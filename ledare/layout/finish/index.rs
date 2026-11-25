//! The index of the crate's checks that read shapes near shapes, where the
//! Python compared every one with every other: the crate `meeting`'s sweep,
//! whose steps this counts for the crate's tests.

use geometry::Rect;

#[cfg(test)]
thread_local! {
    /// The steps of the sweeps on this thread, which the tests count to
    /// hold the checks to the boxes and the pairs that meet.
    pub(crate) static READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The pairs, `(i, j)` of `first`'s `i` and `second`'s `j`, that come
/// within `reach` of each other (`meeting::meeting`), sorted.
pub(crate) fn meeting(first: &[Rect], second: &[Rect], reach: i128) -> Vec<(usize, usize)> {
    let (found, steps) = ::meeting::counted(first, second, reach);
    #[cfg(test)]
    READ.with(|read| read.set(read.get() + steps));
    let _ = steps;
    found
}

/// The pairs of `meeting(first, second, reach)` by `first`'s index: for
/// each of `first`, the indices of `second` that meet it, in their order.
pub(crate) fn near(first: &[Rect], second: &[Rect], reach: i128) -> Vec<Vec<usize>> {
    let mut found: Vec<Vec<usize>> = vec![Vec::new(); first.len()];
    for (i, j) in meeting(first, second, reach) {
        found[i].push(j);
    }
    found
}

/// Rectangles by their lower left corners: a merge-sort tree over the
/// corners sorted by x, each node's sorted by y, built once in O(n log n),
/// which gives the rectangles whose corners lie within a query, one query
/// at a time, in O(log² n + k) for k found, so that a check asks of the
/// rectangles it reads alone, where a sweep takes them all at once.
pub(crate) struct Corners {
    xs: Vec<i64>,
    size: usize,
    nodes: Vec<Vec<(i64, usize)>>,
}

impl Corners {
    pub(crate) fn new(rects: &[Rect]) -> Corners {
        let mut order: Vec<usize> = (0..rects.len()).collect();
        order.sort_by_key(|&i| (rects[i].x0, i));
        let size = rects.len().next_power_of_two().max(1);
        let mut nodes: Vec<Vec<(i64, usize)>> = vec![Vec::new(); 2 * size];
        for (leaf, &i) in order.iter().enumerate() {
            nodes[size + leaf] = vec![(rects[i].y0, i)];
        }
        for node in (1..size).rev() {
            let (left, right) = (&nodes[2 * node], &nodes[2 * node + 1]);
            let mut merged = Vec::with_capacity(left.len() + right.len());
            let (mut a, mut b) = (0, 0);
            while a < left.len() || b < right.len() {
                if b == right.len() || (a < left.len() && left[a] <= right[b]) {
                    merged.push(left[a]);
                    a += 1;
                } else {
                    merged.push(right[b]);
                    b += 1;
                }
            }
            nodes[node] = merged;
        }
        Corners {
            xs: order.iter().map(|&i| rects[i].x0).collect(),
            size,
            nodes,
        }
    }

    /// The rectangles, by index, whose lower left corners lie within
    /// `query`, edges included, sorted: every one that `query` contains
    /// among them.
    pub(crate) fn within(&self, query: &Rect) -> Vec<usize> {
        let mut steps: usize = 0;
        let mut found = Vec::new();
        let mut take = |ys: &[(i64, usize)]| {
            let low = ys.partition_point(|(y, _)| *y < query.y0);
            let high = ys.partition_point(|(y, _)| *y <= query.y1);
            steps += 1 + high.saturating_sub(low);
            found.extend(ys[low..high.max(low)].iter().map(|(_, i)| *i));
        };
        let low = self.xs.partition_point(|x| *x < query.x0);
        let high = self.xs.partition_point(|x| *x <= query.x1);
        let (mut l, mut r) = (low + self.size, high + self.size);
        while l < r {
            if l & 1 == 1 {
                take(&self.nodes[l]);
                l += 1;
            }
            if r & 1 == 1 {
                r -= 1;
                take(&self.nodes[r]);
            }
            l >>= 1;
            r >>= 1;
        }
        found.sort_unstable();
        #[cfg(test)]
        READ.with(|read| read.set(read.get() + steps));
        let _ = steps;
        found
    }
}

/// Counts `steps` of a check's work done outside the sweep, each candidate
/// compared where it is compared, for the crate's tests.
pub(crate) fn count(steps: usize) {
    #[cfg(test)]
    READ.with(|read| read.set(read.get() + steps));
    let _ = steps;
}

/// The area that `rects` cover together, each point once, exactly, None
/// past 128 bits (`geometry::union_area`'s answer): by a sweep in x with
/// the covered length in y held in a segment tree of cover counts over the
/// compressed ys, updated bottom up, O(n log n) of n rectangles, where a
/// scan of every rectangle for each stretch in x read n² of them.
pub(crate) fn union_area(rects: &[Rect]) -> Option<i128> {
    let mut ys: Vec<i64> = rects.iter().flat_map(|r| [r.y0, r.y1]).collect();
    ys.sort_unstable();
    ys.dedup();
    let stretches = ys.len().saturating_sub(1);
    let size = stretches.next_power_of_two().max(1);
    let mut full = vec![0_i128; 2 * size];
    for (j, pair) in ys.windows(2).enumerate() {
        full[size + j] = i128::from(pair[1]) - i128::from(pair[0]);
    }
    for node in (1..size).rev() {
        full[node] = full[2 * node] + full[2 * node + 1];
    }
    let (mut counts, mut covered) = (vec![0_i64; 2 * size], vec![0_i128; 2 * size]);
    let pull = |node: usize, counts: &[i64], covered: &mut [i128]| {
        covered[node] = if counts[node] > 0 {
            full[node]
        } else if node >= size {
            0
        } else {
            covered[2 * node] + covered[2 * node + 1]
        };
    };
    let mut events: Vec<(i64, i64, usize, usize)> = Vec::with_capacity(2 * rects.len());
    for r in rects {
        let (low, high) = (
            ys.partition_point(|y| *y < r.y0),
            ys.partition_point(|y| *y < r.y1),
        );
        events.push((r.x0, 1, low, high));
        events.push((r.x1, -1, low, high));
    }
    events.sort_unstable();
    let mut steps: usize = 0;
    let mut area: i128 = 0;
    let mut last: Option<i64> = None;
    for (x, change, low, high) in events {
        if let Some(from) = last {
            let width = i128::from(x) - i128::from(from);
            area = area.checked_add(covered[1].checked_mul(width)?)?;
        }
        last = Some(x);
        // The stretches from `low` to `high`, of their canonical nodes, then
        // each node above the two ends recomputed.
        let (mut a, mut b) = (low + size, high + size);
        let ends = (a, b.saturating_sub(1).max(a));
        while a < b {
            steps += 1;
            if a & 1 == 1 {
                counts[a] += change;
                pull(a, &counts, &mut covered);
                a += 1;
            }
            if b & 1 == 1 {
                b -= 1;
                counts[b] += change;
                pull(b, &counts, &mut covered);
            }
            a >>= 1;
            b >>= 1;
        }
        for end in [ends.0, ends.1] {
            let mut node = end >> 1;
            while node >= 1 {
                steps += 1;
                pull(node, &counts, &mut covered);
                node >>= 1;
            }
        }
    }
    count(steps);
    Some(area)
}

#[cfg(test)]
#[path = "index_tests.rs"]
mod tests;
