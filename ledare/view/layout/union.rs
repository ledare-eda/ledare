//! Exact orthogonal rectangle union in integer coordinates.
//!
//! Given a set of axis-aligned rectangles `[x0, y0, x1, y1]` (on one layer and
//! group), computes the exact boundary loops of their union as closed
//! orthogonal polygons with no redundant collinear vertices and no interior
//! seam lines between touching or overlapping rectangles.
//!
//! Outer boundaries are wound counterclockwise (positive signed area in Y-up
//! coordinates) and holes clockwise (negative signed area), matching Canvas
//! 2D's `nonzero` fill rule directly.

use std::collections::BTreeMap;

/// An axis-aligned rectangle `[x0, y0, x1, y1]` with `x0 < x1` and `y0 < y1`.
pub type RectI64 = [i64; 4];

/// A closed orthogonal polygon loop as `(x, y)` vertices without repeating the
/// opening vertex.
pub type Loop = Vec<(i64, i64)>;

/// Computes the exact orthogonal union boundary loops of `rects`.
///
/// Empty or degenerate rectangles (`x0 >= x1` or `y0 >= y1`) are ignored.
/// Deterministic: output depends only on the geometric union, never on hash
/// iteration order.
#[must_use]
pub fn union_rects(rects: &[RectI64]) -> Vec<Loop> {
    let valid: Vec<RectI64> = rects
        .iter()
        .copied()
        .filter(|&[x0, y0, x1, y1]| x0 < x1 && y0 < y1)
        .collect();
    if valid.is_empty() {
        return Vec::new();
    }
    if valid.len() == 1 {
        let [x0, y0, x1, y1] = valid[0];
        return vec![vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]];
    }

    let mut ys: Vec<i64> = Vec::with_capacity(valid.len() * 2);
    for &[_, y0, _, y1] in &valid {
        ys.push(y0);
        ys.push(y1);
    }
    ys.sort_unstable();
    ys.dedup();

    // Directed boundary segments stored as `start -> Vec<end>`.
    // In Y-up coordinates, outer boundaries are CCW:
    //   bottom: left -> right
    //   right:  bottom -> top
    //   top:    right -> left
    //   left:   top -> bottom
    // Holes automatically get the opposite (CW) winding.
    let mut horizontal: Vec<((i64, i64), (i64, i64))> = Vec::new();
    let mut vertical_by_x: BTreeMap<i64, Vec<(i64, i64, bool)>> = BTreeMap::new();

    let mut prev: Vec<(i64, i64)> = Vec::new();
    for slab in 0..ys.len() {
        let y = ys[slab];
        let cur = if slab + 1 < ys.len() {
            let y_next = ys[slab + 1];
            let mut spans: Vec<(i64, i64)> = valid
                .iter()
                .filter(|&&[_, ry0, _, ry1]| ry0 <= y && ry1 >= y_next)
                .map(|&[rx0, _, rx1, _]| (rx0, rx1))
                .collect();
            merge_spans(&mut spans);
            for &(x0, x1) in &spans {
                // Right boundary goes up (y -> y_next); left boundary goes down (y_next -> y).
                vertical_by_x.entry(x1).or_default().push((y, y_next, true));
                vertical_by_x
                    .entry(x0)
                    .or_default()
                    .push((y, y_next, false));
            }
            spans
        } else {
            Vec::new()
        };

        // Horizontal boundary edges at `y` come from the symmetric difference
        // between `prev` (below `y`) and `cur` (above `y`).
        for (a, b) in difference(&cur, &prev) {
            // Entering interior moving up => bottom edge => left to right.
            horizontal.push(((a, y), (b, y)));
        }
        for (a, b) in difference(&prev, &cur) {
            // Leaving interior moving up => top edge => right to left.
            horizontal.push(((b, y), (a, y)));
        }
        prev = cur;
    }

    // Coalesce contiguous vertical segments with the same x and direction,
    // and cancel opposite-direction overlaps (which cannot happen on merged
    // intervals, though adjacent slabs with matching direction do merge).
    let mut adj: BTreeMap<(i64, i64), Vec<(i64, i64)>> = BTreeMap::new();
    for (start, end) in horizontal {
        adj.entry(start).or_default().push(end);
    }
    for (x, mut segs) in vertical_by_x {
        segs.sort_unstable();
        let mut idx = 0;
        while idx < segs.len() {
            let (y0, mut y1, up) = segs[idx];
            idx += 1;
            while idx < segs.len() && segs[idx].2 == up && segs[idx].0 == y1 {
                y1 = segs[idx].1;
                idx += 1;
            }
            if up {
                adj.entry((x, y0)).or_default().push((x, y1));
            } else {
                adj.entry((x, y1)).or_default().push((x, y0));
            }
        }
    }

    // Trace all directed cycles cleanly. At a 4-way corner-touching vertex
    // (out-degree 2), choose the right-turn (smallest CCW angle / stay inside
    // own component) so loops never self-intersect.
    let mut loops: Vec<Loop> = Vec::new();
    let starts: Vec<(i64, i64)> = adj.keys().copied().collect();
    for start in starts {
        loop {
            let next_opt = adj.get_mut(&start).and_then(|v| {
                if v.is_empty() {
                    None
                } else {
                    Some(v.remove(0))
                }
            });
            let Some(mut curr) = next_opt else {
                break;
            };
            let mut prev_pt = start;
            let mut ring: Loop = vec![start];
            while curr != start {
                ring.push(curr);
                let in_dx = (curr.0 - prev_pt.0).signum();
                let in_dy = (curr.1 - prev_pt.1).signum();
                let Some(candidates) = adj.get_mut(&curr) else {
                    break;
                };
                if candidates.is_empty() {
                    break;
                }
                let pick = pick_turn(curr, (in_dx, in_dy), candidates);
                let next = candidates.remove(pick);
                prev_pt = curr;
                curr = next;
            }
            simplify_loop(&mut ring);
            if ring.len() >= 4 {
                loops.push(ring);
            }
        }
    }
    loops
}

/// Converts integer-scaled loops back to floating-point coordinates by
/// dividing by `scale`.
#[must_use]
pub fn unscale_loops(loops: &[Loop], scale: f64) -> Vec<Vec<(f64, f64)>> {
    loops
        .iter()
        .map(|ring| {
            ring.iter()
                .map(|&(x, y)| (x as f64 / scale, y as f64 / scale))
                .collect()
        })
        .collect()
}

/// Computes the union of floating-point rectangles quantized at `scale`
/// (e.g., `10.0` for 0.1-unit logical precision or `1.0` for integer nm).
#[must_use]
pub fn union_f64_rects(rects: &[[f64; 4]], scale: f64) -> Vec<Vec<(f64, f64)>> {
    let scaled: Vec<RectI64> = rects
        .iter()
        .map(|&[x0, y0, x1, y1]| {
            #[allow(clippy::cast_possible_truncation)]
            [
                (x0 * scale).round() as i64,
                (y0 * scale).round() as i64,
                (x1 * scale).round() as i64,
                (y1 * scale).round() as i64,
            ]
        })
        .collect();
    unscale_loops(&union_rects(&scaled), scale)
}

/// Merges overlapping or abutting closed intervals `[a, b]` in place.
fn merge_spans(spans: &mut Vec<(i64, i64)>) {
    if spans.is_empty() {
        return;
    }
    spans.sort_unstable();
    let mut write = 0;
    for read in 1..spans.len() {
        if spans[read].0 <= spans[write].1 {
            spans[write].1 = spans[write].1.max(spans[read].1);
        } else {
            write += 1;
            spans[write] = spans[read];
        }
    }
    spans.truncate(write + 1);
}

/// Returns the disjoint intervals in `a \ b`, where both `a` and `b` are
/// sorted, disjoint, non-empty intervals.
fn difference(a: &[(i64, i64)], b: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    let mut j = 0;
    for &(mut lo, hi) in a {
        while j < b.len() && b[j].1 <= lo {
            j += 1;
        }
        let mut k = j;
        while k < b.len() && b[k].0 < hi {
            if b[k].0 > lo {
                out.push((lo, b[k].0));
            }
            lo = lo.max(b[k].1);
            if lo >= hi {
                break;
            }
            k += 1;
        }
        if lo < hi {
            out.push((lo, hi));
        }
    }
    out
}

/// Picks the outgoing edge at `curr` given incoming unit axis direction
/// `(in_dx, in_dy)`. Outer boundaries are CCW (interior on the left), so
/// preferring a left turn at 4-way corner-touching vertices keeps each
/// square as its own simple loop rather than merging into a figure-eight.
fn pick_turn(curr: (i64, i64), in_dir: (i64, i64), candidates: &[(i64, i64)]) -> usize {
    if candidates.len() == 1 {
        return 0;
    }
    // Left turn of (dx, dy) in Y-up is (-dy, dx); straight is (dx, dy);
    // right turn is (dy, -dx).
    let left = (-in_dir.1, in_dir.0);
    let right = (in_dir.1, -in_dir.0);
    let score = |pt: (i64, i64)| -> u8 {
        let dir = ((pt.0 - curr.0).signum(), (pt.1 - curr.1).signum());
        if dir == left {
            0
        } else if dir == in_dir {
            1
        } else if dir == right {
            2
        } else {
            3
        }
    };
    candidates
        .iter()
        .enumerate()
        .min_by_key(|&(_, &pt)| score(pt))
        .map_or(0, |(idx, _)| idx)
}

/// Removes consecutive duplicate or collinear vertices around a closed loop.
fn simplify_loop(ring: &mut Loop) {
    if ring.len() < 3 {
        return;
    }
    let mut changed = true;
    while changed && ring.len() >= 3 {
        changed = false;
        let mut next = Vec::with_capacity(ring.len());
        let n = ring.len();
        for i in 0..n {
            let prev = ring[(i + n - 1) % n];
            let curr = ring[i];
            let after = ring[(i + 1) % n];
            let collinear =
                (prev.0 == curr.0 && curr.0 == after.0) || (prev.1 == curr.1 && curr.1 == after.1);
            if !collinear && curr != prev {
                next.push(curr);
            } else {
                changed = true;
            }
        }
        *ring = next;
    }
}
