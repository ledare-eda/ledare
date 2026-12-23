// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic pure-Rust SVG renderer for [`Scene`], providing an instant
//! static vector diagram (Logical or Proportional) with KLayout layer colors,
//! stipple patterns, unioned polygons, symmetry axis, margin headers, calm
//! via glyphs, and non-overlapping priority labels.

use std::fmt::Write;

use gds_view::data::Fill;

use crate::scene::Scene;

/// Renders `scene` as a self-contained deterministic SVG document.
///
/// # Errors
///
/// Returns an error if the requested mode (`logical` or `proportional`) is not
/// available on `scene` (for instance, requesting SVG export on a mask-only
/// scene or proportional mode without lowered routing data).
pub fn render(
    scene: &Scene,
    proportional: bool,
    width: u32,
    height: u32,
) -> Result<String, String> {
    if proportional && !scene.has_proportional {
        return Err(
            "SVG proportional mode requires lowered routing data (--drawn or --lowered-rows)"
                .to_owned(),
        );
    }
    if !proportional && !scene.has_logical {
        return Err(
            "SVG logical mode requires routing IR (--expanded and --rows); SVG export does not support mask-only GDS scenes"
                .to_owned(),
        );
    }
    let use_prop = proportional;
    let extent = if use_prop {
        scene.p_extent
    } else {
        scene.l_extent
    };
    let cell = if use_prop { scene.cell_p } else { scene.cell_l };
    let polys = if use_prop {
        &scene.p_merged
    } else {
        &scene.l_merged
    };

    let w = f64::from(width.max(240));
    let h = f64::from(height.max(180));
    let pad_top = if scene.col_headers.is_empty() {
        24.0
    } else {
        76.0
    };
    let pad_left = if !scene.track_headers.is_empty() {
        92.0
    } else {
        24.0
    };
    let pad_right = if scene.row_headers.is_empty() {
        24.0
    } else {
        96.0
    };
    let pad_bot = 24.0;
    let avail_w = (w - pad_left - pad_right).max(40.0);
    let avail_h = (h - pad_top - pad_bot).max(40.0);
    let ew = (extent[2] - extent[0]).max(1.0);
    let eh = (extent[3] - extent[1]).max(1.0);
    let scale = (avail_w / ew).min(avail_h / eh);
    let ox = pad_left + (avail_w - ew * scale) * 0.5 - extent[0] * scale;
    let oy = pad_top + (avail_h + eh * scale) * 0.5 + extent[1] * scale;
    let to_svg = |x: f64, y: f64| -> (f64, f64) { (x * scale + ox, oy - y * scale) };

    let mut out = String::with_capacity(1 << 15);
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">"
    );
    out.push_str("<defs>");
    for (li, layer) in scene.palette.look.layers.iter().enumerate() {
        if let Fill::Stipple(si) = layer.stipple
            && let Some(stipple) = scene.palette.look.stipples.get(si)
        {
            let sw = stipple
                .rows
                .iter()
                .map(String::len)
                .max()
                .unwrap_or(1)
                .max(1);
            let sh = stipple.rows.len().max(1);
            let _ = write!(
                out,
                "<pattern id=\"p{li}\" width=\"{sw}\" height=\"{sh}\" patternUnits=\"userSpaceOnUse\">"
            );
            for (ry, row_str) in stipple.rows.iter().enumerate() {
                for (rx, b) in row_str.bytes().enumerate() {
                    if b == b'*' {
                        let _ = write!(
                            out,
                            "<rect x=\"{rx}\" y=\"{ry}\" width=\"1\" height=\"1\" fill=\"{}\"/>",
                            layer.fill
                        );
                    }
                }
            }
            out.push_str("</pattern>");
        }
    }
    out.push_str("</defs>");
    let _ = writeln!(
        out,
        "<rect x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" fill=\"#000000\"/>"
    );

    // Cell outline, row-owned territory boxes, multi-frame outlines, symmetry axes.
    let (cx0, cy1) = to_svg(cell[0], cell[1]);
    let (cx1, cy0) = to_svg(cell[2], cell[3]);
    let _ = writeln!(
        out,
        "<rect x=\"{cx0:.1}\" y=\"{cy0:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"none\" stroke=\"#2a303b\" stroke-dasharray=\"4 4\"/>",
        (cx1 - cx0).max(0.0),
        (cy1 - cy0).max(0.0)
    );
    for rg in &scene.row_groups {
        let b = if use_prop { rg.p } else { rg.l };
        let (x0, y1) = to_svg(b[0], b[1]);
        let (x1, y0) = to_svg(b[2], b[3]);
        let _ = writeln!(
            out,
            "<rect x=\"{x0:.1}\" y=\"{y0:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"rgba(255,255,255,0.025)\" stroke=\"rgba(255,255,255,0.14)\" stroke-dasharray=\"3 3\"/>",
            (x1 - x0).max(0.0),
            (y1 - y0).max(0.0)
        );
    }
    if scene.frames.len() > 1 {
        for f in &scene.frames {
            let b = if use_prop { f.p } else { f.l };
            let (x0, y1) = to_svg(b[0], b[1]);
            let (x1, y0) = to_svg(b[2], b[3]);
            let _ = writeln!(
                out,
                "<rect x=\"{x0:.1}\" y=\"{y0:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"none\" stroke=\"#334155\" stroke-dasharray=\"5 3\"/>",
                (x1 - x0).max(0.0),
                (y1 - y0).max(0.0)
            );
        }
        frame_names(scene, use_prop, [cx1, cy1], to_svg, &mut out);
    }
    for ax in &scene.axes {
        let a = if use_prop { ax.p } else { ax.l };
        let (x0, y0) = to_svg(a[0], a[1]);
        let (x1, y1) = to_svg(a[2], a[3]);
        let _ = writeln!(
            out,
            "<line x1=\"{x0:.1}\" y1=\"{y0:.1}\" x2=\"{x1:.1}\" y2=\"{y1:.1}\" stroke=\"#768092\" stroke-dasharray=\"8 3 2 3\" stroke-width=\"0.9\"/>"
        );
    }

    // Unioned polygons layer-by-layer in KLayout draw order.
    for (li, layer) in scene.palette.look.layers.iter().enumerate() {
        if !layer.visible {
            continue;
        }
        let mut d = String::new();
        for poly in polys.iter().filter(|p| p.layer == li) {
            for ring in &poly.loops {
                if ring.len() < 3 {
                    continue;
                }
                for (pi, &(px, py)) in ring.iter().enumerate() {
                    let (sx, sy) = to_svg(px, py);
                    let cmd = if pi == 0 { 'M' } else { 'L' };
                    let _ = write!(d, "{cmd}{sx:.1},{sy:.1}");
                }
                d.push('Z');
            }
        }
        if d.is_empty() {
            continue;
        }
        let (fill_attr, fill_opacity) = match layer.stipple {
            Fill::Hollow => ("none".to_owned(), "1"),
            Fill::Translucent => (layer.fill.clone(), "0.35"),
            Fill::Stipple(_) => (format!("url(#p{li})"), "1"),
        };
        let stroke_w = layer.width.max(1);
        let _ = writeln!(
            out,
            "<path d=\"{d}\" fill=\"{fill_attr}\" fill-opacity=\"{fill_opacity}\" fill-rule=\"evenodd\" stroke=\"{}\" stroke-width=\"{stroke_w}\"/>",
            layer.frame
        );
    }

    // Static calm via glyphs.
    for v in &scene.vias {
        let (vx, vy) = to_svg(
            if use_prop { v.px } else { v.lx },
            if use_prop { v.py } else { v.ly },
        );
        if v.kind == "via" {
            let hs = if v.col_via { 3.6 } else { 3.0 };
            let dash = if v.free_x {
                " stroke-dasharray=\"2 1.2\""
            } else {
                ""
            };
            let _ = writeln!(
                out,
                "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"1\" fill=\"#0b0d11\" stroke=\"#cbd5e1\"{dash}/>",
                vx - hs,
                vy - hs,
                hs * 2.0,
                hs * 2.0
            );
            let _ = writeln!(
                out,
                "<circle cx=\"{vx:.1}\" cy=\"{vy:.1}\" r=\"1.0\" fill=\"#e2e8f0\"/>"
            );
        }
    }

    // Margin row & track headers: every frame's rows at the rightmost
    // frame's edge, and its tracks at the leftmost's.
    let row_margin_x = scene
        .row_headers
        .iter()
        .map(|rh| if use_prop { rh.px } else { rh.lx })
        .fold(f64::NEG_INFINITY, f64::max);
    for rh in &scene.row_headers {
        let (rx, ry) = to_svg(row_margin_x, if use_prop { rh.py } else { rh.ly });
        let _ = writeln!(
            out,
            "<text x=\"{:.1}\" y=\"{:.1}\" fill=\"#cbd5e1\" font-family=\"monospace\" font-size=\"9\">{}</text>",
            rx + 8.0,
            ry + 3.0,
            escape_xml(&rh.name)
        );
    }
    let track_margin_x = scene
        .track_headers
        .iter()
        .map(|th| if use_prop { th.frame_px } else { th.frame_lx })
        .fold(f64::INFINITY, f64::min);
    for th in &scene.track_headers {
        let (tx, ty) = to_svg(track_margin_x, if use_prop { th.py } else { th.ly });
        let _ = writeln!(
            out,
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" fill=\"#94a3b8\" font-family=\"monospace\" font-size=\"8.5\">{}</text>",
            tx - 6.0,
            ty + 3.0,
            escape_xml(&th.name)
        );
    }

    // Priority-ordered non-overlapping labels.
    let mut indices: Vec<usize> = (0..scene.labels.len()).collect();
    indices.sort_by(|&a, &b| {
        scene.labels[b]
            .priority
            .cmp(&scene.labels[a].priority)
            .then_with(|| a.cmp(&b))
    });
    let mut placed: Vec<[f64; 4]> = Vec::new();
    for idx in indices {
        let lbl = &scene.labels[idx];
        if let Some(li) = lbl.layer
            && !scene.palette.look.layers.get(li).is_some_and(|l| l.visible)
        {
            continue;
        }
        let pt = if use_prop { lbl.p } else { lbl.l };
        let (ax, ay) = to_svg(pt[0], pt[1]);
        let lw = ((lbl.text.len() as f64) * 6.0 + 6.0).max(18.0);
        let lh = 13.0;
        let box_rect = [ax - lw * 0.5, ay - lh * 0.5, ax + lw * 0.5, ay + lh * 0.5];
        let collides = placed.iter().any(|p| {
            box_rect[0] < p[2] + 2.0
                && box_rect[2] > p[0] - 2.0
                && box_rect[1] < p[3] + 2.0
                && box_rect[3] > p[1] - 2.0
        });
        if collides {
            continue;
        }
        placed.push(box_rect);
        let bg = if lbl.kind == "device" {
            "rgba(0,0,0,0.72)"
        } else {
            "rgba(6,7,9,0.78)"
        };
        let _ = writeln!(
            out,
            "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{lw:.1}\" height=\"{lh:.1}\" rx=\"2\" fill=\"{bg}\"/>\
             <text x=\"{ax:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"{}\" font-family=\"monospace\" font-size=\"9.5\" font-weight=\"600\">{}</text>",
            box_rect[0],
            box_rect[1],
            ay + 3.0,
            lbl.color,
            escape_xml(&lbl.text)
        );
    }

    out.push_str("</svg>\n");
    Ok(out)
}

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}
/// The names of frames that stand side by side, as js/draw_scene.mjs draws them:
/// together under the cell's `bottom`, on as many lines as they need, and left of
/// its `right`.
fn frame_names(
    scene: &Scene,
    use_prop: bool,
    [right, bottom]: [f64; 2],
    to_svg: impl Fn(f64, f64) -> (f64, f64),
    out: &mut String,
) {
    let mut named: Vec<(f64, f64, &str)> = (scene.frames.iter())
        .map(|f| {
            let b = if use_prop { f.p } else { f.l };
            let (x, y) = to_svg(b[0], b[1]);
            (x + 4.0, y, f.name.as_str())
        })
        .collect();
    let lowest = named.iter().map(|n| n.1).fold(bottom, f64::max);
    named.retain(|n| !n.2.is_empty());
    named.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut ends: Vec<f64> = Vec::new();
    for (x, _, name) in named {
        // A character of a 9 px monospaced font is about 5.4 px wide.
        let wide = 5.4 * format!("frame: {name}").chars().count() as f64;
        let x = x.min(right - wide);
        let end = x + wide + 6.0;
        let line = ends.iter().position(|&end| end <= x);
        let line = line.unwrap_or_else(|| {
            ends.push(0.0);
            ends.len() - 1
        });
        ends[line] = end;
        let y = lowest + 11.0 * line as f64;
        let _ = writeln!(
            out,
            "<text x=\"{x:.1}\" y=\"{:.1}\" fill=\"#94a3b8\" font-family=\"monospace\" font-size=\"9\">frame: {}</text>",
            y + 11.0,
            escape_xml(name)
        );
    }
}
