//! Phase 6 (symmetric half-DAG longest-path Logical X solver) and Phase 7
//! (logical `(x, y)` coordinate assignment for contacts and graph nodes).

use std::collections::{BTreeMap, BTreeSet};

use graph_rust_proto::ledare::routing::{boundary, node};
use placed_rust_proto::ledare::rows::contact;

use super::columns::ColumnsData;
use super::constraints::{Equivalences, XConstraints};
use super::solve_y::YPlacement;
use super::tracks::TracksData;
use super::{
    CAP_UNIT_PITCH, CELL_CONTACT_PITCH, COL_PITCH, CONTACT_PITCH, FRAME_SEP, LogicalLayout,
    PlaceInput, RowKind,
};

pub(super) struct XPlacement {
    pub(super) contact_place_key: BTreeMap<String, String>,
    pub(super) sym_key: BTreeMap<String, String>,
    pub(super) log_x: BTreeMap<String, f64>,
    pub(super) cell_box: [f64; 4],
}

impl XPlacement {
    pub(super) fn x_of(&self, key: &str) -> f64 {
        self.log_x.get(key).copied().unwrap_or(0.0)
    }
}

pub(super) fn solve(
    input: &PlaceInput<'_>,
    eq: &Equivalences,
    xcon: &mut XConstraints,
    cols: &ColumnsData,
    y: &YPlacement,
) -> XPlacement {
    let PlaceInput {
        rows,
        row_kinds,
        multi_frame,
        frame_order,
        contacts_i,
        obj_rect,
        node_by_name,
        ..
    } = input;
    let multi_frame = *multi_frame;
    let across = &eq.across;
    let XConstraints {
        centre_nm,
        mates_x,
        edges_x,
        at_nm,
        ..
    } = xcon;
    let centre_nm = *centre_nm;
    let mates_x = &*mates_x;
    let edges_x = &*edges_x;
    let raw_cols = &cols.raw_cols;
    let col_of_place = &cols.col_of_place;
    let band_y = &y.band_y;
    // 6. True Logical X via symmetric half-DAG longest-path solver!
    let axis_val = centre_nm.unwrap_or(0.0);
    let mut contact_place_key: BTreeMap<String, String> = BTreeMap::new();
    for (&name, kind) in node_by_name {
        if let node::Kind::Pin(p) = kind
            && let Some(ci) = contacts_i.get(&p.source)
            && ci.kind != Some(contact::Kind::RAIL)
            && !name.ends_with(".left_end")
            && !name.ends_with(".right_end")
        {
            contact_place_key.insert(p.source.clone(), across.find_ro(name));
        }
    }
    for (cname, ci) in contacts_i {
        if ci.kind == Some(contact::Kind::RAIL) || contact_place_key.contains_key(cname) {
            continue;
        }
        let key = format!("c:{cname}");
        contact_place_key.insert(cname.clone(), key.clone());
        at_nm.insert(key, (ci.rect[0] + ci.rect[2]) as f64 * 0.5);
    }

    let mut all_x_keys: Vec<String> = at_nm.keys().cloned().collect();
    all_x_keys.sort_by(|a, b| at_nm[a].total_cmp(&at_nm[b]).then_with(|| a.cmp(b)));

    let mut sym_key: BTreeMap<String, String> = BTreeMap::new();
    if centre_nm.is_some() {
        for (p, (q, _)) in mates_x {
            sym_key.insert(p.clone(), q.clone());
        }
        for oname in obj_rect.keys() {
            if oname.starts_with("row.") {
                let kl = format!("{oname}:L");
                let kr = format!("{oname}:R");
                if let (Some(&xl), Some(&xr)) = (at_nm.get(&kl), at_nm.get(&kr))
                    && ((xl + xr) * 0.5 - axis_val).abs() < 10.0
                {
                    sym_key.insert(kl.clone(), kr.clone());
                    sym_key.insert(kr, kl);
                }
            }
        }
        for r in &rows.rows {
            let cxs: Vec<(String, f64)> = r
                .contacts
                .iter()
                .filter_map(|c| {
                    let k = contact_place_key.get(&c.name)?;
                    Some((k.clone(), *at_nm.get(k)?))
                })
                .collect();
            for (k1, x1) in &cxs {
                if sym_key.contains_key(k1) {
                    continue;
                }
                for (k2, x2) in &cxs {
                    if ((x1 + x2) * 0.5 - axis_val).abs() < 10.0 {
                        sym_key.insert(k1.clone(), k2.clone());
                        sym_key.insert(k2.clone(), k1.clone());
                        break;
                    }
                }
            }
        }
    }

    let mut frame_sep_pairs: Vec<(String, String)> = Vec::new();
    if multi_frame {
        for pair in frame_order.windows(2) {
            let ra = pair[0]
                .2
                .iter()
                .map(|rn| format!("row.{rn}:R"))
                .filter(|k| at_nm.contains_key(k))
                .max_by(|a, b| at_nm[a].total_cmp(&at_nm[b]));
            let rb = pair[1]
                .2
                .iter()
                .map(|rn| format!("row.{rn}:L"))
                .filter(|k| at_nm.contains_key(k))
                .min_by(|a, b| at_nm[a].total_cmp(&at_nm[b]));
            if let (Some(ka), Some(kb)) = (ra, rb) {
                frame_sep_pairs.push((ka, kb));
            }
        }
    }

    let mut log_x: BTreeMap<String, f64> = BTreeMap::new();
    let contact_key_set: BTreeSet<&str> = contact_place_key.values().map(String::as_str).collect();
    if centre_nm.is_some() {
        let solve_half = |keys_outward: &[String], sign: f64| -> BTreeMap<String, f64> {
            let idx_h: BTreeMap<&str, usize> = keys_outward
                .iter()
                .enumerate()
                .map(|(i, k)| (k.as_str(), i))
                .collect();
            let mut edges_h: Vec<(usize, usize, f64)> = Vec::new();
            for i in 0..keys_outward.len().saturating_sub(1) {
                edges_h.push((i, i + 1, 0.0));
            }
            let mut h_cols: Vec<usize> = raw_cols
                .iter()
                .filter_map(|c| idx_h.get(c.place.as_str()).copied())
                .collect();
            h_cols.sort_unstable();
            h_cols.dedup();
            for pair in h_cols.windows(2) {
                let a = &keys_outward[pair[0]];
                let b = &keys_outward[pair[1]];
                if (at_nm[a] - at_nm[b]).abs() > 2.0 {
                    edges_h.push((pair[0], pair[1], COL_PITCH));
                }
            }
            for r in &rows.rows {
                let rkind = row_kinds.get(&r.name).copied().unwrap_or(RowKind::Unknown);
                let mut rc: Vec<usize> = r
                    .contacts
                    .iter()
                    .filter_map(|c| {
                        let k = contact_place_key.get(&c.name)?;
                        idx_h.get(k.as_str()).copied()
                    })
                    .collect();
                rc.sort_unstable();
                rc.dedup();
                let pitch = match rkind {
                    RowKind::Instances => CELL_CONTACT_PITCH,
                    RowKind::CapacitorUnits => CAP_UNIT_PITCH,
                    _ => CONTACT_PITCH,
                };
                for pair in rc.windows(2) {
                    let a = &keys_outward[pair[0]];
                    let b = &keys_outward[pair[1]];
                    if (at_nm[a] - at_nm[b]).abs() > 2.0 {
                        edges_h.push((pair[0], pair[1], pitch));
                    }
                }
                let lk = format!("row.{}:L", r.name);
                let rk = format!("row.{}:R", r.name);
                if let (Some(&li), Some(&ri)) = (idx_h.get(lk.as_str()), idx_h.get(rk.as_str()))
                    && li < ri
                {
                    if rkind == RowKind::Capacitors {
                        edges_h.push((li, ri, 132.0));
                    } else if rkind == RowKind::Resistors {
                        edges_h.push((li, ri, 64.0));
                    }
                }
                if let Some(&last_c) = rc.last() {
                    let end_k = format!("row.{}:{}", r.name, if sign > 0.0 { 'R' } else { 'L' });
                    if let Some(&ei) = idx_h.get(end_k.as_str())
                        && last_c < ei
                    {
                        edges_h.push((last_c, ei, 16.0));
                    }
                }
            }
            for e in edges_x {
                let (u, v) = if sign > 0.0 {
                    (&e.a, &e.b)
                } else {
                    (&e.b, &e.a)
                };
                if let (Some(&ui), Some(&vi)) = (idx_h.get(u.as_str()), idx_h.get(v.as_str()))
                    && ui < vi
                {
                    let g = match e.kind {
                        "wire" => 20.0,
                        "order" => 17.0,
                        "within" => 14.0,
                        _ => 0.0,
                    };
                    if g > 0.0 {
                        edges_h.push((ui, vi, g));
                    }
                }
            }
            for (ka, kb) in &frame_sep_pairs {
                let (u, v) = if sign > 0.0 { (ka, kb) } else { (kb, ka) };
                if let (Some(&ui), Some(&vi)) = (idx_h.get(u.as_str()), idx_h.get(v.as_str()))
                    && ui < vi
                {
                    edges_h.push((ui, vi, FRAME_SEP));
                }
            }
            let mut dist = vec![0.0_f64; keys_outward.len()];
            for (i, k) in keys_outward.iter().enumerate() {
                dist[i] = if (at_nm[k] - axis_val).abs() < 1.0 {
                    0.0
                } else if col_of_place.contains_key(k) || contact_key_set.contains(k.as_str()) {
                    15.0
                } else {
                    10.0
                };
            }
            let mut out_adj: Vec<Vec<(usize, f64)>> = vec![Vec::new(); keys_outward.len()];
            for (u, v, g) in edges_h {
                out_adj[u].push((v, g));
            }
            for u in 0..keys_outward.len() {
                for &(v, g) in &out_adj[u] {
                    if dist[u] + g > dist[v] {
                        dist[v] = dist[u] + g;
                    }
                }
            }
            keys_outward
                .iter()
                .enumerate()
                .map(|(i, k)| (k.clone(), dist[i]))
                .collect()
        };

        let right_keys: Vec<String> = all_x_keys
            .iter()
            .filter(|k| at_nm[*k] >= axis_val - 1.0)
            .cloned()
            .collect();
        let left_keys: Vec<String> = all_x_keys
            .iter()
            .filter(|k| at_nm[*k] <= axis_val + 1.0)
            .rev()
            .cloned()
            .collect();
        let dist_r = solve_half(&right_keys, 1.0);
        let dist_l = solve_half(&left_keys, -1.0);
        for k in &right_keys {
            let v = if let Some(mk) = sym_key.get(k) {
                dist_r[k].max(dist_l.get(mk).copied().unwrap_or(0.0))
            } else {
                dist_r[k]
            };
            log_x.insert(k.clone(), v);
        }
        for k in &left_keys {
            if log_x.contains_key(k) {
                continue;
            }
            let v = if let Some(mk) = sym_key.get(k) {
                dist_l[k].max(dist_r.get(mk).copied().unwrap_or(0.0))
            } else {
                dist_l[k]
            };
            log_x.insert(k.clone(), -v);
        }
    } else {
        let idx_all: BTreeMap<&str, usize> = all_x_keys
            .iter()
            .enumerate()
            .map(|(i, k)| (k.as_str(), i))
            .collect();
        let mut edges_a: Vec<(usize, usize, f64)> = Vec::new();
        for i in 0..all_x_keys.len().saturating_sub(1) {
            edges_a.push((i, i + 1, 0.0));
        }
        let mut all_c: Vec<usize> = raw_cols
            .iter()
            .filter_map(|c| idx_all.get(c.place.as_str()).copied())
            .collect();
        all_c.sort_unstable();
        all_c.dedup();
        for pair in all_c.windows(2) {
            if (at_nm[&all_x_keys[pair[0]]] - at_nm[&all_x_keys[pair[1]]]).abs() > 2.0 {
                edges_a.push((pair[0], pair[1], COL_PITCH));
            }
        }
        for r in &rows.rows {
            let rkind = row_kinds.get(&r.name).copied().unwrap_or(RowKind::Unknown);
            let mut rc: Vec<usize> = r
                .contacts
                .iter()
                .filter_map(|c| {
                    let k = contact_place_key.get(&c.name)?;
                    idx_all.get(k.as_str()).copied()
                })
                .collect();
            rc.sort_unstable();
            rc.dedup();
            let pitch = if rkind == RowKind::CapacitorUnits {
                CAP_UNIT_PITCH
            } else {
                CONTACT_PITCH
            };
            for pair in rc.windows(2) {
                if (at_nm[&all_x_keys[pair[0]]] - at_nm[&all_x_keys[pair[1]]]).abs() > 2.0 {
                    edges_a.push((pair[0], pair[1], pitch));
                }
            }
            let lk = format!("row.{}:L", r.name);
            let rk = format!("row.{}:R", r.name);
            let pad = if rkind == RowKind::CapacitorUnits {
                18.0
            } else {
                16.0
            };
            if let (Some(&li), Some(&first_c)) = (idx_all.get(lk.as_str()), rc.first())
                && li < first_c
            {
                edges_a.push((li, first_c, pad));
            }
            if let (Some(&last_c), Some(&ri)) = (rc.last(), idx_all.get(rk.as_str()))
                && last_c < ri
            {
                edges_a.push((last_c, ri, pad));
            }
        }
        for e in edges_x {
            if let (Some(&ui), Some(&vi)) = (idx_all.get(e.a.as_str()), idx_all.get(e.b.as_str()))
                && ui < vi
                && (at_nm[&e.a] - at_nm[&e.b]).abs() > 2.0
            {
                let g = match e.kind {
                    "order" => 18.0,
                    "wire" => 17.0,
                    "within" => 14.0,
                    _ => 0.0,
                };
                if g > 0.0 {
                    edges_a.push((ui, vi, g));
                }
            }
        }
        let mut dist = vec![0.0_f64; all_x_keys.len()];
        let mut out_adj: Vec<Vec<(usize, f64)>> = vec![Vec::new(); all_x_keys.len()];
        for (u, v, g) in edges_a {
            out_adj[u].push((v, g));
        }
        for u in 0..all_x_keys.len() {
            for &(v, g) in &out_adj[u] {
                if dist[u] + g > dist[v] {
                    dist[v] = dist[u] + g;
                }
            }
        }
        let mid = dist
            .first()
            .and_then(|lo| dist.last().map(|hi| (lo + hi) * 0.5))
            .unwrap_or(0.0);
        for (i, k) in all_x_keys.iter().enumerate() {
            log_x.insert(k.clone(), dist[i] - mid);
        }
    }

    let x_of = |key: &str| -> f64 { log_x.get(key).copied().unwrap_or(0.0) };

    // Logical cell box covering all rows and columns.
    let mut cell_x0 = f64::INFINITY;
    let mut cell_x1 = f64::NEG_INFINITY;
    let mut cell_y0 = 0.0_f64;
    let mut cell_y1 = f64::NEG_INFINITY;
    for r in &rows.rows {
        let lx0 = x_of(&format!("row.{}:L", r.name));
        let lx1 = x_of(&format!("row.{}:R", r.name));
        cell_x0 = cell_x0.min(lx0);
        cell_x1 = cell_x1.max(lx1);
        if let Some(&(y0, y1)) = band_y.get(&r.name) {
            cell_y0 = cell_y0.min(y0);
            cell_y1 = cell_y1.max(y1);
        }
    }
    for c in raw_cols {
        let cx = x_of(&c.place);
        cell_x0 = cell_x0.min(cx);
        cell_x1 = cell_x1.max(cx);
    }
    for &(y0, y1) in band_y.values() {
        cell_y0 = cell_y0.min(y0);
        cell_y1 = cell_y1.max(y1);
    }
    if !cell_x0.is_finite() {
        cell_x0 = -100.0;
        cell_x1 = 100.0;
    }
    if !cell_y1.is_finite() {
        cell_y1 = 100.0;
    }
    let cell_box = [cell_x0 - 12.0, cell_y0 - 8.0, cell_x1 + 12.0, cell_y1 + 8.0];
    XPlacement {
        contact_place_key,
        sym_key,
        log_x,
        cell_box,
    }
}

pub(super) fn assign_nodes_and_contacts(
    input: &PlaceInput<'_>,
    eq: &Equivalences,
    xcon: &XConstraints,
    tracks: &TracksData,
    y: &YPlacement,
    x: &XPlacement,
) -> (LogicalLayout, BTreeMap<String, Vec<(f64, f64)>>) {
    let PlaceInput {
        rows,
        row_kinds,
        contacts_i,
        row_env_nm,
        node_by_name,
        node_names,
        ..
    } = input;
    let Equivalences {
        across, upright, ..
    } = eq;
    let centre_nm = xcon.centre_nm;
    let on_track = &tracks.on_track;
    let band_y = &y.band_y;
    let y_in_row = |rname: &str, y_nm: f64| y.y_in_row(input, rname, y_nm);
    let contact_place_key = &x.contact_place_key;
    let cell_box = x.cell_box;
    let x_of = |key: &str| x.x_of(key);
    // 7. Assign logical `(x, y)` to every graph node and contact!
    let mut out = LogicalLayout {
        cell_box,
        axis_x: centre_nm.map(|_| 0.0),
        centre_nm,
        ..Default::default()
    };

    // Row piecewise-linear X anchors & contacts.
    let mut row_anchors: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
    for r in &rows.rows {
        let env = row_env_nm[&r.name];
        let lx0 = x_of(&format!("row.{}:L", r.name));
        let lx1 = x_of(&format!("row.{}:R", r.name));
        let is_cells = row_kinds.get(&r.name) == Some(&RowKind::Instances);
        let mut pts = vec![(env[0] as f64, lx0), (env[2] as f64, lx1)];
        for c in &r.contacts {
            let Some(ci) = contacts_i.get(&c.name) else {
                continue;
            };
            if is_cells && (ci.rect[2] - ci.rect[0]) * 2 > (env[2] - env[0]) {
                continue;
            }
            if let Some(pk) = contact_place_key.get(&c.name) {
                pts.push(((ci.rect[0] + ci.rect[2]) as f64 * 0.5, x_of(pk)));
            }
        }
        pts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut dedup: Vec<(f64, f64)> = Vec::new();
        for p in pts {
            if dedup.last().is_none_or(|prev| (p.0 - prev.0).abs() > 2.0) {
                dedup.push(p);
            }
        }
        row_anchors.insert(r.name.clone(), dedup);
    }

    let map_x_in_row = |rname: &str, px_nm: f64| -> f64 {
        let Some(anc) = row_anchors.get(rname) else {
            return 0.0;
        };
        if anc.is_empty() {
            return 0.0;
        }
        if px_nm <= anc[0].0 {
            return anc[0].1;
        }
        if px_nm >= anc[anc.len() - 1].0 {
            return anc[anc.len() - 1].1;
        }
        for pair in anc.windows(2) {
            if pair[0].0 <= px_nm && px_nm <= pair[1].0 {
                let u = if pair[1].0 > pair[0].0 {
                    (px_nm - pair[0].0) / (pair[1].0 - pair[0].0)
                } else {
                    0.5
                };
                return pair[0].1 + u * (pair[1].1 - pair[0].1);
            }
        }
        anc[anc.len() - 1].1
    };

    for (cname, ci) in contacts_i {
        let rkind = row_kinds.get(&ci.row).copied().unwrap_or(RowKind::Unknown);
        let (ry0, ry1) = band_y.get(&ci.row).copied().unwrap_or((0.0, 40.0));
        if ci.kind == Some(contact::Kind::RAIL) && rkind == RowKind::Taps {
            let lx0 = x_of(&format!("row.{}:L", ci.row));
            let lx1 = x_of(&format!("row.{}:R", ci.row));
            let cy = (ry0 + ry1) * 0.5;
            out.contacts
                .insert(cname.clone(), [lx0, cy - 5.0, lx1, cy + 5.0]);
            continue;
        }
        let ly0 = y_in_row(&ci.row, ci.rect[1] as f64);
        let ly1 = y_in_row(&ci.row, ci.rect[3] as f64);
        let env = row_env_nm[&ci.row];
        if rkind == RowKind::Instances && (ci.rect[2] - ci.rect[0]) * 2 > (env[2] - env[0]) {
            let lx0 = map_x_in_row(&ci.row, ci.rect[0] as f64);
            let lx1 = map_x_in_row(&ci.row, ci.rect[2] as f64);
            let cy = (ly0 + ly1) * 0.5;
            let hh = ((ly1 - ly0) * 0.5).max(3.0);
            out.contacts
                .insert(cname.clone(), [lx0, cy - hh, lx1, cy + hh]);
        } else if rkind == RowKind::Capacitors || rkind == RowKind::Resistors {
            let lx0 = map_x_in_row(&ci.row, ci.rect[0] as f64);
            let lx1 = map_x_in_row(&ci.row, ci.rect[2] as f64);
            out.contacts.insert(
                cname.clone(),
                [
                    lx0.min(lx1 - 4.0),
                    ly0.min(ly1 - 4.0),
                    lx1.max(lx0 + 4.0),
                    ly1.max(ly0 + 4.0),
                ],
            );
        } else {
            let cx = contact_place_key
                .get(cname)
                .map(|k| x_of(k))
                .unwrap_or_else(|| map_x_in_row(&ci.row, (ci.rect[0] + ci.rect[2]) as f64 * 0.5));
            let h = (ly1 - ly0).max(5.0);
            let cy = (ly0 + ly1) * 0.5;
            out.contacts.insert(
                cname.clone(),
                [cx - 3.0, cy - h * 0.5, cx + 3.0, cy + h * 0.5],
            );
        }
    }

    // Graph node logical (x, y).
    let node_y_lookup = |name: &str| -> Option<f64> {
        let u = upright.find_ro(name);
        if let Some(tr) = on_track.get(&u)
            && let Some(&(y0, y1)) = band_y.get(tr)
        {
            return Some((y0 + y1) * 0.5);
        }
        if let Some(kind) = node_by_name.get(name) {
            match kind {
                node::Kind::Boundary(b) => match b.side.as_known() {
                    Some(boundary::Side::TOP) => return Some(cell_box[3]),
                    Some(boundary::Side::BOTTOM) => return Some(cell_box[1]),
                    _ => {}
                },
                node::Kind::Pin(p) => {
                    if let Some(ci) = contacts_i.get(&p.source) {
                        let rkind = row_kinds.get(&ci.row).copied().unwrap_or(RowKind::Unknown);
                        if ci.kind == Some(contact::Kind::RAIL)
                            && rkind == RowKind::Taps
                            && let Some(&(y0, y1)) = band_y.get(&ci.row)
                        {
                            return Some((y0 + y1) * 0.5);
                        }
                        return Some(
                            (y_in_row(&ci.row, ci.rect[1] as f64)
                                + y_in_row(&ci.row, ci.rect[3] as f64))
                                * 0.5,
                        );
                    }
                }
                _ => {}
            }
        }
        None
    };

    // Map every upright equivalence class to its logical Y.
    let mut u_to_y: BTreeMap<String, f64> = BTreeMap::new();
    for name in node_names {
        let u = upright.find_ro(name);
        if !u_to_y.contains_key(&u)
            && let Some(y) = node_y_lookup(name)
        {
            u_to_y.insert(u, y);
        }
    }
    let fallback_y = (cell_box[1] + cell_box[3]) * 0.5;
    for (&name, kind) in node_by_name {
        let x = match kind {
            node::Kind::Boundary(b) if b.side.as_known() == Some(boundary::Side::LEFT) => {
                cell_box[0]
            }
            node::Kind::Boundary(b) if b.side.as_known() == Some(boundary::Side::RIGHT) => {
                cell_box[2]
            }
            _ => x_of(&across.find_ro(name)),
        };
        let y = node_y_lookup(name)
            .or_else(|| u_to_y.get(&upright.find_ro(name)).copied())
            .unwrap_or(fallback_y);
        out.nodes.insert(name.to_owned(), (x, y));
    }
    (out, row_anchors)
}
