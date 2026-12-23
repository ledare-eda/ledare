// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Phase 3: frames, symmetry axes, placed rows (transistor, passive, tap,
//! guard ring, instance), row headers, contacts, and nwell geometry.

use std::collections::{BTreeMap, BTreeSet};

use placed_rust_proto::ledare::rows::contact;
use placement_rust_proto::ledare::rows::declared_row;

use super::SceneInput;
use super::child_boundary::{ResolvedChildPlacement, map_rect_between_outlines};
use super::interface::{rect_i64_to_f64, rects_bounds_i64, transform_region_rects};
use super::mask::passives::{passive_contact_rects, rects_enclose_f64};
use super::mask::{rects_overlap_f64, rects_touch_f64};
use super::netlist::NetlistData;
use super::routing::{map_prop_rect_to_logical, rows_envelope, union_rect_slice};
use super::transistors::{decl_str, emit_transistor_row, row_badge, row_kind_name, union_box};
use super::types::{
    AxisItem, ColHeaderItem, EntityItem, FrameBox, GapLabelItem, LabelItem, MaskRawShape,
    MorphRect, RowHeaderItem, TrackHeaderItem, ViaGlyphItem,
};
use crate::logical::RowKind;

pub(super) struct SceneGeom {
    pub(super) morph_rects: Vec<MorphRect>,
    pub(super) prop_only_rects: Vec<MorphRect>,
    pub(super) entities: Vec<EntityItem>,
    pub(super) entity_by_name: BTreeMap<String, usize>,
    pub(super) labels: Vec<LabelItem>,
    pub(super) col_headers: Vec<ColHeaderItem>,
    pub(super) track_headers: Vec<TrackHeaderItem>,
    pub(super) row_headers: Vec<RowHeaderItem>,
    pub(super) gap_labels: Vec<GapLabelItem>,
    pub(super) vias: Vec<ViaGlyphItem>,
    pub(super) next_group: usize,
    pub(super) multi_frame: bool,
    pub(super) first_frame_key: String,
    pub(super) frames: Vec<FrameBox>,
    pub(super) frame_p_by_key: BTreeMap<String, [f64; 4]>,
    pub(super) frame_l_by_key: BTreeMap<String, [f64; 4]>,
    pub(super) cell_p: [f64; 4],
    pub(super) cell_l: [f64; 4],
    pub(super) axes: Vec<AxisItem>,
    pub(super) passive_mask_shapes: Vec<MaskRawShape>,
    pub(super) passive_mask_devices: BTreeSet<usize>,
}

pub(super) fn build(ctx: &SceneInput<'_>, netlist: &mut NetlistData) -> SceneGeom {
    let inputs = ctx.inputs;
    let rows_prop = ctx.rows_prop;
    let logical = &ctx.logical;
    let origin_by_name = &ctx.origin_by_name;
    let top_module = ctx.top_module;
    let top_geom = ctx.top_geom;
    let palette = &ctx.palette;
    let prop_points = &ctx.prop_points;
    let prop_row_by_name = &ctx.prop_row_by_name;
    let format_loc = |start: u32| ctx.format_loc(start);
    let layer_idx = |name: &str| ctx.layer_idx(name);
    let gds_key = |name: &str| ctx.gds_key(name);
    let NetlistData {
        net_index,
        devices,
        device_index,
        row_devices,
        nwell_rects_p,
        ..
    } = netlist;
    // -------------------------------------------------------------------------
    // 3. Build Frames, Axes, Rows, Row Headers, Contacts, and Nwell
    // -------------------------------------------------------------------------
    let mut morph_rects: Vec<MorphRect> = Vec::new();
    let mut entities: Vec<EntityItem> = Vec::new();
    let mut entity_by_name: BTreeMap<String, usize> = BTreeMap::new();
    let mut labels: Vec<LabelItem> = Vec::new();
    let col_headers: Vec<ColHeaderItem> = Vec::new();
    let track_headers: Vec<TrackHeaderItem> = Vec::new();
    let mut row_headers: Vec<RowHeaderItem> = Vec::new();
    let gap_labels: Vec<GapLabelItem> = Vec::new();
    let vias: Vec<ViaGlyphItem> = Vec::new();
    let mut next_group = 1usize;

    let multi_frame = logical.frames.len() > 1;
    let first_frame_key = logical
        .frames
        .first()
        .map(|f| f.name.clone())
        .unwrap_or_default();

    let mut frames: Vec<FrameBox> = Vec::new();
    let mut frame_p_by_key: BTreeMap<String, [f64; 4]> = BTreeMap::new();
    let mut frame_l_by_key: BTreeMap<String, [f64; 4]> = BTreeMap::new();
    for (idx, lf) in logical.frames.iter().enumerate() {
        let (p_box, p_axis_x) = if let Some(pf) = rows_prop.frames.get(idx) {
            let env = pf.envelope.as_option().or(pf.extent.as_option());
            if let Some(e) = env {
                (
                    [e.x0 as f64, e.y0 as f64, e.x1 as f64, e.y1 as f64],
                    pf.offset as f64,
                )
            } else {
                ([lf.x0, lf.y0, lf.x1, lf.y1], lf.axis_x)
            }
        } else {
            let b = rows_envelope(rows_prop).unwrap_or([lf.x0, lf.y0, lf.x1, lf.y1]);
            (b, lf.centre_nm.unwrap_or((b[0] + b[2]) * 0.5))
        };
        frame_l_by_key.insert(lf.name.clone(), [lf.x0, lf.y0, lf.x1, lf.y1]);
        frame_p_by_key.insert(lf.name.clone(), p_box);
        frames.push(FrameBox {
            name: if !lf.label.is_empty() {
                lf.label.clone()
            } else {
                lf.name.clone()
            },
            l: [lf.x0, lf.y0, lf.x1, lf.y1],
            p: p_box,
            l_axis_x: lf.axis_x,
            p_axis_x,
        });
    }

    // Proportional cell bounding box (rows + lowered points, cleanly framed).
    let mut cell_p = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for r in &rows_prop.rows {
        if let Some(e) = r.envelope.as_option() {
            cell_p[0] = cell_p[0].min(e.x0 as f64);
            cell_p[1] = cell_p[1].min(e.y0 as f64);
            cell_p[2] = cell_p[2].max(e.x1 as f64);
            cell_p[3] = cell_p[3].max(e.y1 as f64);
        }
    }
    for &(px, py) in prop_points.values() {
        cell_p[0] = cell_p[0].min(px);
        cell_p[1] = cell_p[1].min(py);
        cell_p[2] = cell_p[2].max(px);
        cell_p[3] = cell_p[3].max(py);
    }
    if !cell_p[0].is_finite() {
        cell_p = logical.cell_box;
    } else {
        cell_p = [
            cell_p[0] - 240.0,
            cell_p[1] - 240.0,
            cell_p[2] + 240.0,
            cell_p[3] + 240.0,
        ];
    }
    let cell_l = logical.cell_box;

    // Always-visible faint dash-dot symmetry axis line(s).
    let mut axes: Vec<AxisItem> = Vec::new();
    for (idx, lf) in logical.frames.iter().enumerate() {
        if lf.has_axis {
            let p_ax = lf
                .centre_nm
                .or_else(|| frames.get(idx).map(|f| f.p_axis_x))
                .unwrap_or(0.0);
            let pf = frames
                .get(idx)
                .map_or(cell_p, |f| [f.p[0], f.p[1], f.p[2], f.p[3]]);
            axes.push(AxisItem {
                l: [lf.axis_x, cell_l[1] - 6.0, lf.axis_x, cell_l[3] + 6.0],
                p: [
                    p_ax,
                    pf[1].min(cell_p[1]) - 180.0,
                    p_ax,
                    pf[3].max(cell_p[3]) + 180.0,
                ],
            });
        }
    }

    // Emit Rows (Transistors with piecewise-linear Logical X & per-finger
    // attribution, Taps, Capacitors, Resistors, Diodes, Child Cells).
    //
    // Build a lookup from row name -> exact placed shapes from `rows_prop.shapes`
    // (via `rows_prop.owners`) so Proportional mode renders true lowered silicon
    // geometry (channel lengths, poly overhangs & gate straps, split diffusions,
    // tap heights, row metal straps, and passive plates/bodies) instead of
    // synthetic approximations.
    let mut shape_owner: BTreeMap<usize, &str> = BTreeMap::new();
    for o in &rows_prop.owners {
        if o.shape >= 0 {
            shape_owner.insert(o.shape as usize, o.row.as_str());
        }
    }
    let mut row_shapes_by_name: BTreeMap<&str, Vec<&cell_rust_proto::ledare::Shape>> =
        BTreeMap::new();
    let mut unowned_taps: Vec<&cell_rust_proto::ledare::Shape> = Vec::new();
    for (idx, sh) in rows_prop.shapes.iter().enumerate() {
        if let Some(&rname) = shape_owner.get(&idx) {
            row_shapes_by_name.entry(rname).or_default().push(sh);
        } else if sh.layer == "tap" {
            unowned_taps.push(sh);
        }
    }

    // Extra Proportional-only shapes (e.g. poly gate straps, row M1 jumpers,
    // `$native_join` / `$pad_join` bridges) that union into `p_polys`/`p_merged`
    // without cluttering Logical mode or distorting the Logical <-> Proportional
    // 1-to-1 morph.
    let mut prop_only_rects: Vec<MorphRect> = Vec::new();
    let mut passive_mask_shapes: Vec<MaskRawShape> = Vec::new();
    let mut passive_mask_devices: BTreeSet<usize> = BTreeSet::new();

    let mut dev_l_bounds: BTreeMap<usize, [f64; 4]> = BTreeMap::new();
    let mut dev_p_bounds: BTreeMap<usize, [f64; 4]> = BTreeMap::new();

    for (rname, lrow) in &logical.rows {
        let p_row = prop_row_by_name.get(rname.as_str()).copied();
        let p_env = p_row
            .and_then(|r| r.envelope.as_option())
            .map(|e| [e.x0 as f64, e.y0 as f64, e.x1 as f64, e.y1 as f64])
            .unwrap_or([lrow.x0, lrow.y0, lrow.x1, lrow.y1]);
        let l_env = [lrow.x0, lrow.y0, lrow.x1, lrow.y1];

        let origin_key = format!("row.{rname}");
        let src = origin_by_name
            .get(origin_key.as_str())
            .map(|o| format_loc(o.start))
            .unwrap_or_default();
        let kind_str = row_kind_name(lrow.kind);

        let ent_idx = entities.len();
        entity_by_name.insert(format!("row.{rname}"), ent_idx);
        entity_by_name.insert(rname.clone(), ent_idx);

        let row_net = p_row
            .and_then(|r| r.rail.as_option())
            .and_then(|c| c.shape.as_option())
            .and_then(|s| net_index.get(&s.net).copied());

        let rdevs = row_devices.get(rname).cloned().unwrap_or_default();
        let mut held_by = lrow.held_by.clone();
        if !rdevs.is_empty() {
            held_by.insert(0, format!("Holds {}.", rdevs.join(", ")));
        }
        if held_by.is_empty() {
            held_by.push(format!("{kind_str} placed by rows."));
        }
        // What its gaps leave open is the row's gap sentence (logical's
        // `row_gaps_sentence`), among what it holds where they are pinned.
        let left_open = lrow.left_open.clone();
        let prop_note = format!(
            "Silicon box: {:.2} × {:.2} µm (y = {:.2}..{:.2} µm).",
            (p_env[2] - p_env[0]) * 1e-3,
            (p_env[3] - p_env[1]) * 1e-3,
            p_env[1] * 1e-3,
            p_env[3] * 1e-3
        );
        let detail = if rdevs.is_empty() {
            format!("{kind_str} `{rname}`. {prop_note}")
        } else {
            format!(
                "{kind_str} `{rname}` holding {}. {prop_note}",
                rdevs.join(", ")
            )
        };

        entities.push(EntityItem {
            name: rname.clone(),
            kind: kind_str.to_owned(),
            title: format!("{kind_str} `{rname}`"),
            source: src,
            net: row_net,
            device: None,
            layer: None,
            anchored: Some(true),
            freedom: "anchored".to_owned(),
            l_box: l_env,
            p_box: p_env,
            detail,
            held_by,
            left_open,
            prop_note,
            mates: Vec::new(),
            nbrs: Vec::new(),
            unord: Vec::new(),
            listed: Vec::new(),
            mask_nbrs: Vec::new(),
            statements: Vec::new(),
            overlays: Vec::new(),
        });

        // Row header badge (`[P]`, `[N]`, `[C]`, `[R]`, `[D]`, `[X]`, or rail).
        let (badge, badge_kind) = row_badge(
            lrow.kind,
            &rdevs,
            device_index,
            devices,
            p_env,
            nwell_rects_p,
        );
        // Every frame's rows are labelled in the right margin, from their
        // frame's right edge (the user's decision of 2026-11-26).
        let frame_l_box = frame_l_by_key.get(&lrow.frame).copied().unwrap_or(cell_l);
        let frame_p_box = frame_p_by_key.get(&lrow.frame).copied().unwrap_or(cell_p);
        row_headers.push(RowHeaderItem {
            entity: ent_idx,
            name: rname.clone(),
            pin: lrow.pinned,
            badge: badge.to_owned(),
            badge_kind: badge_kind.to_owned(),
            lx: frame_l_box[2],
            ly: (l_env[1] + l_env[3]) * 0.5,
            px: frame_p_box[2],
            py: (p_env[1] + p_env[3]) * 0.5,
        });

        // Draw row shapes per kind.
        let row_shapes = row_shapes_by_name
            .get(rname.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let mut emitted_row_metal: Vec<[f64; 4]> = Vec::new();
        // The row's children drawn from their interfaces, whose pins are
        // their contacts' metal.
        let mut interface_children: Vec<&ResolvedChildPlacement<'_>> = Vec::new();
        match lrow.kind {
            RowKind::Transistors => {
                emit_transistor_row(
                    rname,
                    lrow,
                    l_env,
                    p_env,
                    ent_idx,
                    p_row,
                    row_shapes,
                    inputs.declarations,
                    top_module,
                    top_geom,
                    device_index,
                    net_index,
                    &layer_idx,
                    &gds_key,
                    &mut next_group,
                    &mut morph_rects,
                    &mut prop_only_rects,
                    &mut labels,
                    &mut dev_l_bounds,
                    &mut dev_p_bounds,
                );
            }
            RowKind::Taps => {
                let tap_l = layer_idx("tap");
                let m1_l = layer_idx("m1");
                let g = next_group;
                next_group += 1;
                let cy_l = (l_env[1] + l_env[3]) * 0.5;
                let cy_p = (p_env[1] + p_env[3]) * 0.5;
                let ph = ((p_env[3] - p_env[1]) * 0.42).max(120.0);
                let p_tap = row_shapes
                    .iter()
                    .copied()
                    .chain(unowned_taps.iter().copied())
                    .filter(|s| s.layer == "tap")
                    .filter_map(|s| s.rect.as_option())
                    .map(|r| [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64])
                    .find(|r| {
                        let ry = (r[1] + r[3]) * 0.5;
                        ry >= p_env[1] - 50.0 && ry <= p_env[3] + 50.0
                    })
                    .unwrap_or(p_env);
                morph_rects.push(MorphRect {
                    layer: tap_l,
                    l: [l_env[0], l_env[1] + 2.0, l_env[2], l_env[3] - 2.0],
                    p: p_tap,
                    net: row_net,
                    device: None,
                    entity: Some(ent_idx),
                    group: g,
                    gds_key: gds_key("tap"),
                });
                let p_rail = p_row
                    .and_then(|r| r.rail.as_option())
                    .and_then(|c| c.shape.as_option())
                    .and_then(|s| s.rect.as_option())
                    .map(|r| [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64])
                    .unwrap_or([p_env[0], cy_p - ph * 0.5, p_env[2], cy_p + ph * 0.5]);
                emitted_row_metal.push(p_rail);
                morph_rects.push(MorphRect {
                    layer: m1_l,
                    l: [l_env[0], cy_l - 4.5, l_env[2], cy_l + 4.5],
                    p: p_rail,
                    net: row_net,
                    device: None,
                    entity: Some(ent_idx),
                    group: g,
                    gds_key: gds_key("m1"),
                });
            }
            RowKind::Capacitors => {
                let (cap_name, cap_l) = palette
                    .by_name
                    .get("capm")
                    .map(|&i| ("capm", i))
                    .or_else(|| palette.by_name.get("cap2m").map(|&i| ("cap2m", i)))
                    .or_else(|| palette.by_name.get("m3").map(|&i| ("m3", i)))
                    .unwrap_or_else(|| ("m1", layer_idx("m1")));
                let (bot_name, bot_l) = palette
                    .by_name
                    .get("m3")
                    .map(|&i| ("m3", i))
                    .or_else(|| palette.by_name.get("m4").map(|&i| ("m4", i)))
                    .unwrap_or_else(|| ("m1", layer_idx("m1")));
                let dev_term_p = passive_contact_rects(rname, p_row, device_index);
                let row_dev_ids: Vec<usize> = rdevs
                    .iter()
                    .filter_map(|d| device_index.get(d).copied())
                    .collect();
                let cap_shapes: Vec<(&cell_rust_proto::ledare::Shape, [f64; 4])> = {
                    let mut v: Vec<_> = row_shapes
                        .iter()
                        .copied()
                        .filter(|s| matches!(s.layer.as_str(), "capm" | "cap2m"))
                        .filter_map(|s| {
                            s.rect
                                .as_option()
                                .map(|r| (s, [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64]))
                        })
                        .collect();
                    v.sort_by(|(_, a), (_, b)| {
                        (a[0] + a[2])
                            .total_cmp(&(b[0] + b[2]))
                            .then_with(|| (a[1] + a[3]).total_cmp(&(b[1] + b[3])))
                    });
                    v
                };
                let plate_metals: Vec<(&cell_rust_proto::ledare::Shape, [f64; 4])> = {
                    let mut v: Vec<_> = row_shapes
                        .iter()
                        .copied()
                        .filter(|s| matches!(s.layer.as_str(), "m3" | "m4" | "m5"))
                        .filter_map(|s| {
                            s.rect
                                .as_option()
                                .map(|r| (s, [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64]))
                        })
                        .collect();
                    v.sort_by(|(_, a), (_, b)| {
                        (a[0] + a[2])
                            .total_cmp(&(b[0] + b[2]))
                            .then_with(|| (a[1] + a[3]).total_cmp(&(b[1] + b[3])))
                    });
                    v
                };
                let g = next_group;
                next_group += 1;

                if !cap_shapes.is_empty() || !plate_metals.is_empty() {
                    let mut cap_owners: Vec<Option<usize>> = Vec::with_capacity(cap_shapes.len());
                    for (idx, &(_, cr)) in cap_shapes.iter().enumerate() {
                        let owner = if row_dev_ids.len() == 1 {
                            Some(row_dev_ids[0])
                        } else {
                            let matched: Vec<usize> = dev_term_p
                                .iter()
                                .filter(|(_, pads)| {
                                    pads.iter().any(|pad| rects_overlap_f64(cr, *pad))
                                })
                                .map(|(&di, _)| di)
                                .collect();
                            if matched.len() == 1 {
                                Some(matched[0])
                            } else if cap_shapes.len() == row_dev_ids.len() {
                                Some(row_dev_ids[idx])
                            } else {
                                None
                            }
                        };
                        cap_owners.push(owner);
                    }

                    // Emit bottom/top plate metals attributed per device.
                    let n_bot = plate_metals.len().max(1);
                    let l_bot_step = (l_env[2] - l_env[0]) / n_bot as f64;
                    for (idx, &(s, pr)) in plate_metals.iter().enumerate() {
                        let owner = if row_dev_ids.len() == 1 {
                            Some(row_dev_ids[0])
                        } else {
                            let mut cand: BTreeSet<usize> = BTreeSet::new();
                            for (&di, pads) in &dev_term_p {
                                if pads.iter().any(|pad| rects_overlap_f64(pr, *pad)) {
                                    cand.insert(di);
                                }
                            }
                            for (ci, &(_, cr)) in cap_shapes.iter().enumerate() {
                                if rects_overlap_f64(pr, cr)
                                    && let Some(di) = cap_owners[ci]
                                {
                                    cand.insert(di);
                                }
                            }
                            if cand.len() == 1 {
                                cand.into_iter().next()
                            } else {
                                None
                            }
                        };
                        let lx0 = lrow.map_x(pr[0]).clamp(l_env[0], l_env[2] - 4.0);
                        let lx1 = lrow.map_x(pr[2]).clamp(lx0 + 4.0, l_env[2]);
                        let lr = if lx1 - lx0 >= 4.0 {
                            [lx0, l_env[1], lx1, l_env[3]]
                        } else {
                            [
                                l_env[0] + idx as f64 * l_bot_step,
                                l_env[1],
                                l_env[0] + (idx + 1) as f64 * l_bot_step,
                                l_env[3],
                            ]
                        };
                        let ni = net_index.get(&s.net).copied();
                        let grp =
                            ni.map_or_else(|| owner.map_or(g, |di| 40_000 + di), |n| 10_000 + n);
                        morph_rects.push(MorphRect {
                            layer: layer_idx(&s.layer),
                            l: lr,
                            p: pr,
                            net: ni,
                            device: owner,
                            entity: Some(ent_idx),
                            group: grp,
                            gds_key: gds_key(&s.layer),
                        });
                        if let Some(di) = owner {
                            union_box(&mut dev_l_bounds, di, lr);
                            union_box(&mut dev_p_bounds, di, pr);
                            passive_mask_shapes.push(MaskRawShape {
                                layer: s.layer.clone(),
                                rect: pr,
                                net: None,
                                device: Some(di),
                            });
                            passive_mask_devices.insert(di);
                        }
                    }

                    // Emit top plates (`capm`/`cap2m`) attributed per device.
                    let n_cap = cap_shapes.len().max(1);
                    let l_cap_step = (l_env[2] - l_env[0]) / n_cap as f64;
                    for (idx, &(s, pr)) in cap_shapes.iter().enumerate() {
                        let owner = cap_owners[idx];
                        let lx0 = lrow.map_x(pr[0]).clamp(l_env[0] + 4.0, l_env[2] - 8.0);
                        let lx1 = lrow.map_x(pr[2]).clamp(lx0 + 4.0, l_env[2] - 4.0);
                        let lr = if lx1 - lx0 >= 4.0 {
                            [lx0, l_env[1] + 6.0, lx1, l_env[3] - 6.0]
                        } else {
                            [
                                l_env[0] + idx as f64 * l_cap_step + 4.0,
                                l_env[1] + 6.0,
                                (l_env[0] + (idx + 1) as f64 * l_cap_step - 4.0)
                                    .max(l_env[0] + idx as f64 * l_cap_step + 8.0),
                                l_env[3] - 6.0,
                            ]
                        };
                        let ni = net_index.get(&s.net).copied();
                        let grp =
                            ni.map_or_else(|| owner.map_or(g, |di| 40_000 + di), |n| 10_000 + n);
                        morph_rects.push(MorphRect {
                            layer: layer_idx(&s.layer),
                            l: lr,
                            p: pr,
                            net: ni,
                            device: owner,
                            entity: Some(ent_idx),
                            group: grp,
                            gds_key: gds_key(&s.layer),
                        });
                        if let Some(di) = owner {
                            union_box(&mut dev_l_bounds, di, lr);
                            union_box(&mut dev_p_bounds, di, pr);
                            passive_mask_shapes.push(MaskRawShape {
                                layer: s.layer.clone(),
                                rect: pr,
                                net: None,
                                device: Some(di),
                            });
                            passive_mask_devices.insert(di);
                        }
                    }
                } else {
                    // Synthetic fallback when no placed shapes exist in `row_shapes`.
                    let count = row_dev_ids.len().max(1);
                    let l_step = (l_env[2] - l_env[0]) / count as f64;
                    let p_step = (p_env[2] - p_env[0]) / count as f64;
                    for idx in 0..count {
                        let owner = row_dev_ids.get(idx).copied();
                        let l_box = [
                            l_env[0] + idx as f64 * l_step,
                            l_env[1],
                            l_env[0] + (idx + 1) as f64 * l_step,
                            l_env[3],
                        ];
                        let p_box = [
                            p_env[0] + idx as f64 * p_step,
                            p_env[1],
                            p_env[0] + (idx + 1) as f64 * p_step,
                            p_env[3],
                        ];
                        let dg = owner.map_or(g, |di| 40_000 + di);
                        morph_rects.push(MorphRect {
                            layer: bot_l,
                            l: l_box,
                            p: p_box,
                            net: None,
                            device: owner,
                            entity: Some(ent_idx),
                            group: dg,
                            gds_key: gds_key(bot_name),
                        });
                        morph_rects.push(MorphRect {
                            layer: cap_l,
                            l: [
                                l_box[0] + 6.0,
                                l_box[1] + 6.0,
                                (l_box[2] - 6.0).max(l_box[0] + 8.0),
                                (l_box[3] - 6.0).max(l_box[1] + 8.0),
                            ],
                            p: [
                                p_box[0] + (p_box[2] - p_box[0]) * 0.08,
                                p_box[1] + (p_box[3] - p_box[1]) * 0.08,
                                p_box[2] - (p_box[2] - p_box[0]) * 0.08,
                                p_box[3] - (p_box[3] - p_box[1]) * 0.08,
                            ],
                            net: None,
                            device: owner,
                            entity: Some(ent_idx),
                            group: dg,
                            gds_key: gds_key(cap_name),
                        });
                        if let Some(di) = owner {
                            union_box(&mut dev_l_bounds, di, l_box);
                            union_box(&mut dev_p_bounds, di, p_box);
                        }
                    }
                }
                for &di in &row_dev_ids {
                    let lb = dev_l_bounds.get(&di).copied().unwrap_or(l_env);
                    let pb = dev_p_bounds.get(&di).copied().unwrap_or(p_env);
                    labels.push(LabelItem {
                        text: devices[di].name.clone(),
                        kind: "device".to_owned(),
                        l: [(lb[0] + lb[2]) * 0.5, (lb[1] + lb[3]) * 0.5],
                        p: [(pb[0] + pb[2]) * 0.5, (pb[1] + pb[3]) * 0.5],
                        color: "#f8fafc".to_owned(),
                        layer: Some(cap_l),
                        net: None,
                        device: Some(di),
                        entity: Some(ent_idx),
                        priority: 8,
                    });
                }
            }
            RowKind::CapacitorUnits => {
                let (cap_name, cap_l) = palette
                    .by_name
                    .get("capm")
                    .map(|&i| ("capm", i))
                    .or_else(|| palette.by_name.get("cap2m").map(|&i| ("cap2m", i)))
                    .or_else(|| palette.by_name.get("m3").map(|&i| ("m3", i)))
                    .unwrap_or_else(|| ("m1", layer_idx("m1")));
                let (bot_name, bot_l) = palette
                    .by_name
                    .get("m3")
                    .map(|&i| ("m3", i))
                    .or_else(|| palette.by_name.get("m4").map(|&i| ("m4", i)))
                    .unwrap_or_else(|| ("m1", layer_idx("m1")));
                let places: Vec<String> = inputs
                    .declarations
                    .and_then(|decl| {
                        decl.frames
                            .iter()
                            .flat_map(|f| f.rows.iter())
                            .find_map(|r| {
                                if let Some(declared_row::Row::CapacitorUnits(cu)) = &r.row
                                    && decl_str(cu.name.as_option()).as_deref()
                                        == Some(rname.as_str())
                                {
                                    Some(
                                        cu.places
                                            .iter()
                                            .chain(
                                                cu.right
                                                    .as_option()
                                                    .into_iter()
                                                    .flat_map(|r| r.names.iter()),
                                            )
                                            .cloned()
                                            .collect(),
                                    )
                                } else {
                                    None
                                }
                            })
                    })
                    .unwrap_or_default();
                let contact_by_name: BTreeMap<&str, ([f64; 4], &str)> = p_row
                    .map(|pr| {
                        pr.contacts
                            .iter()
                            .filter_map(|c| {
                                let s = c.shape.as_option()?;
                                let r = s.rect.as_option()?;
                                Some((
                                    c.name.as_str(),
                                    (
                                        [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64],
                                        s.net.as_str(),
                                    ),
                                ))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let cap_shapes: Vec<(&cell_rust_proto::ledare::Shape, [f64; 4])> = row_shapes
                    .iter()
                    .copied()
                    .filter(|s| matches!(s.layer.as_str(), "capm" | "cap2m"))
                    .filter_map(|s| {
                        s.rect
                            .as_option()
                            .map(|r| (s, [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64]))
                    })
                    .collect();
                let bot_shapes: Vec<(&cell_rust_proto::ledare::Shape, [f64; 4])> = row_shapes
                    .iter()
                    .copied()
                    .filter(|s| matches!(s.layer.as_str(), "m3" | "m4" | "m5"))
                    .filter_map(|s| {
                        s.rect
                            .as_option()
                            .map(|r| (s, [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64]))
                    })
                    .collect();
                let count = places.len().max(1);
                let p_step = (p_env[2] - p_env[0]) / count as f64;
                let p_pad = (p_step * 0.08).min(240.0);
                let l_step = (l_env[2] - l_env[0]) / count as f64;
                let mut dev_unit_count: BTreeMap<&str, usize> = BTreeMap::new();
                for idx in 0..count {
                    let place = places.get(idx).map(String::as_str).unwrap_or("");
                    if place == "-" {
                        continue;
                    }
                    let unit_k = *dev_unit_count.entry(place).or_insert(0);
                    *dev_unit_count.entry(place).or_insert(0) += 1;
                    let a_key = format!("{rname}.{place}.a.{unit_k}");
                    let b_key = format!("{rname}.{place}.b.{unit_k}");
                    let a_pad = contact_by_name.get(a_key.as_str()).copied();
                    let b_pad = contact_by_name.get(b_key.as_str()).copied();

                    let px0 = p_env[0] + idx as f64 * p_step + p_pad;
                    let px1 = p_env[0] + (idx + 1) as f64 * p_step - p_pad;
                    let lx0 = l_env[0] + idx as f64 * l_step + 2.5;
                    let lx1 = l_env[0] + (idx + 1) as f64 * l_step - 2.5;
                    let l_tile = [lx0, l_env[1] + 4.0, lx1.max(lx0 + 6.0), l_env[3] - 4.0];
                    let fallback_p_tile = [px0, p_env[1], px1.max(px0 + 100.0), p_env[3]];

                    let matched_cap = a_pad.and_then(|(ap, _)| {
                        cap_shapes
                            .iter()
                            .copied()
                            .find(|&(_, cr)| rects_overlap_f64(cr, ap))
                    });
                    let (p_top, top_layer_name, top_l, top_net) = match matched_cap {
                        Some((s, cr)) => (
                            cr,
                            s.layer.as_str(),
                            layer_idx(&s.layer),
                            net_index.get(&s.net).copied(),
                        ),
                        None => (
                            [
                                fallback_p_tile[0]
                                    + (fallback_p_tile[2] - fallback_p_tile[0]) * 0.1,
                                fallback_p_tile[1]
                                    + (fallback_p_tile[3] - fallback_p_tile[1]) * 0.1,
                                fallback_p_tile[2]
                                    - (fallback_p_tile[2] - fallback_p_tile[0]) * 0.1,
                                fallback_p_tile[3]
                                    - (fallback_p_tile[3] - fallback_p_tile[1]) * 0.1,
                            ],
                            cap_name,
                            cap_l,
                            a_pad.and_then(|(_, n)| net_index.get(n).copied()),
                        ),
                    };
                    let matched_bot = bot_shapes
                        .iter()
                        .copied()
                        .filter(|&(s, br)| {
                            rects_enclose_f64(br, p_top) && b_pad.is_none_or(|(_, bn)| s.net == bn)
                        })
                        .min_by(|(_, a), (_, b)| {
                            let aa = (a[2] - a[0]) * (a[3] - a[1]);
                            let bb = (b[2] - b[0]) * (b[3] - b[1]);
                            aa.total_cmp(&bb)
                        });
                    let (p_bot, bot_layer_name, bot_l_used, bot_net) = match matched_bot {
                        Some((s, br)) => (
                            br,
                            s.layer.as_str(),
                            layer_idx(&s.layer),
                            net_index.get(&s.net).copied(),
                        ),
                        None => (
                            fallback_p_tile,
                            bot_name,
                            bot_l,
                            b_pad.and_then(|(_, n)| net_index.get(n).copied()),
                        ),
                    };
                    let di = device_index.get(place).copied();
                    let g = next_group;
                    next_group += 1;
                    morph_rects.push(MorphRect {
                        layer: bot_l_used,
                        l: l_tile,
                        p: p_bot,
                        net: bot_net,
                        device: di,
                        entity: Some(ent_idx),
                        group: g,
                        gds_key: gds_key(bot_layer_name),
                    });
                    morph_rects.push(MorphRect {
                        layer: top_l,
                        l: [
                            l_tile[0] + 2.5,
                            l_tile[1] + 3.0,
                            l_tile[2] - 2.5,
                            l_tile[3] - 3.0,
                        ],
                        p: p_top,
                        net: top_net,
                        device: di,
                        entity: Some(ent_idx),
                        group: g,
                        gds_key: gds_key(top_layer_name),
                    });
                    if let Some(di) = di {
                        union_box(&mut dev_l_bounds, di, l_tile);
                        union_box(&mut dev_p_bounds, di, p_bot);
                        union_box(&mut dev_p_bounds, di, p_top);
                        if matched_cap.is_some() {
                            passive_mask_shapes.push(MaskRawShape {
                                layer: top_layer_name.to_owned(),
                                rect: p_top,
                                net: None,
                                device: Some(di),
                            });
                            passive_mask_devices.insert(di);
                        }
                        if matched_bot.is_some() {
                            passive_mask_shapes.push(MaskRawShape {
                                layer: bot_layer_name.to_owned(),
                                rect: p_bot,
                                net: None,
                                device: Some(di),
                            });
                            passive_mask_devices.insert(di);
                        }
                    }
                    if !place.is_empty() {
                        labels.push(LabelItem {
                            text: place.to_owned(),
                            kind: "device".to_owned(),
                            l: [(l_tile[0] + l_tile[2]) * 0.5, (l_tile[1] + l_tile[3]) * 0.5],
                            p: [(p_top[0] + p_top[2]) * 0.5, (p_top[1] + p_top[3]) * 0.5],
                            color: "#f8fafc".to_owned(),
                            layer: Some(top_l),
                            net: None,
                            device: di,
                            entity: Some(ent_idx),
                            priority: 7,
                        });
                    }
                }
            }
            RowKind::Resistors => {
                let (res_name, res_l) = palette
                    .by_name
                    .get("resistor")
                    .map(|&i| ("resistor", i))
                    .or_else(|| palette.by_name.get("poly").map(|&i| ("poly", i)))
                    .unwrap_or_else(|| ("m1", layer_idx("m1")));
                let dev_term_p = passive_contact_rects(rname, p_row, device_index);
                let row_dev_ids: Vec<usize> = rdevs
                    .iter()
                    .filter_map(|d| device_index.get(d).copied())
                    .collect();
                let g = next_group;
                next_group += 1;

                // Attribute each `poly` head to its owning resistor via the row's
                // device-tagged terminal contacts (`<row>.<dev>.a`, `<row>.<dev>.b`).
                let row_polys: Vec<([f64; 4], &str, Option<usize>)> = row_shapes
                    .iter()
                    .copied()
                    .filter(|s| s.layer == "poly")
                    .filter_map(|s| {
                        let r = s.rect.as_option()?;
                        let pr = [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
                        let owner = if row_dev_ids.len() == 1 {
                            Some(row_dev_ids[0])
                        } else {
                            let matched: Vec<usize> = dev_term_p
                                .iter()
                                .filter(|(_, pads)| {
                                    pads.iter().any(|pad| rects_overlap_f64(pr, *pad))
                                })
                                .map(|(&di, _)| di)
                                .collect();
                            if matched.len() == 1 {
                                Some(matched[0])
                            } else {
                                None
                            }
                        };
                        Some((pr, s.net.as_str(), owner))
                    })
                    .collect();

                let mut res_bodies: Vec<(&cell_rust_proto::ledare::Shape, [f64; 4])> = row_shapes
                    .iter()
                    .copied()
                    .filter(|s| s.layer == "resistor")
                    .filter_map(|s| {
                        s.rect
                            .as_option()
                            .map(|r| (s, [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64]))
                    })
                    .collect();
                res_bodies.sort_by(|(_, a), (_, b)| {
                    (a[0] + a[2])
                        .total_cmp(&(b[0] + b[2]))
                        .then_with(|| (a[1] + a[3]).total_cmp(&(b[1] + b[3])))
                });

                if !res_bodies.is_empty() {
                    let body_y0 = res_bodies
                        .iter()
                        .map(|(_, r)| r[1])
                        .fold(f64::INFINITY, f64::min);
                    let body_y1 = res_bodies
                        .iter()
                        .map(|(_, r)| r[3])
                        .fold(f64::NEG_INFINITY, f64::max);
                    let body_yspan = (body_y1 - body_y0).max(1.0);
                    let count = res_bodies.len();
                    let l_inner_x0 = l_env[0] + 6.0;
                    let l_inner_x1 = l_env[2] - 6.0;
                    let l_inner_y0 = l_env[1] + 8.0;
                    let l_inner_y1 = (l_env[3] - 8.0).max(l_inner_y0 + 4.0);
                    let l_step = (l_inner_x1 - l_inner_x0) / count as f64;
                    for (idx, &(s, pr)) in res_bodies.iter().enumerate() {
                        let owner = if row_dev_ids.len() == 1 {
                            Some(row_dev_ids[0])
                        } else {
                            let touching: BTreeSet<usize> = row_polys
                                .iter()
                                .filter(|(poly_r, _, _)| rects_touch_f64(*poly_r, pr))
                                .filter_map(|(_, _, po)| *po)
                                .collect();
                            if touching.len() == 1 {
                                touching.into_iter().next()
                            } else {
                                let by_box: Vec<usize> = dev_term_p
                                    .iter()
                                    .filter(|(_, pads)| {
                                        let b = union_rect_slice(pads);
                                        rects_overlap_f64(b, pr) || rects_touch_f64(b, pr)
                                    })
                                    .map(|(&di, _)| di)
                                    .collect();
                                if by_box.len() == 1 {
                                    Some(by_box[0])
                                } else if res_bodies.len() == row_dev_ids.len() {
                                    Some(row_dev_ids[idx])
                                } else {
                                    None
                                }
                            }
                        };
                        let mapped_x0 = lrow.map_x(pr[0]).clamp(l_inner_x0, l_inner_x1 - 3.0);
                        let mapped_x1 = lrow.map_x(pr[2]).clamp(mapped_x0 + 3.0, l_inner_x1);
                        let (lx0, lx1) = if mapped_x1 - mapped_x0 >= 3.0 {
                            (mapped_x0, mapped_x1)
                        } else {
                            let sx0 = l_inner_x0 + idx as f64 * l_step;
                            (sx0, (sx0 + l_step).max(sx0 + 3.0))
                        };
                        let ly0 = l_inner_y0
                            + ((pr[1] - body_y0) / body_yspan) * (l_inner_y1 - l_inner_y0);
                        let ly1 = (l_inner_y0
                            + ((pr[3] - body_y0) / body_yspan) * (l_inner_y1 - l_inner_y0))
                            .max(ly0 + 3.0);
                        let l_body = [lx0, ly0, lx1, ly1];
                        let dg = owner.map_or(g, |di| 40_000 + di);
                        morph_rects.push(MorphRect {
                            layer: layer_idx(&s.layer),
                            l: l_body,
                            p: pr,
                            net: net_index.get(&s.net).copied(),
                            device: owner,
                            entity: Some(ent_idx),
                            group: dg,
                            gds_key: gds_key(&s.layer),
                        });
                        if let Some(di) = owner {
                            union_box(&mut dev_l_bounds, di, l_body);
                            union_box(&mut dev_p_bounds, di, pr);
                            passive_mask_shapes.push(MaskRawShape {
                                layer: s.layer.clone(),
                                rect: pr,
                                net: None,
                                device: Some(di),
                            });
                            passive_mask_devices.insert(di);
                        }
                    }
                    for &(pr, pnet, poly_owner) in &row_polys {
                        let ni = net_index.get(pnet).copied();
                        prop_only_rects.push(MorphRect {
                            layer: layer_idx("poly"),
                            l: l_env,
                            p: pr,
                            net: ni,
                            device: poly_owner,
                            entity: Some(ent_idx),
                            group: ni.map_or_else(
                                || poly_owner.map_or(g, |di| 40_000 + di),
                                |n| 10_000 + n,
                            ),
                            gds_key: gds_key("poly"),
                        });
                        if let Some(di) = poly_owner {
                            union_box(&mut dev_p_bounds, di, pr);
                            passive_mask_shapes.push(MaskRawShape {
                                layer: "poly".to_owned(),
                                rect: pr,
                                net: None,
                                device: Some(di),
                            });
                            passive_mask_devices.insert(di);
                        }
                    }
                    for s in row_shapes {
                        if s.layer == "tap"
                            && let Some(r) = s.rect.as_option()
                        {
                            let pr = [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
                            let ni = net_index.get(&s.net).copied();
                            prop_only_rects.push(MorphRect {
                                layer: layer_idx("tap"),
                                l: l_env,
                                p: pr,
                                net: ni,
                                device: None,
                                entity: Some(ent_idx),
                                group: ni.map_or(g, |n| 10_000 + n),
                                gds_key: gds_key("tap"),
                            });
                        }
                    }
                } else {
                    let count = row_dev_ids.len().max(1);
                    let l_inner_x0 = l_env[0] + 6.0;
                    let l_inner_x1 = l_env[2] - 6.0;
                    let l_step = (l_inner_x1 - l_inner_x0) / count as f64;
                    let p_step = (p_env[2] - p_env[0]) / count as f64;
                    for idx in 0..count {
                        let owner = row_dev_ids.get(idx).copied();
                        let l_body = [
                            l_inner_x0 + idx as f64 * l_step,
                            l_env[1] + 10.0,
                            (l_inner_x0 + (idx + 1) as f64 * l_step)
                                .max(l_inner_x0 + idx as f64 * l_step + 3.0),
                            l_env[3] - 10.0,
                        ];
                        let p_body = [
                            p_env[0] + idx as f64 * p_step,
                            p_env[1],
                            p_env[0] + (idx + 1) as f64 * p_step,
                            p_env[3],
                        ];
                        let dg = owner.map_or(g, |di| 40_000 + di);
                        morph_rects.push(MorphRect {
                            layer: res_l,
                            l: l_body,
                            p: p_body,
                            net: None,
                            device: owner,
                            entity: Some(ent_idx),
                            group: dg,
                            gds_key: gds_key(res_name),
                        });
                        if let Some(di) = owner {
                            union_box(&mut dev_l_bounds, di, l_body);
                            union_box(&mut dev_p_bounds, di, p_body);
                        }
                    }
                }
                for &di in &row_dev_ids {
                    let lb = dev_l_bounds.get(&di).copied().unwrap_or(l_env);
                    let pb = dev_p_bounds.get(&di).copied().unwrap_or(p_env);
                    labels.push(LabelItem {
                        text: devices[di].name.clone(),
                        kind: "device".to_owned(),
                        l: [(lb[0] + lb[2]) * 0.5, (lb[1] + lb[3]) * 0.5],
                        p: [(pb[0] + pb[2]) * 0.5, (pb[1] + pb[3]) * 0.5],
                        color: "#f8fafc".to_owned(),
                        layer: Some(res_l),
                        net: None,
                        device: Some(di),
                        entity: Some(ent_idx),
                        priority: 8,
                    });
                }
            }
            RowKind::Diodes => {
                let diff_l = layer_idx("diff");
                let dev_term_p = passive_contact_rects(rname, p_row, device_index);
                let row_dev_ids: Vec<usize> = rdevs
                    .iter()
                    .filter_map(|d| device_index.get(d).copied())
                    .collect();
                let g = next_group;
                next_group += 1;
                let diode_diffs: Vec<(&cell_rust_proto::ledare::Shape, [f64; 4])> = row_shapes
                    .iter()
                    .copied()
                    .filter(|s| s.layer == "diff")
                    .filter_map(|s| {
                        s.rect
                            .as_option()
                            .map(|r| (s, [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64]))
                    })
                    .collect();
                if !diode_diffs.is_empty() {
                    for (idx, &(s, pr)) in diode_diffs.iter().enumerate() {
                        let owner = if row_dev_ids.len() == 1 {
                            Some(row_dev_ids[0])
                        } else {
                            let matched: Vec<usize> = dev_term_p
                                .iter()
                                .filter(|(_, pads)| {
                                    pads.iter().any(|pad| rects_overlap_f64(pr, *pad))
                                })
                                .map(|(&di, _)| di)
                                .collect();
                            if matched.len() == 1 {
                                Some(matched[0])
                            } else if diode_diffs.len() == row_dev_ids.len() {
                                Some(row_dev_ids[idx])
                            } else {
                                None
                            }
                        };
                        let lx0 = lrow.map_x(pr[0]).clamp(l_env[0], l_env[2] - 4.0);
                        let lx1 = lrow.map_x(pr[2]).clamp(lx0 + 4.0, l_env[2]);
                        let lr = [lx0, l_env[1], lx1, l_env[3]];
                        let ni = net_index.get(&s.net).copied();
                        morph_rects.push(MorphRect {
                            layer: diff_l,
                            l: lr,
                            p: pr,
                            net: ni,
                            device: owner,
                            entity: Some(ent_idx),
                            group: owner.map_or(g, |di| 40_000 + di),
                            gds_key: gds_key("diff"),
                        });
                        if let Some(di) = owner {
                            union_box(&mut dev_l_bounds, di, lr);
                            union_box(&mut dev_p_bounds, di, pr);
                            passive_mask_shapes.push(MaskRawShape {
                                layer: "diff".to_owned(),
                                rect: pr,
                                net: None,
                                device: Some(di),
                            });
                            passive_mask_devices.insert(di);
                        }
                    }
                } else {
                    let count = row_dev_ids.len().max(1);
                    let l_step = (l_env[2] - l_env[0]) / count as f64;
                    let p_step = (p_env[2] - p_env[0]) / count as f64;
                    for idx in 0..count {
                        let owner = row_dev_ids.get(idx).copied();
                        let lr = [
                            l_env[0] + idx as f64 * l_step,
                            l_env[1],
                            l_env[0] + (idx + 1) as f64 * l_step,
                            l_env[3],
                        ];
                        let pr = [
                            p_env[0] + idx as f64 * p_step,
                            p_env[1],
                            p_env[0] + (idx + 1) as f64 * p_step,
                            p_env[3],
                        ];
                        morph_rects.push(MorphRect {
                            layer: diff_l,
                            l: lr,
                            p: pr,
                            net: None,
                            device: owner,
                            entity: Some(ent_idx),
                            group: owner.map_or(g, |di| 40_000 + di),
                            gds_key: gds_key("diff"),
                        });
                        if let Some(di) = owner {
                            union_box(&mut dev_l_bounds, di, lr);
                            union_box(&mut dev_p_bounds, di, pr);
                        }
                    }
                }
                for &di in &row_dev_ids {
                    let lb = dev_l_bounds.get(&di).copied().unwrap_or(l_env);
                    let pb = dev_p_bounds.get(&di).copied().unwrap_or(p_env);
                    labels.push(LabelItem {
                        text: devices[di].name.clone(),
                        kind: "device".to_owned(),
                        l: [(lb[0] + lb[2]) * 0.5, (lb[1] + lb[3]) * 0.5],
                        p: [(pb[0] + pb[2]) * 0.5, (pb[1] + pb[3]) * 0.5],
                        color: "#f8fafc".to_owned(),
                        layer: Some(diff_l),
                        net: None,
                        device: Some(di),
                        entity: Some(ent_idx),
                        priority: 8,
                    });
                }
            }
            RowKind::Instances => {
                let row_cells: Vec<&placed_rust_proto::ledare::rows::RowCell> = rows_prop
                    .objects
                    .iter()
                    .filter(|o| o.row == *rname && !o.cells.is_empty())
                    .flat_map(|o| o.cells.iter())
                    .collect();
                let cell_l_layer = layer_idx("cell");
                let count = row_cells.len().max(rdevs.len()).max(1);
                let step = (l_env[2] - l_env[0]) / count as f64;
                for idx in 0..count {
                    let (inst_name, p_cbox) = if let Some(rc) = row_cells.get(idx) {
                        let pb = rc
                            .rect
                            .as_option()
                            .map(|r| [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64])
                            .unwrap_or(p_env);
                        (rc.instance.clone(), pb)
                    } else {
                        let name = rdevs.get(idx).cloned().unwrap_or_else(|| rname.clone());
                        (name, p_env)
                    };
                    let l_cbox = if row_cells.get(idx).is_some() {
                        let lx0 = lrow.map_x(p_cbox[0]);
                        let lx1 = lrow.map_x(p_cbox[2]);
                        if lx1 - lx0 >= 12.0 {
                            [lx0 + 2.0, l_env[1] + 4.0, lx1 - 2.0, l_env[3] - 4.0]
                        } else {
                            [
                                l_env[0] + idx as f64 * step + 4.0,
                                l_env[1] + 4.0,
                                l_env[0] + (idx + 1) as f64 * step - 4.0,
                                l_env[3] - 4.0,
                            ]
                        }
                    } else {
                        [
                            l_env[0] + idx as f64 * step + 4.0,
                            l_env[1] + 4.0,
                            l_env[0] + (idx + 1) as f64 * step - 4.0,
                            l_env[3] - 4.0,
                        ]
                    };
                    let di = device_index.get(&inst_name).copied();
                    if let Some(rc_iface) = ctx.resolved_children_by_inst.get(inst_name.as_str()) {
                        interface_children.push(rc_iface);
                        // Child interface boundary replaces the opaque `cell`
                        // box: emit each transformed pin's exact metal slabs
                        // morphed from its solved Logical box to its placed
                        // Proportional coordinates.
                        let l_child = logical.children.get(&inst_name);
                        let l_out = l_child.map(|c| c.l_outline).unwrap_or(l_cbox);
                        let p_out = rect_i64_to_f64(rc_iface.prop_outline_nm);
                        for cport in &rc_iface.interface.ports {
                            let pnet = rc_iface
                                .parent_net_by_port
                                .get(&cport.name)
                                .and_then(|n| net_index.get(n).copied());
                            for pin in &cport.pins {
                                let Some(reg) = pin.region.as_option() else {
                                    continue;
                                };
                                let t_rects = transform_region_rects(reg, rc_iface.prop_xf);
                                if t_rects.is_empty() {
                                    continue;
                                }
                                let fid = rc_iface
                                    .feature_ids_by_pin
                                    .get(&(cport.name.clone(), pin.key.clone()))
                                    .and_then(|v| v.first())
                                    .cloned()
                                    .unwrap_or_else(|| format!("pin:{}:{}", cport.name, pin.key));
                                let l_pin = l_child
                                    .and_then(|c| c.feature_l_box.get(&fid).copied())
                                    .unwrap_or(l_out);
                                let li = layer_idx(&pin.layer);
                                let grp = pnet.map_or_else(
                                    || {
                                        let g = next_group;
                                        next_group += 1;
                                        g
                                    },
                                    |n| 10_000 + n,
                                );
                                let p_pin_bounds = rects_bounds_i64(&t_rects).map(rect_i64_to_f64);
                                let multi_slab = t_rects.len() > 1;
                                for sr in t_rects {
                                    let pr = rect_i64_to_f64(sr);
                                    let lr = match p_pin_bounds {
                                        Some(pb) if multi_slab => {
                                            map_rect_between_outlines(pr, pb, l_pin)
                                        }
                                        _ => l_pin,
                                    };
                                    morph_rects.push(MorphRect {
                                        layer: li,
                                        l: lr,
                                        p: pr,
                                        net: pnet,
                                        device: di,
                                        entity: Some(ent_idx),
                                        group: grp,
                                        gds_key: gds_key(&pin.layer),
                                    });
                                }
                            }
                        }
                        if let Some(di) = di {
                            union_box(&mut dev_l_bounds, di, l_out);
                            union_box(&mut dev_p_bounds, di, p_out);
                        }
                        labels.push(LabelItem {
                            text: inst_name,
                            kind: "device".to_owned(),
                            l: [(l_out[0] + l_out[2]) * 0.5, (l_out[1] + l_out[3]) * 0.5],
                            p: [(p_out[0] + p_out[2]) * 0.5, (p_out[1] + p_out[3]) * 0.5],
                            color: "#e0e7ff".to_owned(),
                            layer: Some(cell_l_layer),
                            net: None,
                            device: di,
                            entity: Some(ent_idx),
                            priority: 9,
                        });
                    } else {
                        let g = next_group;
                        next_group += 1;
                        morph_rects.push(MorphRect {
                            layer: cell_l_layer,
                            l: l_cbox,
                            p: p_cbox,
                            net: None,
                            device: di,
                            entity: Some(ent_idx),
                            group: g,
                            gds_key: None,
                        });
                        if let Some(di) = di {
                            union_box(&mut dev_l_bounds, di, l_cbox);
                            union_box(&mut dev_p_bounds, di, p_cbox);
                        }
                        labels.push(LabelItem {
                            text: inst_name,
                            kind: "device".to_owned(),
                            l: [(l_cbox[0] + l_cbox[2]) * 0.5, (l_cbox[1] + l_cbox[3]) * 0.5],
                            p: [(p_cbox[0] + p_cbox[2]) * 0.5, (p_cbox[1] + p_cbox[3]) * 0.5],
                            color: "#e0e7ff".to_owned(),
                            layer: Some(cell_l_layer),
                            net: None,
                            device: di,
                            entity: Some(ent_idx),
                            priority: 9,
                        });
                    }
                }
            }
            RowKind::Unknown => {
                let m1_l = layer_idx("m1");
                let g = next_group;
                next_group += 1;
                morph_rects.push(MorphRect {
                    layer: m1_l,
                    l: l_env,
                    p: p_env,
                    net: row_net,
                    device: None,
                    entity: Some(ent_idx),
                    group: g,
                    gds_key: gds_key("m1"),
                });
            }
        }

        // Emit contacts on this row as metal pads + crisp contact net labels.
        // Where `rows_prop.shapes` supplies the row's real drawn `m1` shapes
        // (wider than the routing landing window `c.shape`), morph each contact
        // to its enclosing real `m1` bar and emit any remaining row `m1` straps
        // (e.g. horizontal gate jumpers) into `prop_only_rects`.
        // A contact of a child drawn from its interface is one of that child's
        // pins, which the child's boundary drew at the pin's solved Logical
        // box: it gets neither a pad nor a label here, whose Logical place is
        // the row's mapping of the contact and not the pin's. It still takes
        // the row `m1` bar that encloses it, which is the same pin's metal.
        let is_passive_row = matches!(
            lrow.kind,
            RowKind::Resistors | RowKind::Capacitors | RowKind::CapacitorUnits | RowKind::Diodes
        );
        let row_prefix = format!("{rname}.");
        let row_m1: Vec<([f64; 4], &str)> = row_shapes
            .iter()
            .filter(|s| s.layer == "m1")
            .filter_map(|s| {
                s.rect.as_option().map(|r| {
                    (
                        [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64],
                        s.net.as_str(),
                    )
                })
            })
            .collect();
        let mut used_row_m1 = vec![false; row_m1.len()];
        for (mi, (mr, _)) in row_m1.iter().enumerate() {
            if emitted_row_metal.iter().any(|er| {
                (er[0] - mr[0]).abs() <= 1.0
                    && (er[1] - mr[1]).abs() <= 1.0
                    && (er[2] - mr[2]).abs() <= 1.0
                    && (er[3] - mr[3]).abs() <= 1.0
            }) {
                used_row_m1[mi] = true;
            }
        }
        if let Some(pr) = p_row {
            let mut labeled_net_xs: Vec<(String, f64, f64)> = Vec::new();
            for c in &pr.contacts {
                let Some(l_rect) = logical.contacts.get(&c.name).copied() else {
                    continue;
                };
                let Some(shape) = c.shape.as_option() else {
                    continue;
                };
                let Some(prect) = shape.rect.as_option() else {
                    continue;
                };
                let c_rect = [
                    prect.x0 as f64,
                    prect.y0 as f64,
                    prect.x1 as f64,
                    prect.y1 as f64,
                ];
                let p_rect = if shape.layer == "m1" {
                    if let Some((mi, (mr, _))) =
                        row_m1.iter().enumerate().find(|(_, (mr, mnet))| {
                            *mnet == shape.net.as_str()
                                && mr[0] <= c_rect[0] + 1.0
                                && mr[1] <= c_rect[1] + 1.0
                                && mr[2] >= c_rect[2] - 1.0
                                && mr[3] >= c_rect[3] - 1.0
                        })
                    {
                        used_row_m1[mi] = true;
                        *mr
                    } else {
                        c_rect
                    }
                } else {
                    c_rect
                };
                if interface_children.iter().any(|child| child.owns_contact(c)) {
                    continue;
                }
                let contact_dev = if is_passive_row {
                    c.name
                        .strip_prefix(&row_prefix)
                        .and_then(|rest| rest.split_once('.'))
                        .and_then(|(dname, _)| device_index.get(dname).copied())
                } else {
                    None
                };
                let li = layer_idx(&shape.layer);
                let ni = net_index.get(&shape.net).copied();
                morph_rects.push(MorphRect {
                    layer: li,
                    l: l_rect,
                    p: p_rect,
                    net: ni,
                    device: contact_dev,
                    entity: Some(ent_idx),
                    group: ni.map_or(0, |n| 10_000 + n),
                    gds_key: gds_key(&shape.layer),
                });
                if let Some(di) = contact_dev {
                    union_box(&mut dev_l_bounds, di, l_rect);
                    union_box(&mut dev_p_bounds, di, p_rect);
                }

                // Emit crisp net label on row contacts (S/D, gate strap,
                // passive terminal, child cell pin) avoiding tight duplicates.
                let is_tap_rail =
                    lrow.kind == RowKind::Taps && c.kind.as_known() == Some(contact::Kind::RAIL);
                if !is_tap_rail && !shape.net.is_empty() {
                    let lcx = (l_rect[0] + l_rect[2]) * 0.5;
                    let lcy = (l_rect[1] + l_rect[3]) * 0.5;
                    let pcx = (p_rect[0] + p_rect[2]) * 0.5;
                    let pcy = (p_rect[1] + p_rect[3]) * 0.5;
                    let dup = labeled_net_xs.iter().any(|(n, x, y)| {
                        *n == shape.net && (x - lcx).abs() < 14.0 && (y - lcy).abs() < 12.0
                    });
                    if !dup {
                        labeled_net_xs.push((shape.net.clone(), lcx, lcy));
                        labels.push(LabelItem {
                            text: shape.net.clone(),
                            kind: "contact".to_owned(),
                            l: [lcx, lcy],
                            p: [pcx, pcy],
                            color: "#e5e7eb".to_owned(),
                            layer: Some(li),
                            net: ni,
                            device: contact_dev,
                            entity: Some(ent_idx),
                            priority: 4,
                        });
                    }
                }
            }
        }
        let m1_l = layer_idx("m1");
        for (mi, (mr, mnet)) in row_m1.iter().enumerate() {
            if used_row_m1[mi] {
                continue;
            }
            let ni = net_index.get(*mnet).copied();
            prop_only_rects.push(MorphRect {
                layer: m1_l,
                l: l_env,
                p: *mr,
                net: ni,
                device: None,
                entity: Some(ent_idx),
                group: ni.map_or(0, |n| 10_000 + n),
                gds_key: gds_key("m1"),
            });
        }
    }

    // Add background nwell shapes mapped proportionally into their enclosing
    // logical rows.
    if let Some(&nwell_l) = palette.by_name.get("nwell") {
        for s in &rows_prop.shapes {
            if s.layer != "nwell" {
                continue;
            }
            let Some(r) = s.rect.as_option() else {
                continue;
            };
            let pr = [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
            let lr = map_prop_rect_to_logical(pr, logical, rows_prop);
            morph_rects.push(MorphRect {
                layer: nwell_l,
                l: lr,
                p: pr,
                net: net_index.get(&s.net).copied(),
                device: None,
                entity: None,
                group: 20_000,
                gds_key: gds_key("nwell"),
            });
        }
    }

    // Populate computed device boxes.
    for (di, dev) in devices.iter_mut().enumerate() {
        if let Some(&lb) = dev_l_bounds.get(&di) {
            dev.l_box = lb;
        }
        if let Some(&pb) = dev_p_bounds.get(&di) {
            dev.p_box = pb;
        }
    }

    SceneGeom {
        morph_rects,
        prop_only_rects,
        entities,
        entity_by_name,
        labels,
        col_headers,
        track_headers,
        row_headers,
        gap_labels,
        vias,
        next_group,
        multi_frame,
        first_frame_key,
        frames,
        frame_p_by_key,
        frame_l_by_key,
        cell_p,
        cell_l,
        axes,
        passive_mask_shapes,
        passive_mask_devices,
    }
}
