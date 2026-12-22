// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A static spatial index over rectangles, a bounding volume hierarchy
//! ([`RectIndex`]), which finger recognition (devices/fingers.rs) reads of a
//! cell's polys, diffusion regions and implants, and the lookup of the
//! rectangles that hold a point ([`PointLookup`]) of a layout's strips and
//! plates (placed_passives.rs) and of a cell's recognised fingers
//! (spec/dut/places/places.rs's `extracted`): one index of rectangles, which
//! answers overlap, touch and half-open point queries ([`Query`]).

use std::sync::OnceLock;

use geometry::Rect;

#[cfg(test)]
#[path = "rect_index_tests.rs"]
mod tests;

/// The most rectangles kept in one leaf of a [`RectIndex`].
const LEAF: usize = 8;

/// Below this many rectangles, or below this many queries, a [`RectIndex`]
/// scans in place without building a tree.
const SMALL_SHAPES: usize = 16;
const SMALL_QUERIES: usize = 8;

#[derive(Clone, Debug)]
enum NodeKind {
    Leaf { start: usize, end: usize },
    Branch { left: usize, right: usize },
}

#[derive(Clone, Debug)]
struct Node {
    bbox: Rect,
    kind: NodeKind,
}

/// Spatial predicate answered by [`RectIndex::candidates`].
///
/// - [`Query::Overlap`] matches strict area overlap (`Rect::overlaps`), used
///   for polys and implants so shapes that only touch a channel's boundary are
///   pruned at subtree bounds.
/// - [`Query::Touch`] matches area overlap or a positive-length shared edge
///   (`Rect::touches`), used for diffusion regions beside a channel so
///   corner-only touches are pruned at subtree bounds.
/// - [`Query::Holds`] matches a rectangle that holds the query's lower left
///   corner as a rectangle holds its own, `x0 <= x < x1` and `y0 <= y < y1`
///   (`holds`), used for an extracted point among drawn units or channels
///   ([`PointLookup`]), so that a point on a shared edge is the rectangle's
///   whose lower or left edge it is. A subtree's bounds, the union of its
///   rectangles, hold every point that one of them holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Query {
    Overlap,
    Touch,
    Holds,
}

impl Query {
    fn matches(self, a: &Rect, b: &Rect) -> bool {
        match self {
            Query::Overlap => a.overlaps(b),
            Query::Touch => a.touches(b),
            Query::Holds => holds(a, b.x0, b.y0),
        }
    }

    /// Whether the query takes an inverted rectangle as matching, as the
    /// overlap and touch queries of finger recognition's index always did:
    /// a point query is exact, as no inverted rectangle holds a point.
    fn lenient(self) -> bool {
        match self {
            Query::Overlap | Query::Touch => true,
            Query::Holds => false,
        }
    }
}

/// Whether `rect` is inverted, `x0 > x1` or `y0 > y1`.
fn is_inverted(rect: &Rect) -> bool {
    rect.x0 > rect.x1 || rect.y0 > rect.y1
}

/// Whether `rect` holds the point `(x, y)` as a rectangle holds its own lower
/// left corner, half-open: `x0 <= x < x1` and `y0 <= y < y1`.
#[must_use]
pub fn holds(rect: &Rect, x: i64, y: i64) -> bool {
    rect.x0 <= x && x < rect.x1 && rect.y0 <= y && y < rect.y1
}

/// A static spatial index over rectangles (a cell's polys, diffusion regions
/// or implants, or the rectangles of a [`PointLookup`]): answers
/// [`Query::Overlap`] (`Rect::overlaps`), [`Query::Touch`] (`Rect::touches`)
/// or [`Query::Holds`] ([`holds`]) queries, returning matching indices in
/// strictly ascending order (the rectangles' order).
///
/// Built as an iterative, balanced centroid-bounds BVH when both the shapes
/// and the queries pass their small thresholds; otherwise scans in place
/// with no heap allocation. Leaves are stored in ascending order, and
/// identical stacked rectangles collapse into one leaf so degenerate copies
/// don't build empty depth or require re-sorting. Inverted rectangles
/// (`x0 > x1 || y0 > y1`), which only a caller that doesn't check its
/// rectangles gives, are kept apart and included in every overlap or touch
/// query, and an inverted query rectangle of either returns every index in
/// order; a point query is exact, as no inverted rectangle holds a point.
///
/// Worst case: when `k` distinct shapes genuinely overlap or touch a query
/// (for instance `n` concentric or coincident shapes overlapping `n`
/// channels), the query visits all `k` candidates (`O(k)` when one leaf or
/// already ordered, `O(k log k)` when candidates from several leaves are
/// sorted back into order). Edge-only polys and implants, and
/// corner-only diffusion touches, are rejected at subtree bounds where
/// those bounds miss the query: a stack of identical ones at the root.
/// Edge-only shapes spread along both of a query's edges can leave mixed
/// leaves whose bounds overlap it, so that the query visits leaves in
/// proportion to their number while returning none.
#[derive(Clone, Debug)]
pub struct RectIndex(Built);

/// A [`RectIndex`] as built: a scan of so many rectangles, or a tree.
#[derive(Clone, Debug)]
enum Built {
    Small(usize),
    Tree {
        len: usize,
        entries: Vec<(Rect, usize)>,
        nodes: Vec<Node>,
        inverted: Vec<usize>,
    },
}

impl RectIndex {
    /// The index of `rects`, which `queries` queries will read: a scan of
    /// a few rectangles, or for a few queries, and a tree otherwise.
    #[must_use]
    pub fn build(rects: impl ExactSizeIterator<Item = Rect>, queries: usize) -> RectIndex {
        let len = rects.len();
        if len <= SMALL_SHAPES || queries < SMALL_QUERIES {
            return RectIndex(Built::Small(len));
        }
        let mut entries: Vec<(Rect, usize)> = Vec::with_capacity(len);
        let mut inverted: Vec<usize> = Vec::new();
        for (idx, r) in rects.enumerate() {
            if r.x0 > r.x1 || r.y0 > r.y1 {
                inverted.push(idx);
            } else {
                entries.push((r, idx));
            }
        }
        if entries.is_empty() {
            return RectIndex(Built::Tree {
                len,
                entries,
                nodes: Vec::new(),
                inverted,
            });
        }
        let mut nodes: Vec<Node> = Vec::with_capacity(2 * (entries.len() / LEAF + 1));
        nodes.push(Node {
            bbox: Rect::new(0, 0, 0, 0),
            kind: NodeKind::Leaf { start: 0, end: 0 },
        });
        let mut work: Vec<(usize, usize, usize)> = vec![(0, 0, entries.len())];
        while let Some((node_idx, start, end)) = work.pop() {
            let mut bbox = entries[start].0;
            let mut min_cx = i128::from(bbox.x0) + i128::from(bbox.x1);
            let mut max_cx = min_cx;
            let mut min_cy = i128::from(bbox.y0) + i128::from(bbox.y1);
            let mut max_cy = min_cy;
            let mut all_same = true;
            for &(r, _) in &entries[start + 1..end] {
                if r != bbox {
                    all_same = false;
                }
                bbox = bbox.union(&r);
                let cx = i128::from(r.x0) + i128::from(r.x1);
                let cy = i128::from(r.y0) + i128::from(r.y1);
                min_cx = min_cx.min(cx);
                max_cx = max_cx.max(cx);
                min_cy = min_cy.min(cy);
                max_cy = max_cy.max(cy);
            }
            if end - start <= LEAF || all_same {
                entries[start..end].sort_unstable_by_key(|&(_, idx)| idx);
                nodes[node_idx] = Node {
                    bbox,
                    kind: NodeKind::Leaf { start, end },
                };
                continue;
            }
            let mid = start + (end - start) / 2;
            let split_x = (max_cx - min_cx) >= (max_cy - min_cy);
            entries[start..end].select_nth_unstable_by_key(mid - start, |&(r, _)| {
                if split_x {
                    i128::from(r.x0) + i128::from(r.x1)
                } else {
                    i128::from(r.y0) + i128::from(r.y1)
                }
            });
            let left = nodes.len();
            nodes.push(Node {
                bbox: Rect::new(0, 0, 0, 0),
                kind: NodeKind::Leaf { start: 0, end: 0 },
            });
            let right = nodes.len();
            nodes.push(Node {
                bbox: Rect::new(0, 0, 0, 0),
                kind: NodeKind::Leaf { start: 0, end: 0 },
            });
            nodes[node_idx] = Node {
                bbox,
                kind: NodeKind::Branch { left, right },
            };
            work.push((right, mid, end));
            work.push((left, start, mid));
        }
        RectIndex(Built::Tree {
            len,
            entries,
            nodes,
            inverted,
        })
    }

    /// Writes into `out` every index whose rectangle satisfies `kind` against
    /// `query`, in strictly ascending order (the rectangles' order), clearing
    /// `out` first, of the rectangle at each index, `rect_at`, the one that
    /// `build` was given there; and returns how many rectangles a scan, or
    /// nodes a tree, it visited, which tests bound.
    pub fn candidates(
        &self,
        kind: Query,
        rect_at: impl Fn(usize) -> Rect,
        query: &Rect,
        out: &mut Vec<usize>,
    ) -> usize {
        out.clear();
        let mut visits = 0;
        match &self.0 {
            Built::Small(len) => {
                let inverted_query = kind.lenient() && is_inverted(query);
                for idx in 0..*len {
                    visits += 1;
                    if inverted_query {
                        out.push(idx);
                    } else {
                        let r = rect_at(idx);
                        if (kind.lenient() && is_inverted(&r)) || kind.matches(&r, query) {
                            out.push(idx);
                        }
                    }
                }
            }
            Built::Tree {
                len,
                entries,
                nodes,
                inverted,
            } => {
                if kind.lenient() && is_inverted(query) {
                    out.extend(0..*len);
                    return visits;
                }
                if !nodes.is_empty() && kind.matches(&nodes[0].bbox, query) {
                    // Depth is at most ceil(log2(len / LEAF)) <= 55 for any
                    // addressable slice of `(Rect, usize)`, so 64 slots
                    // suffice without heap allocation.
                    let mut stack = [0usize; 64];
                    let mut top = 1usize;
                    stack[0] = 0;
                    while top > 0 {
                        top -= 1;
                        let node = &nodes[stack[top]];
                        visits += 1;
                        match node.kind {
                            NodeKind::Leaf { start, end } => {
                                for &(r, idx) in &entries[start..end] {
                                    if kind.matches(&r, query) {
                                        out.push(idx);
                                    }
                                }
                            }
                            NodeKind::Branch { left, right } => {
                                if kind.matches(&nodes[right].bbox, query) {
                                    stack[top] = right;
                                    top += 1;
                                }
                                if kind.matches(&nodes[left].bbox, query) {
                                    stack[top] = left;
                                    top += 1;
                                }
                            }
                        }
                    }
                }
                if kind.lenient() {
                    out.extend_from_slice(inverted);
                }
                if out.windows(2).any(|w| w[0] > w[1]) {
                    out.sort_unstable();
                }
            }
        }
        visits
    }
}

/// Rectangles, each by its index among them, and the lookup of those that
/// hold a point (`Query::Holds`): a layout's strips and plates
/// (placed_passives.rs's `Drawn`) and a cell's recognised fingers' channels
/// (spec/dut/places/places.rs's `extracted`). Their index ([`RectIndex`]) is
/// built at the first lookup, so that a reader that looks no point up builds
/// none, and every later lookup reads it.
#[derive(Clone, Debug)]
pub struct PointLookup {
    rects: Vec<Rect>,
    index: OnceLock<RectIndex>,
}

impl PointLookup {
    /// The lookup of `rects`, which builds no index yet.
    #[must_use]
    pub fn new(rects: Vec<Rect>) -> PointLookup {
        PointLookup {
            rects,
            index: OnceLock::new(),
        }
    }

    /// Writes into `out` the index of each rectangle that holds `(x, y)` as
    /// a rectangle holds its own lower left corner, `x0 <= x < x1` and
    /// `y0 <= y < y1` ([`holds`]), in ascending order, clearing `out` first;
    /// and returns how many rectangles or nodes it visited, which tests bound.
    pub fn holding(&self, (x, y): (i64, i64), out: &mut Vec<usize>) -> usize {
        // As many queries as any: a reader looks up every card's point.
        let index =
            (self.index).get_or_init(|| RectIndex::build(self.rects.iter().copied(), usize::MAX));
        index.candidates(
            Query::Holds,
            |at| self.rects[at],
            &Rect::new(x, y, x, y),
            out,
        )
    }
}
