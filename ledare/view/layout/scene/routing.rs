// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Phase 4 (routing graph tracks, columns, segments, vias, free ends, edge
//! pins), Phase 4b (row & inter-frame gap annotations), and routing geometry
//! mapping/union helpers.

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::RelaxationStatement;
use gds_view::PdkLayers;
use graph_rust_proto::ledare::routing::{boundary, node, segment};
use lowering_rust_proto::ledare::lowering::cut_choice;
use placed_rust_proto::ledare::rows::{Rows, gap};
use statements_rust_proto::ledare::statement;

use super::SceneInput;
use super::mask::passives::is_cut_layer;
use super::netlist::{NetlistData, infer_node_nets};
use super::rows::SceneGeom;
use super::types::{
    ColHeaderItem, EntityItem, GapLabelItem, MorphRect, RowGroupItem, TrackHeaderItem, UnionPoly,
    ViaGlyphItem,
};
use crate::logical::LogicalLayout;
use crate::union;

pub(super) struct RoutingData {
    pub(super) node_nets: BTreeMap<String, String>,
    pub(super) track_prop_y: BTreeMap<String, f64>,
    pub(super) row_groups: Vec<RowGroupItem>,
    pub(super) col_prop_x: BTreeMap<String, f64>,
}

pub(super) fn build(
    ctx: &SceneInput<'_>,
    netlist: &NetlistData,
    geom: &mut SceneGeom,
) -> RoutingData {
    let inputs = ctx.inputs;
    let graph = ctx.graph;
    let rows_prop = ctx.rows_prop;
    let logical = &ctx.logical;
    let origin_by_name = &ctx.origin_by_name;
    let track_wire_start = &ctx.track_wire_start;
    let prop_points = &ctx.prop_points;
    let prop_row_by_name = &ctx.prop_row_by_name;
    let format_loc = |start: u32| ctx.format_loc(start);
    let format_origin = |o: &expansion_rust_proto::ledare::stick::Origin| ctx.format_origin(o);
    let layer_idx = |name: &str| ctx.layer_idx(name);
    let gds_key = |name: &str| ctx.gds_key(name);
    let net_index = &netlist.net_index;
    let SceneGeom {
        morph_rects,
        prop_only_rects,
        entities,
        entity_by_name,
        col_headers,
        track_headers,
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
        ..
    } = geom;
    let multi_frame = *multi_frame;
    let cell_p = *cell_p;
    let cell_l = *cell_l;
    // -------------------------------------------------------------------------
    // 4. Routing Graph: Tracks, Columns, Segments, Vias, Free Ends, Edge Pins
    // -------------------------------------------------------------------------
    let node_nets = infer_node_nets(inputs.expanded, graph, rows_prop);

    let mut drawn_by_owner: BTreeMap<&str, Vec<&cell_rust_proto::ledare::Shape>> = BTreeMap::new();
    let mut seg_to_run: BTreeMap<&str, (&str, usize)> = BTreeMap::new();
    if let Some(drawn) = inputs.drawn {
        for owned in &drawn.shapes {
            if let Some(shape) = owned.shape.as_option() {
                drawn_by_owner
                    .entry(owned.owner.as_str())
                    .or_default()
                    .push(shape);
            }
        }
        for run in &drawn.runs {
            let n = run.segments.len();
            for seg in &run.segments {
                seg_to_run.insert(seg.as_str(), (run.name.as_str(), n));
            }
        }
    }
    let mut emitted_drawn_owners: BTreeSet<&str> = BTreeSet::new();

    // Via cut info & `no_end_pads` statement rules (respecting `nets`, `at`,
    // and `layers` restrictions; kept `Drawn.end_rooms` are reserved rooms for
    // finish-stage end pads, never `no_end_pads` waivers).
    let mut via_cuts_info: BTreeMap<String, String> = BTreeMap::new();
    let mut via_way: BTreeMap<String, &'static str> = BTreeMap::new();
    let no_end_pad_rules: Vec<&RelaxationStatement> = inputs
        .rows_statements
        .into_iter()
        .flat_map(|s| s.statements.iter())
        .chain(inputs.expanded.statements.iter())
        .filter_map(|st| match &st.kind {
            Some(statement::Kind::NoEndPads(r)) => Some(r.as_ref()),
            _ => None,
        })
        .collect();
    if let Some(drawn) = inputs.drawn {
        if let Some(ch) = drawn.choices.as_option() {
            for room in &ch.rooms {
                let way = match room.way.as_known() {
                    Some(cut_choice::Way::X) => "x",
                    Some(cut_choice::Way::Y) => "y",
                    _ => "1",
                };
                let way_label = match way {
                    "x" => "2×X",
                    "y" => "2×Y",
                    _ => "1×",
                };
                for v in &room.vias {
                    via_way.insert(v.via.clone(), way);
                    let cuts = v
                        .cuts
                        .iter()
                        .map(std::string::ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(",");
                    via_cuts_info.insert(v.via.clone(), format!("{way_label} ({cuts})"));
                }
            }
        }
        for ck in &drawn.cuts_kept {
            via_way.entry(ck.choice.clone()).or_insert("1");
            via_cuts_info.insert(ck.choice.clone(), format!("1-cut ({})", ck.why));
        }
    }

    let mut seg_to_entity: BTreeMap<String, usize> = BTreeMap::new();
    let mut track_prop_y: BTreeMap<String, f64> = BTreeMap::new();
    let mut track_prop_box: BTreeMap<String, [f64; 4]> = BTreeMap::new();

    // Track entities from `logical.track_order` (covers BOTH `.stk` and `.stk.star`!).
    for tname in &logical.track_order {
        let Some(lt) = logical.tracks.get(tname) else {
            continue;
        };
        let mut px0 = f64::INFINITY;
        let mut px1 = f64::NEG_INFINITY;
        let mut py0 = f64::INFINITY;
        let mut py1 = f64::NEG_INFINITY;
        for n in &lt.nodes {
            if let Some(&(x, y)) = prop_points.get(n) {
                px0 = px0.min(x);
                px1 = px1.max(x);
                py0 = py0.min(y);
                py1 = py1.max(y);
            }
        }
        if !px0.is_finite() {
            px0 = lt.x0;
            px1 = lt.x1;
            py0 = lt.y - 4.0;
            py1 = lt.y + 4.0;
        } else {
            py0 -= 130.0;
            py1 += 130.0;
        }
        let py_mid = (py0 + py1) * 0.5;
        track_prop_y.insert(tname.clone(), py_mid);
        track_prop_box.insert(tname.clone(), [px0, py0, px1, py1]);

        let src = track_wire_start
            .get(tname.as_str())
            .map(|&s| format_loc(s))
            .or_else(|| {
                lt.segments
                    .iter()
                    .find_map(|sn| origin_by_name.get(sn.as_str()))
                    .map(|o| format_origin(o))
            })
            .unwrap_or_default();

        let ent_idx = entities.len();
        entity_by_name.insert(tname.clone(), ent_idx);
        let first_net = lt.nets.first().and_then(|n| net_index.get(n).copied());
        let first_layer = lt.layers.first().map(|l| layer_idx(l));
        let prop_note = format!("Lowered Y = {:.3} µm.", py_mid * 1e-3);

        entities.push(EntityItem {
            name: tname.clone(),
            kind: "track".to_owned(),
            title: format!("Track `{}` ({})", lt.display, lt.nets.join(", ")),
            source: src,
            net: if lt.nets.len() == 1 { first_net } else { None },
            device: None,
            layer: first_layer,
            anchored: Some(lt.pin_anchored),
            freedom: if lt.pin_anchored {
                "anchored".to_owned()
            } else {
                "free".to_owned()
            },
            l_box: [lt.x0 - 6.0, lt.y - 6.0, lt.x1 + 6.0, lt.y + 6.0],
            p_box: [px0, py0, px1, py1],
            detail: format!(
                "Horizontal lane `{}` carrying {} on {} ({} wire(s)). {prop_note}",
                lt.display,
                lt.nets.join(", "),
                lt.layers.join(", "),
                lt.wire_count
            ),
            held_by: lt.held_by.clone(),
            left_open: lt.left_open.clone(),
            prop_note,
            mates: Vec::new(),
            nbrs: Vec::new(),
            unord: Vec::new(),
            listed: Vec::new(),
            mask_nbrs: Vec::new(),
            statements: Vec::new(),
            overlays: Vec::new(),
        });

        let on_left_margin = !multi_frame || lt.frame == *first_frame_key;
        let frame_l_box = frame_l_by_key.get(&lt.frame).copied().unwrap_or(cell_l);
        let frame_p_box = frame_p_by_key.get(&lt.frame).copied().unwrap_or(cell_p);
        track_headers.push(TrackHeaderItem {
            entity: ent_idx,
            name: lt.display.clone(),
            pin: lt.exported,
            margin: on_left_margin,
            lx: lt.x0,
            ly: lt.y,
            px: px0,
            py: py_mid,
            frame_lx: frame_l_box[0],
            frame_px: frame_p_box[0],
            net: if lt.nets.len() == 1 { first_net } else { None },
        });

        for seg_name in &lt.segments {
            seg_to_entity.insert(seg_name.clone(), ent_idx);
        }
    }

    // Row-owned track territory boxes (`{row} + own tracks`).
    let mut row_groups: Vec<RowGroupItem> = Vec::new();
    for rg in &logical.row_groups {
        let mut pb = prop_row_by_name
            .get(rg.row.as_str())
            .and_then(|r| r.envelope.as_option())
            .map(|e| [e.x0 as f64, e.y0 as f64, e.x1 as f64, e.y1 as f64])
            .unwrap_or(rg.l);
        if let Some(lrow) = logical.rows.get(&rg.row) {
            for tname in &lrow.owned_tracks {
                if let Some(&tb) = track_prop_box.get(tname) {
                    pb[0] = pb[0].min(tb[0]);
                    pb[1] = pb[1].min(tb[1]);
                    pb[2] = pb[2].max(tb[2]);
                    pb[3] = pb[3].max(tb[3]);
                }
            }
        }
        row_groups.push(RowGroupItem {
            label: format!("{} + own tracks", rg.row),
            l: rg.l,
            p: [pb[0] - 140.0, pb[1] - 120.0, pb[2] + 140.0, pb[3] + 120.0],
        });
    }

    // Column entities from `logical.column_order` (covers BOTH `.stk` and `.stk.star`!).
    let mut col_prop_x: BTreeMap<String, f64> = BTreeMap::new();
    for cname in &logical.column_order {
        let Some(lcol) = logical.columns.get(cname) else {
            continue;
        };
        let mut px0 = f64::INFINITY;
        let mut px1 = f64::NEG_INFINITY;
        let mut py0 = f64::INFINITY;
        let mut py1 = f64::NEG_INFINITY;
        for n in &lcol.nodes {
            if let Some(&(x, y)) = prop_points.get(n) {
                px0 = px0.min(x);
                px1 = px1.max(x);
                py0 = py0.min(y);
                py1 = py1.max(y);
            }
        }
        if !px0.is_finite() {
            px0 = lcol.x - 4.0;
            px1 = lcol.x + 4.0;
            py0 = lcol.y0;
            py1 = lcol.y1;
        } else {
            px0 -= 150.0;
            px1 += 150.0;
        }
        let px_mid = (px0 + px1) * 0.5;
        col_prop_x.insert(cname.clone(), px_mid);

        let src = lcol
            .nodes
            .iter()
            .chain(lcol.segments.iter())
            .find_map(|n| origin_by_name.get(n.as_str()))
            .map(|o| format_origin(o))
            .unwrap_or_default();
        let ni = net_index.get(&lcol.net).copied();
        let li = Some(layer_idx(&lcol.layer));
        let prop_note = format!("Lowered X = {:.3} µm.", px_mid * 1e-3);

        let ent_idx = entities.len();
        entity_by_name.insert(cname.clone(), ent_idx);
        if lcol.ir_name != *cname {
            entity_by_name
                .entry(lcol.ir_name.clone())
                .or_insert(ent_idx);
        }
        entities.push(EntityItem {
            name: cname.clone(),
            kind: "column".to_owned(),
            title: format!("Column `{}` ({} on {})", cname, lcol.net, lcol.layer),
            source: src,
            net: ni,
            device: None,
            layer: li,
            anchored: Some(lcol.anchored),
            freedom: lcol.freedom.as_str().to_owned(),
            l_box: [lcol.x - 6.0, lcol.y0, lcol.x + 6.0, lcol.y1],
            p_box: [px0, py0, px1, py1],
            detail: format!(
                "Column `{}` carrying net `{}` on {} ({}; {prop_note})",
                cname, lcol.net, lcol.layer, lcol.anchor_note
            ),
            held_by: lcol.held_by.clone(),
            left_open: lcol.left_open.clone(),
            prop_note,
            mates: Vec::new(),
            nbrs: Vec::new(),
            unord: Vec::new(),
            listed: Vec::new(),
            mask_nbrs: Vec::new(),
            statements: Vec::new(),
            overlays: Vec::new(),
        });

        col_headers.push(ColHeaderItem {
            entity: ent_idx,
            name: cname.clone(),
            pin: lcol.exported,
            freedom: lcol.freedom.as_str().to_owned(),
            lx: lcol.x,
            px: px_mid,
            l_y0: lcol.y0,
            l_y1: lcol.y1,
            p_y0: py0,
            p_y1: py1,
            net: ni,
            layer: li,
        });

        for seg_name in &lcol.segments {
            seg_to_entity.insert(seg_name.clone(), ent_idx);
        }
    }

    // Emit every Graph Segment as a MorphRect.
    let wide_nets: BTreeMap<String, i64> = graph
        .widths
        .iter()
        .flat_map(|w| w.nets.iter().map(move |n| (n.clone(), w.nm)))
        .collect();

    for seg in &graph.segments {
        let (Some(&(lx0, ly0)), Some(&(lx1, ly1))) =
            (logical.nodes.get(&seg.start), logical.nodes.get(&seg.end))
        else {
            continue;
        };
        let net_name = node_nets
            .get(&seg.start)
            .or_else(|| node_nets.get(&seg.end))
            .cloned()
            .unwrap_or_default();
        let ni = net_index.get(&net_name).copied();
        let li = layer_idx(&seg.layer);
        let ent = seg_to_entity.get(&seg.name).copied();

        let is_wide = seg.width > 0 || wide_nets.contains_key(&net_name);
        let half_lw = if is_wide { 4.0 } else { 2.6 };
        let l_legs: Vec<[f64; 4]> = if (lx1 - lx0).abs() > 0.5 && (ly1 - ly0).abs() > 0.5 {
            let horiz_first = matches!(
                seg.direction.as_known(),
                Some(segment::Direction::LEFT | segment::Direction::RIGHT)
            );
            if horiz_first {
                vec![
                    [
                        lx0.min(lx1) - half_lw,
                        ly0 - half_lw,
                        lx0.max(lx1) + half_lw,
                        ly0 + half_lw,
                    ],
                    [
                        lx1 - half_lw,
                        ly0.min(ly1) - half_lw,
                        lx1 + half_lw,
                        ly0.max(ly1) + half_lw,
                    ],
                ]
            } else {
                vec![
                    [
                        lx0 - half_lw,
                        ly0.min(ly1) - half_lw,
                        lx0 + half_lw,
                        ly0.max(ly1) + half_lw,
                    ],
                    [
                        lx0.min(lx1) - half_lw,
                        ly1 - half_lw,
                        lx0.max(lx1) + half_lw,
                        ly1 + half_lw,
                    ],
                ]
            }
        } else {
            vec![[
                lx0.min(lx1) - half_lw,
                ly0.min(ly1) - half_lw,
                lx0.max(lx1) + half_lw,
                ly0.max(ly1) + half_lw,
            ]]
        };

        let (owner_key, run_len) = seg_to_run
            .get(seg.name.as_str())
            .copied()
            .unwrap_or((seg.name.as_str(), 1));
        let drawn_seg_rects: Vec<[f64; 4]> = drawn_by_owner
            .get(owner_key)
            .map(|shapes| {
                shapes
                    .iter()
                    .filter(|s| s.layer == seg.layer)
                    .filter_map(|s| s.rect.as_option())
                    .map(|r| [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64])
                    .collect()
            })
            .unwrap_or_default();

        let p_rect = if !drawn_seg_rects.is_empty() {
            let first_emit = emitted_drawn_owners.insert(owner_key);
            if run_len > 1 {
                let run_box = union_rect_slice(&drawn_seg_rects);
                // Preserve the run's exact outer endpoints in Proportional mode
                // while slicing each segment smoothly along the run axis for the
                // Logical <-> Proportional morph.
                if first_emit {
                    for &dr in &drawn_seg_rects {
                        prop_only_rects.push(MorphRect {
                            layer: li,
                            l: l_legs[0],
                            p: dr,
                            net: ni,
                            device: None,
                            entity: ent,
                            group: ni.map_or(0, |n| 10_000 + n),
                            gds_key: gds_key(&seg.layer),
                        });
                    }
                }
                slice_run_box(prop_points, &seg.start, &seg.end, run_box)
            } else {
                if first_emit && drawn_seg_rects.len() > 1 {
                    for &dr in &drawn_seg_rects {
                        prop_only_rects.push(MorphRect {
                            layer: li,
                            l: l_legs[0],
                            p: dr,
                            net: ni,
                            device: None,
                            entity: ent,
                            group: ni.map_or(0, |n| 10_000 + n),
                            gds_key: gds_key(&seg.layer),
                        });
                    }
                }
                drawn_seg_rects[0]
            }
        } else {
            fallback_prop_seg(prop_points, &seg.start, &seg.end, seg.width, l_legs[0])
        };

        for l_rect in l_legs {
            morph_rects.push(MorphRect {
                layer: li,
                l: l_rect,
                p: p_rect,
                net: ni,
                device: None,
                entity: ent,
                group: ni.map_or(0, |n| 10_000 + n),
                gds_key: gds_key(&seg.layer),
            });
        }
    }

    // Emit Vias, Free Ends (`Junction.reaching`), and TOP/BOTTOM Boundaries.
    for n in &graph.nodes {
        match &n.kind {
            Some(node::Kind::Via(v)) => {
                let Some(&(lx, ly)) = logical.nodes.get(&v.name) else {
                    continue;
                };
                let (px, py) = prop_points.get(&v.name).copied().unwrap_or((lx, ly));
                let net_name = node_nets.get(&v.name).cloned().unwrap_or_default();
                let ni = net_index.get(&net_name).copied();
                let bot_l = layer_idx(&v.bottom);
                let top_l = layer_idx(&v.top);
                let cut_name = cut_layer_between(&v.bottom, &v.top);
                let cut_l = cut_name.map(&layer_idx);
                let na = logical.node_analysis.get(&v.name);

                let src = origin_by_name
                    .get(v.name.as_str())
                    .map(|o| format_origin(o))
                    .unwrap_or_default();
                let what = origin_by_name
                    .get(v.name.as_str())
                    .map(|o| o.what.as_str())
                    .unwrap_or("");
                let cut_note = via_cuts_info
                    .get(&v.name)
                    .cloned()
                    .unwrap_or_else(|| "1×".to_owned());
                let free_x = na.map_or(v.at.is_none(), |a| a.free_x);
                let col_via = na.is_some_and(|a| a.col_via);
                let way = via_way.get(&v.name).copied().unwrap_or("1");
                let drawn_via_shapes = drawn_by_owner
                    .get(v.name.as_str())
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let mut via_metals: Vec<&str> = vec![v.bottom.as_str(), v.top.as_str()];
                for s in drawn_via_shapes {
                    if !is_cut_layer(&s.layer) && !via_metals.contains(&s.layer.as_str()) {
                        via_metals.push(s.layer.as_str());
                    }
                }
                let no_end_pad = no_end_pad_rules.iter().any(|r| {
                    let net_ok = r.nets.is_empty() || r.nets.iter().any(|n| n == &net_name);
                    let at_ok = r.at.is_empty() || r.at.iter().any(|a| a == &v.name);
                    let layer_ok = r.layers.is_empty()
                        || via_metals.iter().any(|m| r.layers.iter().any(|l| l == m));
                    net_ok && at_ok && layer_ok
                });

                let mut held_by = na.map(|a| a.held_by.clone()).unwrap_or_default();
                held_by.insert(
                    0,
                    format!("Joins `{}` ↔ `{}` on `{net_name}`.", v.bottom, v.top),
                );
                let mut left_open = na.map(|a| a.left_open.clone()).unwrap_or_default();
                if left_open.is_empty() {
                    left_open.push("Both axes fixed by row/contact anchors.".to_owned());
                }
                let prop_note = format!(
                    "Lowered at ({:.3}, {:.3}) µm; cuts: {cut_note}.",
                    px * 1e-3,
                    py * 1e-3
                );

                let ent_idx = entities.len();
                entity_by_name.insert(v.name.clone(), ent_idx);
                entities.push(EntityItem {
                    name: v.name.clone(),
                    kind: "via".to_owned(),
                    title: format!("Via `{}` ({} ↔ {}, {})", v.name, v.bottom, v.top, net_name),
                    source: src,
                    net: ni,
                    device: None,
                    layer: cut_l.or(Some(top_l)),
                    anchored: Some(!free_x),
                    freedom: if free_x {
                        "free".to_owned()
                    } else {
                        "anchored".to_owned()
                    },
                    l_box: [lx - 5.0, ly - 5.0, lx + 5.0, ly + 5.0],
                    p_box: [px - 150.0, py - 150.0, px + 150.0, py + 150.0],
                    detail: format!(
                        "Via `{}` joining {} to {} on `{}` [{}]{}. {prop_note}",
                        v.name,
                        v.bottom,
                        v.top,
                        net_name,
                        cut_note,
                        if what.is_empty() {
                            String::new()
                        } else {
                            format!(" — {what}")
                        },
                    ),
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

                vias.push(ViaGlyphItem {
                    entity: ent_idx,
                    kind: "via".to_owned(),
                    free_x,
                    col_via,
                    way: way.to_owned(),
                    no_end_pad,
                    lx,
                    ly,
                    px,
                    py,
                    net: ni,
                });

                emitted_drawn_owners.insert(v.name.as_str());
                let l_pad = [lx - 4.0, ly - 4.0, lx + 4.0, ly + 4.0];
                let l_cut = [lx - 2.2, ly - 2.2, lx + 2.2, ly + 2.2];
                if !drawn_via_shapes.is_empty() {
                    // Emit every actual lowered shape of this via (including
                    // multi-cut arrays and intermediate pads/cuts of stacked
                    // vias such as `m1` <-> `m3`!).
                    for s in drawn_via_shapes {
                        let Some(r) = s.rect.as_option() else {
                            continue;
                        };
                        let pr = [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
                        let is_cut = is_cut_layer(&s.layer);
                        let grp = if is_cut {
                            let cg = *next_group;
                            *next_group += 1;
                            cg
                        } else {
                            ni.map_or(0, |n| 10_000 + n)
                        };
                        morph_rects.push(MorphRect {
                            layer: layer_idx(&s.layer),
                            l: if is_cut { l_cut } else { l_pad },
                            p: pr,
                            net: ni,
                            device: None,
                            entity: Some(ent_idx),
                            group: grp,
                            gds_key: gds_key(&s.layer),
                        });
                    }
                } else {
                    morph_rects.push(MorphRect {
                        layer: bot_l,
                        l: l_pad,
                        p: [px - 150.0, py - 150.0, px + 150.0, py + 150.0],
                        net: ni,
                        device: None,
                        entity: Some(ent_idx),
                        group: ni.map_or(0, |n| 10_000 + n),
                        gds_key: gds_key(&v.bottom),
                    });
                    morph_rects.push(MorphRect {
                        layer: top_l,
                        l: l_pad,
                        p: [px - 150.0, py - 150.0, px + 150.0, py + 150.0],
                        net: ni,
                        device: None,
                        entity: Some(ent_idx),
                        group: ni.map_or(0, |n| 10_000 + n),
                        gds_key: gds_key(&v.top),
                    });
                    if let (Some(cl), Some(cname)) = (cut_l, cut_name) {
                        morph_rects.push(MorphRect {
                            layer: cl,
                            l: l_cut,
                            p: [px - 85.0, py - 85.0, px + 85.0, py + 85.0],
                            net: ni,
                            device: None,
                            entity: Some(ent_idx),
                            group: 30_000 + ent_idx,
                            gds_key: gds_key(cname),
                        });
                    }
                }
            }
            Some(node::Kind::Junction(j)) if j.reaching => {
                let Some(&(lx, ly)) = logical.nodes.get(&j.name) else {
                    continue;
                };
                let (px, py) = prop_points.get(&j.name).copied().unwrap_or((lx, ly));
                let net_name = node_nets.get(&j.name).cloned().unwrap_or_default();
                let ni = net_index.get(&net_name).copied();
                let na = logical.node_analysis.get(&j.name);
                let free_x = na.is_none_or(|a| a.free_x);
                let prop_note = format!("Lowered end at ({:.3}, {:.3}) µm.", px * 1e-3, py * 1e-3);
                let ent_idx = entities.len();
                entity_by_name.insert(j.name.clone(), ent_idx);
                entities.push(EntityItem {
                    name: j.name.clone(),
                    kind: "end".to_owned(),
                    title: format!("Free end `{}` ({net_name})", j.name),
                    source: origin_by_name
                        .get(j.name.as_str())
                        .map(|o| format_origin(o))
                        .unwrap_or_default(),
                    net: ni,
                    device: None,
                    layer: Some(layer_idx(&j.layer)),
                    anchored: Some(!free_x),
                    freedom: if free_x {
                        "free".to_owned()
                    } else {
                        "anchored".to_owned()
                    },
                    l_box: [lx - 4.0, ly - 4.0, lx + 4.0, ly + 4.0],
                    p_box: [px - 120.0, py - 120.0, px + 120.0, py + 120.0],
                    detail: format!(
                        "Reaching junction `{}` on {} (net `{net_name}`). {prop_note}",
                        j.name, j.layer
                    ),
                    held_by: na.map(|a| a.held_by.clone()).unwrap_or_default(),
                    left_open: na.map(|a| a.left_open.clone()).unwrap_or_default(),
                    prop_note,
                    mates: Vec::new(),
                    nbrs: Vec::new(),
                    unord: Vec::new(),
                    listed: Vec::new(),
                    mask_nbrs: Vec::new(),
                    statements: Vec::new(),
                    overlays: Vec::new(),
                });
                vias.push(ViaGlyphItem {
                    entity: ent_idx,
                    kind: "end".to_owned(),
                    free_x,
                    col_via: false,
                    way: "1".to_owned(),
                    no_end_pad: false,
                    lx,
                    ly,
                    px,
                    py,
                    net: ni,
                });
            }
            Some(node::Kind::Boundary(b))
                if matches!(
                    b.side.as_known(),
                    Some(boundary::Side::TOP | boundary::Side::BOTTOM)
                ) =>
            {
                let Some(&(lx, ly)) = logical.nodes.get(&b.name) else {
                    continue;
                };
                let (px, py) = prop_points.get(&b.name).copied().unwrap_or((lx, ly));
                let net_name = node_nets.get(&b.name).cloned().unwrap_or_default();
                let ni = net_index.get(&net_name).copied();
                let na = logical.node_analysis.get(&b.name);
                let free_x = na.is_some_and(|a| a.free_x);
                let is_top = b.side.as_known() == Some(boundary::Side::TOP);
                let prop_note = format!(
                    "Lowered edge pin at ({:.3}, {:.3}) µm.",
                    px * 1e-3,
                    py * 1e-3
                );
                let ent_idx = entities.len();
                entity_by_name.insert(b.name.clone(), ent_idx);
                entities.push(EntityItem {
                    name: b.name.clone(),
                    kind: "edge".to_owned(),
                    title: format!(
                        "{} edge pin `{}` ({net_name})",
                        if is_top { "Top" } else { "Bottom" },
                        b.name
                    ),
                    source: origin_by_name
                        .get(b.name.as_str())
                        .map(|o| format_origin(o))
                        .unwrap_or_default(),
                    net: ni,
                    device: None,
                    layer: Some(layer_idx(&b.layer)),
                    anchored: Some(!free_x),
                    freedom: if free_x {
                        "free".to_owned()
                    } else {
                        "anchored".to_owned()
                    },
                    l_box: [lx - 4.0, ly - 4.0, lx + 4.0, ly + 4.0],
                    p_box: [px - 120.0, py - 120.0, px + 120.0, py + 120.0],
                    detail: format!(
                        "Boundary pin `{}` at {} edge on {} (net `{net_name}`). {prop_note}",
                        b.name,
                        if is_top { "top" } else { "bottom" },
                        b.layer
                    ),
                    held_by: na.map(|a| a.held_by.clone()).unwrap_or_default(),
                    left_open: na.map(|a| a.left_open.clone()).unwrap_or_default(),
                    prop_note,
                    mates: Vec::new(),
                    nbrs: Vec::new(),
                    unord: Vec::new(),
                    listed: Vec::new(),
                    mask_nbrs: Vec::new(),
                    statements: Vec::new(),
                    overlays: Vec::new(),
                });
                vias.push(ViaGlyphItem {
                    entity: ent_idx,
                    kind: if is_top { "top" } else { "bot" }.to_owned(),
                    free_x,
                    col_via: false,
                    way: "1".to_owned(),
                    no_end_pad: false,
                    lx,
                    ly,
                    px,
                    py,
                    net: ni,
                });
            }
            _ => {}
        }
    }

    // Emit any remaining lowered routing shapes whose synthetic owners
    // (`$native_join:...`, `$pad_join:...`, etc.) do not correspond to a single
    // graph segment or via so Proportional mode and Mask highlights match the
    // lowered metal geometry completely.
    for (owner, shapes) in &drawn_by_owner {
        if emitted_drawn_owners.contains(owner) {
            continue;
        }
        for s in shapes {
            let Some(r) = s.rect.as_option() else {
                continue;
            };
            let ni = net_index.get(&s.net).copied();
            prop_only_rects.push(MorphRect {
                layer: layer_idx(&s.layer),
                l: cell_l,
                p: [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64],
                net: ni,
                device: None,
                entity: None,
                group: ni.map_or(0, |n| 10_000 + n),
                gds_key: gds_key(&s.layer),
            });
        }
    }

    // -------------------------------------------------------------------------
    // 4b. Row Gap & Inter-Frame Gap Annotations (`gap_labels`)
    // -------------------------------------------------------------------------
    let drawn_row_gaps: BTreeMap<
        (String, String),
        &lowering_rust_proto::ledare::lowering::GapTaken,
    > = inputs
        .drawn
        .and_then(|d| d.choices.as_option())
        .map(|ch| {
            ch.gaps
                .iter()
                .map(|g| ((g.upper.clone(), g.lower.clone()), g))
                .collect()
        })
        .unwrap_or_default();

    if let Some(last_lf) = logical.frames.last() {
        let frame_l_box = frame_l_by_key.get(&last_lf.name).copied().unwrap_or(cell_l);
        let frame_p_box = frame_p_by_key.get(&last_lf.name).copied().unwrap_or(cell_p);
        for pair in last_lf.rows_top_down.windows(2) {
            let (ru, rl) = (&pair[0], &pair[1]);
            let (Some(lru), Some(lrl)) = (logical.rows.get(ru), logical.rows.get(rl)) else {
                continue;
            };
            let g_taken = drawn_row_gaps
                .get(&(ru.clone(), rl.clone()))
                .or_else(|| drawn_row_gaps.get(&(rl.clone(), ru.clone())))
                .copied();
            let (l_text, exact) = match g_taken
                .and_then(|g| g.stated.as_option())
                .and_then(|s| s.gap.as_ref())
            {
                Some(gap::Gap::Nm(0)) => ("gap=0 (exact)".to_owned(), true),
                Some(gap::Gap::Nm(nm)) => (format!("gap={:.2} µm", *nm as f64 * 1e-3), true),
                Some(gap::Gap::AtLeast(nm)) if *nm > 0 => {
                    (format!("↕ ≥{:.2} µm", *nm as f64 * 1e-3), false)
                }
                _ => ("↕ auto".to_owned(), false),
            };
            let p_text = if let Some(gt) = g_taken {
                if exact {
                    format!("{:.2} µm (exact)", gt.nm as f64 * 1e-3)
                } else {
                    format!("↕ {:.2} µm", gt.nm as f64 * 1e-3)
                }
            } else {
                l_text.clone()
            };
            let ly = (lru.y0 + lrl.y1) * 0.5;
            let py = match (
                prop_row_by_name
                    .get(ru.as_str())
                    .and_then(|r| r.envelope.as_option()),
                prop_row_by_name
                    .get(rl.as_str())
                    .and_then(|r| r.envelope.as_option()),
            ) {
                (Some(eu), Some(el)) => (eu.y0 as f64 + el.y1 as f64) * 0.5,
                _ => ly,
            };
            gap_labels.push(GapLabelItem {
                l_text,
                p_text,
                exact,
                vertical: true,
                lx: frame_l_box[2],
                ly,
                px: frame_p_box[2],
                py,
            });
        }
    }

    if multi_frame {
        let fg_map: BTreeMap<(&str, &str), &lowering_rust_proto::ledare::lowering::FrameGapTaken> =
            inputs
                .drawn
                .and_then(|d| d.choices.as_option())
                .map(|ch| {
                    ch.frame_gaps
                        .iter()
                        .map(|fg| ((fg.left.as_str(), fg.right.as_str()), fg))
                        .collect()
                })
                .unwrap_or_default();
        for pair in frames.windows(2) {
            let (fl, fr) = (&pair[0], &pair[1]);
            let fg = fg_map.get(&(fl.name.as_str(), fr.name.as_str())).copied();
            let (l_text, exact) = match fg
                .and_then(|g| g.stated.as_option())
                .and_then(|s| s.gap.as_ref())
            {
                Some(gap::Gap::Nm(nm)) => (format!("↔ {:.2} µm (exact)", *nm as f64 * 1e-3), true),
                Some(gap::Gap::AtLeast(nm)) if *nm > 0 => {
                    (format!("↔ ≥{:.2} µm", *nm as f64 * 1e-3), false)
                }
                _ => ("↔ auto".to_owned(), false),
            };
            let p_text = if let Some(g) = fg {
                format!("↔ {:.2} µm", g.nm as f64 * 1e-3)
            } else {
                format!("↔ {:.2} µm", (fr.p[0] - fl.p[2]).max(0.0) * 1e-3)
            };
            gap_labels.push(GapLabelItem {
                l_text,
                p_text,
                exact,
                vertical: false,
                lx: (fl.l[2] + fr.l[0]) * 0.5,
                ly: fl.l[3].min(fr.l[3]) + 10.0,
                px: (fl.p[2] + fr.p[0]) * 0.5,
                py: fl.p[3].min(fr.p[3]) + 320.0,
            });
        }
    }

    RoutingData {
        node_nets,
        track_prop_y,
        row_groups,
        col_prop_x,
    }
}

/// same-net routing segments and via pads merge seamlessly with zero interior
/// seams at bends).
pub(super) fn union_morph_rects<'a>(
    rects: impl IntoIterator<Item = &'a MorphRect>,
    proportional: bool,
    scale: f64,
    split_by_entity: bool,
) -> Vec<UnionPoly> {
    type Key = (
        usize,
        usize,
        Option<usize>,
        Option<usize>,
        Option<usize>,
        Option<(i32, i32)>,
    );
    let mut buckets: BTreeMap<Key, Vec<[f64; 4]>> = BTreeMap::new();
    for r in rects {
        let entity_key = if split_by_entity || r.device.is_some() {
            r.entity
        } else {
            None
        };
        let key = (r.layer, r.group, r.net, r.device, entity_key, r.gds_key);
        buckets
            .entry(key)
            .or_default()
            .push(if proportional { r.p } else { r.l });
    }
    let mut out = Vec::with_capacity(buckets.len());
    for ((layer, _group, net, device, entity, gds_key), list) in buckets {
        let loops = union::union_f64_rects(&list, scale);
        if !loops.is_empty() {
            out.push(UnionPoly {
                layer,
                loops,
                net,
                device,
                entity,
                gds_key,
            });
        }
    }
    out
}

pub(super) fn cut_layer_between(bottom: &str, top: &str) -> Option<&'static str> {
    match (bottom, top) {
        ("diff" | "poly" | "tap", "li" | "m1") => Some("contact"),
        ("li", "m1") => Some("mcon"),
        ("m1", "m2") => Some("via1"),
        ("m2", "m3") => Some("via2"),
        ("m3", "m4") => Some("via3"),
        ("m4", "m5") => Some("via4"),
        ("m5", "m6") => Some("via5"),
        ("capm" | "cap2m", _) => Some("capm_via"),
        _ => None,
    }
}

/// Whether cut layer `cut` joins conductor `layer`: by the PDK's own cuts where
/// its descriptor names `cut`, else by the layer names of [`cut_layer_between`].
pub(super) fn cut_joins_layer(pdk: Option<&PdkLayers>, cut: &str, layer: &str) -> bool {
    if let Some(joined) = pdk.and_then(|p| p.cut_conductors.get(cut)) {
        return joined.contains(layer);
    }
    let metal = |name: &str| name.strip_prefix('m').and_then(|n| n.parse::<u32>().ok());
    match cut {
        "contact" | "licon" => matches!(layer, "diff" | "poly" | "tap" | "li" | "m1"),
        "mcon" => matches!(layer, "li" | "m1"),
        "capm_via" => matches!(layer, "capm" | "cap2m") || metal(layer).is_some(),
        _ => match (
            cut.strip_prefix("via").and_then(|n| n.parse::<u32>().ok()),
            metal(layer),
        ) {
            (Some(via), Some(level)) => level == via || level == via + 1,
            _ => false,
        },
    }
}

pub(super) fn fallback_prop_seg(
    prop_points: &BTreeMap<String, (f64, f64)>,
    start: &str,
    end: &str,
    width: i64,
    fallback: [f64; 4],
) -> [f64; 4] {
    let (Some(&(x0, y0)), Some(&(x1, y1))) = (prop_points.get(start), prop_points.get(end)) else {
        return fallback;
    };
    let half = if width > 0 { width as f64 * 0.5 } else { 110.0 };
    [
        x0.min(x1) - half,
        y0.min(y1) - half,
        x0.max(x1) + half,
        y0.max(y1) + half,
    ]
}

pub(super) fn union_rect_slice(rects: &[[f64; 4]]) -> [f64; 4] {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for r in rects {
        b[0] = b[0].min(r[0]);
        b[1] = b[1].min(r[1]);
        b[2] = b[2].max(r[2]);
        b[3] = b[3].max(r[3]);
    }
    b
}

pub(super) fn slice_run_box(
    prop_points: &BTreeMap<String, (f64, f64)>,
    start: &str,
    end: &str,
    run_box: [f64; 4],
) -> [f64; 4] {
    let (Some(&(x0, y0)), Some(&(x1, y1))) = (prop_points.get(start), prop_points.get(end)) else {
        return run_box;
    };
    let horiz = (run_box[2] - run_box[0]) >= (run_box[3] - run_box[1]);
    if horiz {
        let sx0 = x0.min(x1).clamp(run_box[0], run_box[2]);
        let sx1 = x0.max(x1).clamp(run_box[0], run_box[2]);
        if sx1 > sx0 + 1.0 {
            [sx0, run_box[1], sx1, run_box[3]]
        } else {
            run_box
        }
    } else {
        let sy0 = y0.min(y1).clamp(run_box[1], run_box[3]);
        let sy1 = y0.max(y1).clamp(run_box[1], run_box[3]);
        if sy1 > sy0 + 1.0 {
            [run_box[0], sy0, run_box[2], sy1]
        } else {
            run_box
        }
    }
}

pub(super) fn rows_envelope(rows: &Rows) -> Option<[f64; 4]> {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for r in &rows.rows {
        if let Some(e) = r.envelope.as_option() {
            b[0] = b[0].min(e.x0 as f64);
            b[1] = b[1].min(e.y0 as f64);
            b[2] = b[2].max(e.x1 as f64);
            b[3] = b[3].max(e.y1 as f64);
        }
    }
    b[0].is_finite().then_some(b)
}

/// The Logical box of a drawn rectangle: around the rows that stand in it or
/// hold it, by the middles. A well's edge can pass under a capacitor beside its
/// rows, which stands in no well. A rectangle that no row stands in or holds
/// takes the rows it touches, and one that touches none takes the whole view.
pub(super) fn map_prop_rect_to_logical(
    pr: [f64; 4],
    logical: &LogicalLayout,
    rows_prop: &Rows,
) -> [f64; 4] {
    let holds = |outer: [f64; 4], inner: [f64; 4]| {
        let (x, y) = (
            f64::midpoint(inner[0], inner[2]),
            f64::midpoint(inner[1], inner[3]),
        );
        outer[0] <= x && x <= outer[2] && outer[1] <= y && y <= outer[3]
    };
    let (mut standing, mut touching) = (None, None);
    for row in &rows_prop.rows {
        let Some(e) = row.envelope.as_option() else {
            continue;
        };
        let Some(lr) = logical.rows.get(&row.name) else {
            continue;
        };
        let env = [e.x0 as f64, e.y0 as f64, e.x1 as f64, e.y1 as f64];
        if env[0] >= pr[2] || env[2] <= pr[0] || env[1] >= pr[3] || env[3] <= pr[1] {
            continue;
        }
        let around = |b: Option<[f64; 4]>| {
            let b = b.unwrap_or([
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ]);
            Some([
                b[0].min(lr.x0 - 8.0),
                b[1].min(lr.y0 - 6.0),
                b[2].max(lr.x1 + 8.0),
                b[3].max(lr.y1 + 6.0),
            ])
        };
        touching = around(touching);
        if holds(pr, env) || holds(env, pr) {
            standing = around(standing);
        }
    }
    standing.or(touching).unwrap_or(logical.extent)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect;
    use gds_view::PdkLayers;
    use placed_rust_proto::ledare::rows::{Row, Rows};

    use super::{
        cut_joins_layer, cut_layer_between, map_prop_rect_to_logical, slice_run_box,
        union_rect_slice,
    };
    use crate::logical::{LogicalLayout, LogicalRow, RowKind};

    #[test]
    fn maps_adjacent_layer_pairs_to_cut_layers() {
        assert_eq!(cut_layer_between("poly", "li"), Some("contact"));
        assert_eq!(cut_layer_between("li", "m1"), Some("mcon"));
        assert_eq!(cut_layer_between("m1", "m2"), Some("via1"));
        assert_eq!(cut_layer_between("capm", "m4"), Some("capm_via"));
        assert_eq!(cut_layer_between("m1", "m4"), None);
    }

    #[test]
    fn cut_joins_only_the_conductors_it_lands_on() {
        // Without a descriptor, every pair that `cut_layer_between` names is
        // joined at both ends, and a via skips no level.
        for (bottom, top) in [
            ("poly", "li"),
            ("diff", "m1"),
            ("li", "m1"),
            ("m1", "m2"),
            ("m2", "m3"),
            ("m5", "m6"),
            ("capm", "m4"),
        ] {
            let cut = cut_layer_between(bottom, top).unwrap();
            assert!(cut_joins_layer(None, cut, bottom), "{cut} on {bottom}");
            assert!(cut_joins_layer(None, cut, top), "{cut} on {top}");
        }
        assert!(!cut_joins_layer(None, "via1", "m3"));
        assert!(!cut_joins_layer(None, "via2", "m1"));
        assert!(!cut_joins_layer(None, "mcon", "m2"));
        assert!(!cut_joins_layer(None, "m1", "m1"));

        // A descriptor's cuts decide where it names the cut: GF180MCU's
        // contact lands on `m1` and never on `li`.
        let pdk = PdkLayers {
            cut_conductors: BTreeMap::from([(
                "contact".to_owned(),
                BTreeSet::from(["diff".to_owned(), "poly".to_owned(), "m1".to_owned()]),
            )]),
            ..PdkLayers::default()
        };
        assert!(cut_joins_layer(Some(&pdk), "contact", "m1"));
        assert!(!cut_joins_layer(Some(&pdk), "contact", "li"));
        assert!(cut_joins_layer(Some(&pdk), "via2", "m3"));
    }

    #[test]
    fn slices_run_box_along_segment_direction_and_unions_rects() {
        let pts = BTreeMap::from([
            ("a".to_owned(), (10.0, 10.0)),
            ("b".to_owned(), (60.0, 10.0)),
            ("c".to_owned(), (10.0, 70.0)),
            ("d".to_owned(), (10.0, 25.0)),
        ]);
        assert_eq!(
            slice_run_box(&pts, "a", "b", [0.0, 0.0, 100.0, 20.0]),
            [10.0, 0.0, 60.0, 20.0]
        );
        assert_eq!(
            slice_run_box(&pts, "c", "d", [0.0, 0.0, 20.0, 100.0]),
            [0.0, 25.0, 20.0, 70.0]
        );
        assert_eq!(
            union_rect_slice(&[[0.0, 10.0, 20.0, 30.0], [15.0, 0.0, 40.0, 25.0]]),
            [0.0, 0.0, 40.0, 30.0]
        );
    }

    #[test]
    fn a_drawn_rectangle_covers_the_rows_that_stand_in_it() {
        let mut rows = Rows::default();
        let mut logical = LogicalLayout {
            extent: [-500.0, -500.0, 500.0, 500.0],
            ..Default::default()
        };
        // The capacitor stands beside the other rows, and Logical draws it
        // lower down than they reach.
        for (name, kind, drawn, l) in [
            (
                "tap",
                RowKind::Taps,
                [0, 900, 1000, 1000],
                [0, 90, 100, 100],
            ),
            (
                "pmos",
                RowKind::Transistors,
                [0, 500, 1000, 800],
                [0, 60, 100, 80],
            ),
            (
                "nmos",
                RowKind::Transistors,
                [0, 100, 1000, 300],
                [0, 10, 100, 40],
            ),
            (
                "cap",
                RowKind::Capacitors,
                [1000, 200, 2000, 1000],
                [120, 0, 200, 70],
            ),
        ] {
            let [x0, y0, x1, y1] = drawn;
            rows.rows.push(Row {
                name: name.to_owned(),
                envelope: MessageField::some(Rect {
                    x0,
                    y0,
                    x1,
                    y1,
                    ..Default::default()
                }),
                ..Default::default()
            });
            let [x0, y0, x1, y1] = l.map(f64::from);
            logical.rows.insert(
                name.to_owned(),
                LogicalRow {
                    name: name.to_owned(),
                    frame: String::new(),
                    kind,
                    rail: false,
                    x0,
                    y0,
                    x1,
                    y1,
                    pinned: false,
                    owned_tracks: Vec::new(),
                    gap_above: None,
                    gap_below: None,
                    unordered_cols: Vec::new(),
                    held_by: Vec::new(),
                    left_open: Vec::new(),
                    x_anchors: Vec::new(),
                },
            );
        }
        let map = |rect| map_prop_rect_to_logical(rect, &logical, &rows);
        // A well under two rows, whose edge passes under the capacitor.
        assert_eq!(
            map([-50.0, 450.0, 1050.0, 1050.0]),
            [-8.0, 54.0, 108.0, 106.0]
        );
        // A channel of one row that reaches into the next.
        assert_eq!(map([100.0, 280.0, 150.0, 780.0]), [-8.0, 54.0, 108.0, 86.0]);
        // What only touches a row takes that row, and what is clear of all rows
        // the whole view.
        assert_eq!(map([-50.0, 250.0, 20.0, 350.0]), [-8.0, 4.0, 108.0, 46.0]);
        assert_eq!(map([0.0, 2000.0, 10.0, 2010.0]), logical.extent);
    }
}
