// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Exact step-budgeted Bentley-Ottmann sweep-line grouping of diagonal
//! cross-sections that share an endpoint or intersect, so stepped-corner
//! diagonals belonging to one wire collapse into one connected component.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::exact::{S384, U384, binary_search_steps, sort_budgeted_by};
use crate::{Raised, Sets};

/// Hard step bound on exact sweep-line diagonal wire grouping.
pub const MOST_GROUPING_STEPS: usize = 1 << 23;

#[derive(Clone, Copy)]
pub(crate) struct DiagSeg {
    pub idx: usize,
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
}

fn take_group_steps(steps_left: &mut usize, count: usize) -> Result<(), Raised> {
    if count > *steps_left {
        return Err(Raised::Memory(format!(
            "more than {MOST_GROUPING_STEPS} diagonal wire-grouping steps"
        )));
    }
    *steps_left -= count;
    Ok(())
}

fn take_group_step(steps_left: &mut usize) -> Result<(), Raised> {
    take_group_steps(steps_left, 1)
}

/// Exact rational sweep-line point `(x / d, y / d)` with strictly positive
/// shared denominator `d > 0`, ordered lexicographically by `(x, y)` using
/// cross-multiplication so equal rationals coalesce regardless of denominator.
#[derive(Clone, Copy, Debug)]
struct ExactPoint {
    x: S384,
    y: S384,
    d: U384,
}

impl ExactPoint {
    fn from_int(x: i64, y: i64) -> Self {
        Self {
            x: S384::from_i64(x),
            y: S384::from_i64(y),
            d: U384::ONE,
        }
    }
}

impl Ord for ExactPoint {
    fn cmp(&self, other: &Self) -> Ordering {
        self.x
            .mul_u384(other.d)
            .cmp(&other.x.mul_u384(self.d))
            .then_with(|| self.y.mul_u384(other.d).cmp(&other.y.mul_u384(self.d)))
    }
}

impl PartialOrd for ExactPoint {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for ExactPoint {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for ExactPoint {}

/// Exact comparison of slopes `a.dy / a.dx` vs `b.dy / b.dx` for non-vertical
/// segments (`dx > 0`), without overflow for arbitrary `i64` coordinates.
fn cmp_slope(a: &DiagSeg, b: &DiagSeg) -> Ordering {
    let sa = a.y1.cmp(&a.y0);
    let sb = b.y1.cmp(&b.y0);
    match sa.cmp(&sb) {
        Ordering::Equal if sa == Ordering::Equal => Ordering::Equal,
        Ordering::Equal => {
            let lhs = u128::from(a.y1.abs_diff(a.y0)) * u128::from(b.x1.abs_diff(b.x0));
            let rhs = u128::from(b.y1.abs_diff(b.y0)) * u128::from(a.x1.abs_diff(a.x0));
            if sa == Ordering::Greater {
                lhs.cmp(&rhs)
            } else {
                rhs.cmp(&lhs)
            }
        }
        other => other,
    }
}

/// Exact comparison of non-vertical segment `seg`'s `y` value at `p.x` against
/// `p.y` (`Less` means `seg` lies below `p`, `Equal` means `p` lies on `seg`'s
/// line, `Greater` means `seg` lies above `p`).
fn cmp_seg_vs_point(seg: &DiagSeg, p: &ExactPoint) -> Ordering {
    let dsx = U384::from_u64(seg.x1.abs_diff(seg.x0));
    let dsy = S384::diff_i64(seg.y1, seg.y0);
    let sx0_d = S384::from_i64(seg.x0).mul_u384(p.d);
    let sy0_d = S384::from_i64(seg.y0).mul_u384(p.d);
    let lhs = sy0_d.mul_u384(dsx).add(p.x.sub(sx0_d).mul(dsy));
    let rhs = p.y.mul_u384(dsx);
    lhs.cmp(&rhs)
}

/// Computes the exact transverse intersection point of two non-vertical
/// segments `below` and `above` (`below` lies below `above` at `cur`), if
/// `slope(below) > slope(above)` and the intersection lies on both closed
/// segments strictly after `cur`.
fn future_crossing(below: &DiagSeg, above: &DiagSeg, cur: &ExactPoint) -> Option<ExactPoint> {
    if cmp_slope(below, above) != Ordering::Greater {
        return None;
    }
    let dax = S384::from_u64(below.x1.abs_diff(below.x0));
    let day = S384::diff_i64(below.y1, below.y0);
    let dbx = S384::from_u64(above.x1.abs_diff(above.x0));
    let dby = S384::diff_i64(above.y1, above.y0);
    // Strictly positive because `slope(below) > slope(above)`.
    let den = day.mul(dbx).sub(dax.mul(dby));
    debug_assert!(!den.neg && !den.mag.is_zero());
    let dx0 = S384::diff_i64(below.x0, above.x0);
    let dy0 = S384::diff_i64(below.y0, above.y0);
    let num_t = dx0.mul(dby).sub(dy0.mul(dbx));
    if num_t.neg || num_t.mag > den.mag {
        return None;
    }
    let num_u = dx0.mul(day).sub(dy0.mul(dax));
    if num_u.neg || num_u.mag > den.mag {
        return None;
    }
    let qx = S384::from_i64(below.x0).mul(den).add(num_t.mul(dax));
    let qy = S384::from_i64(below.y0).mul(den).add(num_t.mul(day));
    let q = ExactPoint {
        x: qx,
        y: qy,
        d: den.mag,
    };
    (q > *cur).then_some(q)
}

const TREAP_NONE: usize = usize::MAX;

struct TreapNode {
    prio: u64,
    left: usize,
    right: usize,
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Arena-backed deterministic Treap for the Bentley-Ottmann sweep status,
/// using purely iterative `split`, `merge`, `build_sorted`, and traversals
/// with every visited node charged to `steps_left`.
struct StatusTreap {
    nodes: Vec<TreapNode>,
}

impl StatusTreap {
    fn new(len: usize) -> Self {
        let nodes = (0..len)
            .map(|id| TreapNode {
                prio: splitmix64(id as u64 + 1),
                left: TREAP_NONE,
                right: TREAP_NONE,
            })
            .collect();
        Self { nodes }
    }

    fn split(
        &mut self,
        mut cur: usize,
        steps_left: &mut usize,
        mut to_left: impl FnMut(usize) -> bool,
    ) -> Result<(usize, usize), Raised> {
        let mut left_root = TREAP_NONE;
        let mut right_root = TREAP_NONE;
        let mut left_tail = TREAP_NONE;
        let mut right_tail = TREAP_NONE;
        while cur != TREAP_NONE {
            take_group_step(steps_left)?;
            if to_left(cur) {
                let next = self.nodes[cur].right;
                self.nodes[cur].right = TREAP_NONE;
                if left_tail == TREAP_NONE {
                    left_root = cur;
                } else {
                    self.nodes[left_tail].right = cur;
                }
                left_tail = cur;
                cur = next;
            } else {
                let next = self.nodes[cur].left;
                self.nodes[cur].left = TREAP_NONE;
                if right_tail == TREAP_NONE {
                    right_root = cur;
                } else {
                    self.nodes[right_tail].left = cur;
                }
                right_tail = cur;
                cur = next;
            }
        }
        Ok((left_root, right_root))
    }

    fn merge(
        &mut self,
        mut a: usize,
        mut b: usize,
        steps_left: &mut usize,
    ) -> Result<usize, Raised> {
        let mut root = TREAP_NONE;
        let mut attach: Option<(usize, bool)> = None;
        while a != TREAP_NONE && b != TREAP_NONE {
            take_group_step(steps_left)?;
            let (winner, next_is_right) = if self.nodes[a].prio >= self.nodes[b].prio {
                let w = a;
                a = self.nodes[w].right;
                (w, true)
            } else {
                let w = b;
                b = self.nodes[w].left;
                (w, false)
            };
            match attach {
                None => root = winner,
                Some((parent, true)) => self.nodes[parent].right = winner,
                Some((parent, false)) => self.nodes[parent].left = winner,
            }
            attach = Some((winner, next_is_right));
        }
        let rem = if a != TREAP_NONE { a } else { b };
        match attach {
            None => root = rem,
            Some((parent, true)) => self.nodes[parent].right = rem,
            Some((parent, false)) => self.nodes[parent].left = rem,
        }
        Ok(root)
    }

    fn build_sorted(&mut self, ids: &[usize], steps_left: &mut usize) -> Result<usize, Raised> {
        take_group_steps(steps_left, ids.len())?;
        let mut stack: Vec<usize> = Vec::with_capacity(ids.len());
        for &id in ids {
            self.nodes[id].left = TREAP_NONE;
            self.nodes[id].right = TREAP_NONE;
            let prio = self.nodes[id].prio;
            let mut last_popped = TREAP_NONE;
            while let Some(&top) = stack.last() {
                if self.nodes[top].prio < prio {
                    last_popped = stack.pop().expect("non-empty");
                } else {
                    break;
                }
            }
            self.nodes[id].left = last_popped;
            if let Some(&top) = stack.last() {
                self.nodes[top].right = id;
            }
            stack.push(id);
        }
        Ok(stack.first().copied().unwrap_or(TREAP_NONE))
    }

    fn rightmost(&self, mut cur: usize, steps_left: &mut usize) -> Result<Option<usize>, Raised> {
        if cur == TREAP_NONE {
            return Ok(None);
        }
        while self.nodes[cur].right != TREAP_NONE {
            take_group_step(steps_left)?;
            cur = self.nodes[cur].right;
        }
        Ok(Some(cur))
    }

    fn leftmost(&self, mut cur: usize, steps_left: &mut usize) -> Result<Option<usize>, Raised> {
        if cur == TREAP_NONE {
            return Ok(None);
        }
        while self.nodes[cur].left != TREAP_NONE {
            take_group_step(steps_left)?;
            cur = self.nodes[cur].left;
        }
        Ok(Some(cur))
    }

    fn collect_inorder(
        &self,
        mut cur: usize,
        out: &mut Vec<usize>,
        steps_left: &mut usize,
    ) -> Result<(), Raised> {
        let mut stack = Vec::new();
        while cur != TREAP_NONE || !stack.is_empty() {
            while cur != TREAP_NONE {
                take_group_step(steps_left)?;
                stack.push(cur);
                cur = self.nodes[cur].left;
            }
            let node = stack.pop().expect("non-empty");
            out.push(node);
            cur = self.nodes[node].right;
        }
        Ok(())
    }
}

#[derive(Default)]
struct SweepEvent {
    starts: Vec<usize>,
    v_starts: Vec<usize>,
    v_ends: Vec<usize>,
}

/// Counts distinct DSU components present in `slab`, charging `slab.len()`
/// steps to `steps_left` before allocating or scanning.
fn distinct_components(
    slab: &[DiagSeg],
    sets: &mut Sets,
    steps_left: &mut usize,
) -> Result<usize, Raised> {
    take_group_steps(steps_left, slab.len())?;
    let mut seen: HashSet<usize> = HashSet::with_capacity(slab.len());
    for d in slab {
        seen.insert(sets.find(d.idx));
    }
    Ok(seen.len())
}

fn union_slab_pair(slab: &[DiagSeg], a: usize, b: usize, sets: &mut Sets, comps: &mut usize) {
    let ra = sets.find(slab[a].idx);
    let rb = sets.find(slab[b].idx);
    if ra != rb {
        sets.union(ra, rb);
        *comps -= 1;
    }
}

fn attach_event_anchor(
    slab: &[DiagSeg],
    anchor: &mut Option<usize>,
    id: usize,
    sets: &mut Sets,
    comps: &mut usize,
) {
    if let Some(first) = *anchor {
        union_slab_pair(slab, first, id, sets, comps);
    } else {
        *anchor = Some(id);
    }
}

/// Inserts both endpoints of every segment in `slab` into the sweep event map,
/// charging `O(log |events|)` per endpoint insertion.
fn seed_sweep_events(
    slab: &[DiagSeg],
    steps_left: &mut usize,
) -> Result<BTreeMap<ExactPoint, SweepEvent>, Raised> {
    let mut events: BTreeMap<ExactPoint, SweepEvent> = BTreeMap::new();
    for (id, seg) in slab.iter().enumerate() {
        let insert_cost = binary_search_steps(events.len().max(1)).max(1);
        take_group_steps(steps_left, insert_cost.saturating_mul(2))?;
        let p0 = ExactPoint::from_int(seg.x0, seg.y0);
        let p1 = ExactPoint::from_int(seg.x1, seg.y1);
        if seg.x0 == seg.x1 {
            events.entry(p0).or_default().v_starts.push(id);
            events.entry(p1).or_default().v_ends.push(id);
        } else {
            events.entry(p0).or_default().starts.push(id);
            events.entry(p1).or_default();
        }
    }
    Ok(events)
}

/// Processes active, starting, and ending vertical segments at event `p`,
/// unioning any status segments crossed by starting verticals in `right`.
#[allow(clippy::too_many_arguments)]
fn handle_verticals_at_event(
    slab: &[DiagSeg],
    ev: &SweepEvent,
    treap: &mut StatusTreap,
    mut right: usize,
    active_verticals: &mut Vec<usize>,
    v_pos: &mut Vec<usize>,
    v_hits: &mut Vec<usize>,
    anchor: &mut Option<usize>,
    sets: &mut Sets,
    slab_components: &mut usize,
    steps_left: &mut usize,
) -> Result<usize, Raised> {
    // All currently active verticals share one DSU component by induction,
    // so unioning the representative `first_v` with `anchor` covers all of
    // them in O(1) while preserving the single-component invariant across
    // any newly starting verticals at `p`.
    if let Some(&first_v) = active_verticals.first() {
        take_group_step(steps_left)?;
        attach_event_anchor(slab, anchor, first_v, sets, slab_components);
    }
    if !ev.v_starts.is_empty() {
        if v_pos.is_empty() {
            take_group_steps(steps_left, slab.len())?;
            v_pos.resize(slab.len(), usize::MAX);
        }
        let first_seg = &slab[ev.v_starts[0]];
        let v_x = first_seg.x0;
        let v_y0 = first_seg.y0;
        let mut max_y1 = v_y0;
        for &v in &ev.v_starts {
            take_group_step(steps_left)?;
            attach_event_anchor(slab, anchor, v, sets, slab_components);
            max_y1 = max_y1.max(slab[v].y1);
            v_pos[v] = active_verticals.len();
            active_verticals.push(v);
        }
        if max_y1 > v_y0
            && let Some(v_anchor) = *anchor
        {
            let top = ExactPoint::from_int(v_x, max_y1);
            let (hit, above) = treap.split(right, steps_left, |u| {
                cmp_seg_vs_point(&slab[u], &top) != Ordering::Greater
            })?;
            v_hits.clear();
            treap.collect_inorder(hit, v_hits, steps_left)?;
            for &u in v_hits.iter() {
                union_slab_pair(slab, v_anchor, u, sets, slab_components);
            }
            right = treap.merge(hit, above, steps_left)?;
        }
    }
    if !ev.v_ends.is_empty() {
        for &v in &ev.v_ends {
            take_group_step(steps_left)?;
            let pos = v_pos[v];
            if pos != usize::MAX {
                let last = active_verticals.pop().expect("active vertical");
                if pos < active_verticals.len() {
                    active_verticals[pos] = last;
                    v_pos[last] = pos;
                }
                v_pos[v] = usize::MAX;
            }
        }
    }
    Ok(right)
}

fn schedule_crossing(
    events: &mut BTreeMap<ExactPoint, SweepEvent>,
    below: &DiagSeg,
    above: &DiagSeg,
    p: &ExactPoint,
    steps_left: &mut usize,
) -> Result<(), Raised> {
    take_group_step(steps_left)?;
    if let Some(q) = future_crossing(below, above, p) {
        take_group_steps(steps_left, binary_search_steps(events.len().max(1)).max(1))?;
        events.entry(q).or_default();
    }
    Ok(())
}

/// Reinserts continuing/starting non-vertical segments sorted by post-event
/// slope and schedules any future crossings with newly adjacent neighbors.
#[allow(clippy::too_many_arguments)]
fn reinsert_and_check_neighbors(
    slab: &[DiagSeg],
    p: &ExactPoint,
    left: usize,
    right: usize,
    reinsert: &mut [usize],
    treap: &mut StatusTreap,
    events: &mut BTreeMap<ExactPoint, SweepEvent>,
    steps_left: &mut usize,
) -> Result<usize, Raised> {
    let pred = treap.rightmost(left, steps_left)?;
    let succ = treap.leftmost(right, steps_left)?;
    if reinsert.is_empty() {
        let root = treap.merge(left, right, steps_left)?;
        if let (Some(a), Some(b)) = (pred, succ) {
            schedule_crossing(events, &slab[a], &slab[b], p, steps_left)?;
        }
        return Ok(root);
    }
    sort_budgeted_by(
        reinsert,
        |&a, &b| cmp_slope(&slab[a], &slab[b]).then(a.cmp(&b)),
        || take_group_step(steps_left),
    )?;
    let lowest = reinsert[0];
    let highest = reinsert[reinsert.len() - 1];
    let new_mid = treap.build_sorted(reinsert, steps_left)?;
    let lr = treap.merge(left, new_mid, steps_left)?;
    let root = treap.merge(lr, right, steps_left)?;
    if let Some(a) = pred {
        schedule_crossing(events, &slab[a], &slab[lowest], p, steps_left)?;
    }
    if let Some(b) = succ {
        schedule_crossing(events, &slab[highest], &slab[b], p, steps_left)?;
    }
    Ok(root)
}

/// Runs exact budgeted Bentley-Ottmann sweep-line on one `(x, y)`-overlapping
/// slab, unioning all intersecting or endpoint-sharing segments until either
/// the sweep completes or the slab collapses to a single component.
fn sweep_slab(
    slab: &[DiagSeg],
    sets: &mut Sets,
    slab_components: &mut usize,
    steps_left: &mut usize,
) -> Result<(), Raised> {
    if *slab_components <= 1 {
        return Ok(());
    }
    let mut events = seed_sweep_events(slab, steps_left)?;
    let mut treap = StatusTreap::new(slab.len());
    let mut root = TREAP_NONE;
    let mut active_verticals: Vec<usize> = Vec::new();
    let mut v_pos: Vec<usize> = Vec::new();
    let mut passing: Vec<usize> = Vec::new();
    let mut reinsert: Vec<usize> = Vec::new();
    let mut v_hits: Vec<usize> = Vec::new();

    while !events.is_empty() {
        take_group_steps(steps_left, binary_search_steps(events.len()).max(1))?;
        let Some((p, ev)) = events.pop_first() else {
            break;
        };
        if *slab_components <= 1 {
            break;
        }
        let (left, ge) = treap.split(root, steps_left, |u| {
            cmp_seg_vs_point(&slab[u], &p) == Ordering::Less
        })?;
        let (mid, right) = treap.split(ge, steps_left, |u| {
            cmp_seg_vs_point(&slab[u], &p) == Ordering::Equal
        })?;

        passing.clear();
        treap.collect_inorder(mid, &mut passing, steps_left)?;

        // Every segment passing through, ending at, or starting at `p` meets at `p`.
        let mut anchor: Option<usize> = None;
        reinsert.clear();
        for &id in &passing {
            attach_event_anchor(slab, &mut anchor, id, sets, slab_components);
            let seg = &slab[id];
            if ExactPoint::from_int(seg.x1, seg.y1) != p {
                reinsert.push(id);
            }
        }
        for &id in &ev.starts {
            take_group_step(steps_left)?;
            attach_event_anchor(slab, &mut anchor, id, sets, slab_components);
            reinsert.push(id);
        }
        let right = handle_verticals_at_event(
            slab,
            &ev,
            &mut treap,
            right,
            &mut active_verticals,
            &mut v_pos,
            &mut v_hits,
            &mut anchor,
            sets,
            slab_components,
            steps_left,
        )?;
        if *slab_components <= 1 {
            break;
        }
        root = reinsert_and_check_neighbors(
            slab,
            &p,
            left,
            right,
            &mut reinsert,
            &mut treap,
            &mut events,
            steps_left,
        )?;
    }
    Ok(())
}

/// Unions diagonal cross-sections that share an endpoint or intersect, using
/// `O(D)` endpoint hashing, independent `(x, y)`-interval slab partitioning,
/// and exact budgeted Bentley-Ottmann sweep-line on each multi-component slab.
pub(crate) fn group_diagonals(diags: Vec<DiagSeg>, sets: &mut Sets) -> Result<(), Raised> {
    let mut steps_left = MOST_GROUPING_STEPS;
    group_diagonals_with_budget(diags, sets, &mut steps_left)
}

fn group_diagonals_with_budget(
    mut diags: Vec<DiagSeg>,
    sets: &mut Sets,
    steps_left: &mut usize,
) -> Result<(), Raised> {
    if diags.len() <= 1 {
        return Ok(());
    }
    take_group_steps(steps_left, diags.len())?;
    let mut components = diags.len();
    let mut by_end: HashMap<(i64, i64), usize> = HashMap::with_capacity(diags.len() * 2);
    for d in &diags {
        for pt in [(d.x0, d.y0), (d.x1, d.y1)] {
            if let Some(&prev) = by_end.get(&pt) {
                if sets.find(prev) != sets.find(d.idx) {
                    sets.union(prev, d.idx);
                    components -= 1;
                }
            } else {
                by_end.insert(pt, d.idx);
            }
        }
    }
    if components <= 1 {
        return Ok(());
    }

    // Partition into independent x-interval slabs, then y-interval slabs.
    sort_budgeted_by(
        &mut diags,
        |a, b| (a.x0, a.x1, a.y0, a.y1).cmp(&(b.x0, b.x1, b.y0, b.y1)),
        || take_group_step(steps_left),
    )?;
    let mut x_start = 0;
    while x_start < diags.len() {
        take_group_step(steps_left)?;
        let mut x_end = x_start + 1;
        let mut max_x1 = diags[x_start].x1;
        while x_end < diags.len() && diags[x_end].x0 <= max_x1 {
            take_group_step(steps_left)?;
            max_x1 = max_x1.max(diags[x_end].x1);
            x_end += 1;
        }
        let x_slab = &mut diags[x_start..x_end];
        if distinct_components(x_slab, sets, steps_left)? > 1 {
            sort_budgeted_by(
                x_slab,
                |a, b| {
                    (a.y0.min(a.y1), a.y0.max(a.y1), a.x0, a.x1).cmp(&(
                        b.y0.min(b.y1),
                        b.y0.max(b.y1),
                        b.x0,
                        b.x1,
                    ))
                },
                || take_group_step(steps_left),
            )?;
            let mut y_start = 0;
            while y_start < x_slab.len() {
                take_group_step(steps_left)?;
                let mut y_end = y_start + 1;
                let mut max_y1 = x_slab[y_start].y0.max(x_slab[y_start].y1);
                while y_end < x_slab.len() {
                    let y0 = x_slab[y_end].y0.min(x_slab[y_end].y1);
                    if y0 > max_y1 {
                        break;
                    }
                    take_group_step(steps_left)?;
                    max_y1 = max_y1.max(x_slab[y_end].y0.max(x_slab[y_end].y1));
                    y_end += 1;
                }
                let y_slab = &x_slab[y_start..y_end];
                let mut slab_components = distinct_components(y_slab, sets, steps_left)?;
                if slab_components > 1 {
                    sweep_slab(y_slab, sets, &mut slab_components, steps_left)?;
                }
                y_start = y_end;
            }
        }
        x_start = x_end;
    }
    Ok(())
}

/// Exact orientation sign (-1, 0, +1) of `(q - p) x (r - p)` for arbitrary
/// `i64` points, without overflow or float rounding.
#[cfg(test)]
fn orient(p: (i64, i64), q: (i64, i64), r: (i64, i64)) -> i8 {
    let dx1 = i128::from(q.0) - i128::from(p.0);
    let dy1 = i128::from(q.1) - i128::from(p.1);
    let dx2 = i128::from(r.0) - i128::from(p.0);
    let dy2 = i128::from(r.1) - i128::from(p.1);
    let s1 = dx1.signum() * dy2.signum();
    let s2 = dy1.signum() * dx2.signum();
    let ord = match s1.cmp(&s2) {
        Ordering::Equal if s1 == 0 => Ordering::Equal,
        Ordering::Equal => {
            let lhs = dx1.unsigned_abs() * dy2.unsigned_abs();
            let rhs = dy1.unsigned_abs() * dx2.unsigned_abs();
            if s1 > 0 { lhs.cmp(&rhs) } else { rhs.cmp(&lhs) }
        }
        other => other,
    };
    match ord {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

/// Whether closed segments `a0-a1` and `b0-b1` intersect or share an endpoint.
#[cfg(test)]
pub(crate) fn segments_meet(
    a0: (i64, i64),
    a1: (i64, i64),
    b0: (i64, i64),
    b1: (i64, i64),
) -> bool {
    let (ax0, ax1) = (a0.0.min(a1.0), a0.0.max(a1.0));
    let (ay0, ay1) = (a0.1.min(a1.1), a0.1.max(a1.1));
    let (bx0, bx1) = (b0.0.min(b1.0), b0.0.max(b1.0));
    let (by0, by1) = (b0.1.min(b1.1), b0.1.max(b1.1));
    if ax1 < bx0 || bx1 < ax0 || ay1 < by0 || by1 < ay0 {
        return false;
    }
    let (o1, o2) = (orient(a0, a1, b0), orient(a0, a1, b1));
    let (o3, o4) = (orient(b0, b1, a0), orient(b0, b1, a1));
    o1 * o2 <= 0 && o3 * o4 <= 0
}

#[cfg(test)]
#[path = "diagonal_groups_tests.rs"]
mod tests;
