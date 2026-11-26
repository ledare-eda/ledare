//! Phase 5: attaches pre-lowering constraint overlays (`RangeBand`,
//! `HardLimit`, `OrderArrow`, `Mate`) and peer lists (`mates`, `nbrs`,
//! `unord`) to scene entities: of each free item, its nearest limit on each
//! side, a hard limit or order only, whose entity, a column, a track or a row,
//! joins `nbrs` where it is order only.

use std::collections::BTreeMap;

use super::types::{EntityItem, OverlayKind};
use crate::logical::{AxisBounds, BoundKind, BoundSide, LogicalLayout};

#[allow(clippy::too_many_arguments)]
pub(super) fn attach_constraint_overlays(
    logical: &LogicalLayout,
    prop_points: &BTreeMap<String, (f64, f64)>,
    prop_row_by_name: &BTreeMap<&str, &placed_rust_proto::ledare::rows::Row>,
    prop_obj_rect: &BTreeMap<String, [f64; 4]>,
    track_prop_y: &BTreeMap<String, f64>,
    col_prop_x: &BTreeMap<String, f64>,
    cell_l: [f64; 4],
    cell_p: [f64; 4],
    entity_by_name: &BTreeMap<String, usize>,
    entities: &mut [EntityItem],
) {
    let resolve_prop_x = |pref: &str, fallback: f64| -> f64 {
        if pref == "cell:x0" {
            return cell_p[0];
        }
        if pref == "cell:x1" {
            return cell_p[2];
        }
        if let Some(rest) = pref.strip_prefix("obj:") {
            if let Some(stem) = rest.strip_suffix(":L")
                && let Some(r) = prop_obj_rect.get(stem)
            {
                return r[0];
            }
            if let Some(stem) = rest.strip_suffix(":R")
                && let Some(r) = prop_obj_rect.get(stem)
            {
                return r[2];
            }
        }
        if let Some(node) = pref.strip_prefix("node:")
            && let Some(&(px, _)) = prop_points.get(node)
        {
            return px;
        }
        fallback
    };

    let resolve_prop_y = |pref: &str, fallback: f64| -> f64 {
        if pref == "cell:y0" {
            return cell_p[1];
        }
        if pref == "cell:y1" {
            return cell_p[3];
        }
        if let Some(rest) = pref.strip_prefix("row:") {
            if let Some(rname) = rest.strip_suffix(":y0")
                && let Some(r) = prop_row_by_name.get(rname)
                && let Some(e) = r.envelope.as_option()
            {
                return e.y0 as f64;
            }
            if let Some(rname) = rest.strip_suffix(":y1")
                && let Some(r) = prop_row_by_name.get(rname)
                && let Some(e) = r.envelope.as_option()
            {
                return e.y1 as f64;
            }
        }
        if let Some(tname) = pref.strip_prefix("track:")
            && let Some(&py) = track_prop_y.get(tname)
        {
            return py;
        }
        if let Some(node) = pref.strip_prefix("node:")
            && let Some(&(_, py)) = prop_points.get(node)
        {
            return py;
        }
        fallback
    };

    let push_x_bounds = |ei: usize,
                         self_lx: f64,
                         self_px: f64,
                         l_y0: f64,
                         l_y1: f64,
                         p_y0: f64,
                         p_y1: f64,
                         xb: &AxisBounds,
                         entities: &mut [EntityItem]| {
        let p_lo = resolve_prop_x(&xb.lo.prop_ref, self_px - 600.0);
        let p_hi = resolve_prop_x(&xb.hi.prop_ref, self_px + 600.0);
        let hard_l = match (&xb.hard_lo, &xb.hard_hi) {
            (Some(hlo), Some(hhi))
                if xb.lo.kind == BoundKind::OrderOnly || xb.hi.kind == BoundKind::OrderOnly =>
            {
                Some([
                    hlo.l_coord.min(hhi.l_coord),
                    l_y0,
                    hlo.l_coord.max(hhi.l_coord),
                    l_y1,
                ])
            }
            _ => None,
        };
        let hard_p = match (&xb.hard_lo, &xb.hard_hi) {
            (Some(hlo), Some(hhi))
                if xb.lo.kind == BoundKind::OrderOnly || xb.hi.kind == BoundKind::OrderOnly =>
            {
                let ph0 = resolve_prop_x(&hlo.prop_ref, p_lo);
                let ph1 = resolve_prop_x(&hhi.prop_ref, p_hi);
                Some([ph0.min(ph1), p_y0, ph0.max(ph1), p_y1])
            }
            _ => None,
        };

        entities[ei].overlays.push(OverlayKind::RangeBand {
            l: [
                xb.lo.l_coord.min(xb.hi.l_coord),
                l_y0,
                xb.lo.l_coord.max(xb.hi.l_coord),
                l_y1,
            ],
            p: [p_lo.min(p_hi), p_y0, p_lo.max(p_hi), p_y1],
            hard_l,
            hard_p,
        });

        let l_ymid = (l_y0 + l_y1) * 0.5;
        let p_ymid = (p_y0 + p_y1) * 0.5;
        let arrow_sep_l = ((l_y1 - l_y0) * 0.14).clamp(4.0, 10.0);
        let arrow_sep_p = ((p_y1 - p_y0) * 0.14).clamp(120.0, 320.0);

        add_x_bound_side(
            ei,
            &xb.lo,
            self_lx,
            self_px,
            p_lo,
            l_y0,
            l_y1,
            p_y0,
            p_y1,
            l_ymid + arrow_sep_l,
            p_ymid + arrow_sep_p,
            -1,
            entity_by_name,
            entities,
        );
        add_x_bound_side(
            ei,
            &xb.hi,
            self_lx,
            self_px,
            p_hi,
            l_y0,
            l_y1,
            p_y0,
            p_y1,
            l_ymid - arrow_sep_l,
            p_ymid - arrow_sep_p,
            1,
            entity_by_name,
            entities,
        );
    };

    let push_y_bounds = |ei: usize,
                         self_ly: f64,
                         self_py: f64,
                         l_x0: f64,
                         l_x1: f64,
                         p_x0: f64,
                         p_x1: f64,
                         yb: &AxisBounds,
                         entities: &mut [EntityItem]| {
        let p_lo = resolve_prop_y(&yb.lo.prop_ref, self_py - 500.0);
        let p_hi = resolve_prop_y(&yb.hi.prop_ref, self_py + 500.0);
        entities[ei].overlays.push(OverlayKind::RangeBand {
            l: [
                l_x0,
                yb.lo.l_coord.min(yb.hi.l_coord),
                l_x1,
                yb.lo.l_coord.max(yb.hi.l_coord),
            ],
            p: [p_x0, p_lo.min(p_hi), p_x1, p_lo.max(p_hi)],
            hard_l: None,
            hard_p: None,
        });

        let l_xmid = (l_x0 + l_x1) * 0.5;
        let p_xmid = (p_x0 + p_x1) * 0.5;
        let sep_l = ((l_x1 - l_x0) * 0.14).clamp(6.0, 20.0);
        let sep_p = ((p_x1 - p_x0) * 0.14).clamp(180.0, 600.0);

        // In Y-up world coordinates: `hi` is ABOVE (screen top -> `side = -1`),
        // `lo` is BELOW (screen bottom -> `side = 1`).
        add_y_bound_side(
            ei,
            &yb.hi,
            self_ly,
            self_py,
            p_hi,
            l_x0,
            l_x1,
            p_x0,
            p_x1,
            l_xmid - sep_l,
            p_xmid - sep_p,
            -1,
            entity_by_name,
            entities,
        );
        add_y_bound_side(
            ei,
            &yb.lo,
            self_ly,
            self_py,
            p_lo,
            l_x0,
            l_x1,
            p_x0,
            p_x1,
            l_xmid + sep_l,
            p_xmid + sep_p,
            1,
            entity_by_name,
            entities,
        );
    };

    // 1. Columns.
    for (cname, lcol) in &logical.columns {
        let Some(&ei) = entity_by_name.get(cname) else {
            continue;
        };
        let p_cx = col_prop_x
            .get(cname)
            .copied()
            .unwrap_or((entities[ei].p_box[0] + entities[ei].p_box[2]) * 0.5);
        let p_y0 = (entities[ei].p_box[1] - 180.0).max(cell_p[1]);
        let p_y1 = (entities[ei].p_box[3] + 180.0).min(cell_p[3]);
        let l_y0 = (lcol.y0 - 4.0).max(cell_l[1]);
        let l_y1 = (lcol.y1 + 4.0).min(cell_l[3]);

        if let Some(xb) = &lcol.x_bounds {
            push_x_bounds(ei, lcol.x, p_cx, l_y0, l_y1, p_y0, p_y1, xb, entities);
        }
        if let Some((mname, tr)) = &lcol.sym_mate
            && let Some(&mei) = entity_by_name.get(mname)
            && let Some(mcol) = logical.columns.get(mname)
        {
            if !entities[ei].mates.contains(&mei) {
                entities[ei].mates.push(mei);
            }
            let mp_cx = col_prop_x
                .get(mname)
                .copied()
                .unwrap_or((entities[mei].p_box[0] + entities[mei].p_box[2]) * 0.5);
            let l_my = lcol.y1.min(mcol.y1);
            let p_my = entities[ei].p_box[3].min(entities[mei].p_box[3]);
            entities[ei].overlays.push(OverlayKind::Mate {
                l: [lcol.x, l_my, mcol.x, l_my],
                p: [p_cx, p_my, mp_cx, p_my],
                label: if tr == "half_turn" {
                    "↻ half_turn".to_owned()
                } else {
                    "⇄ mirror_x".to_owned()
                },
            });
        }
        for u in &lcol.unordered_cols {
            if let Some(&uei) = entity_by_name.get(u)
                && !entities[ei].unord.contains(&uei)
            {
                entities[ei].unord.push(uei);
            }
        }
    }

    // 2. Tracks.
    for (tname, lt) in &logical.tracks {
        let Some(&ei) = entity_by_name.get(tname) else {
            continue;
        };
        let p_cy = track_prop_y
            .get(tname)
            .copied()
            .unwrap_or((entities[ei].p_box[1] + entities[ei].p_box[3]) * 0.5);
        let l_x0 = (lt.x0 - 8.0).max(cell_l[0]);
        let l_x1 = (lt.x1 + 8.0).min(cell_l[2]);
        let p_x0 = (entities[ei].p_box[0] - 200.0).max(cell_p[0]);
        let p_x1 = (entities[ei].p_box[2] + 200.0).min(cell_p[2]);
        if let Some(yb) = &lt.y_bounds {
            push_y_bounds(ei, lt.y, p_cy, l_x0, l_x1, p_x0, p_x1, yb, entities);
        }
    }

    // 3. Rows (`unordered_cols`).
    for (rname, lrow) in &logical.rows {
        let Some(&ei) = entity_by_name.get(rname) else {
            continue;
        };
        for u in &lrow.unordered_cols {
            if let Some(&uei) = entity_by_name.get(u)
                && !entities[ei].unord.contains(&uei)
            {
                entities[ei].unord.push(uei);
            }
        }
    }

    // 4. Vias, Free Ends, and Edge Pins (`node_analysis`).
    for (nname, na) in &logical.node_analysis {
        let Some(&ei) = entity_by_name.get(nname) else {
            continue;
        };
        let Some(&(lx, ly)) = logical.nodes.get(nname) else {
            continue;
        };
        let (px, py) = prop_points.get(nname).copied().unwrap_or((lx, ly));
        if let Some(xb) = &na.x_bounds {
            push_x_bounds(
                ei,
                lx,
                px,
                (ly - 18.0).max(cell_l[1]),
                (ly + 18.0).min(cell_l[3]),
                (py - 480.0).max(cell_p[1]),
                (py + 480.0).min(cell_p[3]),
                xb,
                entities,
            );
        }
        if let Some(yb) = &na.y_bounds {
            push_y_bounds(
                ei,
                ly,
                py,
                (lx - 24.0).max(cell_l[0]),
                (lx + 24.0).min(cell_l[2]),
                (px - 650.0).max(cell_p[0]),
                (px + 650.0).min(cell_p[2]),
                yb,
                entities,
            );
        }
        if let Some((mname, tr)) = &na.sym_mate
            && let Some(&(mlx, mly)) = logical.nodes.get(mname)
        {
            let (mpx, mpy) = prop_points.get(mname).copied().unwrap_or((mlx, mly));
            if let Some(&mei) = entity_by_name.get(mname)
                && !entities[ei].mates.contains(&mei)
            {
                entities[ei].mates.push(mei);
            }
            entities[ei].overlays.push(OverlayKind::Mate {
                l: [lx, ly, mlx, mly],
                p: [px, py, mpx, mpy],
                label: if tr == "half_turn" {
                    "↻ half_turn".to_owned()
                } else {
                    "⇄ mirror_x".to_owned()
                },
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn add_x_bound_side(
    ei: usize,
    bs: &BoundSide,
    self_lx: f64,
    self_px: f64,
    p_coord: f64,
    l_y0: f64,
    l_y1: f64,
    p_y0: f64,
    p_y1: f64,
    arrow_ly: f64,
    arrow_py: f64,
    side: i8,
    entity_by_name: &BTreeMap<String, usize>,
    entities: &mut [EntityItem],
) {
    match bs.kind {
        BoundKind::HardLimit => {
            entities[ei].overlays.push(OverlayKind::HardLimit {
                l: [bs.l_coord, l_y0, bs.l_coord, l_y1],
                p: [p_coord, p_y0, p_coord, p_y1],
                label: format!("hard limit: {}", bs.label),
                horizontal: false,
                side,
            });
        }
        BoundKind::OrderOnly => {
            let dir = if side < 0 { "←" } else { "→" };
            entities[ei].overlays.push(OverlayKind::OrderArrow {
                l: [self_lx, arrow_ly, bs.l_coord, arrow_ly],
                p: [self_px, arrow_py, p_coord, arrow_py],
                label: format!("{dir} {} (order only)", bs.label),
            });
            if let Some(peer) = &bs.peer_entity
                && let Some(&pei) = entity_by_name.get(peer)
                && !entities[ei].nbrs.contains(&pei)
            {
                entities[ei].nbrs.push(pei);
            }
        }
        BoundKind::Open => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn add_y_bound_side(
    ei: usize,
    bs: &BoundSide,
    self_ly: f64,
    self_py: f64,
    p_coord: f64,
    l_x0: f64,
    l_x1: f64,
    p_x0: f64,
    p_x1: f64,
    arrow_lx: f64,
    arrow_px: f64,
    side: i8,
    entity_by_name: &BTreeMap<String, usize>,
    entities: &mut [EntityItem],
) {
    match bs.kind {
        BoundKind::HardLimit => {
            entities[ei].overlays.push(OverlayKind::HardLimit {
                l: [l_x0, bs.l_coord, l_x1, bs.l_coord],
                p: [p_x0, p_coord, p_x1, p_coord],
                label: format!("hard limit: {}", bs.label),
                horizontal: true,
                side,
            });
        }
        BoundKind::OrderOnly => {
            let dir = if side < 0 { "↑" } else { "↓" };
            entities[ei].overlays.push(OverlayKind::OrderArrow {
                l: [arrow_lx, self_ly, arrow_lx, bs.l_coord],
                p: [arrow_px, self_py, arrow_px, p_coord],
                label: format!("{dir} {} (order only)", bs.label),
            });
            if let Some(peer) = &bs.peer_entity
                && let Some(&pei) = entity_by_name.get(peer)
                && !entities[ei].nbrs.contains(&pei)
            {
                entities[ei].nbrs.push(pei);
            }
        }
        BoundKind::Open => {}
    }
}
