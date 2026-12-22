// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The refusal of image rows of unequal heights whose equal gaps contradict
//! their statement's paired pins ([`Expander::check_image_heights`]): the
//! image bands that equal gaps chain together ([`Chain`]), and the heights at
//! which their pins let the statement's axis stand ([`PinHeights`]).

use std::collections::{BTreeMap, BTreeSet};

use graph_rust_proto::ledare::routing::{Correspondence, Segment, correspondence::Axis, node};
use placed_rust_proto::ledare::rows::{Row, Rows};
use stick_frontend::Span;
use stick_frontend::variant::{Id, Symmetry};

use super::super::classes::{Classes, Shared};
use super::super::written;
use super::Expander;
use crate::gaps;

/// The heights between two, both among them; none where `lo` is above `hi`.
#[derive(Clone, Copy)]
struct Interval {
    lo: i128,
    hi: i128,
}

/// The placed rows, by their indices, as the check reads them.
struct PlacedRows<'r> {
    rows: &'r [Row],
    /// Each row's index by its name.
    at: BTreeMap<&'r str, usize>,
    /// The adjacent rows of each frame, the upper first.
    adjacent: BTreeSet<(usize, usize)>,
    /// The rows that `head_cuts` places again ([`Expander::recut_rows`]).
    recut: BTreeSet<usize>,
}

/// A native pin's terminal as placed: its row, its rectangle's bottom and
/// top, and its layer.
struct Terminal<'r> {
    row: usize,
    y: (i64, i64),
    layer: &'r str,
}

/// Where the graph's native pins let what is level with them stand.
struct PinHeights<'r> {
    /// Each native pin's terminal, by its name in the placed rows.
    terminals: BTreeMap<&'r str, Terminal<'r>>,
    /// Each pin node's native pin.
    source: BTreeMap<&'r str, &'r str>,
    /// The nodes that are level with a pin, in classes of one height.
    levels: Classes,
    /// Of each class, by the row of its pins, the heights at which they let
    /// it stand, from the row's origin.
    windows: BTreeMap<String, BTreeMap<usize, Interval>>,
}

/// Two bands that a statement makes each other's images: their places among
/// the frame's, the upper's first, and their placed rows.
#[derive(Clone, Copy)]
struct BandPair {
    upper: usize,
    lower: usize,
    top: usize,
    bottom: usize,
}

/// A maximal run of image band pairs, outer to inner, each linked to the next
/// by two gaps that are held equal.
struct Chain<'c> {
    rows: &'c PlacedRows<'c>,
    pairs: &'c [BandPair],
    /// Of each pair, how far the sum of its rows' origins stands above the
    /// innermost pair's.
    shift: Vec<i128>,
    /// The sum, over the pairs before each, of how much taller the upper row
    /// is than the lower.
    prefix_diff: Vec<i128>,
    /// How many of the pairs before each hold a row that `head_cuts` places
    /// again.
    prefix_recut: Vec<usize>,
}

/// Two pairs of a chain that can't share a mirror height, and which way they
/// miss it: 1 where the outer pair's lies above the inner's, else -1.
#[derive(Clone, Copy)]
struct Contradiction {
    outer: usize,
    inner: usize,
    dir: i128,
}

/// Two rows, the lesser index first.
fn unordered(a: usize, b: usize) -> (usize, usize) {
    if a <= b { (a, b) } else { (b, a) }
}

impl Interval {
    fn is_empty(self) -> bool {
        self.lo > self.hi
    }

    /// Narrows what `found` holds at `key`, or everything where it holds
    /// nothing there, to this.
    fn narrow<K: Ord>(self, found: &mut BTreeMap<K, Interval>, key: K) {
        found
            .entry(key)
            .and_modify(|cur| {
                cur.lo = cur.lo.max(self.lo);
                cur.hi = cur.hi.min(self.hi);
            })
            .or_insert(self);
    }
}

impl PlacedRows<'_> {
    /// Row-local envelope bottom (`e0`) and top (`e1`).
    fn envelope(&self, row: usize) -> Option<(i128, i128)> {
        let row = &self.rows[row];
        let env = row.envelope.as_option()?;
        let off = i128::from(row.offset);
        Some((i128::from(env.y0) - off, i128::from(env.y1) - off))
    }

    /// The height of a row that has an envelope, as every band pair's do.
    fn height(&self, row: usize) -> i128 {
        let (e0, e1) = self.envelope(row).expect("checked envelope");
        e1 - e0
    }

    /// How much taller the upper row of `pair` is than the lower.
    fn taller(&self, pair: &BandPair) -> i128 {
        self.height(pair.top) - self.height(pair.bottom)
    }

    /// Partitions `pairs` into maximal runs where consecutive band pairs are
    /// linked by a distinct pair of adjacent gaps held equal by `Alike`.
    fn linked_runs<'p>(&self, pairs: &'p [BandPair]) -> impl Iterator<Item = &'p [BandPair]> {
        pairs.chunk_by(|a, b| {
            let (above, below) = ((a.top, b.top), (b.bottom, a.bottom));
            b.upper == a.upper + 1
                && b.lower + 1 == a.lower
                && self.adjacent.contains(&above)
                && self.adjacent.contains(&below)
                && above != below
        })
    }
}

impl PinHeights<'_> {
    /// The terminal of the pin node `node`.
    fn terminal(&self, node: &str) -> Option<&Terminal<'_>> {
        self.terminals.get(self.source.get(node)?)
    }

    /// By row, the heights at which the pins level with `node` let it stand.
    fn of(&mut self, node: &str) -> Option<&BTreeMap<usize, Interval>> {
        if !self.levels.contains(node) {
            return None;
        }
        self.windows.get(&self.levels.class(node))
    }
}

impl<'c> Chain<'c> {
    fn new(rows: &'c PlacedRows<'c>, pairs: &'c [BandPair]) -> Self {
        // Express `S(t) = $row[r_top(t)] + $row[r_bot(t)]` as
        // `S_ref + shift[t]` with `S_ref = S(run.len() - 1)`:
        //   S(t) - S(t + 1) = (e1(r_top(t+1)) + e0(r_bot(t+1)))
        //                   - (e0(r_top(t))   + e1(r_bot(t))).
        let envelope = |row: usize| rows.envelope(row).expect("checked envelope");
        let mut shift = vec![0i128; pairs.len()];
        for t in (0..pairs.len() - 1).rev() {
            let (e0_top_t, _) = envelope(pairs[t].top);
            let (_, e1_bot_t) = envelope(pairs[t].bottom);
            let (_, e1_top_n) = envelope(pairs[t + 1].top);
            let (e0_bot_n, _) = envelope(pairs[t + 1].bottom);
            shift[t] = shift[t + 1] + (e1_top_n + e0_bot_n) - (e0_top_t + e1_bot_t);
        }
        let mut prefix_diff = vec![0i128; pairs.len() + 1];
        let mut prefix_recut = vec![0usize; pairs.len() + 1];
        for (t, pair) in pairs.iter().enumerate() {
            prefix_diff[t + 1] = prefix_diff[t] + rows.taller(pair);
            let touched =
                usize::from(rows.recut.contains(&pair.top) || rows.recut.contains(&pair.bottom));
            prefix_recut[t + 1] = prefix_recut[t] + touched;
        }
        Self {
            rows,
            pairs,
            shift,
            prefix_diff,
            prefix_recut,
        }
    }

    /// Intervals for `4 * y_axis - 2 * S_ref` per band pair index `t`, as the
    /// paired nodes of `corr`, and its `about` where its y axis isn't free,
    /// bound it, merging bounds at each `t`.
    fn axis_heights(
        &self,
        corr: &Correspondence,
        pins: &mut PinHeights<'_>,
    ) -> BTreeMap<usize, Interval> {
        let pair_to_t: BTreeMap<(usize, usize), usize> = (self.pairs.iter().enumerate())
            .map(|(t, pair)| (unordered(pair.top, pair.bottom), t))
            .collect();
        let mut per_t: BTreeMap<usize, Interval> = BTreeMap::new();
        let free_y = corr.free.iter().any(|a| a.as_known() == Some(Axis::Y));
        if !free_y
            && let Some(about) = corr.about.as_option()
            && let (Some(a), Some(b)) = (pins.terminal(&about.first), pins.terminal(&about.second))
            && let Some(&t) = pair_to_t.get(&unordered(a.row, b.row))
        {
            let twice = |at: &Terminal<'_>| {
                i128::from(at.y.0) + i128::from(at.y.1)
                    - 2 * i128::from(self.rows.rows[at.row].offset)
            };
            let val = twice(a) + twice(b) + 2 * self.shift[t];
            Interval { lo: val, hi: val }.narrow(&mut per_t, t);
        }
        for pair in &corr.pairs {
            let Some(a_wins) = pins.of(&pair.first).cloned() else {
                continue;
            };
            let Some(b_wins) = pins.of(&pair.second) else {
                continue;
            };
            for (&ra, a) in a_wins.iter().filter(|(_, a)| !a.is_empty()) {
                for (&rb, b) in b_wins.iter().filter(|(_, b)| !b.is_empty()) {
                    if let Some(&t) = pair_to_t.get(&unordered(ra, rb)) {
                        let found = Interval {
                            lo: 2 * (a.lo + b.lo + self.shift[t]),
                            hi: 2 * (a.hi + b.hi + self.shift[t]),
                        };
                        found.narrow(&mut per_t, t);
                    }
                }
            }
        }
        per_t
    }

    /// How far the height of an end pair `t` of a contradiction can explain
    /// it. Mirror-oriented endpoints shift in the same direction by at most
    /// `max(0, 2 * dir * (H_top - H_bot))`.
    fn end_explains(&self, t: usize, dir: i128) -> i128 {
        (2 * dir * self.rows.taller(&self.pairs[t])).max(0)
    }

    /// How far the heights of the pairs strictly between the ends of `found`
    /// explain it. Interior rows strictly between `t_outer` and `t_inner`
    /// shift `lo_outer - hi_inner` by `+2 * sum(H_top - H_bot)` and
    /// `lo_inner - hi_outer` by `-2 * sum(H_top - H_bot)`.
    fn interior_explains(&self, found: Contradiction) -> i128 {
        let signed_interior = self.prefix_diff[found.inner] - self.prefix_diff[found.outer + 1];
        2 * found.dir * signed_interior
    }

    /// The contradictions among `per_t`, the axis's heights at each pair: of
    /// the band pairs whose own pin bounds are mutually consistent, the minimal
    /// cross-band spans whose contradiction is explained by unequal image row
    /// heights (checking the signed contribution of intervening rows so
    /// cancelling height differences aren't blamed, and skipping any span whose
    /// row geometry `head_cuts` will re-place).
    fn contradictions(&self, per_t: &BTreeMap<usize, Interval>) -> Vec<Contradiction> {
        let consistent: Vec<(usize, Interval)> = per_t
            .iter()
            .filter(|(_, i)| !i.is_empty())
            .map(|(&t, &i)| (t, i))
            .collect();
        // For each `t_outer`, only the tightest conflicting `t_inner` can be
        // minimal.
        let mut min_right: BTreeMap<usize, Contradiction> = BTreeMap::new();
        for &(t_i, i) in &consistent {
            for &(t_j, j) in &consistent {
                if t_i == t_j || i.lo <= j.hi {
                    continue;
                }
                let excess = i.lo - j.hi;
                let found = Contradiction {
                    outer: t_i.min(t_j),
                    inner: t_i.max(t_j),
                    dir: if t_i < t_j { 1 } else { -1 },
                };
                if self.prefix_recut[found.inner + 1] > self.prefix_recut[found.outer] {
                    continue;
                }
                let max_explained = self.interior_explains(found)
                    + self.end_explains(found.outer, found.dir)
                    + self.end_explains(found.inner, found.dir);
                if max_explained < excess {
                    continue;
                }
                min_right
                    .entry(found.outer)
                    .and_modify(|cur| {
                        if found.inner < cur.inner {
                            *cur = found;
                        }
                    })
                    .or_insert(found);
            }
        }
        // Retain only minimal spans (no strictly contained span with `t_outer <
        // c < d <= t_inner`) in a single reverse sweep.
        let mut minimal: Vec<Contradiction> = Vec::new();
        let mut best_right = usize::MAX;
        for &found in min_right.values().rev() {
            if found.inner < best_right {
                best_right = found.inner;
                minimal.push(found);
            }
        }
        minimal.reverse();
        minimal
    }

    /// The refusal of statement `s` for `found`, with the contributing unequal
    /// rows inside its span; `None` where no row contributes.
    fn refusal(&self, s: &Symmetry, found: Contradiction) -> Option<String> {
        let name = |row: usize| &self.rows.rows[row].name;
        let format_pair = |pair: &BandPair| -> String {
            if pair.top == pair.bottom {
                format!("`{}`", name(pair.top))
            } else {
                format!("`{}`/`{}`", name(pair.top), name(pair.bottom))
            }
        };
        let include_interior = self.interior_explains(found) > 0;
        let rows_text: Vec<String> = (found.outer..=found.inner)
            .filter(|&t| {
                if t == found.outer || t == found.inner {
                    self.end_explains(t, found.dir) > 0
                } else {
                    include_interior && self.rows.taller(&self.pairs[t]) != 0
                }
            })
            .map(|t| {
                let BandPair { top, bottom, .. } = self.pairs[t];
                format!(
                    "`{}` ({} nm) and `{}` ({} nm)",
                    name(top),
                    self.rows.height(top),
                    name(bottom),
                    self.rows.height(bottom),
                )
            })
            .collect();
        if rows_text.is_empty() {
            return None;
        }
        Some(format!(
            "this {} holds image gaps between its bands equal, so {} and {} can't share a mirror \
             height while its image rows differ in height: {}: give them equal heights (for \
             instance by splitting unpaired devices across both halves) or move devices without \
             an image out of them",
            s.kind.word(),
            format_pair(&self.pairs[found.outer]),
            format_pair(&self.pairs[found.inner]),
            rows_text.join(", "),
        ))
    }
}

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
        if rows.rows.len() < 2 {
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
        let placed = self.placed_rows(rows);
        let mut pins = self.pin_heights(rows, &placed);
        let mut refused: Vec<(Span, String)> = Vec::new();
        for &frame in &variant.frames {
            for s in &variant.frame(frame).symmetry {
                if !s.kind.swaps_y() || !self.paired(s) {
                    continue;
                }
                let Some(&corr) = corr_by_span.get(&(s.range.start, s.range.end)) else {
                    continue;
                };
                let pairs = self.band_pairs(frame, s, &placed);
                for run in placed.linked_runs(&pairs).filter(|run| run.len() > 1) {
                    let chain = Chain::new(&placed, run);
                    let heights = chain.axis_heights(corr, &mut pins);
                    let said = (chain.contradictions(&heights).into_iter())
                        .filter_map(|found| chain.refusal(s, found));
                    refused.extend(said.map(|said| (s.range, said)));
                }
            }
        }
        for (range, message) in refused {
            self.fail(range, message);
        }
    }

    /// `rows` as the check reads them: each row's index by its name, and the
    /// adjacent pairs within each frame.
    fn placed_rows<'r>(&self, rows: &'r Rows) -> PlacedRows<'r> {
        let row_frames: Vec<&str> = rows.rows.iter().map(|r| r.frame.as_str()).collect();
        let at: BTreeMap<&str, usize> = rows
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| (r.name.as_str(), i))
            .collect();
        PlacedRows {
            rows: &rows.rows,
            adjacent: row_gaps::adjacent(&row_frames).into_iter().collect(),
            recut: self.recut_rows(rows, &at),
            at,
        }
    }

    /// Rows whose gate heads are named by a `head_cuts` join, by `row_at`, each
    /// row's index by its name: they will be re-placed in `draw/lowering.rs`
    /// once the expansion's single-cut statements are applied, which can change
    /// their envelope height and gate pin windows; the check conservatively
    /// skips any span containing one.
    fn recut_rows(&self, rows: &Rows, row_at: &BTreeMap<&str, usize>) -> BTreeSet<usize> {
        let variant = self.variant;
        let anchor_row = anchor_rows(rows, row_at);
        let mut recut: BTreeSet<usize> = BTreeSet::new();
        for g in written::gate_joins(variant) {
            if g.head_cuts.is_none() {
                continue;
            }
            let band = self.lines.band(g.of.band);
            if let Some(label) = variant.thing(band).label.as_deref()
                && let Some(&row) = row_at.get(label)
            {
                recut.insert(row);
            }
            let heads = self.join_heads.get(&g.range).into_iter().flatten();
            recut.extend(heads.filter_map(|head| anchor_row.get(head.as_str())));
        }
        recut
    }

    /// Where the graph's native pins let what is level with them stand, as
    /// `rows` place them.
    fn pin_heights<'r>(&'r self, rows: &'r Rows, placed: &PlacedRows<'r>) -> PinHeights<'r> {
        let mut pins = PinHeights {
            terminals: terminals(rows, &placed.at),
            source: BTreeMap::new(),
            levels: Classes::default(),
            windows: BTreeMap::new(),
        };
        // Map graph Pin nodes to their source, and Via nodes with `at` to their
        // anchored Pin node.
        let mut via_at: BTreeMap<&str, &str> = BTreeMap::new();
        for n in &self.graph.nodes {
            match &n.kind {
                Some(node::Kind::Pin(p)) => {
                    pins.source.insert(p.name.as_str(), p.source.as_str());
                }
                Some(node::Kind::Via(v)) => {
                    if let Some(at) = v.at.as_deref() {
                        via_at.insert(v.name.as_str(), at);
                    }
                }
                _ => {}
            }
        }
        let halves = self.pin_halves(&pins, &via_at);
        // Propagate guaranteed y-equality across `Via.at` and horizontal
        // `LEFT`/`RIGHT` segments so any node rigidly level with a native pin
        // inherits its row-local y window.
        for &pin in pins.source.keys() {
            pins.levels.add(pin);
        }
        let level_runs = (self.graph.segments.iter())
            .filter(|seg| Shared::Y.along(seg))
            .map(|seg| (seg.start.as_str(), seg.end.as_str()));
        for (a, b) in via_at.iter().map(|(&v, &p)| (v, p)).chain(level_runs) {
            pins.levels.add(a);
            pins.levels.add(b);
            pins.levels.unite(a, b);
        }
        // For each y-equivalence class, store the intersected row-local
        // `[lo, hi]` y-window per row index. Skip individual pins whose own
        // shrunk window is already empty (so pin-too-narrow errors stay theirs).
        for (&pin, &source) in &pins.source {
            let Some(terminal) = pins.terminals.get(source) else {
                continue;
            };
            let half = halves.get(pin).copied().unwrap_or(0);
            let offset = i128::from(placed.rows[terminal.row].offset);
            let window = Interval {
                lo: i128::from(terminal.y.0) + half - offset,
                hi: i128::from(terminal.y.1) - half - offset,
            };
            if window.is_empty() {
                continue;
            }
            let class = pins.windows.entry(pins.levels.class(pin)).or_default();
            window.narrow(class, terminal.row);
        }
        pins
    }

    /// Minimum guaranteed y half-pad on each Pin node's native layer,
    /// matching `graph_footprints::wires::segment_footprints` (`placing::wide`) and
    /// `PdkLayers.pads` (1-cut minimum pad side), of the segments that end at
    /// it, or at a via on it by `via_at`, and of those vias.
    fn pin_halves<'r>(
        &'r self,
        pins: &PinHeights<'r>,
        via_at: &BTreeMap<&'r str, &'r str>,
    ) -> BTreeMap<&'r str, i128> {
        let on_layer = |pin: &str, layer: &str| {
            pins.terminal(pin)
                .is_some_and(|terminal| terminal.layer == layer)
        };
        let mut halves: BTreeMap<&str, i128> = BTreeMap::new();
        let mut keep = |pin: &'r str, half: i128| {
            let entry = halves.entry(pin).or_insert(0);
            *entry = (*entry).max(half);
        };
        for seg in &self.graph.segments {
            for end in [seg.start.as_str(), seg.end.as_str()] {
                let pin = if pins.source.contains_key(end) {
                    Some(end)
                } else {
                    via_at.get(end).copied()
                };
                if let Some(pin) = pin
                    && on_layer(pin, &seg.layer)
                {
                    keep(pin, self.segment_half(seg));
                }
            }
        }
        for n in &self.graph.nodes {
            if let Some(node::Kind::Via(v)) = &n.kind
                && let Some(pin) = v.at.as_deref()
                && on_layer(pin, &v.bottom)
                && let Some(&(side, end)) = self.pdk.pads.get(v.bottom.as_str())
            {
                keep(pin, i128::from(side.min(end)).max(0) / 2);
            }
        }
        halves
    }

    /// Half the width that the drawing gives `seg` at the least, on the grid.
    fn segment_half(&self, seg: &Segment) -> i128 {
        let raw = if seg.width > 0 {
            seg.width
        } else {
            (self.pdk.min_widths.get(seg.layer.as_str()).copied()).unwrap_or(0)
        };
        if raw <= 0 {
            return 0;
        }
        let raw = i128::from(raw);
        let grid = i128::from(self.pdk.grid);
        let wide = if grid > 0 {
            let step = 2 * grid;
            ((raw + step - 1) / step) * step
        } else {
            raw
        };
        wide / 2
    }

    /// Image band pairs `(k, k')` of `s`, a statement of `frame`, with
    /// `k <= k'`, ordered outer to inner, that have placed rows with
    /// envelopes.
    fn band_pairs(&self, frame: Id, s: &Symmetry, placed: &PlacedRows<'_>) -> Vec<BandPair> {
        let variant = self.variant;
        let bands = gaps::bands(variant, frame);
        let place: BTreeMap<Id, usize> = bands.iter().enumerate().map(|(k, &b)| (b, k)).collect();
        let row_of_band = |k: usize| -> Option<usize> {
            let label = variant.thing(bands[k]).label.as_deref()?;
            let row = placed.at.get(label).copied()?;
            placed.envelope(row).map(|_| row)
        };
        let mut image: BTreeMap<Id, Id> = BTreeMap::new();
        for &(a, b) in &s.judged.lines {
            image.insert(a, b);
            image.insert(b, a);
        }
        (bands.iter().enumerate())
            .filter_map(|(upper, band)| {
                let &lower = place.get(image.get(band)?)?;
                (upper <= lower).then_some(())?;
                Some(BandPair {
                    upper,
                    lower,
                    top: row_of_band(upper)?,
                    bottom: row_of_band(lower)?,
                })
            })
            .collect()
    }
}

/// The placed row of each native pin that `rows` anchor, by `row_at`, each
/// row's index by its name.
fn anchor_rows<'r>(rows: &'r Rows, row_at: &BTreeMap<&str, usize>) -> BTreeMap<&'r str, usize> {
    rows.anchors
        .iter()
        .filter_map(|a| Some((a.name.as_str(), *row_at.get(a.row.as_str())?)))
        .collect()
}

/// Maps each native pin source name to its placed row index, terminal
/// rectangle and layer (reading `Rows.pins`/`Rows.anchors`, with a
/// fallback to each row's contacts and rail for synthetic rows).
fn terminals<'r>(
    rows: &'r Rows,
    row_at: &BTreeMap<&str, usize>,
) -> BTreeMap<&'r str, Terminal<'r>> {
    let anchor_row = anchor_rows(rows, row_at);
    let mut found: BTreeMap<&str, Terminal<'_>> = BTreeMap::new();
    for pin in &rows.pins {
        if let (Some(&row), Some(shape)) =
            (anchor_row.get(pin.name.as_str()), pin.shape.as_option())
            && let Some(rect) = shape.rect.as_option()
        {
            let y = (rect.y0, rect.y1);
            let layer = shape.layer.as_str();
            found.insert(pin.name.as_str(), Terminal { row, y, layer });
        }
    }
    for (row, placed) in rows.rows.iter().enumerate() {
        for c in placed.contacts.iter().chain(placed.rail.as_option()) {
            if !found.contains_key(c.name.as_str())
                && let Some(shape) = c.shape.as_option()
                && let Some(rect) = shape.rect.as_option()
            {
                let y = (rect.y0, rect.y1);
                let layer = shape.layer.as_str();
                found.insert(c.name.as_str(), Terminal { row, y, layer });
            }
        }
    }
    found
}

#[cfg(test)]
#[path = "image_heights_tests.rs"]
mod tests;
