// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Phase 9: populates [`LogicalLayout`] frames, columns, tracks, rows,
//! row-group territories, per-node analyses, and final logical extents.

use std::collections::{BTreeMap, BTreeSet};

use graph_rust_proto::ledare::routing::{boundary, node};

use super::columns::ColumnsData;
use super::constraints::{ConstraintAnalysis, Equivalences, XConstraints};
use super::solve_x::XPlacement;
use super::solve_y::YPlacement;
use super::tracks::TracksData;
use super::{
    Freedom, LogicalColumn, LogicalFrame, LogicalLayout, LogicalRow, LogicalTrack, NodeAnalysis,
    PlaceInput, RowGap, RowGroupBox, RowKind,
};

#[allow(clippy::too_many_arguments)]
pub(super) fn populate(
    input: &PlaceInput<'_>,
    eq: &Equivalences,
    xcon: &XConstraints,
    cols: &ColumnsData,
    tracks: &TracksData,
    y: &YPlacement,
    x: &XPlacement,
    analysis: &ConstraintAnalysis,
    mut row_anchors: BTreeMap<String, Vec<(f64, f64)>>,
    out: &mut LogicalLayout,
) {
    let PlaceInput {
        rows,
        row_kinds,
        multi_frame,
        frame_order,
        row_frame,
        node_by_name,
        pinned_rows,
        ..
    } = input;
    let multi_frame = *multi_frame;
    let Equivalences {
        across, upright, ..
    } = eq;
    let XConstraints {
        fixed_x,
        centre_nm,
        mates_all,
        sym_node_pairs,
        edges_x,
        ends_nm,
        slots_x,
        ..
    } = xcon;
    let centre_nm = *centre_nm;
    let ColumnsData {
        raw_cols,
        col_of_place,
        exported_cols,
        exported_h_places,
        ..
    } = cols;
    let TracksData {
        raw_tracks,
        on_track,
        owned_by,
        pin_anchored_track,
        placed_rows_by_frame,
        track_by_name,
        ..
    } = tracks;
    let YPlacement {
        band_y,
        row_group_y,
        frame_y_bounds,
        ..
    } = y;
    let cell_box = x.cell_box;
    let x_of = |key: &str| x.x_of(key);
    let reached_x = &analysis.reached_x;
    let fallback_y = (cell_box[1] + cell_box[3]) * 0.5;
    let place_label = |p: &str| ConstraintAnalysis::place_label(input, eq, cols, p);
    let ordered_x = |p: &str, q: &str| analysis.ordered_x(xcon, p, q);
    let analyze_x_bounds = |p: &str| analysis.analyze_x_bounds(input, eq, xcon, cols, x, p);
    let analyze_y_bounds =
        |tname: &str| ConstraintAnalysis::analyze_y_bounds(input, tracks, y, x, tname);
    // 9. Populate Frames, Rows, RowGroups, Tracks, Columns, and NodeAnalysis!
    for (fidx, (fn_key, fn_label, _)) in frame_order.iter().enumerate() {
        let f_rows_ord = placed_rows_by_frame
            .get(fn_key)
            .cloned()
            .unwrap_or_default();
        let mut fx0 = f64::INFINITY;
        let mut fx1 = f64::NEG_INFINITY;
        for rn in &f_rows_ord {
            fx0 = fx0.min(x_of(&format!("row.{rn}:L")));
            fx1 = fx1.max(x_of(&format!("row.{rn}:R")));
        }
        for c in raw_cols {
            if c.frame == *fn_key {
                let cx = x_of(&c.place);
                fx0 = fx0.min(cx - 8.0);
                fx1 = fx1.max(cx + 8.0);
            }
        }
        if !fx0.is_finite() {
            fx0 = cell_box[0];
            fx1 = cell_box[2];
        }
        let (fy0, fy1) = frame_y_bounds.get(fn_key).copied().unwrap_or((0.0, 100.0));
        out.frames.push(LogicalFrame {
            name: fn_key.clone(),
            label: fn_label.clone(),
            x0: fx0 - 6.0,
            y0: fy0 - 4.0,
            x1: fx1 + 6.0,
            y1: fy1 + 4.0,
            axis_x: if fidx == 0 && centre_nm.is_some() {
                0.0
            } else {
                (fx0 + fx1) * 0.5
            },
            has_axis: fidx == 0 && centre_nm.is_some(),
            centre_nm: if fidx == 0 { centre_nm } else { None },
            rows_top_down: f_rows_ord,
        });
    }

    // Columns (sorted left-to-right by logical X).
    let mut col_indices: Vec<usize> = (0..raw_cols.len()).collect();
    col_indices.sort_by(|&a, &b| {
        x_of(&raw_cols[a].place)
            .total_cmp(&x_of(&raw_cols[b].place))
            .then_with(|| raw_cols[a].label.cmp(&raw_cols[b].label))
    });

    let mut unordered_pair_count = 0usize;
    for &idx in &col_indices {
        let rc = &raw_cols[idx];
        let lx = x_of(&rc.place);
        let mut cy0 = f64::INFINITY;
        let mut cy1 = f64::NEG_INFINITY;
        for n in &rc.nodes {
            if let Some(&(_, ny)) = out.nodes.get(n) {
                cy0 = cy0.min(ny);
                cy1 = cy1.max(ny);
            }
        }
        if !cy0.is_finite() {
            cy0 = cell_box[1];
            cy1 = cell_box[3];
        }
        let freedom = if fixed_x.contains_key(&rc.place) {
            Freedom::Anchored
        } else if slots_x.contains_key(&rc.place) {
            Freedom::Slot
        } else {
            Freedom::Free
        };
        let mut held_by = Vec::new();
        let mut left_open = Vec::new();
        if rc.ir_name != rc.label {
            held_by.push(format!("IR run `{}` ({} segs).", rc.ir_name, rc.segs.len()));
        }
        if multi_frame && !rc.frame.is_empty() {
            held_by.push(format!("Frame `{}`.", rc.frame));
        }
        let anchor_note = if let Some((_, _, desc, _)) = fixed_x.get(&rc.place) {
            held_by.push(desc.clone());
            desc.clone()
        } else if let Some((a, b)) = slots_x.get(&rc.place) {
            let note = format!(
                "Lands in slot between `{}` and `{}`.",
                place_label(a),
                place_label(b)
            );
            held_by.push(note.clone());
            note
        } else {
            "Free within column order.".to_owned()
        };

        let mut withins_lbl: Vec<String> = Vec::new();
        let mut orders_lbl: Vec<String> = Vec::new();
        for e in edges_x {
            if e.a == rc.place || e.b == rc.place {
                if e.kind == "within" && !withins_lbl.contains(&e.label) {
                    withins_lbl.push(e.label.clone());
                } else if e.kind == "order" && !e.label.is_empty() && !orders_lbl.contains(&e.label)
                {
                    orders_lbl.push(e.label.clone());
                }
            }
        }
        if !withins_lbl.is_empty() {
            held_by.push(format!("Points stand {}.", withins_lbl.join(", ")));
        }
        if !orders_lbl.is_empty() {
            let head: Vec<&str> = orders_lbl.iter().take(4).map(String::as_str).collect();
            let extra = if orders_lbl.len() > 4 {
                format!(" (+{} more)", orders_lbl.len() - 4)
            } else {
                String::new()
            };
            held_by.push(format!("Ordered by {}{extra}.", head.join(", ")));
        }

        let mut sym_mate: Option<(String, String)> = None;
        if let Some((mp, mtr)) = mates_all.get(&rc.place)
            && mp != &rc.place
            && let Some(&mi) = col_of_place.get(mp)
        {
            let mname = raw_cols[mi].label.clone();
            held_by.push(format!(
                "Symmetry mate of `{mname}` under `{mtr}`: one coordinate places both."
            ));
            sym_mate = Some((mname, (*mtr).to_owned()));
        }

        let x_bounds = analyze_x_bounds(&rc.place);
        if let Some(xb) = &x_bounds {
            left_open.push(format!(
                "X chosen by the lowering. Nearest limit {}.",
                xb.describe_x()
            ));
        }

        let mut unord_cols: Vec<String> = Vec::new();
        for &oi in &col_indices {
            if oi == idx {
                continue;
            }
            let oc = &raw_cols[oi];
            if oc.frame == rc.frame && !ordered_x(&rc.place, &oc.place) {
                unord_cols.push(oc.label.clone());
                if idx < oi {
                    unordered_pair_count += 1;
                }
            }
        }
        if !unord_cols.is_empty() {
            let head: Vec<&str> = unord_cols.iter().take(6).map(String::as_str).collect();
            let extra = if unord_cols.len() > 6 {
                format!(" (+{} more)", unord_cols.len() - 6)
            } else {
                String::new()
            };
            left_open.push(format!(
                "Unordered against {}{extra}: may stand on either side or at the same X.",
                head.join(", ")
            ));
        }
        if held_by.is_empty() {
            held_by.push("No direct X anchor.".to_owned());
        }

        out.column_order.push(rc.label.clone());
        out.columns.insert(
            rc.label.clone(),
            LogicalColumn {
                label: rc.label.clone(),
                ir_name: rc.ir_name.clone(),
                frame: rc.frame.clone(),
                net: rc.net.clone(),
                layer: rc.layer.clone(),
                nodes: rc.nodes.clone(),
                segments: rc.segs.clone(),
                x: lx,
                y0: cy0,
                y1: cy1,
                anchored: freedom == Freedom::Anchored,
                freedom,
                exported: exported_cols.contains(&rc.label),
                anchor_note,
                sym_mate,
                x_bounds,
                unordered_cols: unord_cols,
                held_by,
                left_open,
            },
        );
    }
    out.unordered_column_pairs = unordered_pair_count;

    // Tracks.
    for rt in raw_tracks {
        let (ty0, ty1) = band_y
            .get(&rt.name)
            .copied()
            .unwrap_or((fallback_y - 4.0, fallback_y + 4.0));
        let ly = (ty0 + ty1) * 0.5;
        let mut lx0 = f64::INFINITY;
        let mut lx1 = f64::NEG_INFINITY;
        for n in &rt.nodes {
            if let Some(&(nx, _)) = out.nodes.get(n) {
                lx0 = lx0.min(nx);
                lx1 = lx1.max(nx);
            }
        }
        if !lx0.is_finite() {
            lx0 = cell_box[0];
            lx1 = cell_box[2];
        }
        let pin_anc = pin_anchored_track.contains_key(&rt.name);
        let own = owned_by.get(&rt.name).cloned();
        let exported = rt
            .nodes
            .iter()
            .any(|n| exported_h_places.contains_key(&upright.find_ro(n)));
        let y_bounds = (!pin_anc).then(|| analyze_y_bounds(&rt.name));
        let mut held_by = Vec::new();
        let mut left_open = Vec::new();
        if let Some((rn, _)) = pin_anchored_track.get(&rt.name) {
            held_by.push(format!(
                "Pin-anchored: extends child cell pin inside `{rn}` horizontally."
            ));
            left_open.push("Y fixed by the placed child cell's pin height.".to_owned());
        } else {
            if let Some((rn, above)) = &own {
                held_by.push(format!(
                    "Row-owned ({} `{rn}`): contacts escape to it, and it may lie over `{rn}`.",
                    if *above { "above" } else { "below" }
                ));
            } else {
                held_by.push("Channel lane: kept outside rows.".to_owned());
            }
            if rt.wire_count > 1 {
                held_by.push(format!(
                    "Holds {} horizontal runs ({}).",
                    rt.wire_count,
                    rt.nets.join(", ")
                ));
            }
            if let Some(yb) = &y_bounds {
                left_open.push(format!(
                    "Y chosen by the lowering. Nearest limit {}.",
                    yb.describe_y()
                ));
            }
        }
        out.track_order.push(rt.name.clone());
        out.tracks.insert(
            rt.name.clone(),
            LogicalTrack {
                label: rt.name.clone(),
                display: rt.display.clone(),
                frame: rt.frame.clone(),
                y: ly,
                x0: lx0,
                x1: lx1,
                nets: rt.nets.clone(),
                layers: rt.layers.clone(),
                nodes: rt.nodes.clone(),
                segments: rt.segs.clone(),
                wire_count: rt.wire_count,
                owned_by: own,
                pin_anchored: pin_anc,
                exported,
                y_bounds,
                held_by,
                left_open,
            },
        );
    }

    // Rows & row-owned track territory boxes.
    for r in &rows.rows {
        let rname = &r.name;
        let fkey = row_frame.get(rname).cloned().unwrap_or_default();
        let kind = row_kinds.get(rname).copied().unwrap_or(RowKind::Unknown);
        let lx0 = x_of(&format!("row.{rname}:L"));
        let lx1 = x_of(&format!("row.{rname}:R"));
        let (ly0, ly1) = band_y.get(rname).copied().unwrap_or((0.0, 40.0));
        let own_tracks: Vec<String> = owned_by
            .iter()
            .filter(|(t, (rn, _))| rn == rname && track_by_name.contains_key(*t))
            .map(|(t, _)| t.clone())
            .collect();
        if !own_tracks.is_empty()
            && kind == RowKind::Transistors
            && let Some(&(gy0, gy1)) = row_group_y.get(rname)
        {
            out.row_groups.push(RowGroupBox {
                row: rname.clone(),
                frame: fkey.clone(),
                l: [lx0 - 6.0, gy0, lx1 + 6.0, gy1],
            });
        }

        let mut held_by = Vec::new();
        let mut left_open = Vec::new();
        let mut within_cols = Vec::new();
        let mut left_cols = Vec::new();
        let mut right_cols = Vec::new();
        let mut unord_cols = Vec::new();
        let kl = format!("row.{rname}:L");
        let kr = format!("row.{rname}:R");
        if ends_nm.contains_key(&kl) && ends_nm.contains_key(&kr) {
            for c in raw_cols {
                if multi_frame && c.frame != fkey {
                    continue;
                }
                let p = &c.place;
                if reached_x.get(p).is_some_and(|s| s.contains(&kl)) {
                    left_cols.push(c.label.clone());
                } else if reached_x.get(&kr).is_some_and(|s| s.contains(p)) {
                    right_cols.push(c.label.clone());
                } else if reached_x.get(&kl).is_some_and(|s| s.contains(p))
                    && reached_x.get(p).is_some_and(|s| s.contains(&kr))
                {
                    within_cols.push(c.label.clone());
                } else {
                    unord_cols.push(c.label.clone());
                }
            }
        }
        if multi_frame && !fkey.is_empty() {
            held_by.push(format!("In frame `{fkey}`."));
        }
        if !within_cols.is_empty() {
            held_by.push(format!("Within ends: {}.", within_cols.join(", ")));
        }
        if !left_cols.is_empty() {
            held_by.push(format!("Left of row: {}.", left_cols.join(", ")));
        }
        if !right_cols.is_empty() {
            held_by.push(format!("Right of row: {}.", right_cols.join(", ")));
        }
        if !own_tracks.is_empty() {
            held_by.push(format!(
                "Owns tracks allowed over row: {}.",
                own_tracks.join(", ")
            ));
        }
        if !unord_cols.is_empty() {
            let head: Vec<&str> = unord_cols.iter().take(6).map(String::as_str).collect();
            let extra = if unord_cols.len() > 6 {
                format!(" (+{} more)", unord_cols.len() - 6)
            } else {
                String::new()
            };
            left_open.push(format!(
                "No X order against columns: {}{extra}.",
                head.join(", ")
            ));
        }
        let gap_above = input.gap_above.get(rname).cloned();
        let gap_below = input.gap_below.get(rname).cloned();
        if let Some(sentence) = row_gaps_sentence(gap_above.as_ref(), gap_below.as_ref()) {
            let pinned = [&gap_above, &gap_below]
                .into_iter()
                .flatten()
                .all(|g| g.mode.is_pinned());
            if pinned {
                held_by.push(sentence);
            } else {
                left_open.push(sentence);
            }
        }

        out.rows.insert(
            rname.clone(),
            LogicalRow {
                name: rname.clone(),
                frame: fkey,
                kind,
                rail: kind == RowKind::Taps,
                x0: lx0,
                y0: ly0,
                x1: lx1,
                y1: ly1,
                pinned: pinned_rows.contains(rname),
                owned_tracks: own_tracks,
                gap_above,
                gap_below,
                unordered_cols: unord_cols,
                held_by,
                left_open,
                x_anchors: row_anchors.remove(rname).unwrap_or_default(),
            },
        );
    }

    // Per-node constraint analysis for Vias, Junctions, and TOP/BOTTOM boundaries.
    let mut node_in_col: BTreeSet<&str> = BTreeSet::new();
    for c in raw_cols {
        for n in &c.nodes {
            node_in_col.insert(n.as_str());
        }
    }
    let mut sym_mate_by_node: BTreeMap<&str, (String, &'static str)> = BTreeMap::new();
    for (a, b, tr) in sym_node_pairs {
        if a != b {
            sym_mate_by_node
                .entry(a.as_str())
                .or_insert_with(|| (b.clone(), *tr));
            sym_mate_by_node
                .entry(b.as_str())
                .or_insert_with(|| (a.clone(), *tr));
        }
    }

    for (&name, kind) in node_by_name {
        if matches!(kind, node::Kind::Pin(_)) {
            continue;
        }
        if let node::Kind::Boundary(b) = kind
            && matches!(
                b.side.as_known(),
                Some(boundary::Side::LEFT | boundary::Side::RIGHT)
            )
        {
            continue;
        }
        let place = across.find_ro(name);
        let free_x = !fixed_x.contains_key(&place);
        let tr = on_track.get(&upright.find_ro(name)).cloned();
        let mut held_by = Vec::new();
        let mut left_open = Vec::new();
        let x_bounds = if let Some((_, _, desc, _)) = fixed_x.get(&place) {
            held_by.push(format!("Across: {desc}"));
            None
        } else {
            let xb = analyze_x_bounds(&place);
            if let Some(b) = &xb {
                left_open.push(format!(
                    "Across, chosen by the lowering. Nearest limit {}.",
                    b.describe_x()
                ));
            }
            xb
        };
        let y_bounds = if let Some(tname) = &tr
            && !pin_anchored_track.contains_key(tname)
        {
            let yb = analyze_y_bounds(tname);
            let disp = track_by_name
                .get(tname)
                .map(|&i| raw_tracks[i].display.as_str())
                .unwrap_or(tname.as_str());
            if let Some((rn, _)) = owned_by.get(tname) {
                held_by.push(format!("Up/down: on `{disp}` (may lie over `{rn}`)."));
            } else {
                held_by.push(format!("Up/down: on `{disp}`."));
            }
            left_open.push(format!(
                "Up and down, chosen by the lowering. Nearest limit {}.",
                yb.describe_y()
            ));
            Some(yb)
        } else if let node::Kind::Boundary(b) = kind {
            let side = match b.side.as_known() {
                Some(boundary::Side::TOP) => "top",
                Some(boundary::Side::BOTTOM) => "bottom",
                _ => "cell",
            };
            held_by.push(format!("At the cell's `{side}` edge."));
            None
        } else {
            held_by.push("Up/down: anchored on row/rail/child-pin metal.".to_owned());
            None
        };
        let sym_mate = sym_mate_by_node.get(name).map(|(m, tr)| {
            held_by.push(format!("Image of `{m}` under `{tr}`."));
            (m.clone(), (*tr).to_owned())
        });
        out.node_analysis.insert(
            name.to_owned(),
            NodeAnalysis {
                free_x,
                col_via: node_in_col.contains(name),
                track: tr,
                sym_mate,
                x_bounds,
                y_bounds,
                held_by,
                left_open,
            },
        );
    }

    let mut ex0 = cell_box[0];
    let mut ey0 = cell_box[1];
    let mut ex1 = cell_box[2];
    let mut ey1 = cell_box[3];
    for &(nx, ny) in out.nodes.values() {
        ex0 = ex0.min(nx - 10.0);
        ex1 = ex1.max(nx + 10.0);
        ey0 = ey0.min(ny - 10.0);
        ey1 = ey1.max(ny + 10.0);
    }
    out.extent = [ex0 - 16.0, ey0 - 16.0, ex1 + 16.0, ey1 + 16.0];
}

/// What a row's gaps to its frame's neighbouring rows are, as one sentence:
/// "Its gap above, to row `a`, is pinned at 1060 nm; its gap below, to row
/// `b`, can still widen (auto)."; none where the row has no neighbour in its
/// frame.
fn row_gaps_sentence(above: Option<&RowGap>, below: Option<&RowGap>) -> Option<String> {
    let clause = |side: &str, gap: Option<&RowGap>| -> String {
        match gap {
            Some(g) => format!("its gap {side}, to row `{}`, {}", g.row, g.mode.clause()),
            None => format!("no row of its frame stands {side} it"),
        }
    };
    if above.is_none() && below.is_none() {
        return None;
    }
    let text = format!("{}; {}.", clause("above", above), clause("below", below));
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
}
