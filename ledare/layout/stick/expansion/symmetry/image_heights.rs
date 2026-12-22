// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The refusal of image rows of unequal heights whose equal gaps contradict
//! their statement's paired pins.

use std::collections::{BTreeMap, BTreeSet};

use graph_rust_proto::ledare::routing::{
    Correspondence, correspondence::Axis, node, segment::Direction as SegmentDir,
};
use placed_rust_proto::ledare::rows::Rows;
use stick_frontend::Span;
use stick_frontend::variant::Id;

use super::super::written;
use super::Expander;
use crate::gaps;

impl Expander<'_> {
    /// Refuses each `mirror_y` or `half_turn` statement whose derived equal
    /// gaps (`Alike`) make its paired native pins (and `about`, when its y
    /// axis isn't free) contradictory because image bands between or at them
    /// differ in envelope height.
    ///
    /// Along any contiguous chain of image band pairs `(r_top(t), r_bot(t))`
    /// linked by equal adjacent gaps, the lowering holds
    /// `gap(r_top(t), r_top(t + 1)) == gap(r_bot(t + 1), r_bot(t))`, which
    /// fixes `$row[r_top(t)] + $row[r_bot(t)]` across the chain up to one
    /// shared reference offset. Every paired native pin window (shrunk by the
    /// guaranteed minimum half-width of any segment or via pad landing on it)
    /// and a fixed `about` then project onto intervals for `4 * y_axis`
    /// relative to that reference; disjoint intervals at two different band
    /// pairs that are explained by unequal image row heights cannot hold at
    /// any gap widths.
    pub(in crate::expand) fn check_image_heights(&mut self, rows: &Rows) {
        let placed = &rows.rows;
        if placed.len() < 2 {
            return;
        }
        let variant = self.variant;
        let has_swapping = variant.frames.iter().any(|&frame| {
            variant
                .frame(frame)
                .symmetry
                .iter()
                .any(|s| s.kind.swaps_y() && self.paired(s))
        });
        if !has_swapping {
            return;
        }

        // Map each correspondence provenance span to its emitted Correspondence.
        let corr_by_span: BTreeMap<(u32, u32), &Correspondence> = self
            .correspondences
            .iter()
            .zip(&self.graph.correspondences)
            .map(|(orig, corr)| ((orig.start, orig.end), corr))
            .collect();

        // Map each placed row name to its index, and collect adjacent pairs
        // within each frame.
        let row_frames: Vec<&str> = placed.iter().map(|r| r.frame.as_str()).collect();
        let adjacent: BTreeSet<(usize, usize)> =
            row_gaps::adjacent(&row_frames).into_iter().collect();
        let row_at: BTreeMap<&str, usize> = placed
            .iter()
            .enumerate()
            .map(|(i, r)| (r.name.as_str(), i))
            .collect();

        // Map each native pin source name to its placed row index, terminal
        // rectangle and layer (reading `Rows.pins`/`Rows.anchors`, with a
        // fallback to each row's contacts and rail for synthetic rows).
        let anchor_row: BTreeMap<&str, usize> = rows
            .anchors
            .iter()
            .filter_map(|a| Some((a.name.as_str(), *row_at.get(a.row.as_str())?)))
            .collect();

        // Rows whose gate heads are named by a `head_cuts` join will be
        // re-placed in `draw/lowering.rs` once the expansion's single-cut
        // statements are applied, which can change their envelope height and
        // gate pin windows; conservatively skip any span containing one.
        let mut head_cut_rows: BTreeSet<usize> = BTreeSet::new();
        for g in written::gate_joins(variant) {
            if g.head_cuts.is_none() {
                continue;
            }
            let band = self.lines.band(g.of.band);
            if let Some(label) = variant.thing(band).label.as_deref()
                && let Some(&r_idx) = row_at.get(label)
            {
                head_cut_rows.insert(r_idx);
            }
            for head in self.join_heads.get(&g.range).into_iter().flatten() {
                if let Some(&r_idx) = anchor_row.get(head.as_str()) {
                    head_cut_rows.insert(r_idx);
                }
            }
        }
        let mut pin_terminal: BTreeMap<&str, (usize, (i64, i64), &str)> = BTreeMap::new();
        for pin in &rows.pins {
            if let (Some(&r_idx), Some(shape)) =
                (anchor_row.get(pin.name.as_str()), pin.shape.as_option())
                && let Some(rect) = shape.rect.as_option()
            {
                pin_terminal.insert(
                    pin.name.as_str(),
                    (r_idx, (rect.y0, rect.y1), shape.layer.as_str()),
                );
            }
        }
        for (r_idx, row) in placed.iter().enumerate() {
            for c in row.contacts.iter().chain(row.rail.as_option()) {
                if !pin_terminal.contains_key(c.name.as_str())
                    && let Some(shape) = c.shape.as_option()
                    && let Some(rect) = shape.rect.as_option()
                {
                    pin_terminal.insert(
                        c.name.as_str(),
                        (r_idx, (rect.y0, rect.y1), shape.layer.as_str()),
                    );
                }
            }
        }

        // Map graph Pin nodes to their source, and Via nodes with `at` to their
        // anchored Pin node.
        let mut pin_source: BTreeMap<&str, &str> = BTreeMap::new();
        let mut via_at: BTreeMap<&str, &str> = BTreeMap::new();
        for n in &self.graph.nodes {
            match &n.kind {
                Some(node::Kind::Pin(p)) => {
                    pin_source.insert(p.name.as_str(), p.source.as_str());
                }
                Some(node::Kind::Via(v)) => {
                    if let Some(at) = v.at.as_deref() {
                        via_at.insert(v.name.as_str(), at);
                    }
                }
                _ => {}
            }
        }

        // Minimum guaranteed y half-pad on each Pin node's native layer,
        // matching `graph_footprints::segment_footprints` (`placing::wide`) and
        // `PdkLayers.pads` (1-cut minimum pad side).
        let grid = i128::from(self.pdk.grid);
        let seg_half = |layer: &str, seg_width: i64| -> i128 {
            let raw = if seg_width > 0 {
                seg_width
            } else {
                self.pdk.min_widths.get(layer).copied().unwrap_or(0)
            };
            if raw <= 0 {
                return 0;
            }
            let raw = i128::from(raw);
            let wide = if grid > 0 {
                let step = 2 * grid;
                ((raw + step - 1) / step) * step
            } else {
                raw
            };
            wide / 2
        };
        let mut pin_half: BTreeMap<&str, i128> = BTreeMap::new();
        for seg in &self.graph.segments {
            for end in [seg.start.as_str(), seg.end.as_str()] {
                let pin_name = if pin_source.contains_key(end) {
                    Some(end)
                } else {
                    via_at.get(end).copied()
                };
                if let Some(pin_name) = pin_name
                    && let Some(&source) = pin_source.get(pin_name)
                    && let Some(&(_, _, layer)) = pin_terminal.get(source)
                    && layer == seg.layer
                {
                    let half = seg_half(&seg.layer, seg.width);
                    let entry = pin_half.entry(pin_name).or_insert(0);
                    *entry = (*entry).max(half);
                }
            }
        }
        for n in &self.graph.nodes {
            if let Some(node::Kind::Via(v)) = &n.kind
                && let Some(pin_name) = v.at.as_deref()
                && let Some(&source) = pin_source.get(pin_name)
                && let Some(&(_, _, layer)) = pin_terminal.get(source)
                && layer == v.bottom
                && let Some(&(side, end)) = self.pdk.pads.get(v.bottom.as_str())
            {
                let half = i128::from(side.min(end)).max(0) / 2;
                let entry = pin_half.entry(pin_name).or_insert(0);
                *entry = (*entry).max(half);
            }
        }

        // Propagate guaranteed y-equality across `Via.at` and horizontal
        // `LEFT`/`RIGHT` segments so any node rigidly level with a native pin
        // inherits its row-local y window.
        let mut parent: BTreeMap<&str, &str> = BTreeMap::new();
        for &p in pin_source.keys() {
            parent.insert(p, p);
        }
        for (&v, &p) in &via_at {
            parent.entry(v).or_insert(v);
            parent.entry(p).or_insert(p);
        }
        for seg in &self.graph.segments {
            if matches!(
                seg.direction.as_known(),
                Some(SegmentDir::LEFT | SegmentDir::RIGHT)
            ) {
                parent
                    .entry(seg.start.as_str())
                    .or_insert(seg.start.as_str());
                parent.entry(seg.end.as_str()).or_insert(seg.end.as_str());
            }
        }
        fn find_str<'a>(parent: &mut BTreeMap<&'a str, &'a str>, mut cur: &'a str) -> &'a str {
            let mut trail = Vec::new();
            while let Some(&p) = parent.get(cur) {
                if p == cur {
                    break;
                }
                trail.push(cur);
                cur = p;
            }
            for node in trail {
                parent.insert(node, cur);
            }
            cur
        }
        fn unite_str<'a>(parent: &mut BTreeMap<&'a str, &'a str>, a: &'a str, b: &'a str) {
            let (ra, rb) = (find_str(parent, a), find_str(parent, b));
            if ra != rb {
                let (root, merged) = if ra <= rb { (ra, rb) } else { (rb, ra) };
                parent.insert(merged, root);
            }
        }
        for (&v, &p) in &via_at {
            unite_str(&mut parent, v, p);
        }
        for seg in &self.graph.segments {
            if matches!(
                seg.direction.as_known(),
                Some(SegmentDir::LEFT | SegmentDir::RIGHT)
            ) {
                unite_str(&mut parent, seg.start.as_str(), seg.end.as_str());
            }
        }

        // For each y-equivalence class, store the intersected row-local
        // `[lo, hi]` y-window per row index. Skip individual pins whose own
        // shrunk window is already empty (so pin-too-narrow errors stay theirs).
        let mut class_windows: BTreeMap<&str, BTreeMap<usize, (i128, i128)>> = BTreeMap::new();
        for (&pin_name, &source) in &pin_source {
            let Some(&(r_idx, (y0, y1), _)) = pin_terminal.get(source) else {
                continue;
            };
            let half = pin_half.get(pin_name).copied().unwrap_or(0);
            let offset = i128::from(placed[r_idx].offset);
            let lo = i128::from(y0) + half - offset;
            let hi = i128::from(y1) - half - offset;
            if lo > hi {
                continue;
            }
            let root = find_str(&mut parent, pin_name);
            class_windows
                .entry(root)
                .or_default()
                .entry(r_idx)
                .and_modify(|(cur_lo, cur_hi)| {
                    *cur_lo = (*cur_lo).max(lo);
                    *cur_hi = (*cur_hi).min(hi);
                })
                .or_insert((lo, hi));
        }

        // Row-local envelope bottom (`e0`) and top (`e1`).
        let envelope_of = |r_idx: usize| -> Option<(i128, i128)> {
            let row = &placed[r_idx];
            let env = row.envelope.as_option()?;
            let off = i128::from(row.offset);
            Some((i128::from(env.y0) - off, i128::from(env.y1) - off))
        };

        let mut refused: Vec<(Span, String)> = Vec::new();
        for &frame in &variant.frames {
            let bands = gaps::bands(variant, frame);
            let place: BTreeMap<Id, usize> =
                bands.iter().enumerate().map(|(k, &b)| (b, k)).collect();
            let row_of_band = |k: usize| -> Option<usize> {
                let label = variant.thing(bands[k]).label.as_deref()?;
                row_at.get(label).copied()
            };

            for s in &variant.frame(frame).symmetry {
                if !s.kind.swaps_y() || !self.paired(s) {
                    continue;
                }
                let Some(&corr) = corr_by_span.get(&(s.range.start, s.range.end)) else {
                    continue;
                };
                let mut image: BTreeMap<Id, Id> = BTreeMap::new();
                for &(a, b) in &s.judged.lines {
                    image.insert(a, b);
                    image.insert(b, a);
                }
                // Image band pairs `(k, k')` with `k <= k'`, ordered outer to
                // inner, that have placed rows with envelopes.
                let mut pairs: Vec<(usize, usize, usize, usize)> = Vec::new();
                for (k, &band) in bands.iter().enumerate() {
                    let Some(&k_img) = image.get(&band).and_then(|img| place.get(img)) else {
                        continue;
                    };
                    if k > k_img {
                        continue;
                    }
                    let (Some(r_top), Some(r_bot)) = (row_of_band(k), row_of_band(k_img)) else {
                        continue;
                    };
                    if envelope_of(r_top).is_none() || envelope_of(r_bot).is_none() {
                        continue;
                    }
                    pairs.push((k, k_img, r_top, r_bot));
                }
                if pairs.len() < 2 {
                    continue;
                }

                // Partition into maximal runs where consecutive band pairs are
                // linked by a distinct pair of adjacent gaps held equal by
                // `Alike`.
                let mut run_start = 0;
                while run_start < pairs.len() {
                    let mut run_end = run_start + 1;
                    while run_end < pairs.len() {
                        let (k0, k0_img, r0_top, r0_bot) = pairs[run_end - 1];
                        let (k1, k1_img, r1_top, r1_bot) = pairs[run_end];
                        let linked = k1 == k0 + 1
                            && k1_img + 1 == k0_img
                            && adjacent.contains(&(r0_top, r1_top))
                            && adjacent.contains(&(r1_bot, r0_bot))
                            && (r0_top, r1_top) != (r1_bot, r0_bot);
                        if !linked {
                            break;
                        }
                        run_end += 1;
                    }
                    let run = &pairs[run_start..run_end];
                    run_start = run_end;
                    if run.len() < 2 {
                        continue;
                    }

                    // Express `S(t) = $row[r_top(t)] + $row[r_bot(t)]` as
                    // `S_ref + shift[t]` with `S_ref = S(run.len() - 1)`:
                    //   S(t) - S(t + 1) = (e1(r_top(t+1)) + e0(r_bot(t+1)))
                    //                   - (e0(r_top(t))   + e1(r_bot(t))).
                    let mut shift = vec![0i128; run.len()];
                    for t in (0..run.len() - 1).rev() {
                        let (_, _, r_top_t, r_bot_t) = run[t];
                        let (_, _, r_top_n, r_bot_n) = run[t + 1];
                        let (e0_top_t, _) = envelope_of(r_top_t).expect("checked envelope");
                        let (_, e1_bot_t) = envelope_of(r_bot_t).expect("checked envelope");
                        let (_, e1_top_n) = envelope_of(r_top_n).expect("checked envelope");
                        let (e0_bot_n, _) = envelope_of(r_bot_n).expect("checked envelope");
                        shift[t] = shift[t + 1] + (e1_top_n + e0_bot_n) - (e0_top_t + e1_bot_t);
                    }

                    let mut pair_to_t: BTreeMap<(usize, usize), usize> = BTreeMap::new();
                    for (t, &(_, _, r_top, r_bot)) in run.iter().enumerate() {
                        let key = if r_top <= r_bot {
                            (r_top, r_bot)
                        } else {
                            (r_bot, r_top)
                        };
                        pair_to_t.insert(key, t);
                    }

                    // Collect intervals for `4 * y_axis - 2 * S_ref` per band
                    // pair index `t`, merging bounds at each `t`.
                    let mut per_t: BTreeMap<usize, (i128, i128)> = BTreeMap::new();
                    let mut record = |t: usize, lo: i128, hi: i128| {
                        per_t
                            .entry(t)
                            .and_modify(|(cur_lo, cur_hi)| {
                                *cur_lo = (*cur_lo).max(lo);
                                *cur_hi = (*cur_hi).min(hi);
                            })
                            .or_insert((lo, hi));
                    };

                    let free_y = corr.free.iter().any(|a| a.as_known() == Some(Axis::Y));
                    if !free_y
                        && let Some(about) = corr.about.as_option()
                        && let (Some(&sa), Some(&sb)) = (
                            pin_source.get(about.first.as_str()),
                            pin_source.get(about.second.as_str()),
                        )
                        && let (Some(&(ra, (ay0, ay1), _)), Some(&(rb, (by0, by1), _))) =
                            (pin_terminal.get(sa), pin_terminal.get(sb))
                    {
                        let key = if ra <= rb { (ra, rb) } else { (rb, ra) };
                        if let Some(&t) = pair_to_t.get(&key) {
                            let val = (i128::from(ay0) + i128::from(ay1))
                                + (i128::from(by0) + i128::from(by1))
                                - 2 * i128::from(placed[ra].offset)
                                - 2 * i128::from(placed[rb].offset)
                                + 2 * shift[t];
                            record(t, val, val);
                        }
                    }

                    for pair in &corr.pairs {
                        let a_root = parent
                            .contains_key(pair.first.as_str())
                            .then(|| find_str(&mut parent, pair.first.as_str()));
                        let b_root = parent
                            .contains_key(pair.second.as_str())
                            .then(|| find_str(&mut parent, pair.second.as_str()));
                        let (Some(a_root), Some(b_root)) = (a_root, b_root) else {
                            continue;
                        };
                        let (Some(a_wins), Some(b_wins)) =
                            (class_windows.get(a_root), class_windows.get(b_root))
                        else {
                            continue;
                        };
                        for (&ra, &(la, ha)) in a_wins {
                            if la > ha {
                                continue;
                            }
                            for (&rb, &(lb, hb)) in b_wins {
                                if lb > hb {
                                    continue;
                                }
                                let key = if ra <= rb { (ra, rb) } else { (rb, ra) };
                                if let Some(&t) = pair_to_t.get(&key) {
                                    let lo = 2 * (la + lb + shift[t]);
                                    let hi = 2 * (ha + hb + shift[t]);
                                    record(t, lo, hi);
                                }
                            }
                        }
                    }

                    // Keep only band pairs whose own pin bounds are mutually
                    // consistent, then find minimal cross-band spans whose
                    // contradiction is explained by unequal image row heights
                    // (checking the signed contribution of intervening rows so
                    // cancelling height differences aren't blamed, and skipping
                    // any span whose row geometry `head_cuts` will re-place).
                    let consistent: Vec<(usize, i128, i128)> = per_t
                        .into_iter()
                        .filter(|&(_, (lo, hi))| lo <= hi)
                        .map(|(t, (lo, hi))| (t, lo, hi))
                        .collect();
                    let height_of = |r_idx: usize| -> i128 {
                        let (e0, e1) = envelope_of(r_idx).expect("checked envelope");
                        e1 - e0
                    };
                    let mut prefix_diff = vec![0i128; run.len() + 1];
                    let mut prefix_head_cut = vec![0usize; run.len() + 1];
                    for (t, &(_, _, r_top, r_bot)) in run.iter().enumerate() {
                        prefix_diff[t + 1] = prefix_diff[t] + (height_of(r_top) - height_of(r_bot));
                        let touched = usize::from(
                            head_cut_rows.contains(&r_top) || head_cut_rows.contains(&r_bot),
                        );
                        prefix_head_cut[t + 1] = prefix_head_cut[t] + touched;
                    }
                    let endpoint_contrib = |t: usize, dir: i128| -> i128 {
                        let (_, _, r_top, r_bot) = run[t];
                        (2 * dir * (height_of(r_top) - height_of(r_bot))).max(0)
                    };
                    // For each `t_outer`, only the tightest conflicting
                    // `t_inner` can be minimal.
                    let mut min_right: BTreeMap<usize, (usize, i128)> = BTreeMap::new();
                    for &(t_i, lo_i, _) in &consistent {
                        for &(t_j, _, hi_j) in &consistent {
                            if t_i == t_j || lo_i <= hi_j {
                                continue;
                            }
                            let excess = lo_i - hi_j;
                            let (t_outer, t_inner) = (t_i.min(t_j), t_i.max(t_j));
                            if prefix_head_cut[t_inner + 1] > prefix_head_cut[t_outer] {
                                continue;
                            }
                            // Interior rows strictly between `t_outer` and
                            // `t_inner` shift `lo_outer - hi_inner` by
                            // `+2 * sum(H_top - H_bot)` and `lo_inner - hi_outer`
                            // by `-2 * sum(H_top - H_bot)`. Mirror-oriented
                            // endpoints shift in the same direction by at most
                            // `max(0, 2 * dir * (H_top - H_bot))`.
                            let dir: i128 = if t_i < t_j { 1 } else { -1 };
                            let signed_interior = prefix_diff[t_inner] - prefix_diff[t_outer + 1];
                            let interior_contrib = 2 * dir * signed_interior;
                            let max_explained = interior_contrib
                                + endpoint_contrib(t_outer, dir)
                                + endpoint_contrib(t_inner, dir);
                            if max_explained < excess {
                                continue;
                            }
                            min_right
                                .entry(t_outer)
                                .and_modify(|cur| {
                                    if t_inner < cur.0 {
                                        *cur = (t_inner, dir);
                                    }
                                })
                                .or_insert((t_inner, dir));
                        }
                    }

                    // Retain only minimal spans (no strictly contained span
                    // with `t_outer < c < d <= t_inner`) in a single reverse
                    // sweep, then format the contributing unequal rows inside
                    // each span.
                    let mut minimal: Vec<(usize, usize, i128)> = Vec::new();
                    let mut best_right = usize::MAX;
                    for (&t_outer, &(t_inner, dir)) in min_right.iter().rev() {
                        if t_inner < best_right {
                            best_right = t_inner;
                            minimal.push((t_outer, t_inner, dir));
                        }
                    }
                    minimal.reverse();
                    let format_pair = |u: usize, v: usize| -> String {
                        if u == v {
                            format!("`{}`", placed[u].name)
                        } else {
                            format!("`{}`/`{}`", placed[u].name, placed[v].name)
                        }
                    };
                    for (t_outer, t_inner, dir) in minimal {
                        let (_, _, a_top, a_bot) = run[t_outer];
                        let (_, _, b_top, b_bot) = run[t_inner];
                        let include_interior =
                            2 * dir * (prefix_diff[t_inner] - prefix_diff[t_outer + 1]) > 0;
                        let rows_text: Vec<String> = (t_outer..=t_inner)
                            .filter(|&t| {
                                if t == t_outer {
                                    endpoint_contrib(t_outer, dir) > 0
                                } else if t == t_inner {
                                    endpoint_contrib(t_inner, dir) > 0
                                } else {
                                    include_interior && height_of(run[t].2) != height_of(run[t].3)
                                }
                            })
                            .map(|t| {
                                let (_, _, r_top, r_bot) = run[t];
                                format!(
                                    "`{}` ({} nm) and `{}` ({} nm)",
                                    placed[r_top].name,
                                    height_of(r_top),
                                    placed[r_bot].name,
                                    height_of(r_bot),
                                )
                            })
                            .collect();
                        if rows_text.is_empty() {
                            continue;
                        }
                        refused.push((
                            s.range,
                            format!(
                                "this {} holds image gaps between its bands equal, so {} and {} \
                                 can't share a mirror height while its image rows differ in \
                                 height: {}: give them equal heights (for instance by splitting \
                                 unpaired devices across both halves) or move devices without an \
                                 image out of them",
                                s.kind.word(),
                                format_pair(a_top, a_bot),
                                format_pair(b_top, b_bot),
                                rows_text.join(", "),
                            ),
                        ));
                    }
                }
            }
        }

        for (range, message) in refused {
            self.fail(range, message);
        }
    }
}

#[cfg(test)]
#[path = "image_heights_tests.rs"]
mod tests;
