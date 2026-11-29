// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Rectangles packed once into a tree of boxes, which many queries read
//! one at a time, each finding the rectangles that meet it (`Boxes`): the
//! sign-off checks' index where their Python scanned every rectangle for
//! each query, and the queries come one at a time, between steps that may
//! raise, so that no sweep over them all can find their pairs at once (the
//! crate `meeting`). The source's taps' holdings and runs read it, and the
//! records' end-pad reading.

use geometry::Rect;

#[cfg(test)]
#[path = "boxes_tests.rs"]
mod tests;

/// How many boxes a node holds, a leaf's rectangles or a node's children.
const FAN: usize = 16;

/// Rectangles packed once into a tree of boxes, sorted into slices by
/// their centres' x and each slice by their centres' y, sixteen to a box
/// (a sort-tile-recursive R-tree), so that each of many queries reads the
/// boxes that meet it and their rectangles, however large the rectangles
/// are, and none is built again for a query. Built and read by loops
/// alone, no recursion.
pub struct Boxes {
    rects: Vec<Rect>,
    /// The rectangles' places, in the leaves' order.
    order: Vec<usize>,
    /// The boxes, the leaves first, each its bound and the range of the
    /// level below that it holds, of `order` for a leaf.
    levels: Vec<Vec<(Rect, usize, usize)>>,
}

/// Whether `a` and `b` meet, edges included.
fn meet(a: &Rect, b: &Rect) -> bool {
    a.x0 <= b.x1 && b.x0 <= a.x1 && a.y0 <= b.y1 && b.y0 <= a.y1
}

/// `items`, boxes, in the order that packs them, each slice of them by
/// their centres' x sorted by their centres' y.
fn packed<T>(items: &mut [T], bound: impl Fn(&T) -> Rect) {
    let centre = |r: Rect, x: bool| {
        if x {
            i128::from(r.x0) + i128::from(r.x1)
        } else {
            i128::from(r.y0) + i128::from(r.y1)
        }
    };
    items.sort_by_key(|item| centre(bound(item), true));
    let leaves = items.len().div_ceil(FAN);
    let slices = (leaves as f64).sqrt().ceil().max(1.0) as usize;
    for slice in items.chunks_mut(slices * FAN) {
        slice.sort_by_key(|item| centre(bound(item), false));
    }
}

/// The boxes of `items`, sixteen to a box in their order, each its bound
/// and its range of them.
fn grouped<T>(items: &[T], bound: impl Fn(&T) -> Rect) -> Vec<(Rect, usize, usize)> {
    (0..items.len())
        .step_by(FAN)
        .filter_map(|start| {
            let end = (start + FAN).min(items.len());
            let held = Rect::bounding(items[start..end].iter().map(&bound))?;
            Some((held, start, end))
        })
        .collect()
}

impl Boxes {
    /// `rects` packed, each known by its place among them.
    pub fn new(rects: Vec<Rect>) -> Boxes {
        let mut order: Vec<usize> = (0..rects.len()).collect();
        packed(&mut order, |&k| rects[k]);
        let mut level = grouped(&order, |&k| rects[k]);
        let mut levels = Vec::new();
        while level.len() > FAN {
            packed(&mut level, |node| node.0);
            let above = grouped(&level, |node| node.0);
            levels.push(level);
            level = above;
        }
        levels.push(level);
        Boxes {
            rects,
            order,
            levels,
        }
    }

    /// The rectangles, in their order.
    pub fn rects(&self) -> &[Rect] {
        &self.rects
    }

    /// The places of the rectangles that meet `around`, edges included, in
    /// their order.
    pub fn meeting(&self, around: &Rect) -> Vec<usize> {
        self.counted(around).0
    }

    /// `meeting`, with the boxes and rectangles that it read, which a
    /// caller's test counts.
    pub fn counted(&self, around: &Rect) -> (Vec<usize>, usize) {
        let mut found = Vec::new();
        let mut steps = 0;
        let top = self.levels.len() - 1;
        let mut open: Vec<(usize, usize)> = (0..self.levels[top].len()).map(|k| (top, k)).collect();
        while let Some((level, k)) = open.pop() {
            steps += 1;
            let (b, start, end) = self.levels[level][k];
            if !meet(&b, around) {
                continue;
            }
            if level > 0 {
                open.extend((start..end).map(|child| (level - 1, child)));
                continue;
            }
            for &item in &self.order[start..end] {
                steps += 1;
                if meet(&self.rects[item], around) {
                    found.push(item);
                }
            }
        }
        found.sort_unstable();
        (found, steps)
    }
}
