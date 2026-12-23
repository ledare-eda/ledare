// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Phase 5: attaches pre-lowering constraint overlays (`RangeBand`,
//! `HardLimit`, `OrderArrow`, `Mate`) and peer lists (`mates`, `nbrs`,
//! `unord`) to scene entities: of each free item, its nearest limit on each
//! side, a hard limit or order only, whose entity, a column, a track or a row,
//! joins `nbrs` where it is order only.

use std::collections::BTreeMap;

use super::child_boundary::ChildBoundaryScene;
use super::types::{EntityItem, OverlayKind, RangeAxes};
use crate::logical::{AxisBounds, BoundKind, BoundSide, LogicalLayout};

#[allow(clippy::too_many_arguments)]
pub(super) fn attach_constraint_overlays(
    logical: &LogicalLayout,
    prop_points: &BTreeMap<String, (f64, f64)>,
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
        // A row's limit is its bound, the object `row.<name>` that the
        // lowering orders a track's wire against: its active rectangle, not
        // its envelope, which reaches further (the scene takes the envelope
        // only for a row whose rows give no bound).
        if let Some(rest) = pref.strip_prefix("row:") {
            for (suffix, top) in [(":y0", false), (":y1", true)] {
                if let Some(rname) = rest.strip_suffix(suffix)
                    && let Some(r) = prop_obj_rect.get(&format!("row.{rname}"))
                {
                    return if top { r[3] } else { r[1] };
                }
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

    // A free item's range in one direction: its two nearest limits, in L
    // and P, and across, the wider span to the hard limits beyond an order-
    // only neighbour.
    let x_span = |self_px: f64, xb: &AxisBounds| -> Span {
        let p_lo = resolve_prop_x(&xb.lo.prop_ref, self_px - 600.0);
        let p_hi = resolve_prop_x(&xb.hi.prop_ref, self_px + 600.0);
        let hard = match (&xb.hard_lo, &xb.hard_hi) {
            (Some(hlo), Some(hhi))
                if xb.lo.kind == BoundKind::OrderOnly || xb.hi.kind == BoundKind::OrderOnly =>
            {
                let ph0 = resolve_prop_x(&hlo.prop_ref, p_lo);
                let ph1 = resolve_prop_x(&hhi.prop_ref, p_hi);
                Some((ordered(hlo.l_coord, hhi.l_coord), ordered(ph0, ph1)))
            }
            _ => None,
        };
        Span {
            l: ordered(xb.lo.l_coord, xb.hi.l_coord),
            p: ordered(p_lo, p_hi),
            p_lo,
            p_hi,
            hard,
        }
    };
    let y_span = |self_py: f64, yb: &AxisBounds| -> Span {
        let p_lo = resolve_prop_y(&yb.lo.prop_ref, self_py - 500.0);
        let p_hi = resolve_prop_y(&yb.hi.prop_ref, self_py + 500.0);
        Span {
            l: ordered(yb.lo.l_coord, yb.hi.l_coord),
            p: ordered(p_lo, p_hi),
            p_lo,
            p_hi,
            hard: None,
        }
    };

    // The limits across of an item, its walls spanning `wall` up and down,
    // and its arrows placed within `arrows` (L's y0, y1, then P's).
    let push_x_sides = |ei: usize,
                        self_lx: f64,
                        self_px: f64,
                        xb: &AxisBounds,
                        span: &Span,
                        wall: [f64; 4],
                        arrows: [f64; 4],
                        entities: &mut [EntityItem]| {
        let [l_y0, l_y1, p_y0, p_y1] = arrows;
        let l_ymid = (l_y0 + l_y1) * 0.5;
        let p_ymid = (p_y0 + p_y1) * 0.5;
        let arrow_sep_l = ((l_y1 - l_y0) * 0.14).clamp(4.0, 10.0);
        let arrow_sep_p = ((p_y1 - p_y0) * 0.14).clamp(120.0, 320.0);
        for (bs, p_coord, arrow_l, arrow_p, side) in [
            (
                &xb.lo,
                span.p_lo,
                l_ymid + arrow_sep_l,
                p_ymid + arrow_sep_p,
                -1,
            ),
            (
                &xb.hi,
                span.p_hi,
                l_ymid - arrow_sep_l,
                p_ymid - arrow_sep_p,
                1,
            ),
        ] {
            add_x_bound_side(
                ei,
                bs,
                self_lx,
                self_px,
                p_coord,
                wall,
                arrow_l,
                arrow_p,
                side,
                entity_by_name,
                entities,
            );
        }
    };

    // The limits up and down of an item, its walls spanning `wall` across
    // and its arrows placed within `arrows` (L's x0, x1, then P's).
    let push_y_sides = |ei: usize,
                        self_ly: f64,
                        self_py: f64,
                        yb: &AxisBounds,
                        span: &Span,
                        wall: [f64; 4],
                        arrows: [f64; 4],
                        entities: &mut [EntityItem]| {
        let [l_x0, l_x1, p_x0, p_x1] = arrows;
        let l_xmid = (l_x0 + l_x1) * 0.5;
        let p_xmid = (p_x0 + p_x1) * 0.5;
        let sep_l = ((l_x1 - l_x0) * 0.14).clamp(6.0, 20.0);
        let sep_p = ((p_x1 - p_x0) * 0.14).clamp(180.0, 600.0);
        // In Y-up world coordinates: `hi` is ABOVE (screen top -> `side = -1`),
        // `lo` is BELOW (screen bottom -> `side = 1`).
        for (bs, p_coord, arrow_l, arrow_p, side) in [
            (&yb.hi, span.p_hi, l_xmid - sep_l, p_xmid - sep_p, -1),
            (&yb.lo, span.p_lo, l_xmid + sep_l, p_xmid + sep_p, 1),
        ] {
            add_y_bound_side(
                ei,
                bs,
                self_ly,
                self_py,
                p_coord,
                wall,
                arrow_l,
                arrow_p,
                side,
                entity_by_name,
                entities,
            );
        }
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
        // Its walls and arrows span the column and a little more, as before;
        // its range is the column's own height.
        let p_y0 = (entities[ei].p_box[1] - 180.0).max(cell_p[1]);
        let p_y1 = (entities[ei].p_box[3] + 180.0).min(cell_p[3]);
        let l_y0 = (lcol.y0 - 4.0).max(cell_l[1]);
        let l_y1 = (lcol.y1 + 4.0).min(cell_l[3]);

        if let Some(xb) = &lcol.x_bounds {
            let span = x_span(p_cx, xb);
            let ext = [l_y0, l_y1, p_y0, p_y1];
            push_x_sides(ei, lcol.x, p_cx, xb, &span, ext, ext, entities);
            let own_l = [lcol.y0, lcol.y1];
            let own_p = [entities[ei].p_box[1], entities[ei].p_box[3]];
            entities[ei].overlays.push(range_region(
                Some(&span),
                None,
                [0.0; 2],
                [0.0; 2],
                own_l,
                own_p,
            ));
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
        // Its walls and arrows span the track and a little more, as before;
        // its range is the track's own length.
        let l_x0 = (lt.x0 - 8.0).max(cell_l[0]);
        let l_x1 = (lt.x1 + 8.0).min(cell_l[2]);
        let p_x0 = (entities[ei].p_box[0] - 200.0).max(cell_p[0]);
        let p_x1 = (entities[ei].p_box[2] + 200.0).min(cell_p[2]);
        if let Some(yb) = &lt.y_bounds {
            let span = y_span(p_cy, yb);
            let ext = [l_x0, l_x1, p_x0, p_x1];
            push_y_sides(ei, lt.y, p_cy, yb, &span, ext, ext, entities);
            let own_l = [lt.x0, lt.x1];
            let own_p = [entities[ei].p_box[0], entities[ei].p_box[2]];
            entities[ei].overlays.push(range_region(
                None,
                Some(&span),
                own_l,
                own_p,
                [0.0; 2],
                [0.0; 2],
            ));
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
        let xs = na.x_bounds.as_ref().map(|xb| x_span(px, xb));
        let ys = na.y_bounds.as_ref().map(|yb| y_span(py, yb));
        // Arrows stand off the node by a fixed pad, as before; a wall spans
        // the other direction's range where the node has one, the edge of
        // the region that it bounds, else the same pad.
        let x_arrows = [
            (ly - 18.0).max(cell_l[1]),
            (ly + 18.0).min(cell_l[3]),
            (py - 480.0).max(cell_p[1]),
            (py + 480.0).min(cell_p[3]),
        ];
        let y_arrows = [
            (lx - 24.0).max(cell_l[0]),
            (lx + 24.0).min(cell_l[2]),
            (px - 650.0).max(cell_p[0]),
            (px + 650.0).min(cell_p[2]),
        ];
        if let (Some(xb), Some(span)) = (&na.x_bounds, &xs) {
            let wall = ys
                .as_ref()
                .map_or(x_arrows, |y| [y.l[0], y.l[1], y.p[0], y.p[1]]);
            push_x_sides(ei, lx, px, xb, span, wall, x_arrows, entities);
        }
        if let (Some(yb), Some(span)) = (&na.y_bounds, &ys) {
            let wall = xs
                .as_ref()
                .map_or(y_arrows, |x| [x.l[0], x.l[1], x.p[0], x.p[1]]);
            push_y_sides(ei, ly, py, yb, span, wall, y_arrows, entities);
        }
        if xs.is_some() || ys.is_some() {
            let own = (entities[ei].l_box, entities[ei].p_box);
            entities[ei].overlays.push(range_region(
                xs.as_ref(),
                ys.as_ref(),
                [own.0[0], own.0[2]],
                [own.1[0], own.1[2]],
                [own.0[1], own.0[3]],
                [own.1[1], own.1[3]],
            ));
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
    wall: [f64; 4],
    arrow_ly: f64,
    arrow_py: f64,
    side: i8,
    entity_by_name: &BTreeMap<String, usize>,
    entities: &mut [EntityItem],
) {
    let [l_y0, l_y1, p_y0, p_y1] = wall;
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
                peer: (bs.peer_entity.as_ref()).and_then(|p| entity_by_name.get(p).copied()),
                listed: false,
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
    wall: [f64; 4],
    arrow_lx: f64,
    arrow_px: f64,
    side: i8,
    entity_by_name: &BTreeMap<String, usize>,
    entities: &mut [EntityItem],
) {
    let [l_x0, l_x1, p_x0, p_x1] = wall;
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
                peer: (bs.peer_entity.as_ref()).and_then(|p| entity_by_name.get(p).copied()),
                listed: false,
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

/// A free item's range in one direction: its two nearest limits, low first,
/// in L and P; P's limits as resolved (`p_lo`, `p_hi`); and the span to the
/// hard limits beyond an order-only neighbour, where there is one.
struct Span {
    l: [f64; 2],
    p: [f64; 2],
    p_lo: f64,
    p_hi: f64,
    hard: Option<([f64; 2], [f64; 2])>,
}

/// Attaches child-boundary landmarks, abutting edges, continued-route width
/// highlights, and physical-scale detail badges onto the owning instance-row
/// entities so hovering or pinning a row highlights its child boundary features
/// across both Logical and Proportional modes.
pub(super) fn attach_child_boundary_overlays(
    child_boundaries: &[ChildBoundaryScene],
    entity_by_name: &BTreeMap<String, usize>,
    entities: &mut [EntityItem],
) {
    for cb in child_boundaries {
        let Some(&ei) = entity_by_name.get(&cb.row) else {
            continue;
        };
        for lm in &cb.landmarks {
            entities[ei].overlays.push(OverlayKind::Axis {
                l: lm.l_line,
                p: lm.p_line,
                label: format!("{}.{}", cb.instance, lm.name),
            });
        }
        for abut in &cb.abutting_edges {
            let (horizontal, side) = match abut.edge.as_str() {
                "left" => (false, -1),
                "right" => (false, 1),
                "top" => (true, -1),
                "bottom" => (true, 1),
                _ => continue,
            };
            entities[ei].overlays.push(OverlayKind::HardLimit {
                l: abut.l_line,
                p: abut.p_line,
                label: format!("{} abut {}", cb.instance, abut.edge),
                horizontal,
                side,
            });
        }
        for cr in &cb.continued_routes {
            for piece in &cr.pieces {
                entities[ei].overlays.push(OverlayKind::Band {
                    l: piece.l_rect,
                    p: piece.p_rect,
                    label: cr.width_source.clone(),
                    tone: "continued".to_owned(),
                });
            }
        }
        for ind in &cb.detail_indicators {
            let p_mid = [
                (ind.p_box[0] + ind.p_box[2]) * 0.5,
                (ind.p_box[1] + ind.p_box[3]) * 0.5,
            ];
            entities[ei].overlays.push(OverlayKind::Badge {
                l: ind.l_anchor,
                p: p_mid,
                label: ind.label.clone(),
                tone: "detail".to_owned(),
            });
        }
    }
}

fn ordered(a: f64, b: f64) -> [f64; 2] {
    [a.min(b), a.max(b)]
}

/// Where an item may stand, as far as its nearest limits say: in a direction
/// in which it is free, its two limits; in the other, its own extent
/// (`own_*`, used only for a direction without a span), so that no edge of
/// the region means nothing. The hard limits' span across takes the region's
/// extent up and down.
fn range_region(
    x: Option<&Span>,
    y: Option<&Span>,
    own_lx: [f64; 2],
    own_px: [f64; 2],
    own_ly: [f64; 2],
    own_py: [f64; 2],
) -> OverlayKind {
    let (lx, px) = x.map_or((own_lx, own_px), |s| (s.l, s.p));
    let (ly, py) = y.map_or((own_ly, own_py), |s| (s.l, s.p));
    let axes = match (x.is_some(), y.is_some()) {
        (true, true) => RangeAxes::Both,
        (true, false) => RangeAxes::Across,
        _ => RangeAxes::UpDown,
    };
    let (hard_l, hard_p) = match x.and_then(|s| s.hard) {
        Some((hl, hp)) => (
            Some([hl[0], ly[0], hl[1], ly[1]]),
            Some([hp[0], py[0], hp[1], py[1]]),
        ),
        None => (None, None),
    };
    OverlayKind::RangeBand {
        l: [lx[0], ly[0], lx[1], ly[1]],
        p: [px[0], py[0], px[1], py[1]],
        axes,
        hard_l,
        hard_p,
    }
}

#[cfg(test)]
mod tests {
    use super::{OverlayKind, RangeAxes, Span, range_region};

    fn span(l: [f64; 2], p: [f64; 2], hard: Option<([f64; 2], [f64; 2])>) -> Span {
        Span {
            l,
            p,
            p_lo: p[0],
            p_hi: p[1],
            hard,
        }
    }

    #[test]
    fn the_hard_limits_span_takes_the_regions_extent_up_and_down() {
        let own = ([0.0, 10.0], [0.0, 300.0]);
        // Free across only: the envelope is as tall as the item.
        let x = span(
            [-50.0, 50.0],
            [-900.0, 900.0],
            Some(([-80.0, 80.0], [-1500.0, 1500.0])),
        );
        let OverlayKind::RangeBand {
            l,
            axes,
            hard_l,
            hard_p,
            ..
        } = range_region(Some(&x), None, own.0, own.1, [20.0, 30.0], [600.0, 900.0])
        else {
            panic!("a range");
        };
        assert_eq!(axes, RangeAxes::Across);
        assert_eq!(l, [-50.0, 20.0, 50.0, 30.0]);
        assert_eq!(hard_l, Some([-80.0, 20.0, 80.0, 30.0]));
        assert_eq!(hard_p, Some([-1500.0, 600.0, 1500.0, 900.0]));

        // Free both ways: over the range up and down.
        let y = span([0.0, 100.0], [0.0, 3000.0], None);
        let OverlayKind::RangeBand {
            l, axes, hard_l, ..
        } = range_region(
            Some(&x),
            Some(&y),
            own.0,
            own.1,
            [20.0, 30.0],
            [600.0, 900.0],
        )
        else {
            panic!("a range");
        };
        assert_eq!(axes, RangeAxes::Both);
        assert_eq!(l, [-50.0, 0.0, 50.0, 100.0]);
        assert_eq!(hard_l, Some([-80.0, 0.0, 80.0, 100.0]));
    }
}
