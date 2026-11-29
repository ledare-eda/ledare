// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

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

#[cfg(test)]
thread_local! {
    /// The steps of the unions' sweeps on this thread, counted in `READ`
    /// too, which the tests count apart, so that the union's work is held
    /// on its own.
    pub(crate) static UNIONED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts `steps` of a union's sweep (`geometry::union_area_steps`), the
/// index's work, and apart, for the crate's tests.
pub(crate) fn count_union(steps: usize) {
    count(steps);
    #[cfg(test)]
    UNIONED.with(|unioned| unioned.set(unioned.get() + steps));
}

/// Counts `steps` of a check's work done outside the sweep, each candidate
/// compared where it is compared, for the crate's tests.
pub(crate) fn count(steps: usize) {
    #[cfg(test)]
    READ.with(|read| read.set(read.get() + steps));
    let _ = steps;
}

#[cfg(test)]
#[path = "index_tests.rs"]
mod tests;
