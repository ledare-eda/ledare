// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Phase 1 (`across`/`upright` equivalences), Phase 2 (pre-lowering X
//! constraints), and Phase 8 (truthful post-solve constraint & bound analysis).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use graph_rust_proto::ledare::routing::{boundary, correspondence, node, segment, spatial_order};
use placed_rust_proto::ledare::rows::contact;

use super::columns::ColumnsData;
use super::solve_x::XPlacement;
use super::solve_y::YPlacement;
use super::tracks::TracksData;
use super::{AxisBounds, BoundKind, BoundSide, EdgeX, PlaceInput, RowPlace, UnionFind};

pub(super) struct Equivalences {
    pub(super) across: UnionFind,
    pub(super) upright: UnionFind,
    pub(super) node_net: BTreeMap<String, String>,
}

pub(super) struct XConstraints {
    pub(super) fixed_x: BTreeMap<String, (f64, &'static str, String, String)>,
    pub(super) centre_nm: Option<f64>,
    pub(super) mates_x: BTreeMap<String, (String, &'static str)>,
    /// Every mirror pair across, as `mates_x` holds those about the view's
    /// axis: a pair whose correspondence states another centre mirrors about
    /// an axis that the view's one can't show, so the placement and the
    /// limits take it as two free places, and only what the inspector says
    /// of it and its highlighting read it here.
    pub(super) mates_all: BTreeMap<String, (String, &'static str)>,
    pub(super) sym_node_pairs: Vec<(String, String, &'static str)>,
    pub(super) net_partner: BTreeMap<String, String>,
    pub(super) corr_names: BTreeSet<String>,
    pub(super) edges_x: Vec<EdgeX>,
    pub(super) ends_nm: BTreeMap<String, f64>,
    pub(super) slots_x: BTreeMap<String, (String, String)>,
    pub(super) at_nm: BTreeMap<String, f64>,
    pub(super) lo_edge_nm: f64,
    pub(super) hi_edge_nm: f64,
}

pub(super) struct ConstraintAnalysis {
    pub(super) reached_x: BTreeMap<String, BTreeSet<String>>,
    pub(super) all_x_nodes: Vec<String>,
}

pub(super) fn build_equivalences(input: &PlaceInput<'_>) -> Equivalences {
    let PlaceInput {
        expanded,
        graph,
        contacts_i,
        node_by_name,
        node_names,
        seg_by_name,
        seg_export_net,
        has_index,
        ..
    } = input;
    let has_index = *has_index;
    // 1. Equivalence classes: `across` (same X) and `upright` (same Y).
    let mut across = UnionFind::default();
    let mut upright = UnionFind::default();
    for name in node_names {
        across.find(name);
        upright.find(name);
    }
    for seg in &graph.segments {
        match seg.direction.as_known() {
            Some(segment::Direction::UP | segment::Direction::DOWN) => {
                across.join(&seg.start, &seg.end);
            }
            Some(segment::Direction::LEFT | segment::Direction::RIGHT) => {
                upright.join(&seg.start, &seg.end);
            }
            _ => {}
        }
    }
    for (&name, kind) in node_by_name {
        if let node::Kind::Via(v) = kind {
            if let Some(at) = &v.at {
                across.join(name, at);
                upright.join(name, at);
            }
            if let Some(on) = v.on.as_option() {
                upright.join(name, &on.first);
                if on.first == on.second {
                    across.join(name, &on.first);
                }
            }
        }
    }

    // Infer net for every graph node.
    let mut node_net: BTreeMap<String, String> = BTreeMap::new();
    for (&name, kind) in node_by_name {
        if let node::Kind::Pin(p) = kind
            && let Some(ci) = contacts_i.get(&p.source)
        {
            node_net.insert(name.to_owned(), ci.net.clone());
        }
    }
    for (sname, enet) in seg_export_net {
        if let Some(seg) = seg_by_name.get(sname.as_str()) {
            node_net
                .entry(seg.start.clone())
                .or_insert_with(|| enet.clone());
            node_net
                .entry(seg.end.clone())
                .or_insert_with(|| enet.clone());
        }
    }
    if has_index {
        for fr in &expanded.frames {
            for col in &fr.columns {
                for n in &col.nodes {
                    if !col.net.is_empty() {
                        node_net.insert(n.clone(), col.net.clone());
                    }
                }
            }
            for tr in &fr.tracks {
                for w in &tr.wires {
                    for st in &w.stops {
                        if !w.net.is_empty() {
                            node_net.insert(st.clone(), w.net.clone());
                        }
                    }
                }
            }
        }
    }
    let mut adj_net: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for seg in &graph.segments {
        adj_net
            .entry(seg.start.as_str())
            .or_default()
            .push(seg.end.as_str());
        adj_net
            .entry(seg.end.as_str())
            .or_default()
            .push(seg.start.as_str());
    }
    for (&name, kind) in node_by_name {
        if let node::Kind::Via(v) = kind {
            if let Some(at) = &v.at {
                adj_net.entry(name).or_default().push(at.as_str());
                adj_net.entry(at.as_str()).or_default().push(name);
            }
            if let Some(on) = v.on.as_option() {
                adj_net.entry(name).or_default().push(on.first.as_str());
                adj_net.entry(on.first.as_str()).or_default().push(name);
            }
        }
    }
    let mut queue: VecDeque<String> = node_net.keys().cloned().collect();
    while let Some(u) = queue.pop_front() {
        let net = node_net[&u].clone();
        if let Some(nbrs) = adj_net.get(u.as_str()) {
            for &v in nbrs {
                if !node_net.contains_key(v) {
                    node_net.insert(v.to_owned(), net.clone());
                    queue.push_back(v.to_owned());
                }
            }
        }
    }
    Equivalences {
        across,
        upright,
        node_net,
    }
}

pub(super) fn collect_x_constraints(input: &PlaceInput<'_>, eq: &Equivalences) -> XConstraints {
    let PlaceInput {
        expanded,
        graph,
        contacts_i,
        row_env_nm,
        obj_row,
        obj_rect,
        node_by_name,
        seg_by_name,
        ..
    } = input;
    let across = &eq.across;
    let node_net = &eq.node_net;
    // 2. Pre-lowering X constraints: `fixed_x`, `mates_x`, `centre_nm`, `edges_x`, `slots_x`.
    // fixed_x: place -> (x_nm, reason_kind, description, prop_ref)
    let mut fixed_x: BTreeMap<String, (f64, &'static str, String, String)> = BTreeMap::new();
    for (&name, kind) in node_by_name {
        if let node::Kind::Pin(p) = kind
            && let Some(ci) = contacts_i.get(&p.source)
        {
            let place = across.find_ro(name);
            if name.ends_with(".left_end") {
                fixed_x.insert(
                    place,
                    (
                        ci.rect[0] as f64,
                        "rows",
                        format!("Left end of `{}`.", ci.name),
                        format!("node:{name}"),
                    ),
                );
            } else if name.ends_with(".right_end") {
                fixed_x.insert(
                    place,
                    (
                        ci.rect[2] as f64,
                        "rows",
                        format!("Right end of `{}`.", ci.name),
                        format!("node:{name}"),
                    ),
                );
            } else if ci.kind != Some(contact::Kind::RAIL) {
                fixed_x.insert(
                    place,
                    (
                        (ci.rect[0] + ci.rect[2]) as f64 * 0.5,
                        "rows",
                        format!("Stands on `{}`, placed by the rows.", ci.name),
                        format!("node:{name}"),
                    ),
                );
            }
        }
    }

    let mut centre_nm: Option<f64> = None;
    let mut mates_x: BTreeMap<String, (String, &'static str)> = BTreeMap::new();
    let mut mate_centre: BTreeMap<String, f64> = BTreeMap::new();
    let mut sym_node_pairs: Vec<(String, String, &'static str)> = Vec::new();
    let mut net_partner: BTreeMap<String, String> = BTreeMap::new();
    let mut corr_names: BTreeSet<String> = BTreeSet::new();

    let contact_rect_for_about = |rname: &str| -> Option<[i64; 4]> {
        if let Some(ci) = contacts_i.get(rname) {
            return Some(ci.rect);
        }
        if let Some(node::Kind::Pin(p)) = node_by_name.get(rname)
            && let Some(ci) = contacts_i.get(&p.source)
        {
            return Some(ci.rect);
        }
        None
    };

    for corr in &graph.correspondences {
        let tr = match corr.transform.as_known() {
            Some(correspondence::Transform::MIRROR_X) => "mirror_x",
            Some(correspondence::Transform::MIRROR_Y) => "mirror_y",
            Some(correspondence::Transform::HALF_TURN) => "half_turn",
            _ => "symmetry",
        };
        if !corr.name.is_empty() {
            corr_names.insert(corr.name.clone());
        }
        let mut centre = None;
        if tr != "mirror_y"
            && let Some(about) = corr.about.as_option()
            && let (Some(ca), Some(cb)) = (
                contact_rect_for_about(&about.first),
                contact_rect_for_about(&about.second),
            )
        {
            let c = (ca[0] + ca[2] + cb[0] + cb[2]) as f64 * 0.25;
            centre_nm = Some(c);
            centre = Some(c);
        }
        for pair in &corr.pairs {
            sym_node_pairs.push((pair.first.clone(), pair.second.clone(), tr));
            if let (Some(na), Some(nb)) = (node_net.get(&pair.first), node_net.get(&pair.second))
                && na != nb
            {
                net_partner.entry(na.clone()).or_insert_with(|| nb.clone());
                net_partner.entry(nb.clone()).or_insert_with(|| na.clone());
            }
            if tr != "mirror_y" {
                let pa = across.find_ro(&pair.first);
                let pb = across.find_ro(&pair.second);
                if let Some(c) = centre {
                    mate_centre.entry(pa.clone()).or_insert(c);
                    mate_centre.entry(pb.clone()).or_insert(c);
                }
                mates_x.entry(pa.clone()).or_insert((pb.clone(), tr));
                mates_x.entry(pb).or_insert((pa, tr));
            }
        }
    }

    let mates_all = mates_x.clone();
    if let Some(c) = centre_nm {
        let about_axis = |k: &String| mate_centre.get(k).is_none_or(|&m| (m - c).abs() < 10.0);
        mates_x.retain(|p, (q, _)| about_axis(p) && about_axis(q));
    }

    // `pins_at` anchors exported vertical runs to fixed coordinates.
    for pin_at in &expanded.pins_at {
        let nm = match pin_at.at.as_option().and_then(|l| l.value.as_ref()) {
            Some(units_rust_proto::ledare::length::Value::Nm(v)) => *v as f64,
            Some(units_rust_proto::ledare::length::Value::Um(v)) => *v * 1000.0,
            None => continue,
        };
        for exp in &graph.exports {
            if exp.net == pin_at.port
                && let Some(seg) = seg_by_name.get(exp.segment.as_str())
            {
                let p = across.find_ro(&seg.start);
                fixed_x.entry(p).or_insert_with(|| {
                    (
                        nm,
                        "stated",
                        format!("Fixed by parameters `pins_at` at {:.3} µm.", nm * 1e-3),
                        format!("node:{}", seg.start),
                    )
                });
            }
        }
    }

    if let Some(cx) = centre_nm {
        let snapshot: Vec<(String, String, &'static str)> = mates_x
            .iter()
            .map(|(p, (q, tr))| (p.clone(), q.clone(), *tr))
            .collect();
        for (p, q, tr) in &snapshot {
            if p == q && !fixed_x.contains_key(p) {
                fixed_x.insert(
                    p.clone(),
                    (
                        cx,
                        "axis",
                        format!("Its own image under `{tr}`: anchored on the symmetry axis."),
                        format!("node:{p}"),
                    ),
                );
            }
        }
        for (p, q, tr) in &snapshot {
            if !fixed_x.contains_key(p)
                && let Some((qx, qk, _, _)) = fixed_x.get(q).cloned()
                && qk != "axis"
            {
                fixed_x.insert(
                    p.clone(),
                    (
                        2.0 * cx - qx,
                        "image",
                        format!("Mirror image under `{tr}` of a row- or parameter-anchored place."),
                        format!("node:{p}"),
                    ),
                );
            }
        }
    }

    let mut min_row_x = f64::INFINITY;
    let mut max_row_x = f64::NEG_INFINITY;
    for env in row_env_nm.values() {
        min_row_x = min_row_x.min(env[0] as f64);
        max_row_x = max_row_x.max(env[2] as f64);
    }
    if !min_row_x.is_finite() {
        min_row_x = -1000.0;
        max_row_x = 1000.0;
    }
    let span_nm = (max_row_x - min_row_x).max(1.0);
    let lo_edge_nm = min_row_x - 0.35 * span_nm;
    let hi_edge_nm = max_row_x + 0.35 * span_nm;
    let apart_nm = 0.022 * (hi_edge_nm - lo_edge_nm);

    let mut edges_x: Vec<EdgeX> = Vec::new();
    let mut ends_nm: BTreeMap<String, f64> = BTreeMap::new();

    for (oname, &rect) in obj_rect {
        if oname.starts_with("row.") {
            ends_nm.insert(format!("{oname}:L"), rect[0] as f64);
            ends_nm.insert(format!("{oname}:R"), rect[2] as f64);
        }
    }

    let mut ensure_end = |oname: &str, side: usize| -> Option<String> {
        let &rect = obj_rect.get(oname)?;
        let key = format!("{oname}:{}", if side == 0 { 'L' } else { 'R' });
        ends_nm
            .entry(key.clone())
            .or_insert(if side == 0 { rect[0] } else { rect[2] } as f64);
        Some(key)
    };

    let mut reach_x = |item: &str, side: usize| -> Option<String> {
        if obj_rect.contains_key(item) {
            return ensure_end(item, side);
        }
        if let Some(seg) = seg_by_name.get(item) {
            return match seg.direction.as_known() {
                Some(segment::Direction::UP | segment::Direction::DOWN) => {
                    Some(across.find_ro(&seg.start))
                }
                Some(segment::Direction::RIGHT) => {
                    Some(across.find_ro(if side == 0 { &seg.start } else { &seg.end }))
                }
                Some(segment::Direction::LEFT) => {
                    Some(across.find_ro(if side == 0 { &seg.end } else { &seg.start }))
                }
                _ => None,
            };
        }
        node_by_name
            .contains_key(item)
            .then(|| across.find_ro(item))
    };

    for order in &graph.orders {
        if order.direction.as_known() != Some(spatial_order::Direction::LEFT_TO_RIGHT) {
            continue;
        }
        let olbl = if !order.label.is_empty() {
            order.label.clone()
        } else {
            order.name.clone()
        };
        for pair in order.items.windows(2) {
            if let (Some(p), Some(q)) = (reach_x(&pair[0], 1), reach_x(&pair[1], 0))
                && p != q
            {
                edges_x.push(EdgeX {
                    a: p,
                    b: q,
                    gap: apart_nm,
                    kind: "order",
                    label: olbl.clone(),
                });
            }
        }
    }

    for w in &graph.withins {
        let rname = obj_row
            .get(&w.object)
            .map(String::as_str)
            .unwrap_or(w.object.strip_prefix("row.").unwrap_or(&w.object));
        let said = format!("within {rname}'s ends");
        let kl = reach_x(&w.object, 0);
        let p0 = reach_x(&w.item, 0);
        if let (Some(kl), Some(p0)) = (kl, p0)
            && kl != p0
        {
            edges_x.push(EdgeX {
                a: kl,
                b: p0,
                gap: 0.0,
                kind: "within",
                label: said.clone(),
            });
        }
        let p1 = reach_x(&w.item, 1);
        let kr = reach_x(&w.object, 1);
        if let (Some(p1), Some(kr)) = (p1, kr)
            && p1 != kr
        {
            edges_x.push(EdgeX {
                a: p1,
                b: kr,
                gap: 0.0,
                kind: "within",
                label: said,
            });
        }
    }

    for seg in &graph.segments {
        let Some((l, r)) = (match seg.direction.as_known() {
            Some(segment::Direction::RIGHT) => Some((seg.start.as_str(), seg.end.as_str())),
            Some(segment::Direction::LEFT) => Some((seg.end.as_str(), seg.start.as_str())),
            _ => None,
        }) else {
            continue;
        };
        if matches!(node_by_name.get(l), Some(node::Kind::Boundary(_)))
            || matches!(node_by_name.get(r), Some(node::Kind::Boundary(_)))
        {
            continue;
        }
        let pa = across.find_ro(l);
        let pb = across.find_ro(r);
        if pa != pb {
            let loose = matches!(node_by_name.get(l), Some(node::Kind::Junction(_)))
                || matches!(node_by_name.get(r), Some(node::Kind::Junction(_)));
            edges_x.push(EdgeX {
                a: pa,
                b: pb,
                gap: if loose { apart_nm } else { 0.0 },
                kind: "wire",
                label: "wire join order".to_owned(),
            });
        }
    }

    let mut slots_x: BTreeMap<String, (String, String)> = BTreeMap::new();
    for (&name, kind) in node_by_name {
        if let node::Kind::Via(v) = kind
            && let Some(on) = v.on.as_option()
        {
            let f = across.find_ro(&on.first);
            let s = across.find_ro(&on.second);
            let me = across.find_ro(name);
            if f != s
                && let (Some(ff), Some(fs)) = (fixed_x.get(&f), fixed_x.get(&s))
            {
                let (a, b) = if ff.0 <= fs.0 { (f, s) } else { (s, f) };
                if a != me {
                    edges_x.push(EdgeX {
                        a: a.clone(),
                        b: me.clone(),
                        gap: 0.0,
                        kind: "slot",
                        label: "slot start".to_owned(),
                    });
                }
                if me != b {
                    edges_x.push(EdgeX {
                        a: me.clone(),
                        b: b.clone(),
                        gap: 0.0,
                        kind: "slot",
                        label: "slot end".to_owned(),
                    });
                }
                slots_x.insert(me, (a, b));
            }
        }
        if let node::Kind::Pin(p) = kind
            && let Some(ci) = contacts_i.get(&p.source)
            && ci.kind == Some(contact::Kind::RAIL)
        {
            let me = across.find_ro(name);
            if !fixed_x.contains_key(&me) {
                let kl = format!("{}:L", ci.name);
                let kr = format!("{}:R", ci.name);
                ends_nm.insert(kl.clone(), ci.rect[0] as f64);
                ends_nm.insert(kr.clone(), ci.rect[2] as f64);
                edges_x.push(EdgeX {
                    a: kl,
                    b: me.clone(),
                    gap: 0.0,
                    kind: "rail",
                    label: "rail left end".to_owned(),
                });
                edges_x.push(EdgeX {
                    a: me,
                    b: kr,
                    gap: 0.0,
                    kind: "rail",
                    label: "rail right end".to_owned(),
                });
            }
        }
    }

    // Pre-lowering initial X estimate (`at_nm`) preserving all X constraints.
    let mut all_places: BTreeSet<String> = BTreeSet::new();
    for (&name, kind) in node_by_name {
        if let node::Kind::Boundary(b) = kind
            && matches!(
                b.side.as_known(),
                Some(boundary::Side::LEFT | boundary::Side::RIGHT)
            )
        {
            continue;
        }
        all_places.insert(across.find_ro(name));
    }
    let free_places: Vec<String> = all_places
        .iter()
        .filter(|p| !fixed_x.contains_key(p.as_str()))
        .cloned()
        .collect();
    let mut at_nm: BTreeMap<String, f64> = fixed_x
        .iter()
        .map(|(k, v)| (k.clone(), v.0))
        .chain(ends_nm.iter().map(|(k, &v)| (k.clone(), v)))
        .collect();
    let mut low_nm: BTreeMap<String, f64> = all_places
        .iter()
        .chain(ends_nm.keys())
        .map(|p| {
            (
                p.clone(),
                at_nm.get(p).copied().unwrap_or(lo_edge_nm + apart_nm),
            )
        })
        .collect();
    let mut high_nm: BTreeMap<String, f64> = all_places
        .iter()
        .chain(ends_nm.keys())
        .map(|p| {
            (
                p.clone(),
                at_nm.get(p).copied().unwrap_or(hi_edge_nm - apart_nm),
            )
        })
        .collect();

    for _ in 0..(free_places.len() + 4).min(64) {
        for e in &edges_x {
            if let (Some(&la), Some(&lb)) = (low_nm.get(&e.a), low_nm.get(&e.b))
                && !at_nm.contains_key(&e.b)
            {
                let nv = lb.max(la + e.gap);
                low_nm.insert(e.b.clone(), nv);
            }
            if let (Some(&ha), Some(&hb)) = (high_nm.get(&e.a), high_nm.get(&e.b))
                && !at_nm.contains_key(&e.a)
            {
                let nv = ha.min(hb - e.gap);
                high_nm.insert(e.a.clone(), nv);
            }
        }
        if let Some(cx) = centre_nm {
            for p in &free_places {
                if let Some((q, _)) = mates_x.get(p)
                    && q != p
                    && let (Some(&ql), Some(&qh)) = (low_nm.get(q), high_nm.get(q))
                {
                    let nl = low_nm[p].max(2.0 * cx - qh);
                    let nh = high_nm[p].min(2.0 * cx - ql);
                    low_nm.insert(p.clone(), nl);
                    high_nm.insert(p.clone(), nh);
                }
            }
        }
    }

    let mut wired_x: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for e in &edges_x {
        if e.kind == "wire" || e.kind == "slot" {
            wired_x.entry(e.a.as_str()).or_default().push(e.b.as_str());
            wired_x.entry(e.b.as_str()).or_default().push(e.a.as_str());
        }
    }
    let mut sorted_free = free_places;
    sorted_free.sort_by(|a, b| low_nm[a].total_cmp(&low_nm[b]).then_with(|| a.cmp(b)));
    for p in &sorted_free {
        if at_nm.contains_key(p) {
            continue;
        }
        let mut floor = low_nm[p];
        for e in &edges_x {
            if e.b == *p
                && let Some(&ax) = at_nm.get(&e.a)
            {
                floor = floor.max(ax + e.gap);
            }
        }
        let roof = floor.max(high_nm[p]);
        let near: Vec<f64> = wired_x
            .get(p.as_str())
            .into_iter()
            .flatten()
            .filter_map(|&q| at_nm.get(q).copied())
            .collect();
        let want = if near.is_empty() {
            (floor + roof) * 0.5
        } else {
            near.iter().sum::<f64>() / near.len() as f64
        };
        let chosen = want.clamp(floor, roof);
        at_nm.insert(p.clone(), chosen);
        if let Some(cx) = centre_nm
            && let Some((q, _)) = mates_x.get(p)
            && !at_nm.contains_key(q)
        {
            at_nm.insert(q.clone(), 2.0 * cx - chosen);
        }
    }
    XConstraints {
        fixed_x,
        centre_nm,
        mates_x,
        mates_all,
        sym_node_pairs,
        net_partner,
        corr_names,
        edges_x,
        ends_nm,
        slots_x,
        at_nm,
        lo_edge_nm,
        hi_edge_nm,
    }
}

pub(super) fn analyze(xcon: &XConstraints, x: &XPlacement) -> ConstraintAnalysis {
    let XConstraints {
        fixed_x,
        centre_nm,
        edges_x,
        ends_nm,
        at_nm,
        ..
    } = xcon;
    let sym_key = &x.sym_key;
    // 8. Truthful Constraint Analysis (`after_x`, `beyond_x`, `ordered_x`, bounds!).
    let mut after_x: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for e in edges_x {
        after_x.entry(e.a.clone()).or_default().insert(e.b.clone());
        if centre_nm.is_some()
            && let (Some(sa), Some(sb)) = (sym_key.get(&e.a), sym_key.get(&e.b))
        {
            after_x.entry(sb.clone()).or_default().insert(sa.clone());
        }
    }
    let mut standing_x: Vec<String> = at_nm
        .keys()
        .filter(|p| fixed_x.contains_key(p.as_str()) || ends_nm.contains_key(p.as_str()))
        .cloned()
        .collect();
    standing_x.sort_by(|a, b| at_nm[a].total_cmp(&at_nm[b]).then_with(|| a.cmp(b)));
    for pair in standing_x.windows(2) {
        after_x
            .entry(pair[0].clone())
            .or_default()
            .insert(pair[1].clone());
    }

    let mut reached_x: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let all_x_nodes: Vec<String> = at_nm.keys().cloned().collect();
    for p in &all_x_nodes {
        reached_x.insert(p.clone(), reachable_set_bt(&after_x, p));
    }
    ConstraintAnalysis {
        reached_x,
        all_x_nodes,
    }
}

impl ConstraintAnalysis {
    pub(super) fn ordered_x(&self, xcon: &XConstraints, p: &str, q: &str) -> bool {
        let axis_val = xcon.centre_nm.unwrap_or(0.0);
        if p == q {
            return true;
        }
        if self.reached_x.get(p).is_some_and(|s| s.contains(q))
            || self.reached_x.get(q).is_some_and(|s| s.contains(p))
        {
            return true;
        }
        if xcon.centre_nm.is_some()
            && xcon.mates_x.contains_key(p)
            && xcon.mates_x.contains_key(q)
            && let (Some(&xp), Some(&xq)) = (xcon.at_nm.get(p), xcon.at_nm.get(q))
            && (xp - axis_val) * (xq - axis_val) < 0.0
        {
            return true;
        }
        false
    }

    pub(super) fn is_hard_x(xcon: &XConstraints, p: &str) -> bool {
        xcon.fixed_x.contains_key(p) || xcon.ends_nm.contains_key(p)
    }

    pub(super) fn place_label(
        input: &PlaceInput<'_>,
        eq: &Equivalences,
        cols: &ColumnsData,
        p: &str,
    ) -> String {
        if let Some(&ci) = cols.col_of_place.get(p) {
            return cols.raw_cols[ci].label.clone();
        }
        if let Some(stem) = p.strip_suffix(":L").or_else(|| p.strip_suffix(":R")) {
            let side = if p.ends_with(":L") { "left" } else { "right" };
            let r = input
                .obj_row
                .get(stem)
                .map(String::as_str)
                .unwrap_or_else(|| stem.split('.').next().unwrap_or(stem));
            return format!("{r} {side} end");
        }
        for (&n, kind) in &input.node_by_name {
            if eq.across.find_ro(n) == p
                && let node::Kind::Pin(pin) = kind
                && input.contacts_i.contains_key(&pin.source)
            {
                return pin.source.clone();
            }
        }
        p.to_owned()
    }

    pub(super) fn place_prop_ref(
        input: &PlaceInput<'_>,
        eq: &Equivalences,
        xcon: &XConstraints,
        p: &str,
    ) -> String {
        if xcon.ends_nm.contains_key(p) {
            return format!("obj:{p}");
        }
        for n in &input.node_names {
            if eq.across.find_ro(n) == p {
                return format!("node:{n}");
            }
        }
        format!("node:{p}")
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn analyze_x_bounds(
        &self,
        input: &PlaceInput<'_>,
        eq: &Equivalences,
        xcon: &XConstraints,
        cols: &ColumnsData,
        x: &XPlacement,
        p: &str,
    ) -> Option<AxisBounds> {
        let XConstraints {
            fixed_x,
            centre_nm,
            mates_x,
            edges_x,
            at_nm,
            ..
        } = xcon;
        let col_of_place = &cols.col_of_place;
        let raw_cols = &cols.raw_cols;
        let sym_key = &x.sym_key;
        let cell_box = x.cell_box;
        let x_of = |key: &str| x.x_of(key);
        let is_hard_x = |q: &str| Self::is_hard_x(xcon, q);
        let place_label = |q: &str| Self::place_label(input, eq, cols, q);
        let place_prop_ref = |q: &str| Self::place_prop_ref(input, eq, xcon, q);
        let reached_x = &self.reached_x;
        let all_x_nodes = &self.all_x_nodes;
        if fixed_x.contains_key(p) {
            return None;
        }
        let mut preds: Vec<String> = Vec::new();
        let mut succs: Vec<String> = Vec::new();
        for e in edges_x {
            if e.b == p && at_nm.contains_key(&e.a) {
                preds.push(e.a.clone());
            }
            if e.a == p && at_nm.contains_key(&e.b) {
                succs.push(e.b.clone());
            }
        }
        if centre_nm.is_some()
            && let Some((q, _)) = mates_x.get(p)
            && q != p
        {
            for e in edges_x {
                if e.a == *q
                    && let Some(sb) = sym_key.get(&e.b)
                    && at_nm.contains_key(sb)
                {
                    preds.push(sb.clone());
                }
                if e.b == *q
                    && let Some(sa) = sym_key.get(&e.a)
                    && at_nm.contains_key(sa)
                {
                    succs.push(sa.clone());
                }
            }
        }

        // The nearest limit on a side: a hard limit where its x is known
        // before the lowering (a contact, a pin, a row's end), else order only.
        let limit = |q: &str| -> BoundSide {
            let hard = is_hard_x(q);
            let column = col_of_place.get(q).map(|&i| raw_cols[i].label.clone());
            let label = place_label(q);
            let what = match (&column, hard) {
                (_, true) => format!("`{label}`, whose x is known before the lowering"),
                (Some(c), false) => format!("column `{c}`, which the lowering places too"),
                (None, false) => format!("`{label}`, which the lowering places too"),
            };
            BoundSide {
                kind: if hard {
                    BoundKind::HardLimit
                } else {
                    BoundKind::OrderOnly
                },
                label,
                what,
                peer_entity: if hard { None } else { column },
                l_coord: x_of(q),
                prop_ref: place_prop_ref(q),
            }
        };
        let open = |side: &str, l_coord: f64, prop_ref: &str| BoundSide {
            kind: BoundKind::Open,
            label: "cell edge".to_owned(),
            what: format!("the cell's {side} edge"),
            peer_entity: None,
            l_coord,
            prop_ref: prop_ref.to_owned(),
        };

        let lo = preds
            .iter()
            .max_by(|a, b| {
                at_nm[*a]
                    .total_cmp(&at_nm[*b])
                    .then_with(|| is_hard_x(a).cmp(&is_hard_x(b)))
            })
            .map_or_else(|| open("left", cell_box[0], "cell:x0"), |q| limit(q));
        let hi = succs
            .iter()
            .min_by(|a, b| {
                at_nm[*a]
                    .total_cmp(&at_nm[*b])
                    .then_with(|| is_hard_x(b).cmp(&is_hard_x(a)))
            })
            .map_or_else(|| open("right", cell_box[2], "cell:x1"), |q| limit(q));

        let hard_lo = all_x_nodes
            .iter()
            .filter(|q| is_hard_x(q) && reached_x.get(q.as_str()).is_some_and(|s| s.contains(p)))
            .max_by(|a, b| at_nm[*a].total_cmp(&at_nm[*b]))
            .map(|q| limit(q));
        let hard_hi = reached_x
            .get(p)
            .into_iter()
            .flatten()
            .filter(|q| is_hard_x(q) && at_nm.contains_key(q.as_str()))
            .min_by(|a, b| at_nm[*a].total_cmp(&at_nm[*b]))
            .map(|q| limit(q));

        Some(AxisBounds {
            lo,
            hi,
            hard_lo,
            hard_hi,
        })
    }

    /// The nearest limits of track `tname` above and below it, in its frame's
    /// stated order. A neighbouring track, or a point of a procedural
    /// layout's solo lane, which `limit` names by its node, is order only. A
    /// row's edge that bounds a gap, the one that the track stands in, is a
    /// hard limit where the layout pins that gap and order only where it can
    /// still widen; a row's outward edge, which bounds no gap, is a hard limit
    /// where the lowering can't move the row (`RowPlace::is_fixed`) and order
    /// only where it can, or where the view can't tell.
    pub(super) fn analyze_y_bounds(
        input: &PlaceInput<'_>,
        tracks: &TracksData,
        y: &YPlacement,
        x: &XPlacement,
        tname: &str,
    ) -> AxisBounds {
        let PlaceInput {
            multi_frame,
            row_frame,
            gap_above,
            gap_below,
            row_place,
            ..
        } = input;
        let multi_frame = *multi_frame;
        let TracksData {
            raw_tracks,
            above_map,
            track_by_name,
            order_of_line,
            kind_of_line,
            ..
        } = tracks;
        let band_y = &y.band_y;
        let cell_box = x.cell_box;
        let t_frame = track_by_name
            .get(tname)
            .map(|&i| raw_tracks[i].frame.as_str())
            .unwrap_or("");
        let frame_of = |line: &str| -> &str {
            row_frame
                .get(line)
                .map(String::as_str)
                .or_else(|| {
                    track_by_name
                        .get(line)
                        .map(|&i| raw_tracks[i].frame.as_str())
                })
                .unwrap_or("")
        };
        let mut ups: Vec<(usize, &str)> = Vec::new();
        let mut dns: Vec<(usize, &str)> = Vec::new();
        for (u, below) in above_map {
            if below.contains_key(tname)
                && let Some(&oi) = order_of_line.get(u)
                && !(multi_frame && frame_of(u) != t_frame)
            {
                ups.push((oi, u.as_str()));
            }
        }
        if let Some(below) = above_map.get(tname) {
            for l in below.keys() {
                if let Some(&oi) = order_of_line.get(l)
                    && !(multi_frame && frame_of(l) != t_frame)
                {
                    dns.push((oi, l.as_str()));
                }
            }
        }
        // The nearest limit on one side, `line`: `above` where it stands
        // above the track, whose bottom edge then limits it.
        let limit = |line: &str, above: bool| -> BoundSide {
            let fallback = if above { cell_box[3] } else { cell_box[1] };
            let (by0, by1) = band_y.get(line).copied().unwrap_or((fallback, fallback));
            match kind_of_line.get(line) {
                Some('t') => {
                    let display = track_by_name
                        .get(line)
                        .map(|&i| raw_tracks[i].display.clone())
                        .unwrap_or_else(|| line.to_owned());
                    return BoundSide {
                        kind: BoundKind::OrderOnly,
                        what: format!("track `{display}`, which the lowering places too"),
                        label: display,
                        peer_entity: track_by_name.contains_key(line).then(|| line.to_owned()),
                        l_coord: (by0 + by1) * 0.5,
                        prop_ref: format!("track:{line}"),
                    };
                }
                Some('s') => {
                    let (upper, lower) = if above { (line, tname) } else { (tname, line) };
                    let node = solo_node(input, tracks, line, upper, lower, above);
                    let (what, label, peer, prop_ref) = match &node {
                        Some(n) => (
                            format!(
                                "{} `{n}`, which the lowering places too",
                                node_word(input, n)
                            ),
                            n.clone(),
                            Some(n.clone()),
                            format!("node:{n}"),
                        ),
                        None => (
                            format!("lane `{line}`, which the lowering places too"),
                            line.to_owned(),
                            None,
                            format!("track:{line}"),
                        ),
                    };
                    return BoundSide {
                        kind: BoundKind::OrderOnly,
                        what,
                        label,
                        peer_entity: peer,
                        l_coord: (by0 + by1) * 0.5,
                        prop_ref,
                    };
                }
                _ => {}
            }
            // A row: the gap on the track's side of it, where its edge bounds
            // one; else its outward edge, which moves as the row does.
            let gap = if above {
                gap_below.get(line)
            } else {
                gap_above.get(line)
            };
            let (kind, what) = match gap {
                Some(g) => (
                    if g.mode.is_pinned() {
                        BoundKind::HardLimit
                    } else {
                        BoundKind::OrderOnly
                    },
                    format!(
                        "row `{line}`, whose gap to row `{}` {}",
                        g.row,
                        g.mode.clause()
                    ),
                ),
                None => {
                    let place = row_place.get(line);
                    let outermost = format!(
                        "row `{line}`, the {} row of its frame,",
                        if above { "bottom" } else { "top" }
                    );
                    let what = match place {
                        Some(RowPlace::Only) => {
                            format!(
                                "row `{line}`, the layout's only row, which the lowering doesn't move"
                            )
                        }
                        Some(RowPlace::Stays) => {
                            format!("{outermost} which stays where the rows are placed")
                        }
                        Some(RowPlace::Held { by }) => format!(
                            "{outermost} which pinned gaps hold to row `{by}`, which stays where \
                             the rows are placed"
                        ),
                        Some(RowPlace::Aligned { by }) => format!(
                            "{outermost} which the frames' alignment and pinned gaps hold to \
                             row `{by}`, which stays where the rows are placed"
                        ),
                        Some(RowPlace::Moves { why }) => {
                            format!("{outermost} which the lowering can still move: {why}")
                        }
                        Some(RowPlace::Unknown { why }) => {
                            format!("{outermost} whose place the view can't tell: {why}")
                        }
                        None => format!("{outermost} whose place the view can't tell"),
                    };
                    let kind = if place.is_some_and(RowPlace::is_fixed) {
                        BoundKind::HardLimit
                    } else {
                        BoundKind::OrderOnly
                    };
                    (kind, what)
                }
            };
            BoundSide {
                kind,
                label: format!("row {line}"),
                what,
                peer_entity: (kind == BoundKind::OrderOnly).then(|| line.to_owned()),
                l_coord: if above { by0 } else { by1 },
                prop_ref: format!("row:{line}:{}", if above { "y0" } else { "y1" }),
            }
        };
        let open = |side: &str, l_coord: f64, prop_ref: &str| BoundSide {
            kind: BoundKind::Open,
            label: format!("{side} edge"),
            what: format!("the cell's {side} edge"),
            peer_entity: None,
            l_coord,
            prop_ref: prop_ref.to_owned(),
        };
        // In Y-up coordinates, `hi` is visually ABOVE (larger Y) and `lo` is
        // BELOW (smaller Y).
        let hi = ups.iter().max_by_key(|x| x.0).map_or_else(
            || open("top", cell_box[3], "cell:y1"),
            |&(_, u)| limit(u, true),
        );
        let lo = dns.iter().min_by_key(|x| x.0).map_or_else(
            || open("bottom", cell_box[1], "cell:y0"),
            |&(_, l)| limit(l, false),
        );
        AxisBounds {
            lo,
            hi,
            hard_lo: None,
            hard_hi: None,
        }
    }
}

/// The node of solo lane `lane` that limits a track, the lane standing
/// `above` it or below: of the lane's groups, the one that an order between
/// `upper` and `lower` names, else its first; of the group's nodes, a via,
/// else its first. None where the lane holds no node.
fn solo_node(
    input: &PlaceInput<'_>,
    tracks: &TracksData,
    lane: &str,
    upper: &str,
    lower: &str,
    above: bool,
) -> Option<String> {
    let members = tracks.solo_lanes.get(lane)?;
    let named: Vec<&str> = tracks
        .ordered_by
        .get(&(upper.to_owned(), lower.to_owned()))
        .into_iter()
        .flatten()
        .map(|(u, l)| if above { u.as_str() } else { l.as_str() })
        .collect();
    let (_, nodes) = members
        .iter()
        .find(|(ge, _)| named.contains(&ge.as_str()))
        .or_else(|| members.first())?;
    nodes
        .iter()
        .find(|n| matches!(input.node_by_name.get(n.as_str()), Some(node::Kind::Via(_))))
        .or_else(|| nodes.first())
        .cloned()
}

/// What a routing node is, as the inspector names it: "via", "junction",
/// "pin", "boundary".
fn node_word(input: &PlaceInput<'_>, name: &str) -> &'static str {
    match input.node_by_name.get(name) {
        Some(node::Kind::Via(_)) => "via",
        Some(node::Kind::Junction(_)) => "junction",
        Some(node::Kind::Pin(_)) => "pin",
        Some(node::Kind::Boundary(_)) => "boundary",
        None => "point",
    }
}

pub(super) fn can_reach_str(
    edges: &BTreeMap<String, BTreeMap<String, String>>,
    src: &str,
    dst: &str,
) -> bool {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut todo = vec![src];
    while let Some(cur) = todo.pop() {
        if cur == dst {
            return true;
        }
        if let Some(nbrs) = edges.get(cur) {
            for nxt in nbrs.keys() {
                if seen.insert(nxt.as_str()) {
                    todo.push(nxt.as_str());
                }
            }
        }
    }
    false
}

pub(super) fn reachable_set(
    edges: &BTreeMap<String, BTreeMap<String, String>>,
    start: &str,
) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut todo = vec![start];
    while let Some(cur) = todo.pop() {
        if let Some(nbrs) = edges.get(cur) {
            for nxt in nbrs.keys() {
                if seen.insert(nxt.clone()) {
                    todo.push(nxt.as_str());
                }
            }
        }
    }
    seen
}

pub(super) fn reachable_set_bt(
    edges: &BTreeMap<String, BTreeSet<String>>,
    start: &str,
) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut todo = vec![start];
    while let Some(cur) = todo.pop() {
        if let Some(nbrs) = edges.get(cur) {
            for nxt in nbrs {
                if seen.insert(nxt.clone()) {
                    todo.push(nxt.as_str());
                }
            }
        }
    }
    seen
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::{can_reach_str, reachable_set, reachable_set_bt};
    use crate::logical::UnionFind;

    #[test]
    fn union_find_picks_lexicographically_smallest_root() {
        let mut uf = UnionFind::default();
        uf.join("c", "b");
        uf.join("b", "a");
        assert_eq!(uf.find("c"), "a");
        assert_eq!(uf.find_ro("c"), "a");
        assert_eq!(uf.find_ro("z"), "z");
    }

    #[test]
    fn graph_reachability_traverses_directed_edges() {
        let mut edges: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        edges
            .entry("a".to_owned())
            .or_default()
            .insert("b".to_owned(), "e1".to_owned());
        edges
            .entry("b".to_owned())
            .or_default()
            .insert("c".to_owned(), "e2".to_owned());
        assert!(can_reach_str(&edges, "a", "c"));
        assert!(!can_reach_str(&edges, "c", "a"));
        assert_eq!(
            reachable_set(&edges, "a"),
            BTreeSet::from(["b".to_owned(), "c".to_owned()])
        );

        let bt = BTreeMap::from([
            ("a".to_owned(), BTreeSet::from(["b".to_owned()])),
            ("b".to_owned(), BTreeSet::from(["c".to_owned()])),
        ]);
        assert_eq!(
            reachable_set_bt(&bt, "a"),
            BTreeSet::from(["b".to_owned(), "c".to_owned()])
        );
    }
}
