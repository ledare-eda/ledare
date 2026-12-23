// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Phase 5: per-frame top-down logical Y accumulation, flipped into Y-up
//! world coordinates bottom-aligned at `y = 0`. heights.rs then places the
//! frames that the graph relates up and down together.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::heights::{At, Line, Room, Spot, Stack, Stops};
use super::tracks::TracksData;
use super::{
    CHANNEL_GAP, CHANNEL_GAP_DENSE, CHILD_EDGE_PAD, CHILD_FEATURE_GAP_Y, GROUP_PAD, GROUP_TOP_PAD,
    PlaceInput, ROW_H_CAP_SINGLE, ROW_H_CAP_UNIT, ROW_H_CELL_BOT, ROW_H_CELL_TOP, ROW_H_DIODE,
    ROW_H_MOS, ROW_H_MOS_DENSE, ROW_H_RES, ROW_H_TAP, RowKind, SOLO_H, TRACK_H, TRACK_H_DENSE,
    TRACK_OWNED_H, TRACK_OWNED_H_DENSE,
};

#[derive(Clone)]
pub(super) struct YPlacement {
    pub(super) band_y: BTreeMap<String, (f64, f64)>,
    pub(super) row_group_y: BTreeMap<String, (f64, f64)>,
    pub(super) frame_y_bounds: BTreeMap<String, (f64, f64)>,
    /// Ordered monotone `(phys_y_nm, logical_y)` anchors for instance rows with
    /// child interface boundaries, preserving edge feature order and minimum
    /// vertical label spacing while equating shared horizontal attachments.
    pub(super) row_y_anchors: BTreeMap<String, Vec<(f64, f64)>>,
    /// Horizontal child landmarks promised coincident by parent `align_links`
    /// or `line_at`, per instance.
    pub(super) child_promised_landmarks: BTreeMap<String, BTreeSet<String>>,
    /// Promised horizontal `(first_key, second_key, reason)` pairs verified
    /// against solved logical Y.
    pub(super) child_promised_pairs: Vec<(String, String, String)>,
    /// Lookup from horizontal promise key (`child.<inst>:lm:<lm>` or
    /// `child.<inst>:pin:<port>:<key>`) to `(row_name, phys_y_nm)`.
    pub(super) promised_y_key_map: BTreeMap<String, (String, f64)>,
    /// The heights of the lines that no track or row gives, by name
    /// (`heights::free_line`), of those that a constraint reads.
    pub(super) free_y: BTreeMap<String, f64>,
    /// The rows whose places heights.rs parted.
    pub(super) grown: BTreeSet<String>,
    /// What of the inputs can't hold together up and down, each a sentence.
    pub(super) conflicts: Vec<String>,
}

fn record_promised_h_landmark(key: &str, out: &mut BTreeMap<String, BTreeSet<String>>) {
    if let Some(rest) = key.strip_prefix("child.")
        && let Some((inst, lm)) = rest.split_once(":lm:")
    {
        out.entry(inst.to_owned())
            .or_default()
            .insert(lm.to_owned());
    }
}

impl YPlacement {
    pub(super) fn y_in_row(&self, input: &PlaceInput<'_>, rname: &str, y_nm: f64) -> f64 {
        if let Some(anc) = self.row_y_anchors.get(rname)
            && !anc.is_empty()
        {
            if y_nm <= anc[0].0 {
                return anc[0].1;
            }
            let last = anc.len() - 1;
            if y_nm >= anc[last].0 {
                return anc[last].1;
            }
            for pair in anc.windows(2) {
                if pair[0].0 <= y_nm && y_nm <= pair[1].0 {
                    let u = if pair[1].0 > pair[0].0 {
                        (y_nm - pair[0].0) / (pair[1].0 - pair[0].0)
                    } else {
                        0.5
                    };
                    return pair[0].1 + u * (pair[1].1 - pair[0].1);
                }
            }
            return anc[last].1;
        }
        let (y0, y1) = self.band_y.get(rname).copied().unwrap_or((0.0, 40.0));
        let env = input
            .row_env_nm
            .get(rname)
            .copied()
            .unwrap_or([0, 0, 1000, 1000]);
        if env[3] > env[1] {
            y0 + ((y_nm - env[1] as f64) / (env[3] - env[1]) as f64) * (y1 - y0)
        } else {
            (y0 + y1) * 0.5
        }
    }

    pub(super) fn bottom_of(&self, line: &str) -> f64 {
        let band = self.band_y.get(line).map(|b| b.0);
        band.or_else(|| self.free_y.get(line).copied())
            .unwrap_or(0.0)
    }

    pub(super) fn y_of(&self, input: &PlaceInput<'_>, spot: &Spot) -> f64 {
        let Some(&(y0, y1)) = self.band_y.get(&spot.line) else {
            return self.bottom_of(&spot.line);
        };
        match spot.at {
            At::Middle => (y0 + y1) * 0.5,
            At::Top => y1,
            At::Bottom => y0,
            // In a row that grew, the middle's own place, which was made room for.
            At::Nm(lo, hi) if self.grown.contains(&spot.line) => {
                self.y_in_row(input, &spot.line, (lo + hi) * 0.5)
            }
            At::Nm(lo, hi) => {
                let end = |nm| self.y_in_row(input, &spot.line, nm);
                (end(lo) + end(hi)) * 0.5
            }
        }
    }

    /// Stands each track that a pin of a cell holds at the pin.
    pub(super) fn stand_on_pins(&mut self, input: &PlaceInput<'_>, tracks: &TracksData) {
        for (track, (row, nm)) in &tracks.pin_anchored_track {
            let at = self.y_in_row(input, row, *nm);
            self.band_y.insert(track.clone(), (at - 4.0, at + 4.0));
        }
    }

    /// Stands every line of `stops` as `y` places it, with the boxes around a
    /// row and its tracks and around the frame.
    pub(super) fn take(
        &mut self,
        input: &PlaceInput<'_>,
        stacks: &[Stack],
        stops: &BTreeMap<&str, Stops>,
        y: &[f64],
    ) {
        for (line, own) in stops {
            if let Some(at) = self.free_y.get_mut(*line) {
                *at = own.height_of(0.0, y);
            }
        }
        for stack in stacks {
            let moved = |line: &str, at: f64, was: &Self| {
                stops[line].height_of(at - was.bottom_of(line), y)
            };
            let (Some(first), Some(last)) = (stack.lines.first(), stack.lines.last()) else {
                continue;
            };
            if !stops.contains_key(first.name.as_str()) {
                continue;
            }
            let was = self.band_y.clone();
            for line in &stack.lines {
                let (y0, y1) = was[&line.name];
                let now = (moved(&line.name, y0, self), moved(&line.name, y1, self));
                if line.is_row {
                    let mut anchors = self.row_y_anchors.get(&line.name).cloned();
                    if self.grown.contains(&line.name) {
                        // It no longer maps evenly between its own anchors.
                        let env = input.row_env_nm.get(&line.name).copied();
                        let [_, e0, _, e1] = env.unwrap_or([0, 0, 1000, 1000]);
                        let nms = [e0 as f64, e1 as f64].into_iter();
                        let nms = nms.chain(stops[line.name.as_str()].read.iter().copied());
                        let own = anchors.get_or_insert_default();
                        own.extend(nms.map(|nm| (nm, self.y_in_row(input, &line.name, nm))));
                        own.sort_by(|a, b| a.0.total_cmp(&b.0));
                        own.dedup_by(|b, a| b.0 <= a.0);
                    }
                    if let Some(mut anchors) = anchors {
                        for (_, at) in &mut anchors {
                            *at = moved(&line.name, *at, self);
                        }
                        self.row_y_anchors.insert(line.name.clone(), anchors);
                    }
                }
                self.band_y.insert(line.name.clone(), now);
            }
            for (row, group) in &mut self.row_group_y {
                let own = (stack.lines.iter()).filter(|l| l.of_row.as_ref() == Some(row));
                let own: Vec<(f64, f64)> = own.map(|l| self.band_y[&l.name]).collect();
                if !own.is_empty() {
                    let low = own.iter().map(|b| b.0).fold(f64::INFINITY, f64::min);
                    let high = own.iter().map(|b| b.1).fold(f64::NEG_INFINITY, f64::max);
                    *group = (low - GROUP_PAD, high + GROUP_TOP_PAD);
                }
            }
            // The frame's box reaches as far past its lines as before.
            let (y0, y1) = self.frame_y_bounds[&stack.frame];
            let whole = (
                self.band_y[&last.name].0 + y0 - was[&last.name].0,
                self.band_y[&first.name].1 + y1 - was[&first.name].1,
            );
            self.frame_y_bounds.insert(stack.frame.clone(), whole);
        }
    }
}

/// Each frame by its own stack, the stacks, and the room that their tracks keep.
pub(super) fn solve(input: &PlaceInput<'_>, tracks: &TracksData) -> (YPlacement, Vec<Stack>, Room) {
    let PlaceInput {
        row_kinds,
        multi_frame,
        frame_order,
        row_env_nm,
        children,
        ..
    } = input;

    // Collect distinct physical Y levels per instance row that carries child
    // interface boundaries so row heights expand cleanly when needed and every
    // edge feature / horizontal landmark / pin-anchored track keeps monotone
    // order with readable vertical spacing.
    let mut row_child_y_levels: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for ch in *children {
        let levels = row_child_y_levels.entry(ch.row.clone()).or_default();
        levels.push(ch.outline_nm[1] as f64);
        levels.push(ch.outline_nm[3] as f64);
        for f in &ch.features {
            if f.is_vertical_landmark {
                continue;
            }
            if f.is_horizontal_landmark
                && let Some(qnm) = f.landmark_qnm
            {
                levels.push(qnm as f64 / 4.0);
            } else {
                levels.push((f.rect_nm[1] + f.rect_nm[3]) as f64 * 0.5);
            }
        }
    }
    for (rname, y_nm) in tracks.pin_anchored_track.values() {
        if let Some(levels) = row_child_y_levels.get_mut(rname) {
            levels.push(*y_nm);
        }
    }
    let mut row_min_child_h: BTreeMap<String, f64> = BTreeMap::new();
    for (rname, levels) in &mut row_child_y_levels {
        if let Some(env) = row_env_nm.get(rname) {
            levels.push(env[1] as f64);
            levels.push(env[3] as f64);
        }
        levels.sort_by(f64::total_cmp);
        let mut dedup: Vec<f64> = Vec::with_capacity(levels.len());
        for &y in levels.iter() {
            if dedup.last().is_none_or(|&prev| y - prev > 2.0) {
                dedup.push(y);
            }
        }
        let interior = dedup.len().saturating_sub(2);
        let needed = (interior as f64) * CHILD_FEATURE_GAP_Y + 2.0 * CHILD_EDGE_PAD + 16.0;
        row_min_child_h.insert(rname.clone(), needed);
        *levels = dedup;
    }
    let multi_frame = *multi_frame;
    let TracksData {
        owned_by,
        frame_stacks,
        ..
    } = tracks;
    // 5. Compute Logical Y per frame (top-down height accumulation, then flip
    //    into Y-up world coordinates bottom-aligned at y = 0!).
    let max_tracks_in_frame = frame_stacks
        .values()
        .map(|st| st.iter().filter(|(k, _)| *k == 't').count())
        .max()
        .unwrap_or(0);
    let dense_y = max_tracks_in_frame > 16;
    let track_h = if dense_y { TRACK_H_DENSE } else { TRACK_H };
    let track_owned_h = if dense_y {
        TRACK_OWNED_H_DENSE
    } else {
        TRACK_OWNED_H
    };
    let channel_gap = if dense_y {
        CHANNEL_GAP_DENSE
    } else {
        CHANNEL_GAP
    };

    let owner_of = |k: char, name: &str| -> Option<String> {
        if k == 'r' {
            return Some(name.to_owned());
        }
        if (k == 't' || k == 's')
            && let Some((rn, _)) = owned_by.get(name)
        {
            return Some(rn.clone());
        }
        None
    };

    // Pass 1: top-down distances [top_d, bot_d] per frame.
    let mut frame_local_td: BTreeMap<String, BTreeMap<String, (f64, f64)>> = BTreeMap::new();
    let mut frame_group_td: BTreeMap<String, BTreeMap<String, (f64, f64)>> = BTreeMap::new();
    let mut frame_heights: BTreeMap<String, f64> = BTreeMap::new();

    for (fn_key, _, _) in frame_order {
        let Some(st) = frame_stacks.get(fn_key) else {
            continue;
        };
        let mut y_c = 0.0_f64;
        let mut lboxes: BTreeMap<String, (f64, f64)> = BTreeMap::new();
        let mut lgroups: BTreeMap<String, (f64, f64)> = BTreeMap::new();
        let mut prev_owner: Option<String> = None;
        let mut prev_kind: Option<char> = None;
        let mut prev_row: Option<String> = None;

        for (idx, (k, name)) in st.iter().enumerate() {
            let own = owner_of(*k, name);
            if idx > 0 {
                let abutting_cells = *k == 'r'
                    && prev_kind == Some('r')
                    && prev_row.as_ref().is_some_and(|pr| {
                        row_kinds.get(name) == Some(&RowKind::Instances)
                            && row_kinds.get(pr) == Some(&RowKind::Instances)
                    });
                if abutting_cells {
                    y_c += 2.0;
                } else if own != prev_owner {
                    if prev_owner.is_some() {
                        y_c += GROUP_PAD;
                    }
                    y_c += channel_gap;
                    if own.is_some() {
                        y_c += GROUP_TOP_PAD;
                    }
                } else if (*k == 't' || *k == 's') && matches!(prev_kind, Some('t' | 's')) {
                    y_c += if dense_y { 2.0 } else { 3.0 };
                } else {
                    y_c += if dense_y { 3.0 } else { 4.0 };
                }
            } else if own.is_some() {
                y_c += GROUP_TOP_PAD;
            }
            let h = match *k {
                'R' => ROW_H_TAP,
                'r' => match row_kinds.get(name).copied().unwrap_or(RowKind::Unknown) {
                    RowKind::CapacitorUnits => ROW_H_CAP_UNIT,
                    RowKind::Capacitors => ROW_H_CAP_SINGLE,
                    RowKind::Resistors => ROW_H_RES,
                    RowKind::Diodes => ROW_H_DIODE,
                    RowKind::Instances => {
                        let base = if idx == 0 {
                            ROW_H_CELL_TOP
                        } else {
                            ROW_H_CELL_BOT
                        };
                        row_min_child_h
                            .get(name)
                            .copied()
                            .map_or(base, |need| base.max(need))
                    }
                    RowKind::Transistors => {
                        if multi_frame && dense_y {
                            ROW_H_MOS_DENSE
                        } else {
                            ROW_H_MOS
                        }
                    }
                    _ => 42.0,
                },
                's' => SOLO_H,
                _ => {
                    if own.is_some() {
                        track_owned_h
                    } else {
                        track_h
                    }
                }
            };
            lboxes.insert(name.clone(), (y_c, y_c + h));
            if let Some(o) = &own
                && row_kinds.get(o) == Some(&RowKind::Transistors)
            {
                lgroups
                    .entry(o.clone())
                    .and_modify(|g| g.1 = y_c + h + GROUP_PAD)
                    .or_insert((y_c - GROUP_TOP_PAD, y_c + h + GROUP_PAD));
            }
            y_c += h;
            prev_owner = own;
            prev_kind = Some(*k);
            prev_row = if *k == 'r' { Some(name.clone()) } else { None };
        }
        if prev_owner.is_some() {
            y_c += GROUP_PAD;
        }
        frame_local_td.insert(fn_key.clone(), lboxes);
        frame_group_td.insert(fn_key.clone(), lgroups);
        frame_heights.insert(fn_key.clone(), y_c.max(60.0));
    }

    // Expand passive-only frames (e.g. `miller_ota`'s `compensation`) so they
    // align gracefully beside taller transistor frames, but for one with a lane,
    // which has its place between the rows.
    let max_frame_h = frame_heights.values().copied().fold(120.0_f64, f64::max);
    if multi_frame {
        for (fn_key, _, f_rows) in frame_order {
            if f_rows.len() == 2
                && frame_stacks.get(fn_key).is_some_and(|st| st.len() == 2)
                && row_kinds.get(&f_rows[0]) == Some(&RowKind::Capacitors)
                && frame_heights.get(fn_key).copied().unwrap_or(0.0) < max_frame_h * 0.65
            {
                let cap_h = (max_frame_h * 0.48).max(140.0);
                let res_h = (max_frame_h * 0.22).max(72.0);
                let gap_h = 20.0;
                if let Some(lboxes) = frame_local_td.get_mut(fn_key) {
                    lboxes.insert(f_rows[0].clone(), (0.0, cap_h));
                    lboxes.insert(f_rows[1].clone(), (cap_h + gap_h, cap_h + gap_h + res_h));
                }
                frame_heights.insert(fn_key.clone(), cap_h + gap_h + res_h);
            }
        }
    }

    // Convert top-down [top_d, bot_d] into Y-up [y0, y1] bottom-aligned at y = 0!
    // For a frame of height H, top-down y maps to Y-up = H - y (so bottom = 0, top = H).
    let mut band_y: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    let mut row_group_y: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    let mut frame_y_bounds: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    for (fn_key, _, _) in frame_order {
        let fh = frame_heights.get(fn_key).copied().unwrap_or(100.0);
        frame_y_bounds.insert(fn_key.clone(), (0.0, fh));
        if let Some(lboxes) = frame_local_td.get(fn_key) {
            for (name, &(td0, td1)) in lboxes {
                band_y.insert(name.clone(), (fh - td1, fh - td0));
            }
        }
        if let Some(lgroups) = frame_group_td.get(fn_key) {
            for (name, &(td0, td1)) in lgroups {
                row_group_y.insert(name.clone(), (fh - td1, fh - td0));
            }
        }
    }

    // Build monotone piecewise-linear Y anchors for instance rows with child
    // boundaries so every distinct Y feature level keeps at least
    // `CHILD_FEATURE_GAP_Y` spacing and shares exact Y with `pin_anchored_track`.
    let mut row_y_anchors: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
    for (rname, levels) in &row_child_y_levels {
        let Some(&(ry0, ry1)) = band_y.get(rname) else {
            continue;
        };
        if levels.len() < 2 {
            continue;
        }
        let n = levels.len();
        let min_y = levels[0];
        let max_y = levels[n - 1];
        let phys_span = (max_y - min_y).max(1.0);
        let log_span = (ry1 - ry0).max(1.0);
        // Blend proportional position with uniform minimum spacing so distinct
        // levels never collapse while preserving visual proportions.
        let mut ys: Vec<f64> = Vec::with_capacity(n);
        let step_floor = (log_span / (n - 1) as f64).clamp(1.0, CHILD_FEATURE_GAP_Y);
        for (i, &py) in levels.iter().enumerate() {
            let prop_y = ry0 + ((py - min_y) / phys_span) * log_span;
            let ly = if i == 0 {
                ry0
            } else if i + 1 == n {
                ry1
            } else {
                let lo_cap = ys[i - 1] + step_floor;
                let hi_cap = ry1 - ((n - 1 - i) as f64) * step_floor;
                prop_y.clamp(lo_cap, hi_cap.max(lo_cap))
            };
            ys.push(ly);
        }
        row_y_anchors.insert(rname.clone(), levels.iter().copied().zip(ys).collect());
    }

    // Build horizontal promise key lookup and collect parent-promised
    // horizontal axis coincidences (`align_links`, horizontal `line_at`).
    let mut promised_y_key_map: BTreeMap<String, (String, f64)> = BTreeMap::new();
    for ch in *children {
        for f in &ch.features {
            if f.is_horizontal_landmark
                && let Some(qnm) = f.landmark_qnm
            {
                promised_y_key_map.insert(
                    format!("child.{}:lm:{}", ch.instance, f.landmark),
                    (ch.row.clone(), qnm as f64 / 4.0),
                );
            } else if !f.is_vertical_landmark && !f.is_horizontal_landmark {
                promised_y_key_map.insert(
                    format!("child.{}:pin:{}:{}", ch.instance, f.port, f.pin_key),
                    (ch.row.clone(), (f.rect_nm[1] + f.rect_nm[3]) as f64 * 0.5),
                );
            }
        }
    }
    let mut child_promised_landmarks: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut child_promised_pairs: Vec<(String, String, String)> = Vec::new();
    let mut seen_h_pairs: BTreeSet<(String, String)> = BTreeSet::new();
    for ch in *children {
        for p in &ch.promised_axes {
            if p.axis != "horizontal" {
                continue;
            }
            record_promised_h_landmark(&p.first, &mut child_promised_landmarks);
            record_promised_h_landmark(&p.second, &mut child_promised_landmarks);
            let canonical = if p.first <= p.second {
                (p.first.clone(), p.second.clone())
            } else {
                (p.second.clone(), p.first.clone())
            };
            if seen_h_pairs.insert(canonical)
                && promised_y_key_map.contains_key(&p.first)
                && promised_y_key_map.contains_key(&p.second)
            {
                child_promised_pairs.push((p.first.clone(), p.second.clone(), p.reason.clone()));
            }
        }
    }

    let mut placement = YPlacement {
        band_y,
        row_group_y,
        frame_y_bounds,
        row_y_anchors,
        child_promised_landmarks,
        child_promised_pairs,
        promised_y_key_map,
        free_y: BTreeMap::new(),
        grown: BTreeSet::new(),
        conflicts: Vec::new(),
    };

    // Shift multi-frame columns vertically when horizontal alignment promises
    // equate features across distinct frames, then normalize back to y >= 0.
    if !placement.child_promised_pairs.is_empty() && frame_order.len() > 1 {
        let mut row_to_frame: BTreeMap<&str, &str> = BTreeMap::new();
        for (fn_key, _, f_rows) in frame_order {
            for r in f_rows {
                row_to_frame.insert(r.as_str(), fn_key.as_str());
            }
        }
        let mut frame_adj: BTreeMap<&str, Vec<(&str, f64)>> = BTreeMap::new();
        for (a, b, _) in &placement.child_promised_pairs {
            let Some((row_a, py_a)) = placement.promised_y_key_map.get(a) else {
                continue;
            };
            let Some((row_b, py_b)) = placement.promised_y_key_map.get(b) else {
                continue;
            };
            let Some(&fa) = row_to_frame.get(row_a.as_str()) else {
                continue;
            };
            let Some(&fb) = row_to_frame.get(row_b.as_str()) else {
                continue;
            };
            if fa != fb {
                let ly_a = placement.y_in_row(input, row_a, *py_a);
                let ly_b = placement.y_in_row(input, row_b, *py_b);
                let delta = ly_a - ly_b;
                frame_adj.entry(fa).or_default().push((fb, delta));
                frame_adj.entry(fb).or_default().push((fa, -delta));
            }
        }
        if !frame_adj.is_empty() {
            let mut frame_shift: BTreeMap<&str, f64> = BTreeMap::new();
            let mut queue: VecDeque<&str> = VecDeque::new();
            for (fn_key, _, _) in frame_order {
                if frame_shift.contains_key(fn_key.as_str()) {
                    continue;
                }
                frame_shift.insert(fn_key.as_str(), 0.0);
                queue.push_back(fn_key.as_str());
                while let Some(cur) = queue.pop_front() {
                    let cur_shift = frame_shift[cur];
                    if let Some(edges) = frame_adj.get(cur) {
                        for &(nxt, delta) in edges {
                            if !frame_shift.contains_key(nxt) {
                                frame_shift.insert(nxt, cur_shift + delta);
                                queue.push_back(nxt);
                            }
                        }
                    }
                }
            }
            let min_shift = frame_shift.values().copied().fold(f64::INFINITY, f64::min);
            if min_shift.is_finite() {
                for shift in frame_shift.values_mut() {
                    *shift -= min_shift;
                }
            }
            for (fn_key, _, f_rows) in frame_order {
                let shift = frame_shift.get(fn_key.as_str()).copied().unwrap_or(0.0);
                if shift.abs() <= 1e-9 {
                    continue;
                }
                if let Some(b) = placement.frame_y_bounds.get_mut(fn_key) {
                    b.0 += shift;
                    b.1 += shift;
                }
                if let Some(lboxes) = frame_local_td.get(fn_key) {
                    for name in lboxes.keys() {
                        if let Some(by) = placement.band_y.get_mut(name) {
                            by.0 += shift;
                            by.1 += shift;
                        }
                    }
                }
                if let Some(lgroups) = frame_group_td.get(fn_key) {
                    for name in lgroups.keys() {
                        if let Some(gy) = placement.row_group_y.get_mut(name) {
                            gy.0 += shift;
                            gy.1 += shift;
                        }
                    }
                }
                for rname in f_rows {
                    if let Some(anc) = placement.row_y_anchors.get_mut(rname) {
                        for (_, ly) in anc.iter_mut() {
                            *ly += shift;
                        }
                    }
                }
            }
        }
    }

    let abut = |upper: &str, lower: &str| {
        let is_cells = |row: &str| row_kinds.get(row) == Some(&RowKind::Instances);
        is_cells(upper) && is_cells(lower)
    };
    let stacks: Vec<Stack> = (frame_order.iter())
        .filter_map(|(key, _, _)| Some((key, frame_stacks.get(key)?, &frame_local_td[key])))
        .map(|(key, st, boxes)| {
            let line = |(i, (kind, name)): (usize, &(char, String))| {
                let (top, bottom) = boxes[name];
                let of_row = owner_of(*kind, name);
                let joined = i.checked_sub(1).is_some_and(|i| {
                    let (above, upper) = &st[i];
                    of_row.is_some() && of_row == owner_of(*above, upper)
                        || (*kind, *above) == ('r', 'r') && abut(upper, name)
                });
                Line {
                    name: name.clone(),
                    top,
                    bottom,
                    is_row: matches!(kind, 'r' | 'R'),
                    of_row,
                    joined,
                }
            };
            Stack {
                frame: key.clone(),
                height: frame_heights[key],
                lines: st.iter().enumerate().map(line).collect(),
            }
        })
        .collect();
    let room = Room {
        gap: if dense_y { 2.0 } else { 3.0 },
        height: track_h,
    };
    (placement, stacks, room)
}
