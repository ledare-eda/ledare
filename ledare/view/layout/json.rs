//! Compact JSON serialization of a [`Scene`] for `layout_view.js`, reusing
//! [`gds_view::json`]'s KLayout layer, stipple and escaping writers.

use std::collections::BTreeMap;
use std::fmt::Write;

use gds_view::json::{write_groups, write_layers, write_number, write_stipples, write_string};

use crate::scene::{OverlayKind, Scene};

/// Serializes `scene` (with optional embedded `gds_view` Mask JSON and
/// GDS `(layer, datatype) -> [mask layer indices]` lookup map) as inline
/// JSON safe inside `<script type="application/json">`.
#[must_use]
pub fn json(
    scene: &Scene,
    mask_json: Option<&str>,
    mask_key_layers: Option<&BTreeMap<(i32, i32), Vec<usize>>>,
) -> String {
    let mut out = String::with_capacity(1 << 16);
    out.push_str("{\"title\":");
    write_string(&mut out, &scene.title);
    out.push_str(",\"pdk\":");
    write_string(&mut out, &scene.pdk);
    let initial_mode = if scene.has_logical { "logical" } else { "mask" };
    let _ = write!(
        out,
        ",\"hasLogical\":{},\"hasProp\":{},\"hasMaskGeometry\":{},\"initialMode\":\"{initial_mode}\",\"unit\":",
        bool_str(scene.has_logical),
        bool_str(scene.has_proportional),
        bool_str(scene.has_finished_mask),
    );
    write_number(&mut out, scene.unit_um_per_nm);
    out.push_str(",\"lExtent\":");
    write_box(&mut out, scene.l_extent);
    out.push_str(",\"pExtent\":");
    write_box(&mut out, scene.p_extent);
    out.push_str(",\"cellL\":");
    write_box(&mut out, scene.cell_l);
    out.push_str(",\"cellP\":");
    write_box(&mut out, scene.cell_p);
    out.push_str(",\"layers\":");
    write_layers(&mut out, &scene.palette.look.layers);
    out.push_str(",\"stipples\":");
    write_stipples(&mut out, &scene.palette.look.stipples);
    out.push_str(",\"groups\":");
    write_groups(&mut out, &scene.palette.look.groups);

    // Frames
    out.push_str(",\"frames\":[");
    for (i, f) in scene.frames.iter().enumerate() {
        comma(&mut out, i);
        out.push_str("{\"name\":");
        write_string(&mut out, &f.name);
        out.push_str(",\"l\":");
        write_box(&mut out, f.l);
        out.push_str(",\"p\":");
        write_box(&mut out, f.p);
        out.push_str(",\"lAxis\":");
        write_number(&mut out, f.l_axis_x);
        out.push_str(",\"pAxis\":");
        write_number(&mut out, f.p_axis_x);
        out.push('}');
    }
    out.push(']');

    // Row-owned track territory boxes
    out.push_str(",\"rowGroups\":[");
    for (i, rg) in scene.row_groups.iter().enumerate() {
        comma(&mut out, i);
        out.push_str("{\"label\":");
        write_string(&mut out, &rg.label);
        out.push_str(",\"l\":");
        write_box(&mut out, rg.l);
        out.push_str(",\"p\":");
        write_box(&mut out, rg.p);
        out.push('}');
    }
    out.push(']');

    // Always-visible faint dash-dot symmetry axes
    out.push_str(",\"axes\":[");
    for (i, ax) in scene.axes.iter().enumerate() {
        comma(&mut out, i);
        out.push_str("{\"l\":");
        write_box(&mut out, ax.l);
        out.push_str(",\"p\":");
        write_box(&mut out, ax.p);
        out.push('}');
    }
    out.push(']');

    // Top column header rail
    out.push_str(",\"colHeaders\":[");
    for (i, c) in scene.col_headers.iter().enumerate() {
        comma(&mut out, i);
        let _ = write!(out, "{{\"entity\":{},\"name\":", c.entity);
        write_string(&mut out, &c.name);
        let _ = write!(out, ",\"pin\":{},\"freedom\":", bool_str(c.pin));
        write_string(&mut out, &c.freedom);
        out.push_str(",\"lx\":");
        write_number(&mut out, c.lx);
        out.push_str(",\"px\":");
        write_number(&mut out, c.px);
        out.push_str(",\"ly0\":");
        write_number(&mut out, c.l_y0);
        out.push_str(",\"ly1\":");
        write_number(&mut out, c.l_y1);
        out.push_str(",\"py0\":");
        write_number(&mut out, c.p_y0);
        out.push_str(",\"py1\":");
        write_number(&mut out, c.p_y1);
        out.push_str(",\"net\":");
        write_opt_usize(&mut out, c.net);
        out.push_str(",\"layer\":");
        write_opt_usize(&mut out, c.layer);
        out.push('}');
    }
    out.push(']');

    // Left / inline track headers
    out.push_str(",\"trackHeaders\":[");
    for (i, tr) in scene.track_headers.iter().enumerate() {
        comma(&mut out, i);
        let _ = write!(out, "{{\"entity\":{},\"name\":", tr.entity);
        write_string(&mut out, &tr.name);
        let _ = write!(
            out,
            ",\"pin\":{},\"margin\":{},\"lx\":",
            bool_str(tr.pin),
            bool_str(tr.margin)
        );
        write_number(&mut out, tr.lx);
        out.push_str(",\"ly\":");
        write_number(&mut out, tr.ly);
        out.push_str(",\"px\":");
        write_number(&mut out, tr.px);
        out.push_str(",\"py\":");
        write_number(&mut out, tr.py);
        out.push_str(",\"frameLx\":");
        write_number(&mut out, tr.frame_lx);
        out.push_str(",\"framePx\":");
        write_number(&mut out, tr.frame_px);
        out.push_str(",\"net\":");
        write_opt_usize(&mut out, tr.net);
        out.push('}');
    }
    out.push(']');

    // Right / inline row headers with polarity/kind badges
    out.push_str(",\"rowHeaders\":[");
    for (i, rh) in scene.row_headers.iter().enumerate() {
        comma(&mut out, i);
        let _ = write!(out, "{{\"entity\":{},\"name\":", rh.entity);
        write_string(&mut out, &rh.name);
        let _ = write!(out, ",\"pin\":{},\"badge\":", bool_str(rh.pin));
        write_string(&mut out, &rh.badge);
        out.push_str(",\"badgeKind\":");
        write_string(&mut out, &rh.badge_kind);
        let _ = write!(out, ",\"margin\":{},\"lx\":", bool_str(rh.margin));
        write_number(&mut out, rh.lx);
        out.push_str(",\"ly\":");
        write_number(&mut out, rh.ly);
        out.push_str(",\"px\":");
        write_number(&mut out, rh.px);
        out.push_str(",\"py\":");
        write_number(&mut out, rh.py);
        out.push_str(",\"lTop\":");
        write_number(&mut out, rh.l_top);
        out.push_str(",\"pTop\":");
        write_number(&mut out, rh.p_top);
        out.push('}');
    }
    out.push(']');

    // Row gap & inter-frame gap annotations
    out.push_str(",\"gapLabels\":[");
    for (i, g) in scene.gap_labels.iter().enumerate() {
        comma(&mut out, i);
        out.push_str("{\"lText\":");
        write_string(&mut out, &g.l_text);
        out.push_str(",\"pText\":");
        write_string(&mut out, &g.p_text);
        let _ = write!(
            out,
            ",\"exact\":{},\"vert\":{},\"lx\":",
            bool_str(g.exact),
            bool_str(g.vertical)
        );
        write_number(&mut out, g.lx);
        out.push_str(",\"ly\":");
        write_number(&mut out, g.ly);
        out.push_str(",\"px\":");
        write_number(&mut out, g.px);
        out.push_str(",\"py\":");
        write_number(&mut out, g.py);
        out.push('}');
    }
    out.push(']');

    // Calm static via / free-end / edge-triangle glyphs
    out.push_str(",\"vias\":[");
    for (i, v) in scene.vias.iter().enumerate() {
        comma(&mut out, i);
        let _ = write!(out, "{{\"entity\":{},\"kind\":", v.entity);
        write_string(&mut out, &v.kind);
        let _ = write!(
            out,
            ",\"freeX\":{},\"colVia\":{},\"way\":",
            bool_str(v.free_x),
            bool_str(v.col_via)
        );
        write_string(&mut out, &v.way);
        let _ = write!(out, ",\"noEndPad\":{},\"lx\":", bool_str(v.no_end_pad));
        write_number(&mut out, v.lx);
        out.push_str(",\"ly\":");
        write_number(&mut out, v.ly);
        out.push_str(",\"px\":");
        write_number(&mut out, v.px);
        out.push_str(",\"py\":");
        write_number(&mut out, v.py);
        out.push_str(",\"net\":");
        write_opt_usize(&mut out, v.net);
        out.push('}');
    }
    out.push(']');

    // Morph rectangles: [layer, l0,l1,l2,l3, p0,p1,p2,p3, net|null, dev|null, ent|null, group]
    out.push_str(",\"morph\":[");
    for (i, m) in scene.morph_rects.iter().enumerate() {
        comma(&mut out, i);
        let _ = write!(out, "[{},", m.layer);
        for v in m.l {
            write_number(&mut out, v);
            out.push(',');
        }
        for v in m.p {
            write_number(&mut out, v);
            out.push(',');
        }
        write_opt_usize(&mut out, m.net);
        out.push(',');
        write_opt_usize(&mut out, m.device);
        out.push(',');
        write_opt_usize(&mut out, m.entity);
        let _ = write!(out, ",{}]", m.group);
    }
    out.push(']');

    // Exact orthogonal-unioned polygons at rest (`lPolys`/`pPolys` split by
    // entity for per-entity hover; `lMerged`/`pMerged` merged across same-net
    // routing segments & via pads for seamless bends).
    out.push_str(",\"lPolys\":");
    write_union_polys(&mut out, &scene.l_polys);
    out.push_str(",\"pPolys\":");
    write_union_polys(&mut out, &scene.p_polys);
    out.push_str(",\"lMerged\":");
    write_union_polys(&mut out, &scene.l_merged);
    out.push_str(",\"pMerged\":");
    write_union_polys(&mut out, &scene.p_merged);
    out.push_str(",\"maskPolys\":");
    write_union_polys(&mut out, &scene.mask_polys);

    // Devices
    out.push_str(",\"devices\":[");
    for (i, d) in scene.devices.iter().enumerate() {
        comma(&mut out, i);
        out.push_str("{\"name\":");
        write_string(&mut out, &d.name);
        out.push_str(",\"kind\":");
        write_string(&mut out, &d.kind);
        out.push_str(",\"summary\":");
        write_string(&mut out, &d.summary);
        out.push_str(",\"row\":");
        write_string(&mut out, &d.row);
        out.push_str(",\"nets\":");
        write_strings(&mut out, &d.nets);
        out.push_str(",\"mate\":");
        write_string(&mut out, &d.mate);
        let _ = write!(out, ",\"matched\":{},\"lBox\":", bool_str(d.matched));
        write_box(&mut out, d.l_box);
        out.push_str(",\"pBox\":");
        write_box(&mut out, d.p_box);
        out.push_str(",\"detail\":");
        write_string(&mut out, &d.detail);
        out.push('}');
    }
    out.push(']');

    // Nets
    out.push_str(",\"nets\":[");
    for (i, n) in scene.nets.iter().enumerate() {
        comma(&mut out, i);
        out.push_str("{\"name\":");
        write_string(&mut out, &n.name);
        out.push_str(",\"role\":");
        write_string(&mut out, &n.role);
        out.push_str(",\"dir\":");
        write_string(&mut out, &n.direction);
        out.push_str(",\"edge\":");
        write_string(&mut out, &n.edge);
        out.push_str(",\"color\":");
        write_string(&mut out, &n.color);
        out.push_str(",\"mate\":");
        write_string(&mut out, &n.mate);
        out.push_str(",\"rules\":");
        write_strings(&mut out, &n.rules);
        out.push_str(",\"devices\":");
        write_strings(&mut out, &n.devices);
        out.push('}');
    }
    out.push(']');

    // Statements
    out.push_str(",\"statements\":[");
    for (i, s) in scene.statements.iter().enumerate() {
        comma(&mut out, i);
        out.push_str("{\"id\":");
        write_string(&mut out, &s.id);
        out.push_str(",\"kind\":");
        write_string(&mut out, &s.kind);
        out.push_str(",\"badge\":");
        write_string(&mut out, &s.badge);
        out.push_str(",\"title\":");
        write_string(&mut out, &s.title);
        out.push_str(",\"source\":");
        write_string(&mut out, &s.source);
        out.push_str(",\"why\":");
        write_string(&mut out, &s.why);
        out.push_str(",\"detail\":");
        write_string(&mut out, &s.detail);
        out.push_str(",\"nets\":");
        write_usizes(&mut out, &s.nets);
        out.push_str(",\"devices\":");
        write_usizes(&mut out, &s.devices);
        out.push_str(",\"entities\":");
        write_usizes(&mut out, &s.entities);
        out.push_str(",\"overlays\":");
        write_overlays(&mut out, &s.overlays);
        out.push('}');
    }
    out.push(']');

    // Interactive entities
    out.push_str(",\"entities\":[");
    for (i, e) in scene.entities.iter().enumerate() {
        comma(&mut out, i);
        out.push_str("{\"name\":");
        write_string(&mut out, &e.name);
        out.push_str(",\"kind\":");
        write_string(&mut out, &e.kind);
        out.push_str(",\"title\":");
        write_string(&mut out, &e.title);
        out.push_str(",\"source\":");
        write_string(&mut out, &e.source);
        out.push_str(",\"net\":");
        write_opt_usize(&mut out, e.net);
        out.push_str(",\"device\":");
        write_opt_usize(&mut out, e.device);
        out.push_str(",\"layer\":");
        write_opt_usize(&mut out, e.layer);
        out.push_str(",\"anchored\":");
        match e.anchored {
            Some(true) => out.push_str("true"),
            Some(false) => out.push_str("false"),
            None => out.push_str("null"),
        }
        out.push_str(",\"freedom\":");
        write_string(&mut out, &e.freedom);
        out.push_str(",\"lBox\":");
        write_box(&mut out, e.l_box);
        out.push_str(",\"pBox\":");
        write_box(&mut out, e.p_box);
        out.push_str(",\"detail\":");
        write_string(&mut out, &e.detail);
        out.push_str(",\"heldBy\":");
        write_strings(&mut out, &e.held_by);
        out.push_str(",\"leftOpen\":");
        write_strings(&mut out, &e.left_open);
        out.push_str(",\"propNote\":");
        write_string(&mut out, &e.prop_note);
        out.push_str(",\"mates\":");
        write_usizes(&mut out, &e.mates);
        out.push_str(",\"nbrs\":");
        write_usizes(&mut out, &e.nbrs);
        out.push_str(",\"unord\":");
        write_usizes(&mut out, &e.unord);
        out.push_str(",\"statements\":");
        write_usizes(&mut out, &e.statements);
        out.push_str(",\"overlays\":");
        write_overlays(&mut out, &e.overlays);
        out.push('}');
    }
    out.push(']');

    // Labels
    out.push_str(",\"labels\":[");
    for (i, l) in scene.labels.iter().enumerate() {
        comma(&mut out, i);
        out.push('[');
        write_string(&mut out, &l.text);
        out.push(',');
        write_string(&mut out, &l.kind);
        out.push(',');
        write_number(&mut out, l.l[0]);
        out.push(',');
        write_number(&mut out, l.l[1]);
        out.push(',');
        write_number(&mut out, l.p[0]);
        out.push(',');
        write_number(&mut out, l.p[1]);
        out.push(',');
        write_string(&mut out, &l.color);
        out.push(',');
        write_opt_usize(&mut out, l.layer);
        out.push(',');
        write_opt_usize(&mut out, l.net);
        out.push(',');
        write_opt_usize(&mut out, l.device);
        out.push(',');
        write_opt_usize(&mut out, l.entity);
        let _ = write!(out, ",{}]", l.priority);
    }
    out.push_str("],\"mask\":");
    match mask_json {
        Some(mask) => out.push_str(mask),
        None => out.push_str("null"),
    }
    out.push_str(",\"maskKeyLayers\":");
    match mask_key_layers {
        Some(map) => {
            out.push('{');
            for (i, ((layer, dt), indices)) in map.iter().enumerate() {
                comma(&mut out, i);
                let _ = write!(out, "\"{layer}/{dt}\":");
                write_usizes(&mut out, indices);
            }
            out.push('}');
        }
        None => out.push_str("null"),
    }
    out.push('}');
    out
}

fn write_union_polys(out: &mut String, polys: &[crate::scene::UnionPoly]) {
    out.push('[');
    for (i, p) in polys.iter().enumerate() {
        comma(out, i);
        let _ = write!(out, "[{},[", p.layer);
        for (li, ring) in p.loops.iter().enumerate() {
            comma(out, li);
            out.push('[');
            for (pi, &(x, y)) in ring.iter().enumerate() {
                comma(out, pi);
                write_number(out, x);
                out.push(',');
                write_number(out, y);
            }
            out.push(']');
        }
        out.push_str("],");
        write_opt_usize(out, p.net);
        out.push(',');
        write_opt_usize(out, p.device);
        out.push(',');
        write_opt_usize(out, p.entity);
        if let Some((gl, gdt)) = p.gds_key {
            let _ = write!(out, ",\"{gl}/{gdt}\"");
        }
        out.push(']');
    }
    out.push(']');
}

fn write_overlays(out: &mut String, overlays: &[OverlayKind]) {
    out.push('[');
    for (i, ov) in overlays.iter().enumerate() {
        comma(out, i);
        match ov {
            OverlayKind::RangeBand {
                l,
                p,
                hard_l,
                hard_p,
            } => {
                out.push_str("{\"k\":\"range\",\"l\":");
                write_box(out, *l);
                out.push_str(",\"p\":");
                write_box(out, *p);
                if let (Some(hl), Some(hp)) = (hard_l, hard_p) {
                    out.push_str(",\"hardL\":");
                    write_box(out, *hl);
                    out.push_str(",\"hardP\":");
                    write_box(out, *hp);
                }
                out.push('}');
            }
            OverlayKind::Axis { l, p, label } => {
                out.push_str("{\"k\":\"axis\",\"l\":");
                write_box(out, *l);
                out.push_str(",\"p\":");
                write_box(out, *p);
                out.push_str(",\"label\":");
                write_string(out, label);
                out.push('}');
            }
            OverlayKind::Mate { l, p, label } => {
                out.push_str("{\"k\":\"mate\",\"l\":");
                write_box(out, *l);
                out.push_str(",\"p\":");
                write_box(out, *p);
                out.push_str(",\"label\":");
                write_string(out, label);
                out.push('}');
            }
            OverlayKind::HardWall {
                l,
                p,
                label,
                horizontal,
                side,
            } => {
                out.push_str("{\"k\":\"wall\",\"l\":");
                write_box(out, *l);
                out.push_str(",\"p\":");
                write_box(out, *p);
                out.push_str(",\"label\":");
                write_string(out, label);
                let _ = write!(
                    out,
                    ",\"horiz\":{},\"side\":{side}}}",
                    bool_str(*horizontal)
                );
            }
            OverlayKind::FreeArrow { l, p, label } => {
                out.push_str("{\"k\":\"arrow\",\"l\":");
                write_box(out, *l);
                out.push_str(",\"p\":");
                write_box(out, *p);
                out.push_str(",\"label\":");
                write_string(out, label);
                out.push('}');
            }
            OverlayKind::Band { l, p, label, tone } => {
                out.push_str("{\"k\":\"band\",\"l\":");
                write_box(out, *l);
                out.push_str(",\"p\":");
                write_box(out, *p);
                out.push_str(",\"label\":");
                write_string(out, label);
                out.push_str(",\"tone\":");
                write_string(out, tone);
                out.push('}');
            }
            OverlayKind::Badge { l, p, label, tone } => {
                out.push_str("{\"k\":\"badge\",\"l\":[");
                write_number(out, l[0]);
                out.push(',');
                write_number(out, l[1]);
                out.push_str("],\"p\":[");
                write_number(out, p[0]);
                out.push(',');
                write_number(out, p[1]);
                out.push_str("],\"label\":");
                write_string(out, label);
                out.push_str(",\"tone\":");
                write_string(out, tone);
                out.push('}');
            }
        }
    }
    out.push(']');
}

const fn bool_str(b: bool) -> &'static str {
    if b { "true" } else { "false" }
}

fn write_box(out: &mut String, b: [f64; 4]) {
    out.push('[');
    for (i, v) in b.into_iter().enumerate() {
        comma(out, i);
        write_number(out, v);
    }
    out.push(']');
}

fn write_strings(out: &mut String, values: &[String]) {
    out.push('[');
    for (i, v) in values.iter().enumerate() {
        comma(out, i);
        write_string(out, v);
    }
    out.push(']');
}

fn write_usizes(out: &mut String, values: &[usize]) {
    out.push('[');
    for (i, &v) in values.iter().enumerate() {
        comma(out, i);
        let _ = write!(out, "{v}");
    }
    out.push(']');
}

fn write_opt_usize(out: &mut String, value: Option<usize>) {
    match value {
        Some(v) => {
            let _ = write!(out, "{v}");
        }
        None => out.push_str("null"),
    }
}

fn comma(out: &mut String, index: usize) {
    if index > 0 {
        out.push(',');
    }
}
