// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The butted taps' check of a finished cell: each of the block's devices
//! at an outer end of a row of its fingers whose source is on its body's
//! net, against a tap butted there, in the sign-off report's findings. The
//! sign-off program runs it on a cell's fingers and taps (signoff/cells,
//! `Cells::butted_taps`); its tests of cells read this package's fixtures
//! (butted_taps_fixtures_test.rs; proposals/done/layout_in_rust.md, step 15j).
//!
//! GF180MCU LU.8 and §14.3.4 item 3 recommend butting the source and
//! substrate contacts to reduce latch-up risk. Ledare checks the places
//! the rows support (`row(..., butted=True)`, ledare/layout/devices/mos.py):
//! the device nearest each outer end, past any dummies. The rows turn it to
//! put its source there where they butt it, whichever of its terminals
//! stands there now; a source between gates, or at a mirrored row's axis,
//! they can't. It holds the block's own devices, the cell's own fingers (of
//! the path ""), as a placed block's rows are its own layout's, which its
//! own sign-off holds. A device is held where its source is on its body's
//! net, by the circuit, and it is at a row's outer end; it falls short
//! where no tap on that net abuts the row's diffusion there. The rows' own
//! check (`techniques::unbutted`, in `finish`) holds a row that states
//! its taps butted to drawing them, so a stated device never falls short
//! here.
//!
//! Its item is the device, by its name, as the well bias names one ("M3").
//! The rule states no figure, so a finding has value, limit and ratio 0,
//! and every one falls short; its `context` says which end and net, its
//! point (`x_um`, `y_um`) where a butted tap would stand at the first, and
//! its `devices` the device, so that the sign-off view can show it. The
//! descriptor's answer says whether it runs: by its rule; a hazard that a
//! deck answers is DRC's, and one that is unchecked the report lists
//! without a finding.
//!
//! A row is a recorded transistor row of the cell (`TransistorRow`, placed in
//! the top cell's frame), matched within the finger's own drawing scope
//! (`Finger.scope` against `RecordedRow.scope`), filtering planned fingers by
//! device and direction before generating spatial candidates so densely
//! overlapping planned records stay sub-quadratic, resolving overlapping
//! `active` boxes within a scope by row plan, and reporting `Error::Ambiguous`
//! (with sorted record boxes) when a channel still matches more than one record
//! in its scope. Any fingers outside recorded rows (as in hand-drawn cells or
//! cells without row records) are clustered by connected diffusion within their
//! scope — built from the scope's drawn active (`"diff"`) shapes together with
//! its fingers' diffusion runs, using a traversal that removes each reached
//! rectangle from the search. When an unrecorded diffusion component's fingers
//! form one clean row (strictly ordered along the row, sharing a common band
//! across it, with no diffusion rectangle crossing any channel outside its
//! across-band), they stand as that row; otherwise `Error::Ambiguous` names the
//! component's devices rather than guessing across branches (`rows`). At each
//! outer end, connected diffusion within the row is followed through any
//! leading outer dummies so a narrower connected outer dummy carries the outer
//! edge while keeping the live device as the finding's owner. The taps are
//! found by their net and their edge, so that a long row and many taps cost
//! their counts, not their products, as the Python's did
//! (`a_long_row_reads_each_finger_once`, `many_ends_read_their_own_taps`).

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use circuit::modules::Modules;
use circuit_rust_proto::ledare::{Mosfet, Package, device, module};
use geometry::Rect;
use report_rust_proto::ledare::SignoffFinding;
use signoff_rust_proto::ledare::__buffa::oneof::butted_taps::Answer;
use signoff_rust_proto::ledare::ButtedTaps;

/// The hazard's field in the catalogue.
pub const HAZARD: &str = "butted_taps";

/// A finger as the check reads it: the path of the instances that place
/// its cell, "" of the block's own, the drawing scope that drew its channel
/// ("" of the top cell's own drawing, or the flattened subcell's path), its
/// device, its gates' direction, "x" or "y", its channel and its diffusion's
/// run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finger {
    pub path: String,
    pub scope: String,
    pub device: String,
    pub direction: String,
    pub channel: Rect,
    pub diffusion: Rect,
}

/// A cell's recorded transistor row (`TransistorRow`), placed in the top
/// cell's frame: the drawing scope that recorded it, its `active` box, its
/// gate direction ("y" or "x", or None when unspecified), the real devices
/// named by its plan (`groups` and `images`), and whether its plan declares
/// end dummies (`dummies > 0`, or None when no plan was given).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedRow {
    pub scope: String,
    pub active: Rect,
    pub direction: Option<&'static str>,
    pub devices: Vec<String>,
    pub has_dummies: Option<bool>,
}

impl RecordedRow {
    /// A recorded row carrying only its `scope` and `active` box, with no
    /// row plan attached.
    pub fn of(scope: impl Into<String>, active: Rect) -> Self {
        RecordedRow {
            scope: scope.into(),
            active,
            direction: None,
            devices: Vec::new(),
            has_dummies: None,
        }
    }

    fn has_plan(&self) -> bool {
        !self.devices.is_empty() || self.has_dummies.is_some()
    }

    fn direction_ok(&self, dir: &str) -> bool {
        self.direction.is_none_or(|d| d == dir)
    }
}

/// Candidate matcher for one drawing scope's fingers against its recorded
/// transistor rows, using direct checks when either side is small and
/// `meeting::each` only when both subsets are large.
struct ScopeMatcher<'a> {
    scope_fingers: &'a [usize],
    scope_records: &'a [usize],
    found: &'a [&'a Finger],
    recorded: &'a [RecordedRow],
    hits: Vec<Vec<usize>>,
}

impl<'a> ScopeMatcher<'a> {
    fn new(
        scope_fingers: &'a [usize],
        scope_records: &'a [usize],
        found: &'a [&'a Finger],
        recorded: &'a [RecordedRow],
    ) -> Self {
        ScopeMatcher {
            scope_fingers,
            scope_records,
            found,
            recorded,
            hits: vec![Vec::new(); scope_fingers.len()],
        }
    }

    fn match_subset(&mut self, local_fingers: &[usize], cand_records: &[usize]) {
        if local_fingers.is_empty() || cand_records.is_empty() {
            return;
        }
        if cand_records.len() <= 4 || local_fingers.len() <= 4 {
            for &local_fi in local_fingers {
                let channel = self.found[self.scope_fingers[local_fi]].channel;
                for &ri in cand_records {
                    count();
                    work();
                    if self.recorded[self.scope_records[ri]]
                        .active
                        .contains(&channel)
                    {
                        self.hits[local_fi].push(ri);
                    }
                }
            }
            return;
        }
        let channels: Vec<Rect> = local_fingers
            .iter()
            .map(|&local_fi| self.found[self.scope_fingers[local_fi]].channel)
            .collect();
        let actives: Vec<Rect> = cand_records
            .iter()
            .map(|&ri| self.recorded[self.scope_records[ri]].active)
            .collect();
        meeting::each(&channels, &actives, 0, |li, ci| {
            count();
            work();
            if actives[ci].contains(&channels[li]) {
                self.hits[local_fingers[li]].push(cand_records[ci]);
            }
        });
    }
}

/// A row's outer end, its nearest device's source on its body's net: the
/// device, the net, the outermost connected run of diffusion, its side
/// ("left" or "right", "bottom" or "top" for gates along x), and whether a
/// tap on the net abuts the run there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct End {
    pub device: String,
    pub net: String,
    pub diffusion: Rect,
    pub side: &'static str,
    pub butted: bool,
}

/// Why the check can't measure a cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The top module that the package doesn't have, by its name, where the
    /// Python's `modules[package.top]` raised a `KeyError`.
    Missing(String),
    /// A finger's channel matches more than one recorded transistor row in
    /// its own drawing scope even after checking the rows' plans.
    Ambiguous(String),
}

/// `found`'s rows, each of fingers of one direction, ordered along it, with
/// their direction: first partitioned within each drawing scope by
/// `recorded` (matching `Finger.scope` to `RecordedRow.scope`, then
/// resolving overlapping boxes by row plan and refusing unresolved
/// ambiguity); any remaining fingers not held by any recorded row in their
/// scope are clustered by connected diffusion using `active` (the cell's
/// drawn `"diff"` shapes, each with its drawing scope) together with the
/// fingers' diffusion runs. Ordered by direction ("y" then "x"), then by
/// where each row starts across and along it.
pub fn rows(
    found: &[&Finger],
    recorded: &[RecordedRow],
    active: &[(String, Rect)],
) -> Result<Vec<(&'static str, Vec<usize>)>, Error> {
    let (rows, _) = partition_rows(found, recorded, active, None)?;
    Ok(rows)
}

/// 1D closed-interval bucket supporting permanent extraction of every
/// remaining interval overlapping `[qy0, qy1]`. Each item is removed on
/// discovery (`max_y1 = None`), so across all queries a bucket of size `m`
/// extracts each entry at most once in O(log m) time, even at `i64::MIN`.
struct ClosedIntervalBucket {
    items: Vec<(i64, i64, usize)>,
    cap: usize,
    max_y1: Vec<Option<i64>>,
}

impl ClosedIntervalBucket {
    fn build(mut items: Vec<(i64, i64, usize)>) -> Self {
        if items.is_empty() {
            return ClosedIntervalBucket {
                items,
                cap: 0,
                max_y1: Vec::new(),
            };
        }
        items.sort_unstable_by_key(|&(y0, y1, id)| (y0, y1, id));
        let cap = items.len().next_power_of_two();
        let mut max_y1 = vec![None; 2 * cap];
        for (k, &(_, y1, _)) in items.iter().enumerate() {
            max_y1[cap + k] = Some(y1);
        }
        for p in (1..cap).rev() {
            max_y1[p] = max_y1[2 * p].max(max_y1[2 * p + 1]);
        }
        ClosedIntervalBucket { items, cap, max_y1 }
    }

    fn drain_overlapping(&mut self, qy0: i64, qy1: i64, out: &mut Vec<usize>) {
        if self.items.is_empty() || self.max_y1[1] < Some(qy0) {
            return;
        }
        let hi = self.items.partition_point(|&(y0, _, _)| y0 <= qy1);
        if hi == 0 {
            return;
        }
        self.drain_node(1, (0, self.cap), hi, Some(qy0), out);
    }

    fn drain_node(
        &mut self,
        node: usize,
        span: (usize, usize),
        hi: usize,
        qy0: Option<i64>,
        out: &mut Vec<usize>,
    ) {
        let (nl, nr) = span;
        if nl >= hi || self.max_y1[node] < qy0 {
            return;
        }
        if nr - nl == 1 {
            work();
            self.max_y1[node] = None;
            out.push(self.items[nl].2);
            return;
        }
        let mid = nl + (nr - nl) / 2;
        self.drain_node(node * 2, (nl, mid), hi, qy0, out);
        if mid < hi {
            self.drain_node(node * 2 + 1, (mid, nr), hi, qy0, out);
        }
        self.max_y1[node] = self.max_y1[node * 2].max(self.max_y1[node * 2 + 1]);
    }
}

/// 2D rectangle adjacency index for one half of `Rect::touches`: strict
/// overlap on the primary axis (`a0 < b1 && b0 < a1`, represented as
/// elementary gaps on compressed coordinates) and closed overlap on the
/// secondary axis (`a0 <= b1 && b0 <= a1`, held in `ClosedIntervalBucket`s).
/// Running one index with primary=X and one with primary=Y matches
/// `Rect::touches` exactly (area overlap or positive-length shared edge;
/// corner-only touches match neither) while removing each reached entry on
/// discovery in O(N log^2 N) worst-case time.
struct StrictClosedIndex {
    coords: Vec<i64>,
    size: usize,
    cover: Vec<ClosedIntervalBucket>,
    sub: Vec<ClosedIntervalBucket>,
}

impl StrictClosedIndex {
    fn axes(r: &Rect, strict_x: bool) -> (i64, i64, i64, i64) {
        if strict_x {
            (r.x0, r.x1, r.y0, r.y1)
        } else {
            (r.y0, r.y1, r.x0, r.x1)
        }
    }

    fn visit_insert(
        node: usize,
        span: (usize, usize),
        query: (usize, usize),
        item: (i64, i64, usize),
        cover: &mut [Vec<(i64, i64, usize)>],
        sub: &mut [Vec<(i64, i64, usize)>],
    ) {
        let (nl, nr) = span;
        let (ql, qr) = query;
        if ql <= nl && nr <= qr {
            cover[node].push(item);
            return;
        }
        sub[node].push(item);
        let mid = nl + (nr - nl) / 2;
        if ql < mid {
            Self::visit_insert(node * 2, (nl, mid), query, item, cover, sub);
        }
        if qr > mid {
            Self::visit_insert(node * 2 + 1, (mid, nr), query, item, cover, sub);
        }
    }

    fn build(rects: &[Rect], strict_x: bool) -> Self {
        let mut coords: Vec<i64> = Vec::with_capacity(rects.len() * 2);
        for r in rects {
            let (a0, a1, b0, b1) = Self::axes(r, strict_x);
            if a0 < a1 && b0 <= b1 {
                coords.push(a0);
                coords.push(a1);
            }
        }
        coords.sort_unstable();
        coords.dedup();
        if coords.len() < 2 {
            return StrictClosedIndex {
                coords,
                size: 0,
                cover: Vec::new(),
                sub: Vec::new(),
            };
        }
        let gaps = coords.len() - 1;
        let size = gaps.next_power_of_two();
        let mut cover_raw = vec![Vec::new(); 2 * size];
        let mut sub_raw = vec![Vec::new(); 2 * size];
        for (id, r) in rects.iter().enumerate() {
            let (a0, a1, b0, b1) = Self::axes(r, strict_x);
            if a0 >= a1 || b0 > b1 {
                continue;
            }
            let l = coords.binary_search(&a0).expect("a0 in coords");
            let r_idx = coords.binary_search(&a1).expect("a1 in coords");
            Self::visit_insert(
                1,
                (0, size),
                (l, r_idx),
                (b0, b1, id),
                &mut cover_raw,
                &mut sub_raw,
            );
        }
        let cover = cover_raw
            .into_iter()
            .map(ClosedIntervalBucket::build)
            .collect();
        let sub = sub_raw
            .into_iter()
            .map(ClosedIntervalBucket::build)
            .collect();
        StrictClosedIndex {
            coords,
            size,
            cover,
            sub,
        }
    }

    fn drain_neighbors(&mut self, r: &Rect, strict_x: bool, out: &mut Vec<usize>) {
        if self.size == 0 {
            return;
        }
        let (a0, a1, b0, b1) = Self::axes(r, strict_x);
        if a0 >= a1 || b0 > b1 {
            return;
        }
        let l = self.coords.binary_search(&a0).expect("a0 in coords");
        let r_idx = self.coords.binary_search(&a1).expect("a1 in coords");
        self.query_node(1, (0, self.size), (l, r_idx), (b0, b1), out);
    }

    fn query_node(
        &mut self,
        node: usize,
        span: (usize, usize),
        query: (usize, usize),
        closed: (i64, i64),
        out: &mut Vec<usize>,
    ) {
        let (nl, nr) = span;
        let (ql, qr) = query;
        let (b0, b1) = closed;
        if ql <= nl && nr <= qr {
            self.cover[node].drain_overlapping(b0, b1, out);
            self.sub[node].drain_overlapping(b0, b1, out);
            return;
        }
        self.cover[node].drain_overlapping(b0, b1, out);
        let mid = nl + (nr - nl) / 2;
        if ql < mid {
            self.query_node(node * 2, (nl, mid), query, closed, out);
        }
        if qr > mid {
            self.query_node(node * 2 + 1, (mid, nr), query, closed, out);
        }
    }
}

/// Connected diffusion components for one scope's fingers (indexed by their
/// position in `found`), together with each component's diffusion rectangles
/// for fallback clean-row validation. Built lazily per scope only when needed.
struct ScopeComponents {
    /// Component id for each finger index `i` in `found` belonging to this
    /// scope (indexed by local finger slot via `slot`).
    by_finger: HashMap<usize, usize>,
    /// All diffusion rectangles (finger diffusion runs and drawn `"diff"`
    /// shapes) belonging to each component id in this scope.
    rects_by_comp: HashMap<usize, Vec<Rect>>,
}

impl ScopeComponents {
    /// Builds connected diffusion components for `fingers` (indices into
    /// `found`) and `active_rects` (drawn `"diff"` shapes of the same scope).
    /// Two rectangles connect when `Rect::touches` holds (shared area or a
    /// positive-length shared edge; corner-only touches do not connect).
    /// Exact `(y0, y1)` horizontal bands and `(x0, x1)` vertical bands are
    /// collapsed linearly first; remaining cross-band touches are traversed
    /// by BFS over `StrictClosedIndex`es that permanently remove each reached
    /// rectangle, avoiding O(N^2) pair enumeration on overlapping runs of
    /// varying width.
    fn build(fingers: &[usize], found: &[&Finger], active_rects: &[Rect]) -> Self {
        let m = fingers.len();
        let total = m + active_rects.len();
        if total == 0 {
            return ScopeComponents {
                by_finger: HashMap::new(),
                rects_by_comp: HashMap::new(),
            };
        }
        let mut parent: Vec<usize> = (0..total).collect();
        let find = |parent: &mut [usize], mut x: usize| -> usize {
            while parent[x] != x {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            x
        };
        let union = |parent: &mut [usize], a: usize, b: usize| {
            let ra = find(parent, a);
            let rb = find(parent, b);
            if ra != rb {
                let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
                parent[hi] = lo;
            }
        };

        // Step A: merge touching/overlapping rects sharing an exact (y0, y1)
        // band (with y0 < y1 so every horizontal touch is a true `touches`).
        let mut by_y: BTreeMap<(i64, i64), Vec<(usize, Rect)>> = BTreeMap::new();
        let mut spans_a: Vec<(usize, Rect)> = Vec::new();
        for (slot, &fi) in fingers.iter().enumerate() {
            let r = found[fi].diffusion;
            if r.y0 < r.y1 {
                by_y.entry((r.y0, r.y1)).or_default().push((slot, r));
            } else {
                count();
                spans_a.push((slot, r));
            }
        }
        for (offset, &r) in active_rects.iter().enumerate() {
            let id = m + offset;
            if r.y0 < r.y1 {
                by_y.entry((r.y0, r.y1)).or_default().push((id, r));
            } else {
                spans_a.push((id, r));
            }
        }
        for ((y0, y1), mut group) in by_y {
            group.sort_unstable_by_key(|&(id, r)| (r.x0, r.x1, id));
            let mut merged: Vec<(i64, i64, usize)> = Vec::new();
            for (id, r) in group {
                if id < m {
                    count();
                }
                match merged.last_mut() {
                    Some((_, reach, rep)) if r.x0 <= *reach => {
                        union(&mut parent, *rep, id);
                        *reach = (*reach).max(r.x1);
                    }
                    _ => merged.push((r.x0, r.x1, id)),
                }
            }
            for (x0, x1, rep) in merged {
                spans_a.push((rep, Rect::new(x0, y0, x1, y1)));
            }
        }

        // Step B: merge touching/overlapping spans sharing an exact (x0, x1)
        // band (with x0 < x1 so every vertical touch is a true `touches`).
        let mut by_x: BTreeMap<(i64, i64), Vec<(usize, Rect)>> = BTreeMap::new();
        let mut spans_b: Vec<(usize, Rect)> = Vec::new();
        for (rep, r) in spans_a {
            if r.x0 < r.x1 {
                by_x.entry((r.x0, r.x1)).or_default().push((rep, r));
            } else {
                spans_b.push((rep, r));
            }
        }
        for ((x0, x1), mut group) in by_x {
            group.sort_unstable_by_key(|&(rep, r)| (r.y0, r.y1, rep));
            let mut merged: Vec<(i64, i64, usize)> = Vec::new();
            for (rep, r) in group {
                match merged.last_mut() {
                    Some((_, reach, prev)) if r.y0 <= *reach => {
                        union(&mut parent, *prev, rep);
                        *reach = (*reach).max(r.y1);
                    }
                    _ => merged.push((r.y0, r.y1, rep)),
                }
            }
            for (y0, y1, rep) in merged {
                spans_b.push((rep, Rect::new(x0, y0, x1, y1)));
            }
        }

        // Step C: BFS over the exact merged spans, removing each reached
        // rectangle from the search so touching pairs are never enumerated
        // quadratically.
        if spans_b.len() > 1 {
            let rects: Vec<Rect> = spans_b.iter().map(|&(_, r)| r).collect();
            let mut by_x_idx = StrictClosedIndex::build(&rects, true);
            let mut by_y_idx = StrictClosedIndex::build(&rects, false);
            let mut visited = vec![false; rects.len()];
            let mut queue = VecDeque::new();
            let mut neighbors = Vec::new();
            for start in 0..rects.len() {
                if visited[start] {
                    continue;
                }
                visited[start] = true;
                queue.push_back(start);
                while let Some(u) = queue.pop_front() {
                    neighbors.clear();
                    by_x_idx.drain_neighbors(&rects[u], true, &mut neighbors);
                    by_y_idx.drain_neighbors(&rects[u], false, &mut neighbors);
                    for &v in &neighbors {
                        if !visited[v] {
                            visited[v] = true;
                            union(&mut parent, spans_b[u].0, spans_b[v].0);
                            queue.push_back(v);
                        }
                    }
                }
            }
        }

        let mut by_finger = HashMap::with_capacity(m);
        let mut rects_by_comp: HashMap<usize, Vec<Rect>> = HashMap::new();
        for (slot, &fi) in fingers.iter().enumerate() {
            let root = find(&mut parent, slot);
            by_finger.insert(fi, root);
            rects_by_comp
                .entry(root)
                .or_default()
                .push(found[fi].diffusion);
        }
        for (offset, &r) in active_rects.iter().enumerate() {
            let root = find(&mut parent, m + offset);
            rects_by_comp.entry(root).or_default().push(r);
        }
        ScopeComponents {
            by_finger,
            rects_by_comp,
        }
    }

    fn component(&self, finger_index: usize) -> usize {
        self.by_finger[&finger_index]
    }

    fn rects(&self, comp: usize) -> &[Rect] {
        self.rects_by_comp.get(&comp).map_or(&[][..], Vec::as_slice)
    }
}

/// Lazy per-scope diffusion connectivity cache shared between `partition_rows`
/// (unrecorded fallback and multi-record dummy tie-breaks) and `ends` (outer
/// dummy diffusion following).
struct DiffusionCache<'a> {
    found: &'a [&'a Finger],
    fingers_by_scope: HashMap<&'a str, Vec<usize>>,
    active_by_scope: HashMap<&'a str, Vec<Rect>>,
    built: HashMap<&'a str, ScopeComponents>,
}

impl<'a> DiffusionCache<'a> {
    fn new(
        found: &'a [&'a Finger],
        fingers_by_scope: HashMap<&'a str, Vec<usize>>,
        active: &'a [(String, Rect)],
    ) -> Self {
        let mut active_by_scope: HashMap<&'a str, Vec<Rect>> = HashMap::new();
        for (scope, rect) in active {
            active_by_scope
                .entry(scope.as_str())
                .or_default()
                .push(*rect);
        }
        DiffusionCache {
            found,
            fingers_by_scope,
            active_by_scope,
            built: HashMap::new(),
        }
    }

    fn of_scope(&mut self, scope: &'a str) -> &ScopeComponents {
        self.built.entry(scope).or_insert_with(|| {
            let fingers = self
                .fingers_by_scope
                .get(scope)
                .map_or(&[][..], Vec::as_slice);
            let active = self
                .active_by_scope
                .get(scope)
                .map_or(&[][..], Vec::as_slice);
            ScopeComponents::build(fingers, self.found, active)
        })
    }
}

fn scope_label(scope: &str) -> String {
    if scope.is_empty() {
        "the top cell".to_owned()
    } else {
        format!("subcell '{scope}'")
    }
}

fn ambiguity_message(finger: &Finger, records: &[&RecordedRow]) -> String {
    let mut rects: Vec<Rect> = records.iter().map(|r| r.active).collect();
    rects.sort_unstable_by_key(|r| (r.x0, r.y0, r.x1, r.y1));
    let boxes: Vec<String> = rects.iter().map(Rect::to_string).collect();
    format!(
        "channel of {} at {} in {} matches {} recorded transistor rows ({})",
        finger.device,
        finger.channel,
        scope_label(&finger.scope),
        records.len(),
        boxes.join(", ")
    )
}

fn fallback_ambiguity_message(scope: &str, fingers: &[usize], found: &[&Finger]) -> String {
    let mut devices: Vec<&str> = fingers.iter().map(|&i| found[i].device.as_str()).collect();
    devices.sort_unstable();
    devices.dedup();
    format!(
        "unrecorded diffusion component in {} connects {} without forming one clean row",
        scope_label(scope),
        devices.join(", ")
    )
}

/// Returns whether an along-ordered unrecorded diffusion component forms one
/// clean row: strictly disjoint channels along the row, one shared band
/// across it (`max low < min high`), and no diffusion rectangle in the
/// component crossing any channel's along-span outside that channel's
/// across-band (which prevents branched drains, parallel straps, or bypass
/// loops around a gate from hiding an exposed terminal).
fn is_clean_fallback_row(
    cluster: &[usize],
    found: &[&Finger],
    along: &str,
    comp_rects: &[Rect],
) -> bool {
    if cluster.len() <= 1 {
        return true;
    }
    let mut max_across_low = i64::MIN;
    let mut min_across_high = i64::MAX;
    let mut prev_along_high: Option<i64> = None;
    let mut channels: Vec<(i64, i64, i64, i64)> = Vec::with_capacity(cluster.len());
    for &fi in cluster {
        let ch = found[fi].channel;
        let (a0, a1) = along_span(&ch, along);
        let (b0, b1) = across_span(&ch, along);
        if a0 >= a1 || b0 >= b1 {
            return false;
        }
        if let Some(prev) = prev_along_high
            && a0 < prev
        {
            return false;
        }
        prev_along_high = Some(a1);
        max_across_low = max_across_low.max(b0);
        min_across_high = min_across_high.min(b1);
        channels.push((a0, a1, b0, b1));
    }
    if max_across_low >= min_across_high {
        return false;
    }
    // Segment tree over channel across-bands storing (max b0, min b1) so each
    // diffusion rectangle checks all channels it overlaps along the row in
    // O(log k).
    let cap = channels.len().next_power_of_two();
    let mut tree = vec![(i64::MIN, i64::MAX); 2 * cap];
    for (k, &(_, _, b0, b1)) in channels.iter().enumerate() {
        tree[cap + k] = (b0, b1);
    }
    for p in (1..cap).rev() {
        let (l0, l1) = tree[2 * p];
        let (r0, r1) = tree[2 * p + 1];
        tree[p] = (l0.max(r0), l1.min(r1));
    }
    let query = |mut l: usize, mut r: usize| -> (i64, i64) {
        let mut max_b0 = i64::MIN;
        let mut min_b1 = i64::MAX;
        l += cap;
        r += cap;
        while l < r {
            if l & 1 == 1 {
                max_b0 = max_b0.max(tree[l].0);
                min_b1 = min_b1.min(tree[l].1);
                l += 1;
            }
            if r & 1 == 1 {
                r -= 1;
                max_b0 = max_b0.max(tree[r].0);
                min_b1 = min_b1.min(tree[r].1);
            }
            l >>= 1;
            r >>= 1;
        }
        (max_b0, min_b1)
    };
    for &r in comp_rects {
        let (ra0, ra1) = along_span(&r, along);
        let (rb0, rb1) = across_span(&r, along);
        if ra0 >= ra1 || rb0 > rb1 {
            continue;
        }
        let lo = channels.partition_point(|c| c.1 <= ra0);
        let hi = channels.partition_point(|c| c.0 < ra1);
        if lo < hi {
            let (req_b0, req_b1) = query(lo, hi);
            if rb0 < req_b0 || rb1 > req_b1 {
                return false;
            }
        }
    }
    true
}

/// Rows partitioned by direction ("y" or "x"), each holding its finger
/// indices ordered along the row.
type RowGroups = Vec<(&'static str, Vec<usize>)>;

fn partition_rows<'a>(
    found: &'a [&'a Finger],
    recorded: &[RecordedRow],
    active: &'a [(String, Rect)],
    devices: Option<&HashMap<&str, &Mosfet>>,
) -> Result<(RowGroups, DiffusionCache<'a>), Error> {
    let mut scopes: Vec<&'a str> = Vec::new();
    let mut fingers_by_scope: HashMap<&'a str, Vec<usize>> = HashMap::new();
    for (i, f) in found.iter().enumerate() {
        let entry = fingers_by_scope.entry(f.scope.as_str()).or_insert_with(|| {
            scopes.push(f.scope.as_str());
            Vec::new()
        });
        entry.push(i);
    }

    let mut records_by_scope: HashMap<&str, Vec<usize>> = HashMap::new();
    for (r, rec) in recorded.iter().enumerate() {
        records_by_scope
            .entry(rec.scope.as_str())
            .or_default()
            .push(r);
    }

    let mut cache = DiffusionCache::new(found, fingers_by_scope.clone(), active);
    let mut rows: Vec<(&'static str, Vec<usize>)> = Vec::new();

    for scope in scopes {
        let scope_fingers = &fingers_by_scope[scope];
        let scope_records = records_by_scope.get(scope).map_or(&[][..], Vec::as_slice);

        let unrecorded: Vec<usize> = if scope_records.is_empty() {
            scope_fingers.clone()
        } else {
            // Index planned records by device name before spatial matching so
            // densely overlapping planned rows never emit O(F * R) geometric
            // pairs that the plan will immediately reject.
            let mut planned_by_device: HashMap<&str, Vec<usize>> = HashMap::new();
            let mut unplanned_records: Vec<usize> = Vec::new();
            let mut dummy_capable_records: Vec<usize> = Vec::new();
            for (ri, &r) in scope_records.iter().enumerate() {
                let rec = &recorded[r];
                for d in &rec.devices {
                    let list = planned_by_device.entry(d.as_str()).or_default();
                    if list.last() != Some(&ri) {
                        work();
                        list.push(ri);
                    }
                }
                if !rec.has_plan() {
                    unplanned_records.push(ri);
                    dummy_capable_records.push(ri);
                } else if rec.has_dummies != Some(false) {
                    dummy_capable_records.push(ri);
                }
            }

            // When called without a circuit package (`rows()` directly), treat
            // any device explicitly named by a row plan in this scope as real.
            let is_real_device = |name: &str| match devices {
                Some(devs) => devs.contains_key(name),
                None => planned_by_device.contains_key(name),
            };

            let mut real_by_key: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
            let mut real_by_dir: HashMap<&str, Vec<usize>> = HashMap::new();
            let mut dummy_by_dir: HashMap<&str, Vec<usize>> = HashMap::new();
            let mut dummy_by_key: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
            let mut is_real_slot: Vec<bool> = Vec::with_capacity(scope_fingers.len());
            for (local_fi, &fi) in scope_fingers.iter().enumerate() {
                let f = found[fi];
                let real = is_real_device(&f.device);
                is_real_slot.push(real);
                if real {
                    if planned_by_device.contains_key(f.device.as_str()) {
                        real_by_key
                            .entry((f.device.as_str(), f.direction.as_str()))
                            .or_default()
                            .push(local_fi);
                    }
                    if !unplanned_records.is_empty() {
                        real_by_dir
                            .entry(f.direction.as_str())
                            .or_default()
                            .push(local_fi);
                    }
                } else {
                    if !dummy_capable_records.is_empty() {
                        dummy_by_dir
                            .entry(f.direction.as_str())
                            .or_default()
                            .push(local_fi);
                    }
                    if planned_by_device.contains_key(f.device.as_str()) {
                        dummy_by_key
                            .entry((f.device.as_str(), f.direction.as_str()))
                            .or_default()
                            .push(local_fi);
                    }
                }
            }

            let mut matcher = ScopeMatcher::new(scope_fingers, scope_records, found, recorded);
            for ((dev, dir), local_fis) in real_by_key {
                let cands: Vec<usize> = planned_by_device[dev]
                    .iter()
                    .copied()
                    .filter(|&ri| recorded[scope_records[ri]].direction_ok(dir))
                    .collect();
                matcher.match_subset(&local_fis, &cands);
            }
            for (dir, local_fis) in real_by_dir {
                let cands: Vec<usize> = unplanned_records
                    .iter()
                    .copied()
                    .filter(|&ri| recorded[scope_records[ri]].direction_ok(dir))
                    .collect();
                matcher.match_subset(&local_fis, &cands);
            }
            for (dir, local_fis) in dummy_by_dir {
                let cands: Vec<usize> = dummy_capable_records
                    .iter()
                    .copied()
                    .filter(|&ri| recorded[scope_records[ri]].direction_ok(dir))
                    .collect();
                matcher.match_subset(&local_fis, &cands);
            }
            for ((dev, dir), local_fis) in dummy_by_key {
                let cands: Vec<usize> = planned_by_device[dev]
                    .iter()
                    .copied()
                    .filter(|&ri| {
                        let rec = &recorded[scope_records[ri]];
                        rec.has_dummies == Some(false) && rec.direction_ok(dir)
                    })
                    .collect();
                matcher.match_subset(&local_fis, &cands);
            }
            let mut hits = matcher.hits;
            for h in &mut hits {
                h.sort_unstable();
                h.dedup();
            }

            let mut by_record: Vec<Vec<usize>> = vec![Vec::new(); scope_records.len()];
            let mut real_in_record: Vec<Vec<usize>> = vec![Vec::new(); scope_records.len()];
            let mut ambiguous_dummies: Vec<(usize, Vec<usize>)> = Vec::new();
            let mut left: Vec<usize> = Vec::new();

            // Pass 1: assign real fingers and single-match dummies; defer
            // multi-match dummies until real fingers are placed so diffusion
            // connectivity can distinguish overlapping dummied rows.
            for (local_fi, &fi) in scope_fingers.iter().enumerate() {
                let matching = std::mem::take(&mut hits[local_fi]);
                let real = is_real_slot[local_fi];
                match matching.as_slice() {
                    [] => left.push(fi),
                    [ri] => {
                        by_record[*ri].push(fi);
                        if real {
                            real_in_record[*ri].push(fi);
                        }
                    }
                    _ if !real => ambiguous_dummies.push((fi, matching)),
                    _ => {
                        let recs: Vec<&RecordedRow> = matching
                            .iter()
                            .map(|&ri| &recorded[scope_records[ri]])
                            .collect();
                        return Err(Error::Ambiguous(ambiguity_message(found[fi], &recs)));
                    }
                }
            }

            // Pass 2: resolve dummies that matched >1 overlapping record in
            // this scope by checking which candidate record has a real finger
            // sharing connected diffusion with the dummy.
            if !ambiguous_dummies.is_empty() {
                let comps = cache.of_scope(scope);
                let real_comps: Vec<HashSet<usize>> = real_in_record
                    .iter()
                    .map(|reals| reals.iter().map(|&rf| comps.component(rf)).collect())
                    .collect();
                for (fi, matching) in ambiguous_dummies {
                    let dummy_comp = comps.component(fi);
                    let connected: Vec<usize> = matching
                        .iter()
                        .copied()
                        .filter(|&ri| real_comps[ri].contains(&dummy_comp))
                        .collect();
                    match connected.as_slice() {
                        [ri] => by_record[*ri].push(fi),
                        _ => {
                            let recs: Vec<&RecordedRow> = matching
                                .iter()
                                .map(|&ri| &recorded[scope_records[ri]])
                                .collect();
                            return Err(Error::Ambiguous(ambiguity_message(found[fi], &recs)));
                        }
                    }
                }
            }

            for group in by_record {
                if group.is_empty() {
                    continue;
                }
                for along in ["y", "x"] {
                    let mut cluster: Vec<usize> = group
                        .iter()
                        .copied()
                        .filter(|&i| found[i].direction == along)
                        .collect();
                    if cluster.is_empty() {
                        continue;
                    }
                    sort_along(found, along, &mut cluster);
                    rows.push((along, cluster));
                }
            }
            left
        };

        if !unrecorded.is_empty() {
            let comps = cache.of_scope(scope);
            for along in ["y", "x"] {
                let mut by_comp: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
                for &fi in &unrecorded {
                    if found[fi].direction == along {
                        by_comp.entry(comps.component(fi)).or_default().push(fi);
                    }
                }
                // Accept each unrecorded diffusion component only when its
                // fingers form one clean row; otherwise report ambiguity naming
                // the devices rather than guessing across branches.
                for (comp_id, mut component) in by_comp {
                    sort_along(found, along, &mut component);
                    if !is_clean_fallback_row(&component, found, along, comps.rects(comp_id)) {
                        return Err(Error::Ambiguous(fallback_ambiguity_message(
                            scope, &component, found,
                        )));
                    }
                    rows.push((along, component));
                }
            }
        }
    }

    rows.sort_by_key(|(along, cluster)| {
        let dir = usize::from(*along != "y");
        let across_min = cluster
            .iter()
            .map(|&i| across_span(&found[i].channel, along).0)
            .min()
            .unwrap_or(i64::MAX);
        let along_min = along_span(&found[cluster[0]].channel, along).0;
        (dir, across_min, along_min)
    });
    Ok((rows, cache))
}

fn across_span(r: &Rect, along: &str) -> (i64, i64) {
    if along == "y" {
        (r.y0, r.y1)
    } else {
        (r.x0, r.x1)
    }
}

fn along_span(r: &Rect, along: &str) -> (i64, i64) {
    if along == "y" {
        (r.x0, r.x1)
    } else {
        (r.y0, r.y1)
    }
}

fn sort_along(found: &[&Finger], along: &str, cluster: &mut [usize]) {
    cluster.sort_by_key(|&i| along_span(&found[i].channel, along).0);
}

/// Whether `cand` reaches further outward along `side` than `current` (or
/// ties at the outer edge with a strictly wider across-span).
fn further_out(cand: &Rect, current: &Rect, side: &str) -> bool {
    let (c_edge, r_edge, c_span, r_span) = match side {
        "left" => (
            -i128::from(cand.x0),
            -i128::from(current.x0),
            i128::from(cand.y1) - i128::from(cand.y0),
            i128::from(current.y1) - i128::from(current.y0),
        ),
        "right" => (
            i128::from(cand.x1),
            i128::from(current.x1),
            i128::from(cand.y1) - i128::from(cand.y0),
            i128::from(current.y1) - i128::from(current.y0),
        ),
        "bottom" => (
            -i128::from(cand.y0),
            -i128::from(current.y0),
            i128::from(cand.x1) - i128::from(cand.x0),
            i128::from(current.x1) - i128::from(current.x0),
        ),
        _ => (
            i128::from(cand.y1),
            i128::from(current.y1),
            i128::from(cand.x1) - i128::from(cand.x0),
            i128::from(current.x1) - i128::from(current.x0),
        ),
    };
    c_edge > r_edge || (c_edge == r_edge && c_span > r_span)
}

/// The taps of a cell, by their net and the edge that a run's side would
/// meet, a left side a tap's right edge and so on, each edge's taps by
/// where they start along it, with the furthest that any of them so far
/// reaches, so that whether one overlaps a run is a search.
struct Taps<'a> {
    by_edge: HashMap<(&'a str, &'static str, i64), Spans>,
}

/// Spans along an edge, by their starts, and the furthest end of each
/// prefix of them.
#[derive(Default)]
struct Spans {
    spans: Vec<(i64, i64)>,
    reach: Vec<i64>,
}

impl<'a> Taps<'a> {
    fn of(taps: &'a [(String, Rect)]) -> Self {
        let mut by_edge: HashMap<(&str, &'static str, i64), Spans> = HashMap::new();
        for (net, r) in taps {
            let along_y = (r.y0, r.y1);
            let along_x = (r.x0, r.x1);
            for (side, edge, span) in [
                ("left", r.x1, along_y),
                ("right", r.x0, along_y),
                ("bottom", r.y1, along_x),
                ("top", r.y0, along_x),
            ] {
                by_edge
                    .entry((net.as_str(), side, edge))
                    .or_default()
                    .spans
                    .push(span);
            }
        }
        for spans in by_edge.values_mut() {
            spans.spans.sort_unstable();
            let mut furthest = i64::MIN;
            spans.reach = spans
                .spans
                .iter()
                .map(|&(_, end)| {
                    furthest = furthest.max(end);
                    furthest
                })
                .collect();
        }
        Taps { by_edge }
    }

    /// Whether a tap on `net` abuts the run of diffusion `run` at its
    /// `side`: one on its edge that starts before the run's end along it and
    /// ends after its start, as the Python's `_abuts` held each.
    fn butt(&self, net: &str, run: &Rect, side: &'static str) -> bool {
        let (edge, (low, high)) = match side {
            "left" => (run.x0, (run.y0, run.y1)),
            "right" => (run.x1, (run.y0, run.y1)),
            "bottom" => (run.y0, (run.x0, run.x1)),
            _ => (run.y1, (run.x0, run.x1)),
        };
        let Some(spans) = self.by_edge.get(&(net, side, edge)) else {
            return false;
        };
        let before = spans.spans.partition_point(|&(start, _)| {
            count();
            start < high
        });
        before > 0 && spans.reach[before - 1] > low
    }
}

/// Each outer end of a row of the block's own fingers of `found`, whose
/// circuit is `package`, whose cell's own taps are `taps` (each by its net),
/// whose recorded transistor rows are `recorded`, and whose drawn active
/// (`"diff"`) shapes are `active` (each with its drawing scope), where the
/// device nearest it, past any dummies, has its source on its body's net, by
/// the circuit, whichever of its terminals stands there: by device, run and
/// side, with whether a tap on that net abuts the outer connected diffusion
/// run there (following connected diffusion within the row through any
/// connected outer dummies, keeping the live device as the end's owner).
pub fn ends(
    found: &[Finger],
    package: &Package,
    taps: &[(String, Rect)],
    recorded: &[RecordedRow],
    active: &[(String, Rect)],
) -> Result<Vec<End>, Error> {
    let modules = Modules::of(package);
    let top = modules
        .get(&package.top)
        .ok_or_else(|| Error::Missing(package.top.clone()))?;
    let mut devices: HashMap<&str, &Mosfet> = HashMap::new();
    if let Some(module::Body::Netlist(netlist)) = &top.body {
        for d in &netlist.devices {
            if let Some(device::Kind::Mosfet(m)) = &d.kind {
                devices.insert(d.name.as_str(), m);
            }
        }
    }
    let taps = Taps::of(taps);
    let own: Vec<&Finger> = found.iter().filter(|f| f.path.is_empty()).collect();
    let (partitioned, mut cache) = partition_rows(&own, recorded, active, Some(&devices))?;
    let mut out = Vec::new();
    for (along, row) in partitioned {
        let sides = if along == "y" {
            ["left", "right"]
        } else {
            ["bottom", "top"]
        };
        let reversed: Vec<usize> = row.iter().rev().copied().collect();
        for (side, order) in sides.into_iter().zip([&row, &reversed]) {
            let Some(end_pos) = order
                .iter()
                .position(|&i| devices.contains_key(own[i].device.as_str()))
            else {
                continue;
            };
            let end_idx = order[end_pos];
            let end = own[end_idx];
            let mosfet = devices[end.device.as_str()];
            let body = &mosfet.b;
            if (body != &mosfet.s && body != &mosfet.d) || mosfet.s == mosfet.d {
                continue;
            }
            let mut run = end.diffusion;
            if end_pos > 0 {
                let comps = cache.of_scope(end.scope.as_str());
                let end_comp = comps.component(end_idx);
                for &dummy_idx in &order[..end_pos] {
                    let dummy = own[dummy_idx];
                    if dummy.scope == end.scope
                        && comps.component(dummy_idx) == end_comp
                        && further_out(&dummy.diffusion, &run, side)
                    {
                        run = dummy.diffusion;
                    }
                }
            }
            out.push(End {
                device: end.device.clone(),
                net: body.clone(),
                diffusion: run,
                side,
                butted: taps.butt(body, &run, side),
            });
        }
    }
    out.sort_by(|a, b| (&a.device, a.diffusion, a.side).cmp(&(&b.device, b.diffusion, b.side)));
    Ok(out)
}

/// Where a butted tap would stand at `end`: the middle of its run's outer
/// edge, in um in the top cell's frame.
pub fn point(end: &End) -> (f64, f64) {
    let r = &end.diffusion;
    let (x2, y2) = match end.side {
        "left" => (2 * r.x0, r.y0 + r.y1),
        "right" => (2 * r.x1, r.y0 + r.y1),
        "bottom" => (r.x0 + r.x1, 2 * r.y0),
        _ => (r.x0 + r.x1, 2 * r.y1),
    };
    // Twice the point in nm, exact, halved in one rounding.
    (x2 as f64 / 2000.0, y2 as f64 / 2000.0)
}

/// The butted taps' findings and how many devices the check holds, in one
/// pass: returns empty and 0 without measuring rows when the PDK doesn't
/// answer the hazard by its rule.
pub fn measure(
    found: &[Finger],
    package: &Package,
    taps: &[(String, Rect)],
    recorded: &[RecordedRow],
    active: &[(String, Rect)],
    hazard: &ButtedTaps,
) -> Result<(Vec<SignoffFinding>, usize), Error> {
    let Some(Answer::Limits(rules)) = &hazard.answer else {
        return Ok((Vec::new(), 0));
    };
    let all = ends(found, package, taps, recorded, active)?;
    let mut devices: Vec<&str> = all.iter().map(|e| e.device.as_str()).collect();
    devices.sort_unstable();
    devices.dedup();
    let held_count = devices.len();
    let mut short: BTreeMap<String, Vec<End>> = BTreeMap::new();
    for end in all {
        if !end.butted {
            short.entry(end.device.clone()).or_default().push(end);
        }
    }
    let found = short
        .into_iter()
        .map(|(device, ends)| {
            let mut sides: Vec<&str> = Vec::new();
            for end in &ends {
                if !sides.contains(&end.side) {
                    sides.push(end.side);
                }
            }
            // The first unbutted end alone, by run and side, where a
            // device unbutted at both its ends has two: a finding has one
            // point.
            let (x_um, y_um) = point(&ends[0]);
            SignoffFinding {
                hazard: HAZARD.to_owned(),
                devices: vec![device.clone()],
                item: device,
                x_um: Some(x_um),
                y_um: Some(y_um),
                source: hazard.source.clone(),
                guideline: hazard.guideline,
                context: format!(
                    "its source on {}, its body's net, stands at its row's {} end{}, where the \
                     rows can butt a tap, and none butts it there; {} asks for a butted tap \
                     wherever possible",
                    ends[0].net,
                    sides.join(" and "),
                    if ends.len() == 1 { "" } else { "s" },
                    rules.rule
                ),
                ..Default::default()
            }
        })
        .collect();
    Ok((found, held_count))
}

/// The butted taps' findings of the fingers `found` of a finished cell,
/// whose circuit is `package`, whose own taps are `taps`, whose recorded
/// transistor rows are `recorded`, and whose drawn active (`"diff"`) shapes
/// are `active`: each device at a row's end (`ends`) that no tap butts, by
/// its item, once, at the point of its first such end (`point`), as a
/// finding has one; none where the PDK doesn't answer the hazard by its
/// rule.
pub fn findings(
    found: &[Finger],
    package: &Package,
    taps: &[(String, Rect)],
    recorded: &[RecordedRow],
    active: &[(String, Rect)],
    hazard: &ButtedTaps,
) -> Result<Vec<SignoffFinding>, Error> {
    Ok(measure(found, package, taps, recorded, active, hazard)?.0)
}

/// How many devices of the block the check holds (`ends`).
pub fn held(
    found: &[Finger],
    package: &Package,
    taps: &[(String, Rect)],
    recorded: &[RecordedRow],
    active: &[(String, Rect)],
) -> Result<usize, Error> {
    let ends = ends(found, package, taps, recorded, active)?;
    let mut devices: Vec<&str> = ends.iter().map(|e| e.device.as_str()).collect();
    devices.sort_unstable();
    devices.dedup();
    Ok(devices.len())
}

#[cfg(test)]
thread_local! {
    /// How many fingers the rows have read, and taps the ends, for the
    /// count tests.
    static COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Plan-membership and diffusion-component traversal work units, for the
    /// sub-quadratic work-count tests.
    static WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts a finger read into a row, or a tap held to an end.
fn count() {
    #[cfg(test)]
    COUNT.with(|c| c.set(c.get() + 1));
}

/// Counts one plan-membership lookup/insert or one bucket extraction during
/// diffusion-component traversal.
fn work() {
    #[cfg(test)]
    WORK.with(|c| c.set(c.get() + 1));
}

#[cfg(test)]
#[path = "butted_taps_tests.rs"]
mod tests;
