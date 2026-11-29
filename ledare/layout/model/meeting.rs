// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The pairs of two sets of rectangles that come within a reach of each
//! other, found by a sweep in x over their boxes with the boxes' extents in
//! y held in an interval structure (`Active`), so that the work is bounded
//! by the boxes and the pairs of them that meet, never every pair. For n
//! and q boxes and k pairs found: sorting the boxes' ends in x and in y,
//! O((n + q) log(n + q)); the sweep, O((n + q) log(n + q) + k), each box's
//! start and end a walk of its nodes and an update of its lower end, each
//! pair found once; and sorting the pairs into their order, O(k log k).
//! `counted`'s steps are the sweep's alone. The checks of
//! finish/ that read shapes near shapes, where their Python compared every
//! one with every other, find their candidates so (the crate `techniques`,
//! G13's relaxed rules). In model/, with the shape rules that the routing's
//! lowering links, so that routing/, before finish/, may read it too. Built
//! and read by loops alone, no recursion.
//!
//! `meeting` gives the pairs, `(i, j)` of the first set's `i` and the
//! second's `j`, sorted; `near` gives them by the first set's index;
//! `counted` gives them with the steps taken, which a caller's test counts;
//! `each` hands each to a visitor as the sweep finds it, none kept, so that
//! a caller that keeps few of many pairs holds those alone; `each_taking`
//! lets the visitor take a box of the first set out once it has what it
//! needs of it, so that a caller that needs a box's first pair reads no
//! more of its pairs.

use std::collections::{BTreeSet, HashMap};
use std::ops::Bound::{Excluded, Included};

use geometry::Rect;

/// The pairs, `(i, j)` of `first`'s `i` and `second`'s `j`, whose boxes
/// meet: `first`'s rectangle grown by `reach` (none below 0) and
/// `second`'s, edges included. Every pair whose rectangles stand within
/// `reach` of each other along x and along y, each once, sorted by `i` and
/// then `j`.
pub fn meeting(first: &[Rect], second: &[Rect], reach: i128) -> Vec<(usize, usize)> {
    counted(first, second, reach).0
}

/// The pairs of `meeting(first, second, reach)` by `first`'s index: for
/// each of `first`, the indices of `second` that meet it, in their order.
pub fn near(first: &[Rect], second: &[Rect], reach: i128) -> Vec<Vec<usize>> {
    let mut found: Vec<Vec<usize>> = vec![Vec::new(); first.len()];
    for (i, j) in meeting(first, second, reach) {
        found[i].push(j);
    }
    found
}

/// `r`'s span, normalized: the box of an inverted rectangle, as
/// `Rect::new` allows, by which a caller gives it to the sweep, or files it
/// in an index of its own, as the predicates that read the original join
/// it to the rectangles that cover its span (!1211's re-check). A predicate
/// that holds of two rectangles, overlapping or touching, holds of their
/// spans, so that the spans meet in every pair that the predicate takes.
pub fn spanned(r: &Rect) -> Rect {
    Rect::new(
        r.x0.min(r.x1),
        r.y0.min(r.y1),
        r.x0.max(r.x1),
        r.y0.max(r.y1),
    )
}

/// The farthest that two coordinates of 64 bits stand apart.
const FARTHEST: i128 = i64::MAX as i128 - i64::MIN as i128;

/// A rectangle's edges, x0, y0, x1, y1, in 128 bits.
fn wide(r: &Rect) -> [i128; 4] {
    [r.x0, r.y0, r.x1, r.y1].map(i128::from)
}

/// The extents in y of a set's boxes active in the sweep, by index, as a
/// segment tree over the places of every y that a box of either set ends
/// at: each box's extent held in the nodes that cover it whole, as few as
/// its places' range takes, and its lower end in order (`starts`). The
/// extents that meet a closed range [y0, y1] are those that hold y0, found
/// on the path from the root to y0's place, and those whose lower end lies
/// past y0 and not past y1, a range of `starts`: each once.
struct Active {
    /// The places' count, a power of two at least the ys'.
    size: usize,
    /// Each node's extents, densely, so that walking a node reads only
    /// those that are active (!1205's re-check: a hash set's walk reads its
    /// capacity, which extents long gone left), with each one's slot in it.
    nodes: Vec<Vec<usize>>,
    slots: HashMap<(usize, usize), usize>,
    starts: BTreeSet<(i128, usize)>,
}

impl Active {
    fn new(places: usize) -> Active {
        let size = places.next_power_of_two().max(1);
        Active {
            size,
            nodes: vec![Vec::new(); 2 * size],
            slots: HashMap::new(),
            starts: BTreeSet::new(),
        }
    }

    /// The nodes that cover the places from `low` to `high`, both included,
    /// whole, and no more: the segment tree's own, bottom up.
    fn covering(&self, low: usize, high: usize, steps: &mut usize) -> Vec<usize> {
        let mut found = Vec::new();
        let (mut l, mut r) = (low + self.size, high + self.size + 1);
        while l < r {
            *steps += 1;
            if l & 1 == 1 {
                found.push(l);
                l += 1;
            }
            if r & 1 == 1 {
                r -= 1;
                found.push(r);
            }
            l >>= 1;
            r >>= 1;
        }
        found
    }

    fn insert(&mut self, k: usize, (low, high): (usize, usize), start: i128, steps: &mut usize) {
        for node in self.covering(low, high, steps) {
            self.slots.insert((node, k), self.nodes[node].len());
            self.nodes[node].push(k);
        }
        self.starts.insert((start, k));
    }

    fn remove(&mut self, k: usize, (low, high): (usize, usize), start: i128, steps: &mut usize) {
        for node in self.covering(low, high, steps) {
            // The last of the node's extents moved into its slot.
            let slot = self
                .slots
                .remove(&(node, k))
                .expect("an active extent has its slot");
            let held = &mut self.nodes[node];
            held.swap_remove(slot);
            if let Some(&moved) = held.get(slot) {
                self.slots.insert((node, moved), slot);
            }
        }
        self.starts.remove(&(start, k));
    }

    /// The active extents that meet [y0, y1], `place` y0's place.
    fn meeting(&self, place: usize, ys: (i128, i128), steps: &mut usize, found: &mut Vec<usize>) {
        self.meeting_until(place, ys, steps, |k| {
            found.push(k);
            false
        });
    }

    /// Each extent that `meeting` finds, given to `take` in turn, until it
    /// returns true: whether it did.
    fn meeting_until(
        &self,
        place: usize,
        (y0, y1): (i128, i128),
        steps: &mut usize,
        mut take: impl FnMut(usize) -> bool,
    ) -> bool {
        let mut node = place + self.size;
        while node >= 1 {
            *steps += 1;
            for &k in &self.nodes[node] {
                *steps += 1;
                if take(k) {
                    return true;
                }
            }
            node >>= 1;
        }
        for (_, k) in self
            .starts
            .range((Excluded((y0, usize::MAX)), Included((y1, usize::MAX))))
        {
            *steps += 1;
            if take(*k) {
                return true;
            }
        }
        false
    }
}

/// `meeting`, with the steps that the sweep took: each box's start and end,
/// each node of the interval structure walked, and each pair found, which
/// a caller's test counts to hold its work to the boxes and the pairs that
/// meet, never every pair.
pub fn counted(first: &[Rect], second: &[Rect], reach: i128) -> (Vec<(usize, usize)>, usize) {
    let mut found: Vec<(usize, usize)> = Vec::new();
    let steps = each(first, second, reach, |i, j| found.push((i, j)));
    found.sort_unstable();
    let steps = steps + found.len();
    (found, steps)
}

/// Each pair of `meeting(first, second, reach)`, `(i, j)`, given to `visit`
/// as the sweep finds it, once, in no order, none kept: the steps that the
/// sweep took, each box's start and end and each node walked. A caller
/// that reduces the pairs as they come, a union or a tally, never holds them
/// all where boxes that all meet make many (!1211's re-check).
pub fn each(
    first: &[Rect],
    second: &[Rect],
    reach: i128,
    mut visit: impl FnMut(usize, usize),
) -> usize {
    each_taking(first, second, reach, |i, j| {
        visit(i, j);
        false
    })
}

/// `each`, where `visit` takes a box of `first` out of the sweep by
/// returning true, so that none of its pairs that the sweep has yet to
/// find are visited: a caller that needs a box's first pair alone, of
/// some, reads as many as it needs.
pub fn each_taking(
    first: &[Rect],
    second: &[Rect],
    reach: i128,
    mut visit: impl FnMut(usize, usize) -> bool,
) -> usize {
    // A reach past the farthest that two coordinates of 64 bits stand apart
    // reaches as far as that, and no sum past 128 bits is made of it.
    let reach = reach.clamp(0, FARTHEST);
    // No pair where either set is empty, which no sweep need read.
    if first.is_empty() || second.is_empty() {
        return 0;
    }
    let boxes: [Vec<[i128; 4]>; 2] = [
        (first.iter())
            .map(|r| {
                let [x0, y0, x1, y1] = wide(r);
                [x0 - reach, y0 - reach, x1 + reach, y1 + reach]
            })
            .collect(),
        second.iter().map(wide).collect(),
    ];
    let mut ys: Vec<i128> = boxes.iter().flatten().flat_map(|b| [b[1], b[3]]).collect();
    ys.sort_unstable();
    ys.dedup();
    let place = |y: i128| ys.partition_point(|v| *v < y);
    // Each box's start and end in x, the starts first where they are level,
    // so that boxes that touch meet.
    let mut events: Vec<(i128, u8, u8, usize)> = Vec::new();
    for (set, held) in boxes.iter().enumerate() {
        for (k, b) in held.iter().enumerate() {
            events.push((b[0], 0, set as u8, k));
            events.push((b[2], 1, set as u8, k));
        }
    }
    events.sort_unstable();
    let mut active = [Active::new(ys.len()), Active::new(ys.len())];
    let mut taken = vec![false; boxes[0].len()];
    let mut steps: usize = 0;
    let mut met: Vec<usize> = Vec::new();
    for (_, end, set, k) in events {
        let set = usize::from(set);
        let b = boxes[set][k];
        let places = (place(b[1]), place(b[3]));
        steps += 1;
        if set == 0 && taken[k] {
            continue;
        }
        if end == 1 {
            active[set].remove(k, places, b[1], &mut steps);
            continue;
        }
        // Each pair once, as its later box starts: the other's are those
        // already active, but those taken, which are out of the sweep.
        if set == 0 {
            // A box of the first set reads the second's until it is taken.
            let ys = (b[1], b[3]);
            if active[1].meeting_until(places.0, ys, &mut steps, |m| visit(k, m)) {
                taken[k] = true;
                continue;
            }
        } else {
            met.clear();
            active[0].meeting(places.0, (b[1], b[3]), &mut steps, &mut met);
            for &m in &met {
                if visit(m, k) {
                    taken[m] = true;
                    let a = boxes[0][m];
                    active[0].remove(m, (place(a[1]), place(a[3])), a[1], &mut steps);
                }
            }
        }
        active[set].insert(k, places, b[1], &mut steps);
    }
    steps
}

/// Boxes that queries take, each once: `take` gives every box left that
/// meets its query's box, edges included, and takes them, so that no later
/// query gives them again, the work bounded by the boxes and the queries,
/// each a few lookups of trees of them, and the boxes taken, however much
/// they overlap: where a sweep's pairs of boxes that all meet are every
/// pair, a query here takes them all at once (!1211's re-check). Built
/// and read by loops alone. Each box's coordinates as it is given, not
/// inverted.
///
/// A box meets a query where it spans the query's left edge, or its own
/// left edge lies along the query, past that edge, and its extent in y
/// meets the query's: the first by a segment tree over the places of the
/// boxes' edges in x, each box in the nodes that cover its span whole
/// (`spans`), whose path to the query's left edge holds every box that
/// spans it; the second by a tree over the boxes in the order of their
/// left edges (`starts`), whose nodes over the range of those along the
/// query hold every such box. Each node holds its boxes by their extents
/// in y (`Extents`).
pub struct Taking {
    xs: Vec<i64>,
    spans: Tree,
    starts: Tree,
    by_start: Vec<i64>,
    /// Each box's slots in the trees' nodes, (tree, node, slot), by which a
    /// box taken leaves each.
    slots: Vec<Vec<(u8, usize, usize)>>,
    left: Vec<bool>,
    steps: usize,
}

/// A tree's nodes, bottom up, each its boxes by their extents in y.
struct Tree {
    size: usize,
    nodes: Vec<Extents>,
}

/// A node's boxes by their extents in y, sorted by their lower ends, the
/// highest upper end of each range of them left held in a tree of maxima
/// (`highest`), None where none of the range is left: the boxes left whose
/// extents meet [y0, y1] are those, among the first whose lower ends are
/// not past y1, whose upper ends are not below y0, each found by a walk
/// down the tree, and a box taken leaves by its slot's None, apart from
/// every coordinate, `i64::MIN` among them (!1211's re-check).
#[derive(Default)]
struct Extents {
    lows: Vec<i64>,
    ids: Vec<usize>,
    size: usize,
    highest: Vec<Option<i64>>,
}

impl Extents {
    fn new(mut held: Vec<(i64, i64, usize)>) -> Extents {
        held.sort_unstable();
        let size = held.len().next_power_of_two();
        let mut highest = vec![None; 2 * size];
        for (slot, &(_, high, _)) in held.iter().enumerate() {
            highest[size + slot] = Some(high);
        }
        for node in (1..size).rev() {
            highest[node] = highest[2 * node].max(highest[2 * node + 1]);
        }
        Extents {
            lows: held.iter().map(|&(low, _, _)| low).collect(),
            ids: held.iter().map(|&(_, _, id)| id).collect(),
            size,
            highest,
        }
    }

    /// The slot of each box, by its id.
    fn slots(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.ids.iter().enumerate().map(|(slot, &id)| (id, slot))
    }

    /// The boxes left whose extents meet [y0, y1].
    fn meeting(&self, y0: i64, y1: i64, steps: &mut usize, found: &mut Vec<usize>) {
        let end = self.lows.partition_point(|&low| low <= y1);
        if end == 0 {
            return;
        }
        // Each node by the range of slots that it holds, from the root.
        let mut stack = vec![(1, 0, self.size)];
        while let Some((node, from, to)) = stack.pop() {
            *steps += 1;
            if from >= end || self.highest[node].is_none_or(|high| high < y0) {
                continue;
            }
            if node >= self.size {
                found.push(self.ids[node - self.size]);
                continue;
            }
            let half = (from + to) / 2;
            stack.push((2 * node + 1, half, to));
            stack.push((2 * node, from, half));
        }
    }

    /// The box at `slot` leaves.
    fn remove(&mut self, slot: usize, steps: &mut usize) {
        let mut node = self.size + slot;
        self.highest[node] = None;
        while node > 1 {
            *steps += 1;
            node /= 2;
            self.highest[node] = self.highest[2 * node].max(self.highest[2 * node + 1]);
        }
    }
}

impl Tree {
    /// A tree of `places` leaves, each node's boxes those that `held`
    /// gives it.
    fn new(places: usize, held: Vec<Vec<(i64, i64, usize)>>) -> Tree {
        let size = places.next_power_of_two().max(1);
        Tree {
            size,
            nodes: held.into_iter().map(Extents::new).collect(),
        }
    }

    /// The nodes that cover the places from `low` to `high`, both
    /// included, whole, and no more.
    fn covering(size: usize, low: usize, high: usize) -> Vec<usize> {
        let mut found = Vec::new();
        let (mut l, mut r) = (low + size, high + size + 1);
        while l < r {
            if l & 1 == 1 {
                found.push(l);
                l += 1;
            }
            if r & 1 == 1 {
                r -= 1;
                found.push(r);
            }
            l >>= 1;
            r >>= 1;
        }
        found
    }
}

impl Taking {
    pub fn new(boxes: &[Rect]) -> Taking {
        let boxes: Vec<[i64; 4]> = boxes.iter().map(|r| [r.x0, r.y0, r.x1, r.y1]).collect();
        let mut xs: Vec<i64> = boxes.iter().flat_map(|b| [b[0], b[2]]).collect();
        xs.sort_unstable();
        xs.dedup();
        // Each x's place, and the places between them, so that a query's
        // left edge between two finds the boxes that span both.
        let places = 2 * xs.len() + 1;
        let size = places.next_power_of_two().max(1);
        let mut spans: Vec<Vec<(i64, i64, usize)>> = vec![Vec::new(); 2 * size];
        for (id, b) in boxes.iter().enumerate() {
            let low = 2 * xs.partition_point(|&x| x < b[0]) + 1;
            let high = 2 * xs.partition_point(|&x| x < b[2]) + 1;
            for node in Tree::covering(size, low, high) {
                spans[node].push((b[1], b[3], id));
            }
        }
        let mut order: Vec<usize> = (0..boxes.len()).collect();
        order.sort_by_key(|&id| (boxes[id][0], id));
        let by_start: Vec<i64> = order.iter().map(|&id| boxes[id][0]).collect();
        let size_starts = order.len().next_power_of_two().max(1);
        let mut starts: Vec<Vec<(i64, i64, usize)>> = vec![Vec::new(); 2 * size_starts];
        for (at, &id) in order.iter().enumerate() {
            let mut node = size_starts + at;
            while node >= 1 {
                starts[node].push((boxes[id][1], boxes[id][3], id));
                node /= 2;
            }
        }
        let spans = Tree::new(places, spans);
        let starts = Tree::new(order.len(), starts);
        let mut slots: Vec<Vec<(u8, usize, usize)>> = vec![Vec::new(); boxes.len()];
        for (tree, nodes) in [(0u8, &spans.nodes), (1u8, &starts.nodes)] {
            for (node, extents) in nodes.iter().enumerate() {
                for (id, slot) in extents.slots() {
                    slots[id].push((tree, node, slot));
                }
            }
        }
        Taking {
            left: vec![true; boxes.len()],
            xs,
            spans,
            starts,
            by_start,
            slots,
            steps: 0,
        }
    }

    /// Whether the box `id` is left.
    pub fn left(&self, id: usize) -> bool {
        self.left[id]
    }

    /// Takes the box `id`, if left.
    pub fn remove(&mut self, id: usize) {
        if !std::mem::replace(&mut self.left[id], false) {
            return;
        }
        for &(tree, node, slot) in &self.slots[id] {
            let tree = if tree == 0 {
                &mut self.spans
            } else {
                &mut self.starts
            };
            tree.nodes[node].remove(slot, &mut self.steps);
        }
    }

    /// Every box left that meets `query`, edges included, taken, by id in
    /// increasing order.
    pub fn take(&mut self, query: &Rect) -> Vec<usize> {
        let mut found = self.found(query);
        // Each box once: none taken before is given again.
        found.retain(|&id| self.left[id]);
        for &id in &found {
            self.remove(id);
        }
        found
    }

    /// The boxes left that meet `query`, by id in increasing order, each
    /// once.
    fn found(&mut self, query: &Rect) -> Vec<usize> {
        let mut found: Vec<usize> = Vec::new();
        let (y0, y1) = (query.y0, query.y1);
        // The boxes that span the query's left edge: its place, or the
        // place between the two xs about it, and the nodes above it.
        let at = self.xs.partition_point(|&x| x < query.x0);
        let place = if self.xs.get(at) == Some(&query.x0) {
            2 * at + 1
        } else {
            2 * at
        };
        let mut node = self.spans.size + place;
        while node >= 1 {
            self.steps += 1;
            self.spans.nodes[node].meeting(y0, y1, &mut self.steps, &mut found);
            node /= 2;
        }
        // The boxes whose left edges lie along the query, past its left.
        let from = self.by_start.partition_point(|&x| x <= query.x0);
        let to = self.by_start.partition_point(|&x| x <= query.x1);
        if from < to {
            for node in Tree::covering(self.starts.size, from, to - 1) {
                self.steps += 1;
                self.starts.nodes[node].meeting(y0, y1, &mut self.steps, &mut found);
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Every box left that meets `query`, edges included, by id in
    /// increasing order, none taken: for a caller that takes some of them
    /// by a predicate of its own (`remove`).
    pub fn meeting(&mut self, query: &Rect) -> Vec<usize> {
        let mut found = self.found(query);
        found.retain(|&id| self.left[id]);
        found
    }

    /// The steps taken: each node walked, and each slot left.
    pub fn steps(&self) -> usize {
        self.steps
    }
}

#[cfg(test)]
#[path = "meeting_tests.rs"]
mod tests;
