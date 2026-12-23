// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Phase 4: horizontal track/lane discovery, row-owned track assignment, and
//! per-frame logical Y stack ordering.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use graph_rust_proto::ledare::routing::{
    boundary, correspondence, native_access, node, segment, spatial_order,
};

use super::columns::strip_corr_prefix;
use super::constraints::{Equivalences, XConstraints, can_reach_str, reachable_set};
use super::{PlaceInput, RawTrack, RowKind, UnionFind};

pub(super) struct TracksData {
    pub(super) raw_tracks: Vec<RawTrack>,
    pub(super) on_track: BTreeMap<String, String>,
    pub(super) above_map: BTreeMap<String, BTreeMap<String, String>>,
    pub(super) owned_by: BTreeMap<String, (String, bool)>,
    pub(super) pin_anchored_track: BTreeMap<String, (String, f64)>,
    pub(super) frame_stacks: BTreeMap<String, Vec<(char, String)>>,
    pub(super) placed_rows_by_frame: BTreeMap<String, Vec<String>>,
    pub(super) track_by_name: BTreeMap<String, usize>,
    pub(super) order_of_line: BTreeMap<String, usize>,
    pub(super) kind_of_line: BTreeMap<String, char>,
    /// Each solo lane's (`'s'`, a procedural layout's lane of points that no
    /// horizontal wire joins) members: their groups' entities (`G:<rep>`)
    /// and each group's nodes, which, unlike a wire lane's, no track entity
    /// stands for.
    pub(super) solo_lanes: BTreeMap<String, Vec<(String, Vec<String>)>>,
    /// The entities that each of `above_map`'s pairs of lanes was ordered by,
    /// upper and lower, before they were resolved to their lanes.
    pub(super) ordered_by: BTreeMap<(String, String), Vec<(String, String)>>,
}

pub(super) fn discover(
    input: &PlaceInput<'_>,
    eq: &Equivalences,
    xcon: &XConstraints,
) -> TracksData {
    let PlaceInput {
        expanded,
        graph,
        row_kinds,
        row_by_name,
        multi_frame,
        frame_order,
        contacts_i,
        row_env_nm,
        obj_row,
        node_by_name,
        node_names,
        seg_by_name,
        has_index,
        ..
    } = input;
    let multi_frame = *multi_frame;
    let has_index = *has_index;
    let Equivalences {
        across,
        upright,
        node_net,
    } = eq;
    let XConstraints {
        net_partner,
        corr_names,
        at_nm,
        lo_edge_nm,
        hi_edge_nm,
        ..
    } = xcon;
    let lo_edge_nm = *lo_edge_nm;
    let hi_edge_nm = *hi_edge_nm;
    // 4. Tracks / Lanes & Per-Frame Logical Y Stacks!
    let mut raw_tracks: Vec<RawTrack> = Vec::new();
    let mut on_track: BTreeMap<String, String> = BTreeMap::new(); // upright_rep -> track_name
    let mut above_map: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut escapes: BTreeMap<(String, String), BTreeSet<bool>> = BTreeMap::new(); // (track, row) -> {up?}
    let mut owned_by: BTreeMap<String, (String, bool)> = BTreeMap::new(); // track -> (row, above?)
    let mut pin_anchored_track: BTreeMap<String, (String, f64)> = BTreeMap::new();
    let mut frame_stacks: BTreeMap<String, Vec<(char, String)>> = BTreeMap::new(); // 'R'=rail, 'r'=row, 't'=track, 's'=solo
    let mut placed_rows_by_frame: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut solo_lanes: BTreeMap<String, Vec<(String, Vec<String>)>> = BTreeMap::new();
    let mut ordered_by: BTreeMap<(String, String), Vec<(String, String)>> = BTreeMap::new();

    if has_index {
        let mut frame_tracks_map: BTreeMap<String, Vec<String>> = frame_order
            .iter()
            .map(|(k, _, _)| (k.clone(), Vec::new()))
            .collect();
        for (fidx, fr) in expanded.frames.iter().enumerate() {
            let fname = if multi_frame {
                frame_order
                    .get(fidx)
                    .map(|(k, _, _)| k.clone())
                    .unwrap_or_else(|| fr.name.clone())
            } else {
                String::new()
            };
            for t in &fr.tracks {
                let mut tnets = Vec::new();
                let mut tlayers = Vec::new();
                let mut tnodes = Vec::new();
                let mut anchored_pin: Option<(String, f64)> = None;
                for w in &t.wires {
                    if !w.net.is_empty() && !tnets.contains(&w.net) {
                        tnets.push(w.net.clone());
                    }
                    if !w.layer.is_empty() && !tlayers.contains(&w.layer) {
                        tlayers.push(w.layer.clone());
                    }
                    for st in &w.stops {
                        on_track.insert(upright.find_ro(st), t.label.clone());
                        if !tnodes.contains(st) {
                            tnodes.push(st.clone());
                        }
                        if let Some(node::Kind::Pin(p)) = node_by_name.get(st.as_str())
                            && let Some(ci) = contacts_i.get(&p.source)
                            && row_kinds.get(&ci.row) == Some(&RowKind::Instances)
                        {
                            anchored_pin =
                                Some((ci.row.clone(), (ci.rect[1] + ci.rect[3]) as f64 * 0.5));
                        }
                    }
                }
                let node_set: BTreeSet<&str> = tnodes.iter().map(String::as_str).collect();
                let tsegs: Vec<String> = graph
                    .segments
                    .iter()
                    .filter(|s| {
                        matches!(
                            s.direction.as_known(),
                            Some(segment::Direction::LEFT | segment::Direction::RIGHT)
                        ) && (node_set.contains(s.start.as_str())
                            || node_set.contains(s.end.as_str()))
                    })
                    .map(|s| s.name.clone())
                    .collect();
                raw_tracks.push(RawTrack {
                    name: t.label.clone(),
                    display: t.label.clone(),
                    frame: fname.clone(),
                    nets: tnets,
                    layers: tlayers,
                    nodes: tnodes,
                    segs: tsegs,
                    wire_count: t.wires.len(),
                });
                if let Some(ap) = anchored_pin {
                    pin_anchored_track.insert(t.label.clone(), ap);
                } else {
                    frame_tracks_map
                        .entry(fname.clone())
                        .or_default()
                        .push(t.label.clone());
                }
            }
        }

        let line_of_item = |item: &str| -> Option<String> {
            if let Some(r) = obj_row.get(item) {
                return Some(r.clone());
            }
            let target = seg_by_name
                .get(item)
                .map(|s| s.start.as_str())
                .unwrap_or(item);
            if node_by_name.contains_key(target) {
                if let Some(tr) = on_track.get(&upright.find_ro(target)) {
                    return Some(tr.clone());
                }
                if let Some(node::Kind::Pin(p)) = node_by_name.get(target)
                    && let Some(ci) = contacts_i.get(&p.source)
                {
                    return Some(ci.row.clone());
                }
            }
            None
        };

        for order in &graph.orders {
            let dir = order.direction.as_known();
            if !matches!(
                dir,
                Some(
                    spatial_order::Direction::TOP_TO_BOTTOM
                        | spatial_order::Direction::BOTTOM_TO_TOP
                )
            ) {
                continue;
            }
            let olbl = if !order.label.is_empty() {
                order.label.clone()
            } else {
                order.name.clone()
            };
            let items: Vec<&String> = if dir == Some(spatial_order::Direction::TOP_TO_BOTTOM) {
                order.items.iter().collect()
            } else {
                order.items.iter().rev().collect()
            };
            for pair in items.windows(2) {
                if let (Some(u), Some(l)) = (line_of_item(pair[0]), line_of_item(pair[1]))
                    && u != l
                {
                    above_map
                        .entry(u)
                        .or_default()
                        .entry(l)
                        .or_insert(olbl.clone());
                }
            }
        }

        for acc in &graph.accesses {
            if let Some(node::Kind::Pin(p)) = node_by_name.get(acc.pin.as_str())
                && let Some(ci) = contacts_i.get(&p.source)
                && let Some(tr) = on_track.get(&upright.find_ro(&acc.landing))
            {
                let up = acc.side.as_known() == Some(native_access::Side::UP);
                escapes
                    .entry((tr.clone(), ci.row.clone()))
                    .or_default()
                    .insert(up);
            }
        }
        for ((tr, rname), sides) in &escapes {
            let ordered_against = above_map.get(tr).is_some_and(|m| m.contains_key(rname))
                || above_map.get(rname).is_some_and(|m| m.contains_key(tr));
            if !ordered_against {
                owned_by.insert(tr.clone(), (rname.clone(), sides.contains(&true)));
            }
        }

        // Each track and row between which a piece of a column runs, the track
        // above.
        let mut joined_above: BTreeSet<(String, String)> = BTreeSet::new();
        for seg in &graph.segments {
            let (upper, lower) = match seg.direction.as_known() {
                Some(segment::Direction::UP) => (&seg.end, &seg.start),
                Some(segment::Direction::DOWN) => (&seg.start, &seg.end),
                _ => continue,
            };
            if let (Some(u), Some(l)) = (line_of_item(upper), line_of_item(lower)) {
                joined_above.insert((u, l));
            }
        }

        for (fn_key, _, f_rows) in frame_order {
            let f_tracks = frame_tracks_map.get(fn_key).cloned().unwrap_or_default();
            let track_at: BTreeMap<&str, usize> = f_tracks
                .iter()
                .enumerate()
                .map(|(i, t)| (t.as_str(), i))
                .collect();
            // Each row stands below the last track that stands above it. A track is
            // ordered against its nearest row on each side alone, so a row under
            // another row takes the other's place at least: the rows are given from
            // the top down (placed.proto's `Rows` and `Frame`).
            let mut slot: BTreeMap<&str, usize> = BTreeMap::new();
            let mut least = 0;
            for rname in f_rows {
                for (&t, &ti) in &track_at {
                    let ordered = above_map.get(t).is_some_and(|m| m.contains_key(rname));
                    let escapes_up = escapes
                        .get(&(t.to_owned(), rname.clone()))
                        .is_some_and(|sides| sides.contains(&true));
                    let joined = joined_above.contains(&(t.to_owned(), rname.clone()));
                    if ordered || escapes_up || joined {
                        least = least.max(ti + 1);
                    }
                }
                slot.insert(rname, least);
            }
            placed_rows_by_frame.insert(fn_key.clone(), f_rows.clone());
            let mut st = Vec::new();
            for i in 0..=f_tracks.len() {
                for rn in f_rows {
                    if slot[rn.as_str()] == i {
                        let is_rail = row_kinds.get(rn) == Some(&RowKind::Taps);
                        st.push((if is_rail { 'R' } else { 'r' }, rn.clone()));
                    }
                }
                if i < f_tracks.len() {
                    st.push(('t', f_tracks[i].clone()));
                }
            }
            frame_stacks.insert(fn_key.clone(), st);
        }
    } else {
        // Pure-IR run-based Y-lane derivation for `.stk.star` procedural layouts!
        // Each frame's rows from the top down, its key as `frame_order` gives it.
        let frames_top_down: Vec<(&String, Vec<String>)> = frame_order
            .iter()
            .map(|(key, _, f_rows)| {
                let mut top_down = f_rows.clone();
                // Stable: rows at one height keep the order given.
                top_down.sort_by_key(|r| std::cmp::Reverse(row_env_nm.get(r).map_or(0, |e| e[1])));
                (key, top_down)
            })
            .collect();

        let mut anchored_y: BTreeMap<String, (&'static str, String)> = BTreeMap::new();
        for (&name, kind) in node_by_name {
            match kind {
                node::Kind::Pin(p) => {
                    if let Some(ci) = contacts_i.get(&p.source) {
                        anchored_y.insert(upright.find_ro(name), ("row", ci.row.clone()));
                    }
                }
                node::Kind::Boundary(b)
                    if matches!(
                        b.side.as_known(),
                        Some(boundary::Side::TOP | boundary::Side::BOTTOM)
                    ) =>
                {
                    let s = if b.side.as_known() == Some(boundary::Side::TOP) {
                        "TOP"
                    } else {
                        "BOTTOM"
                    };
                    anchored_y.insert(upright.find_ro(name), ("edge", s.to_owned()));
                }
                _ => {}
            }
        }

        let mut h_by_u: BTreeMap<String, Vec<&graph_rust_proto::ledare::routing::Segment>> =
            BTreeMap::new();
        for seg in &graph.segments {
            if matches!(
                seg.direction.as_known(),
                Some(segment::Direction::LEFT | segment::Direction::RIGHT)
            ) && !seg.continues
            {
                let u_rep = upright.find_ro(&seg.start);
                if !anchored_y.contains_key(&u_rep) {
                    h_by_u.entry(u_rep).or_default().push(seg);
                }
            }
        }

        let mut floating_u: BTreeSet<String> = h_by_u.keys().cloned().collect();
        for (&name, kind) in node_by_name {
            if matches!(kind, node::Kind::Via(_) | node::Kind::Junction(_)) {
                let u_rep = upright.find_ro(name);
                if !anchored_y.contains_key(&u_rep) {
                    floating_u.insert(u_rep);
                }
            }
        }

        let mut grp_uf = UnionFind::default();
        for u in &floating_u {
            grp_uf.find(u);
        }
        for corr in &graph.correspondences {
            if corr.transform.as_known() == Some(correspondence::Transform::MIRROR_X) {
                for pr in &corr.pairs {
                    let ua = upright.find_ro(&pr.first);
                    let ub = upright.find_ro(&pr.second);
                    if floating_u.contains(&ua) && floating_u.contains(&ub) {
                        grp_uf.join(&ua, &ub);
                    }
                }
            }
        }

        let mut y_groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut u_to_grp: BTreeMap<String, String> = BTreeMap::new();
        for u in &floating_u {
            let g = grp_uf.find_ro(u);
            u_to_grp.insert(u.clone(), g.clone());
            y_groups.entry(g).or_default().push(u.clone());
        }
        let grp_is_wire: BTreeMap<String, bool> = y_groups
            .iter()
            .map(|(g, us)| (g.clone(), us.iter().any(|u| h_by_u.contains_key(u))))
            .collect();
        let mut grp_nodes: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for name in node_names {
            let u = upright.find_ro(name);
            if let Some(g) = u_to_grp.get(&u) {
                grp_nodes.entry(g.clone()).or_default().push(name.clone());
            }
        }
        let mut grp_xspan: BTreeMap<String, (f64, f64)> = BTreeMap::new();
        for g in y_groups.keys() {
            let mut x0 = f64::INFINITY;
            let mut x1 = f64::NEG_INFINITY;
            if let Some(ns) = grp_nodes.get(g) {
                for n in ns {
                    if let Some(&x) = at_nm.get(&across.find_ro(n)) {
                        x0 = x0.min(x);
                        x1 = x1.max(x);
                    }
                }
            }
            grp_xspan.insert(
                g.clone(),
                if x0.is_finite() {
                    (x0, x1)
                } else {
                    (lo_edge_nm, hi_edge_nm)
                },
            );
        }

        let y_entity_of = |item: &str| -> Option<String> {
            if let Some(r) = obj_row.get(item) {
                return Some(r.clone());
            }
            let target = seg_by_name
                .get(item)
                .map(|s| s.start.as_str())
                .unwrap_or(item);
            if node_by_name.contains_key(target) {
                let u = upright.find_ro(target);
                if let Some(g) = u_to_grp.get(&u) {
                    return Some(format!("G:{g}"));
                }
                if let Some((kind, r)) = anchored_y.get(&u)
                    && *kind == "row"
                {
                    return Some(r.clone());
                }
            }
            None
        };

        let mut dag_edges: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        let mut explicit_ord: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        let mut grp_accesses: BTreeMap<(String, String), BTreeSet<bool>> = BTreeMap::new();

        for (_, rows_top_down) in &frames_top_down {
            for pair in rows_top_down.windows(2) {
                dag_edges
                    .entry(pair[0].clone())
                    .or_default()
                    .insert(pair[1].clone(), "row order".to_owned());
            }
        }
        for order in &graph.orders {
            let dir = order.direction.as_known();
            if !matches!(
                dir,
                Some(
                    spatial_order::Direction::TOP_TO_BOTTOM
                        | spatial_order::Direction::BOTTOM_TO_TOP
                )
            ) {
                continue;
            }
            let olbl = if !order.label.is_empty() {
                order.label.clone()
            } else {
                order.name.clone()
            };
            let items: Vec<&String> = if dir == Some(spatial_order::Direction::TOP_TO_BOTTOM) {
                order.items.iter().collect()
            } else {
                order.items.iter().rev().collect()
            };
            for pair in items.windows(2) {
                if let (Some(u), Some(l)) = (y_entity_of(pair[0]), y_entity_of(pair[1]))
                    && u != l
                {
                    dag_edges
                        .entry(u.clone())
                        .or_default()
                        .entry(l.clone())
                        .or_insert_with(|| olbl.clone());
                    explicit_ord
                        .entry(u)
                        .or_default()
                        .entry(l)
                        .or_insert_with(|| olbl.clone());
                }
            }
        }
        for acc in &graph.accesses {
            if let Some(node::Kind::Pin(p)) = node_by_name.get(acc.pin.as_str())
                && let Some(ci) = contacts_i.get(&p.source)
                && let Some(ge) = y_entity_of(&acc.landing)
                && ge.starts_with("G:")
            {
                let up = acc.side.as_known() == Some(native_access::Side::UP);
                grp_accesses
                    .entry((ge.clone(), ci.row.clone()))
                    .or_default()
                    .insert(up);
                let (u, l) = if up {
                    (ge, ci.row.clone())
                } else {
                    (ci.row.clone(), ge)
                };
                if !can_reach_str(&dag_edges, &l, &u) {
                    dag_edges.entry(u).or_default().entry(l).or_insert_with(|| {
                        if up { "access (up)" } else { "access (down)" }.to_owned()
                    });
                }
            }
        }
        for seg in &graph.segments {
            if !matches!(
                seg.direction.as_known(),
                Some(segment::Direction::UP | segment::Direction::DOWN)
            ) {
                continue;
            }
            if let (Some(ea), Some(eb)) = (y_entity_of(&seg.start), y_entity_of(&seg.end))
                && ea != eb
            {
                let (u, l) = if seg.direction.as_known() == Some(segment::Direction::UP) {
                    (eb, ea)
                } else {
                    (ea, eb)
                };
                if !can_reach_str(&dag_edges, &l, &u) {
                    dag_edges
                        .entry(u)
                        .or_default()
                        .entry(l)
                        .or_insert_with(|| format!("segment {}", seg.name));
                }
            }
        }

        let mut reach_y_cache: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let all_y_keys: Vec<String> = frames_top_down
            .iter()
            .flat_map(|(_, rows_top_down)| rows_top_down.iter().cloned())
            .chain(y_groups.keys().map(|g| format!("G:{g}")))
            .collect();
        for k in &all_y_keys {
            reach_y_cache.insert(k.clone(), reachable_set(&dag_edges, k));
        }

        // The frame that each lane stands in: that of most of the rows that it is
        // ordered against or escapes to, or else the one whose rows it runs over.
        let mut grp_frame: BTreeMap<String, usize> = BTreeMap::new();
        for g in y_groups.keys() {
            let ge = format!("G:{g}");
            let tied_to = |rows_top_down: &[String]| {
                rows_top_down
                    .iter()
                    .filter(|r| {
                        dag_edges.get(&ge).is_some_and(|m| m.contains_key(*r))
                            || dag_edges.get(*r).is_some_and(|m| m.contains_key(&ge))
                    })
                    .count()
            };
            // How far the lane runs over the frame's rows, or less than 0 by how
            // far it stands from them.
            let over = |rows_top_down: &[String]| {
                let envs = || rows_top_down.iter().filter_map(|r| row_env_nm.get(r));
                let x0 = envs().map(|e| e[0]).min().unwrap_or(0) as f64;
                let x1 = envs().map(|e| e[2]).max().unwrap_or(0) as f64;
                let (g0, g1) = grp_xspan[g];
                g1.min(x1) - g0.max(x0)
            };
            let frame = (0..frames_top_down.len())
                .rev()
                .max_by(|&a, &b| {
                    let (a, b) = (&frames_top_down[a].1, &frames_top_down[b].1);
                    tied_to(a)
                        .cmp(&tied_to(b))
                        .then_with(|| over(a).total_cmp(&over(b)))
                })
                .unwrap_or(0);
            grp_frame.insert(ge, frame);
        }

        let mut grp_owned: BTreeMap<String, (String, bool)> = BTreeMap::new();
        let mut used_lane_names: BTreeSet<String> =
            row_by_name.keys().map(|k| (*k).to_owned()).collect();
        let mut ge_to_lane: BTreeMap<String, String> = BTreeMap::new();

        for (f_idx, (fn_key, rows_top_down)) in frames_top_down.iter().enumerate() {
            let row_idx_map: BTreeMap<&str, usize> = rows_top_down
                .iter()
                .enumerate()
                .map(|(i, r)| (r.as_str(), i))
                .collect();
            let f_groups: Vec<String> = y_groups
                .keys()
                .map(|g| format!("G:{g}"))
                .filter(|ge| grp_frame[ge] == f_idx)
                .collect();
            let mut grp_slot: BTreeMap<String, usize> = BTreeMap::new();
            // The lanes that no row stands above, each with the slot right above
            // the topmost row that stands below it.
            let mut topless: BTreeMap<String, usize> = BTreeMap::new();
            // Those that no row bounds on either side.
            let mut unbounded: Vec<String> = Vec::new();
            for ge in &f_groups {
                for ((g_acc, rn), sides) in &grp_accesses {
                    if g_acc == ge
                        && row_idx_map.contains_key(rn.as_str())
                        && !explicit_ord.get(ge).is_some_and(|m| m.contains_key(rn))
                        && !explicit_ord.get(rn).is_some_and(|m| m.contains_key(ge))
                    {
                        grp_owned.insert(ge.clone(), (rn.clone(), sides.contains(&true)));
                        break;
                    }
                }
                let lo_s = rows_top_down
                    .iter()
                    .filter(|r| {
                        reach_y_cache
                            .get(r.as_str())
                            .is_some_and(|s| s.contains(ge))
                    })
                    .map(|r| row_idx_map[r.as_str()] + 1)
                    .max();
                let hi_s = rows_top_down
                    .iter()
                    .filter(|r| {
                        reach_y_cache
                            .get(ge)
                            .is_some_and(|s| s.contains(r.as_str()))
                    })
                    .map(|r| row_idx_map[r.as_str()])
                    .min();
                if let Some((rn, above)) = grp_owned.get(ge) {
                    let want = row_idx_map[rn.as_str()] + usize::from(!*above);
                    let lo = lo_s.unwrap_or(0);
                    let hi = hi_s.unwrap_or(rows_top_down.len());
                    grp_slot.insert(ge.clone(), want.clamp(lo, hi.max(lo)));
                } else if let Some(lo) = lo_s {
                    grp_slot.insert(ge.clone(), lo);
                } else if let Some(hi) = hi_s {
                    topless.insert(ge.clone(), hi);
                } else {
                    unbounded.push(ge.clone());
                }
            }
            // A lane stands no higher than any lane that stands above it, and one
            // of the topless no lower than any lane that it stands above. Two of
            // them keep their order, as what the lower one stands above, the upper
            // one does too.
            let own_slots = grp_slot.clone();
            for (upper, slot) in &own_slots {
                for lower in &reach_y_cache[upper] {
                    if let Some(s) = grp_slot.get_mut(lower) {
                        *s = (*s).max(*slot);
                    }
                }
            }
            let placed = grp_slot.clone();
            for (ge, hi) in topless {
                let slot = reach_y_cache[&ge]
                    .iter()
                    .filter_map(|e| placed.get(e).copied())
                    .fold(hi, usize::min);
                grp_slot.insert(ge, slot);
            }

            // One that no row bounds stands at the top, or by the lowest lane above
            // it, which no lane below it stands above.
            let bounded = grp_slot.clone();
            for ge in unbounded {
                let slot = bounded
                    .iter()
                    .filter(|(upper, _)| reach_y_cache[*upper].contains(&ge))
                    .map(|(_, slot)| *slot)
                    .max();
                grp_slot.insert(ge, slot.unwrap_or(0));
            }

            placed_rows_by_frame.insert((*fn_key).clone(), rows_top_down.clone());
            let mut st: Vec<(char, String)> = Vec::new();
            // What stands on each line of `st`: a row, or a lane's members.
            let mut standing: Vec<Vec<String>> = Vec::new();
            for s_idx in 0..=rows_top_down.len() {
                let slot_ents: Vec<String> = f_groups
                    .iter()
                    .filter(|ge| grp_slot[*ge] == s_idx)
                    .cloned()
                    .collect();
                let packed = pack_ir_lanes(
                    &slot_ents,
                    &reach_y_cache,
                    &grp_is_wire,
                    &grp_xspan,
                    &grp_owned,
                );
                for (is_w, mems) in packed {
                    let (lname, disp) = make_ir_lane_name(
                        is_w,
                        &mems,
                        &y_groups,
                        &h_by_u,
                        node_net,
                        corr_names,
                        net_partner,
                        &mut used_lane_names,
                    );
                    for m in &mems {
                        ge_to_lane.insert(m.clone(), lname.clone());
                        for u in &y_groups[&m[2..]] {
                            on_track.insert(u.clone(), lname.clone());
                        }
                    }
                    if is_w {
                        let mut tnets = Vec::new();
                        let mut tlayers = Vec::new();
                        let mut tnodes = Vec::new();
                        let mut tsegs = Vec::new();
                        for m in &mems {
                            for u in &y_groups[&m[2..]] {
                                if let Some(usegs) = h_by_u.get(u) {
                                    for &hs in usegs {
                                        tsegs.push(hs.name.clone());
                                        if !tlayers.contains(&hs.layer) {
                                            tlayers.push(hs.layer.clone());
                                        }
                                        for end in [&hs.start, &hs.end] {
                                            if !tnodes.contains(end) {
                                                tnodes.push(end.clone());
                                            }
                                            if let Some(nt) = node_net.get(end)
                                                && !tnets.contains(nt)
                                            {
                                                tnets.push(nt.clone());
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        raw_tracks.push(RawTrack {
                            name: lname.clone(),
                            display: disp,
                            frame: (*fn_key).clone(),
                            nets: tnets,
                            layers: tlayers,
                            nodes: tnodes,
                            segs: tsegs,
                            wire_count: mems.len(),
                        });
                        st.push(('t', lname));
                    } else {
                        let members = mems
                            .iter()
                            .map(|m| {
                                (
                                    m.clone(),
                                    grp_nodes.get(&m[2..]).cloned().unwrap_or_default(),
                                )
                            })
                            .collect();
                        solo_lanes.insert(lname.clone(), members);
                        st.push(('s', lname));
                    }
                    standing.push(mems);
                }
                if s_idx < rows_top_down.len() {
                    let rn = &rows_top_down[s_idx];
                    let is_rail = row_kinds.get(rn) == Some(&RowKind::Taps);
                    st.push((if is_rail { 'R' } else { 'r' }, rn.clone()));
                    standing.push(vec![rn.clone()]);
                }
            }
            frame_stacks.insert((*fn_key).clone(), st);
            // The next frames' lanes keep to this stack where an order leads
            // through it, so that all of the stacks can hold together.
            if f_idx + 1 < frames_top_down.len() {
                state_stack(&mut dag_edges, &standing);
                for (k, reached) in &mut reach_y_cache {
                    *reached = reachable_set(&dag_edges, k);
                }
            }
        }

        let resolve_ent =
            |e: &str| -> String { ge_to_lane.get(e).cloned().unwrap_or_else(|| e.to_owned()) };
        for (u, nbrs) in &explicit_ord {
            let ru = resolve_ent(u);
            for (l, lbl) in nbrs {
                let rl = resolve_ent(l);
                if ru != rl {
                    ordered_by
                        .entry((ru.clone(), rl.clone()))
                        .or_default()
                        .push((u.clone(), l.clone()));
                    above_map
                        .entry(ru.clone())
                        .or_default()
                        .entry(rl)
                        .or_insert_with(|| lbl.clone());
                }
            }
        }
        for ((ge, rn), sides) in &grp_accesses {
            let rl = resolve_ent(ge);
            escapes
                .entry((rl, rn.clone()))
                .or_default()
                .extend(sides.iter().copied());
        }
        for (ge, own) in &grp_owned {
            let rl = resolve_ent(ge);
            owned_by.entry(rl).or_insert_with(|| own.clone());
        }
    }

    // Track lookup by name.
    let track_by_name: BTreeMap<String, usize> = raw_tracks
        .iter()
        .enumerate()
        .map(|(i, t)| (t.name.clone(), i))
        .collect();

    // Global ordering index per frame.
    let mut order_of_line: BTreeMap<String, usize> = BTreeMap::new();
    let mut kind_of_line: BTreeMap<String, char> = BTreeMap::new();
    for (fn_key, _, _) in frame_order {
        if let Some(st) = frame_stacks.get(fn_key) {
            for (i, (k, name)) in st.iter().enumerate() {
                order_of_line.insert(name.clone(), i);
                kind_of_line.insert(name.clone(), *k);
            }
        }
    }
    for (tname, (rname, _)) in &pin_anchored_track {
        order_of_line.insert(tname.clone(), *order_of_line.get(rname).unwrap_or(&0));
        kind_of_line.insert(tname.clone(), 't');
    }
    TracksData {
        raw_tracks,
        on_track,
        above_map,
        owned_by,
        pin_anchored_track,
        frame_stacks,
        placed_rows_by_frame,
        track_by_name,
        order_of_line,
        kind_of_line,
        solo_lanes,
        ordered_by,
    }
}

/// Adds to `above` that each line of a frame's stack, of the things that are
/// `standing` on it, stands above the next, and that what stands on one line
/// stands above and below the same things.
fn state_stack(above: &mut BTreeMap<String, BTreeMap<String, String>>, standing: &[Vec<String>]) {
    let why = || "stack".to_owned();
    for things in standing.iter().filter(|things| things.len() > 1) {
        let mut below: Vec<String> = Vec::new();
        for thing in things {
            below.extend(
                above
                    .get(thing)
                    .into_iter()
                    .flatten()
                    .map(|(l, _)| l.clone()),
            );
        }
        for lower in above.values_mut() {
            if things.iter().any(|thing| lower.contains_key(thing)) {
                for thing in things {
                    lower.entry(thing.clone()).or_insert_with(why);
                }
            }
        }
        for thing in things {
            let lower = above.entry(thing.clone()).or_default();
            for l in &below {
                lower.entry(l.clone()).or_insert_with(why);
            }
        }
    }
    for two in standing.windows(2) {
        for upper in &two[0] {
            let lower = above.entry(upper.clone()).or_default();
            for l in &two[1] {
                lower.entry(l.clone()).or_insert_with(why);
            }
        }
    }
}

fn pack_ir_lanes(
    slot_ents: &[String],
    reach_y: &BTreeMap<String, BTreeSet<String>>,
    grp_is_wire: &BTreeMap<String, bool>,
    grp_xspan: &BTreeMap<String, (f64, f64)>,
    grp_owned: &BTreeMap<String, (String, bool)>,
) -> Vec<(bool, Vec<String>)> {
    if slot_ents.is_empty() {
        return Vec::new();
    }
    let s_set: BTreeSet<&str> = slot_ents.iter().map(String::as_str).collect();
    let mut indeg: BTreeMap<&str, usize> = slot_ents.iter().map(|e| (e.as_str(), 0)).collect();
    let mut sub_adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    // Every order between two lanes of the slot, through others too, as through a
    // row of another frame.
    for u in slot_ents {
        for v in reach_y.get(u).into_iter().flatten() {
            if v != u && s_set.contains(v.as_str()) {
                sub_adj.entry(u.as_str()).or_default().push(v.as_str());
                *indeg.entry(v.as_str()).or_insert(0) += 1;
            }
        }
    }
    let mut lvl: BTreeMap<&str, usize> = slot_ents.iter().map(|e| (e.as_str(), 0)).collect();
    let mut q: VecDeque<&str> = slot_ents
        .iter()
        .filter(|e| indeg[e.as_str()] == 0)
        .map(String::as_str)
        .collect();
    let mut topo = Vec::new();
    while let Some(u) = q.pop_front() {
        topo.push(u);
        if let Some(nbrs) = sub_adj.get(u) {
            for &v in nbrs {
                let nv = lvl[v].max(lvl[u] + 1);
                lvl.insert(v, nv);
                let d = indeg.get_mut(v).unwrap();
                *d -= 1;
                if *d == 0 {
                    q.push_back(v);
                }
            }
        }
    }
    for e in slot_ents {
        if !topo.contains(&e.as_str()) {
            topo.push(e.as_str());
        }
    }
    // Where no order says, a row's own lanes stand next to it: those of the row
    // over the slot first, then the lanes of no row, then those of the row under it.
    // A lane goes with the first of these that it or a lane below it is of, so that
    // the three keep every order.
    let own_part = |e: &str| match grp_owned.get(e) {
        Some((_, false)) => 0,
        None => 1,
        Some((_, true)) => 2,
    };
    let part: BTreeMap<&str, u8> = slot_ents
        .iter()
        .map(|e| {
            let below = sub_adj.get(e.as_str()).into_iter().flatten();
            let first = below.map(|&v| own_part(v)).fold(own_part(e), u8::min);
            (e.as_str(), first)
        })
        .collect();
    topo.sort_by(|&a, &b| {
        let ga = &a[2..];
        let gb = &b[2..];
        part[a]
            .cmp(&part[b])
            .then_with(|| lvl[a].cmp(&lvl[b]))
            .then_with(|| (!grp_is_wire[ga]).cmp(&(!grp_is_wire[gb])))
            .then_with(|| grp_xspan[ga].0.total_cmp(&grp_xspan[gb].0))
            .then_with(|| a.cmp(b))
    });

    let mut packed: Vec<(bool, (u8, usize), Vec<String>)> = Vec::new();
    for e in topo {
        let g = &e[2..];
        let is_w = grp_is_wire[g];
        let place = (part[e], lvl[e]);
        let span = grp_xspan[g];
        let mut placed = false;
        for (pw, at, members) in &mut packed {
            if *pw != is_w || *at != place {
                continue;
            }
            let ok = members.iter().all(|m| {
                let ms = grp_xspan[&m[2..]];
                let disjoint = span.1 + 5.0 < ms.0 || ms.1 + 5.0 < span.0;
                disjoint
                    && !reach_y.get(m).is_some_and(|s| s.contains(e))
                    && !reach_y.get(e).is_some_and(|s| s.contains(m))
            });
            if ok {
                members.push(e.to_owned());
                placed = true;
                break;
            }
        }
        if !placed {
            packed.push((is_w, place, vec![e.to_owned()]));
        }
    }
    packed.into_iter().map(|(w, _, m)| (w, m)).collect()
}

#[allow(clippy::too_many_arguments)]
fn make_ir_lane_name(
    is_w: bool,
    mems: &[String],
    y_groups: &BTreeMap<String, Vec<String>>,
    h_by_u: &BTreeMap<String, Vec<&graph_rust_proto::ledare::routing::Segment>>,
    node_net: &BTreeMap<String, String>,
    corr_names: &BTreeSet<String>,
    net_partner: &BTreeMap<String, String>,
    used: &mut BTreeSet<String>,
) -> (String, String) {
    if !is_w {
        let raw = strip_corr_prefix(&mems[0][2..], corr_names).replace(".via", "");
        let base = format!("via_{raw}");
        let mut name = base.clone();
        let mut k = 2usize;
        while !used.insert(name.clone()) {
            name = format!("{base}_{k}");
            k += 1;
        }
        return (name.clone(), name);
    }

    let mut wnets: Vec<String> = Vec::new();
    let mut stems: Vec<String> = Vec::new();
    for m in mems {
        for u in &y_groups[&m[2..]] {
            if let Some(usegs) = h_by_u.get(u) {
                for &s in usegs {
                    if let Some(nt) = node_net.get(&s.start).or_else(|| node_net.get(&s.end))
                        && !wnets.contains(nt)
                    {
                        wnets.push(nt.clone());
                    }
                    let mut st = strip_corr_prefix(&s.name, corr_names).to_owned();
                    for suf in [".feed", "_feed", "_wire"] {
                        if let Some(x) = st.strip_suffix(suf) {
                            st = x.to_owned();
                        }
                    }
                    if let Some((head, tail)) = st.rsplit_once('.')
                        && (tail.starts_with("bus") || tail.starts_with("track"))
                    {
                        st = head.strip_suffix(".collect").unwrap_or(head).to_owned();
                    }
                    if !stems.contains(&st) {
                        stems.push(st);
                    }
                }
            }
        }
    }

    let mut disp = if stems.len() == 1 {
        let st = &stems[0];
        if wnets.len() == 2 && net_partner.get(&wnets[0]) == Some(&wnets[1]) {
            let (a, b) = (&wnets[0], &wnets[1]);
            if let Some(rest) = st.strip_prefix(&format!("{a}_")) {
                format!("{} · {rest}", circuit_references::group([a, b]))
            } else if let Some(rest) = st.strip_prefix(&format!("{b}_")) {
                format!("{} · {rest}", circuit_references::group([b, a]))
            } else {
                circuit_references::group([a, b])
            }
        } else {
            st.replace(".shield.upper", ".sh.up")
                .replace(".shield.lower", ".sh.lo")
        }
    } else if !stems.is_empty() {
        // Two stems that are the lane's nets, as the segments `outp_feed`
        // and `outn_feed` give, are a group of nets, joined as a reference
        // joins a set's members; other stems are the segments' own names,
        // shortened for the heading.
        let shown = &stems[..stems.len().min(2)];
        if shown.iter().all(|st| wnets.contains(st)) {
            circuit_references::group(shown)
        } else {
            shown
                .iter()
                .map(|s| s.replace("feedback_", "fb_").replace("outer_", "out_"))
                .collect::<Vec<_>>()
                .join(" / ")
        }
    } else if !wnets.is_empty() {
        circuit_references::group(&wnets)
    } else {
        "lane".to_owned()
    };

    if disp.chars().count() > 20 {
        let truncated: String = disp.chars().take(19).collect();
        disp = format!("{truncated}…");
    }
    let mut internal = disp.clone();
    let mut k = 2usize;
    while !used.insert(internal.clone()) {
        internal = format!("{disp}#{k}");
        k += 1;
    }
    (internal, disp)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use graph_rust_proto::ledare::routing::Segment;

    use super::{make_ir_lane_name, pack_ir_lanes};

    /// The heading of a wire lane whose two segments are `names`, from the
    /// nodes `a` and `b` on the nets `nets`, which pair each other.
    fn heading(names: [&str; 2], nets: [&str; 2]) -> String {
        let segments: Vec<Segment> = names
            .iter()
            .zip(["a", "b"])
            .map(|(name, node)| Segment {
                name: (*name).to_owned(),
                start: node.to_owned(),
                end: format!("{node}_end"),
                ..Default::default()
            })
            .collect();
        let y_groups = BTreeMap::from([("g".to_owned(), vec!["u0".to_owned(), "u1".to_owned()])]);
        let h_by_u = BTreeMap::from([
            ("u0".to_owned(), vec![&segments[0]]),
            ("u1".to_owned(), vec![&segments[1]]),
        ]);
        let node_net = BTreeMap::from([
            ("a".to_owned(), nets[0].to_owned()),
            ("b".to_owned(), nets[1].to_owned()),
        ]);
        let net_partner = BTreeMap::from([
            (nets[0].to_owned(), nets[1].to_owned()),
            (nets[1].to_owned(), nets[0].to_owned()),
        ]);
        let (_, shown) = make_ir_lane_name(
            true,
            &["G:g".to_owned()],
            &y_groups,
            &h_by_u,
            &node_net,
            &BTreeSet::new(),
            &net_partner,
            &mut BTreeSet::new(),
        );
        shown
    }

    #[test]
    fn a_lane_whose_two_segments_name_its_nets_is_headed_by_their_group() {
        assert_eq!(
            heading(["outp_feed", "outn_feed"], ["outp", "outn"]),
            "outp+outn"
        );
    }

    #[test]
    fn a_lane_whose_two_segments_name_no_nets_is_headed_by_their_stems() {
        assert_eq!(
            heading(["feedback_a_wire", "outer_b"], ["outp", "outn"]),
            "fb_a / out_b"
        );
    }

    #[test]
    fn a_rows_own_lanes_stand_next_to_it_where_no_order_says() {
        let names = ["free", "high", "of_lower", "of_upper"];
        let ents = names.map(|n| format!("G:{n}"));
        let is_wire = names.map(|n| (n.to_owned(), true)).into();
        let xspan = names.map(|n| (n.to_owned(), (0.0, 100.0))).into();
        let owned = BTreeMap::from([
            ("G:of_lower".to_owned(), ("lower".to_owned(), true)),
            ("G:of_upper".to_owned(), ("upper".to_owned(), false)),
        ]);
        let order = |reach: &BTreeMap<String, BTreeSet<String>>| -> Vec<String> {
            pack_ir_lanes(&ents, reach, &is_wire, &xspan, &owned)
                .into_iter()
                .map(|(_, members)| members[0].clone())
                .collect()
        };
        assert_eq!(
            order(&BTreeMap::new()),
            ["G:of_upper", "G:free", "G:high", "G:of_lower"]
        );
        // `high` above `free`: the two stay outside the lower row's lane.
        let above = |upper: &str, lower: &str| {
            BTreeMap::from([(upper.to_owned(), BTreeSet::from([lower.to_owned()]))])
        };
        assert_eq!(
            order(&above("G:high", "G:free")),
            ["G:of_upper", "G:high", "G:free", "G:of_lower"]
        );
        // An order goes before it.
        assert_eq!(
            order(&above("G:of_lower", "G:free")),
            ["G:of_upper", "G:high", "G:of_lower", "G:free"]
        );
    }

    #[test]
    fn packs_disjoint_unordered_wires_into_one_lane_and_separates_ordered_ones() {
        let ents = vec!["g:a".to_owned(), "g:b".to_owned(), "g:c".to_owned()];
        let reach = BTreeMap::from([("g:a".to_owned(), BTreeSet::from(["g:c".to_owned()]))]);
        let is_wire = BTreeMap::from([
            ("a".to_owned(), true),
            ("b".to_owned(), true),
            ("c".to_owned(), true),
        ]);
        let xspan = BTreeMap::from([
            ("a".to_owned(), (0.0, 10.0)),
            ("b".to_owned(), (30.0, 40.0)),
            ("c".to_owned(), (30.0, 40.0)),
        ]);
        let lanes = pack_ir_lanes(&ents, &reach, &is_wire, &xspan, &BTreeMap::new());
        assert_eq!(lanes.len(), 2);
        assert_eq!(lanes[0], (true, vec!["g:a".to_owned(), "g:b".to_owned()]));
        assert_eq!(lanes[1], (true, vec!["g:c".to_owned()]));
    }
}
