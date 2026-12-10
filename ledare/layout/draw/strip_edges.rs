// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Where a layout of several frames' strips meet (proposals/done/frame_fill.md,
//! "Each frame's strip"; decisions/layout_library.md, "The drawing program
//! writes a layout of several frames' strips, ..."). Each seam stands in the
//! gap between two neighbouring frames' envelopes, never inside a frame's
//! rows. A frame mirrored left to right needs its strip to reach as far on
//! each side of its axis as on the other, so that the fill mirrors all of
//! it, of its strip's outer edges as they finally stand, the box's edges
//! beyond the first and the last strip. Of the gap between frame `i` on its
//! left and frame `i + 1` on its right:
//!
//! - frame `i`, mirrored about `a`, its left edge `L` (the seam before, or
//!   the box's left edge), needs the seam at `2a - L`;
//! - frame `i + 1`, mirrored about `b`, needs the seam at `2b - R`, `R` its
//!   right edge: the box's right edge of the last frame, else the next seam,
//!   which can stand anywhere in the next gap, so the seam anywhere from
//!   which the next can mirror it there, `2b - x1` to `2b - x0` of that
//!   gap's `x0` to `x1`.
//!
//! The seam is the gap's middle, rounded down to the grid, clamped into what
//! both neighbours' needs allow and then into the gap, so that a need the
//! gap can't meet is met as nearly as the gap allows; where the needs
//! conflict, no position meeting both, it is the gap's middle clamped into
//! the gap. A frame mirrored top to bottom alone needs nothing across.
//!
//! One pass left to right settles every seam, a step for each gap: a seam's
//! needs read the seam on its left, settled in the step before, and of the
//! frames on its right only their envelopes and the box, which no step
//! moves, so no seam waits on a seam after it. A frame `i + 1` mirrored
//! between two seams is met in two steps: the first seam stands where the
//! next gap can mirror it, and the next step stands the second seam at its
//! mirror. The pass looks one gap ahead: before two frames mirrored in a
//! row, a seam that no frame on its left fixes stands where the first can
//! mirror it, though perhaps not where the second can then mirror that,
//! where a look further ahead might have found a seam meeting both.

use cell_rust_proto::ledare::FillStrip;
use placed_rust_proto::ledare::rows::Rows;

#[cfg(test)]
#[path = "strip_edges_tests.rs"]
mod tests;

/// A frame of a layout of several frames, as its strip's edges read it: its
/// rows' envelope across, `x0` to `x1` in nm, and its axis, x = `axis`, where
/// its strip is mirrored left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Framed {
    pub x0: i64,
    pub x1: i64,
    pub axis: Option<i64>,
}

/// Each of `frames`' strips' edges across, left to right, in a box from
/// `box_x0` to `box_x1` across, on the grid `grid`: the first from the box's
/// left edge and the last to its right, each seam between where the
/// module's doc says.
pub fn edges(frames: &[Framed], box_x0: i64, box_x1: i64, grid: i64) -> Vec<(i64, i64)> {
    let grid = i128::from(grid.max(1));
    let mut seams: Vec<i128> = Vec::new();
    for (i, pair) in frames.windows(2).enumerate() {
        let (left, right) = (pair[0], pair[1]);
        let g0 = i128::from(left.x1);
        let g1 = i128::from(right.x0).max(g0);
        let middle = (g0 + g1).div_euclid(2).div_euclid(grid) * grid;
        // What both neighbours' needs allow, unbounded where neither has one.
        let mut lo = i128::MIN;
        let mut hi = i128::MAX;
        if let Some(a) = left.axis {
            let l = seams.last().copied().unwrap_or(i128::from(box_x0));
            let at = 2 * i128::from(a) - l;
            (lo, hi) = (lo.max(at), hi.min(at));
        }
        if let Some(b) = right.axis {
            // Where the right frame's right edge can stand: the next gap, or
            // the box's right edge of the last frame.
            let (r0, r1) = match frames.get(i + 2) {
                Some(next) => (
                    i128::from(right.x1),
                    i128::from(next.x0).max(i128::from(right.x1)),
                ),
                None => (i128::from(box_x1), i128::from(box_x1)),
            };
            let b = i128::from(b);
            (lo, hi) = (lo.max(2 * b - r1), hi.min(2 * b - r0));
        }
        let seam = if lo <= hi {
            middle.clamp(lo, hi).clamp(g0, g1)
        } else {
            middle.clamp(g0, g1)
        };
        seams.push(seam);
    }
    // Within the 64 bits that the envelopes' edges and the box stand in:
    // each seam is clamped into a gap between two of them.
    let seams: Vec<i64> = seams.into_iter().map(|s| s as i64).collect();
    let starts = std::iter::once(box_x0).chain(seams.iter().copied());
    let ends = seams.iter().copied().chain(std::iter::once(box_x1));
    starts.zip(ends).collect()
}

/// Stands `strips`, a strip of each of `rows`' frames in their order, each
/// mirrored left to right about its `axis_x` where it has one, across the
/// box from `box_x0` to `box_x1`, at the edges that `edges` gives them on
/// the grid `grid`; refused, naming the first that differs, where a strip's
/// frame isn't the rows' frame in its place, which is Ledare's fault.
pub fn span(
    strips: &mut [FillStrip],
    rows: &Rows,
    box_x0: i64,
    box_x1: i64,
    grid: i64,
) -> Result<(), String> {
    for at in 0..strips.len().max(rows.frames.len()) {
        let strip = strips.get(at).map(|s| s.frame.as_str());
        let frame = rows.frames.get(at).map(|f| f.name.as_str());
        if strip != frame {
            return Err(format!(
                "the strip of the frame {} stands where the rows place the frame {}",
                strip.unwrap_or("(none)"),
                frame.unwrap_or("(none)")
            ));
        }
    }
    let framed: Vec<Framed> = (rows.frames.iter().zip(strips.iter()))
        .map(|(frame, strip)| {
            let envelope = frame.envelope.as_option();
            Framed {
                x0: envelope.map_or(0, |r| r.x0),
                x1: envelope.map_or(0, |r| r.x1),
                axis: strip.axis_x,
            }
        })
        .collect();
    for (strip, (x0, x1)) in strips.iter_mut().zip(edges(&framed, box_x0, box_x1, grid)) {
        strip.x0 = x0;
        strip.x1 = x1;
    }
    Ok(())
}
