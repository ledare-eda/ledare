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
//! G13's relaxed rules). Built and read by loops alone, no recursion.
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
/// sweep took, each box's start and end and each node walked.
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

#[cfg(test)]
#[path = "meeting_tests.rs"]
mod tests;
