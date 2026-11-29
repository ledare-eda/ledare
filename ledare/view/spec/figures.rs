// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The figures that measurement types show of their calls (figure.proto,
//! measurement_type.py's `show`), as the page's data holds them: each
//! continuous curve thinned to at most `MOST_POINTS` points (`thinned`: an
//! even sweep's shared stride where it has no gaps on the panel's drawn scales
//! and stays within 1 % of `y`'s drawable span of every dropped point on those
//! scales, carrying the two samples either side of each marker — or the sample
//! at it — beside the curve as full-precision `(uint16 slot, float64 x,
//! float64 y)` extras placed by grid position while the rest of the curve
//! stays quantized, else `along` along the curve's length with pinned marker
//! samples, preserved gaps, extremes and corners), while discrete point series
//! (`CurveKind::POINTS`) are never thinned and keep every point; each
//! continuous curve's abscissa quantized to uint16 on its axis's drawn scale
//! once in a shared table (splitting onto a separate uint16 grid inside a
//! narrower `open_x` so opening zoom up to 1024x stays sub-pixel), discrete
//! point abscissae as exact float32, and values uint16 between their least and
//! greatest, as the saved curves' are; markers and reference lines as they
//! are, which the page writes in its own number format, and the axes' units
//! for the reader (`display`).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap};
use std::fmt::Write as _;

/// The most points that a figure's curve keeps (`thinned`): fewer than a
/// saved curve's, as a page of many conditions holds many figures, and as
/// many as a plot 470 pixels wide shows apart.
pub const MOST_POINTS: usize = 120;

/// Share of a curve's finite y span past which an even sweep's stride
/// falls back to `along`: 1 %.
const INTERPOLATION_SHARE: f64 = 0.01;

/// Maximum deviation (0.1 % of whole and opening spans) a jointly-thinned
/// shared-abscissa group must hold every curve within unless the curve's own
/// individual thinning already exceeds it.
const GROUP_SHARE_TOL: f64 = 0.001;

/// Maximum global-extreme clipping (0.05 % of whole y span) allowed on a
/// jointly-thinned shared abscissa unless individual thinning clips more.
const GROUP_PEAK_CLIP_TOL: f64 = 0.0005;

/// Fraction of a curve's effective drawn y span past which a marker-pinned
/// sample carries an exact float64 extra record so the decoded curve passes
/// through its marker to well under a pixel at the 64x zoom limit (~0.20 px
/// vertically on a 400 px panel at 64x, ~0.72 px on a 1400 px axis, and just
/// above half a uint16 y step so flat plateaus emit no redundant extras).
const MARKER_PIXEL_TOL: f64 = 8e-6;

/// Upper bound on `members.len() * ux.len()` in `resolve_group` before
/// allocating the interpolated `uy_raw`/`uy_s` matrix (~4 MiB peak across both
/// f64 tables; the largest group across the six real gf180mcuD pages is
/// `double_tail`'s 25 × 1,452 = 36,300 cells, over 7× below this bound).
/// Larger groups fall back to same-raw-x subgroups first and then to
/// individual thinning so `resolve_group` stays bounded in memory and time.
const MAX_SHARED_UNION_CELLS: usize = 262_144;
use crate::display;
use crate::proto;
use crate::results_html::{base64, path_crosses_collection};

pub use figure_rust_proto::ledare::measurements::{
    Axis, Curve, CurveKind, Figure, Marker, OpenRange, Panel, Side,
};

fn js(text: &str) -> String {
    crate::html::json_string(text)
}

fn num(value: f64) -> String {
    if value.is_finite() {
        format!("{value}")
    } else {
        "null".to_string()
    }
}

/// An explicit marker value in the page's JSON: a JSON number where finite,
/// else the display word (`"inf"`, `"−inf"`, `"NaN"`) so it survives JSON and
/// stays distinct from `null` (no explicit value).
fn marker_value(value: f64) -> String {
    if value.is_finite() {
        format!("{value}")
    } else {
        js(&display::number(&display::significant(value)))
    }
}

fn side(side: &buffa::EnumValue<Side>) -> &'static str {
    match side.as_known() {
        Some(Side::X) => "x",
        Some(Side::Y) => "y",
        _ => "",
    }
}

fn axis_json(axis: Option<&Axis>) -> String {
    match axis {
        Some(axis) => format!(
            "[{},{},{}]",
            js(&axis.label),
            js(&display::unit(&axis.unit)),
            u8::from(axis.log)
        ),
        None => "[\"\",\"\",0]".to_string(),
    }
}

/// A candidate split of the open interval `(start, end)` at its worst
/// dropped point `at`, ordered by largest deviation first and smallest
/// indices on ties.
#[derive(Clone, Copy)]
struct Split {
    error: f64,
    at: usize,
    start: usize,
    end: usize,
}

impl PartialEq for Split {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Split {}

impl PartialOrd for Split {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Split {
    fn cmp(&self, other: &Self) -> Ordering {
        self.error
            .total_cmp(&other.error)
            .then_with(|| other.at.cmp(&self.at))
            .then_with(|| other.start.cmp(&self.start))
            .then_with(|| other.end.cmp(&self.end))
    }
}

/// How far `(xi, yi)` stands from the segment joining `a` and `b`, scaled
/// to spans `(sx, sy)`: vertical distance in `y / sy` where `xi` lies between
/// distinct `x[a]` and `x[b]`, else normalized Euclidean distance to the
/// segment, or distance to the finite end beside a gap. Non-finite coordinates
/// have deviation 0.
#[allow(clippy::too_many_arguments)]
fn deviation_point(
    x: &[f64],
    y: &[f64],
    sx: f64,
    sy: f64,
    a: usize,
    b: usize,
    xi: f64,
    yi: f64,
) -> f64 {
    if !xi.is_finite() || !yi.is_finite() {
        return 0.0;
    }
    let (xa, ya) = (x[a], y[a]);
    let (xb, yb) = (x[b], y[b]);
    let a_ok = xa.is_finite() && ya.is_finite();
    let b_ok = xb.is_finite() && yb.is_finite();
    match (a_ok, b_ok) {
        (true, true) => {
            let dx = xb - xa;
            let (lo, hi) = (xa.min(xb), xa.max(xb));
            if dx != 0.0 && dx.is_finite() && xi >= lo && xi <= hi {
                let t = (xi - xa) / dx;
                let expected = ya + (yb - ya) * t;
                return (yi - expected).abs() / sy;
            }
            let (ux, uy) = ((xb - xa) / sx, (yb - ya) / sy);
            let (px, py) = ((xi - xa) / sx, (yi - ya) / sy);
            let len2 = ux * ux + uy * uy;
            if len2 == 0.0 || !len2.is_finite() {
                return px.hypot(py);
            }
            let t = ((px * ux + py * uy) / len2).clamp(0.0, 1.0);
            (px - t * ux).hypot(py - t * uy)
        }
        (true, false) => (yi - ya).abs() / sy,
        (false, true) => (yi - yb).abs() / sy,
        (false, false) => 1.0,
    }
}

type SegmentClip = ((f64, f64), (f64, f64));

/// Clips segment `(x0, y0) -> (x1, y1)` to `[bx.0, bx.1] x [by.0, by.1]` using
/// Liang-Barsky, returning the clipped endpoints when the segment intersects
/// the box. Unbounded sides pass `f64::NEG_INFINITY` / `f64::INFINITY`.
fn clip_segment_to_box(
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    bx: (f64, f64),
    by: (f64, f64),
) -> Option<SegmentClip> {
    let mut t0 = 0.0_f64;
    let mut t1 = 1.0_f64;
    let dx = x1 - x0;
    let dy = y1 - y0;
    for (p, q) in [
        (-dx, x0 - bx.0),
        (dx, bx.1 - x0),
        (-dy, y0 - by.0),
        (dy, by.1 - y0),
    ] {
        if !q.is_finite() {
            continue;
        }
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                return None;
            }
        }
    }
    let at = |t: f64| {
        (
            (x0 + dx * t).clamp(bx.0, bx.1),
            (y0 + dy * t).clamp(by.0, by.1),
        )
    };
    let a = if t0 == 0.0 { (x0, y0) } else { at(t0) };
    let b = if t1 == 1.0 { (x1, y1) } else { at(t1) };
    Some((a, b))
}

/// Point on segment `(a, b)` corresponding to `(xi, yi)`: vertically aligned
/// at `xi` when `xi` lies between distinct `x[a]` and `x[b]`, else the closest
/// point on the segment in `(sx, sy)` units.
#[allow(clippy::too_many_arguments)]
fn point_on_segment(
    x: &[f64],
    y: &[f64],
    sx: f64,
    sy: f64,
    a: usize,
    b: usize,
    xi: f64,
    yi: f64,
) -> Option<(f64, f64)> {
    if !xi.is_finite() || !yi.is_finite() {
        return None;
    }
    let (xa, ya) = (x[a], y[a]);
    let (xb, yb) = (x[b], y[b]);
    if !xa.is_finite() || !ya.is_finite() || !xb.is_finite() || !yb.is_finite() {
        return None;
    }
    let dx = xb - xa;
    let (lo, hi) = (xa.min(xb), xa.max(xb));
    if dx != 0.0 && dx.is_finite() && xi >= lo && xi <= hi {
        let t = (xi - xa) / dx;
        return Some((xi, ya + (yb - ya) * t));
    }
    let (ux, uy) = ((xb - xa) / sx, (yb - ya) / sy);
    let (px, py) = ((xi - xa) / sx, (yi - ya) / sy);
    let len2 = ux * ux + uy * uy;
    if len2 == 0.0 || !len2.is_finite() {
        return Some((xa, ya));
    }
    let t = ((px * ux + py * uy) / len2).clamp(0.0, 1.0);
    Some((xa + (xb - xa) * t, ya + (yb - ya) * t))
}

/// Distance from `(px, py)` to the real polyline `start..=end` in `(sx, sy)`
/// units: minimum vertical distance over drawable segments whose x spans `px`
/// when any exist, else minimum normalized Euclidean distance to drawable
/// segments.
#[allow(clippy::too_many_arguments)]
fn distance_to_polyline(
    x: &[f64],
    y: &[f64],
    sx: f64,
    sy: f64,
    start: usize,
    end: usize,
    px: f64,
    py: f64,
) -> f64 {
    let mut best_vert = f64::INFINITY;
    let mut best_euclid = f64::INFINITY;
    for k in start..end {
        let (x0, y0, x1, y1) = (x[k], y[k], x[k + 1], y[k + 1]);
        if !x0.is_finite() || !y0.is_finite() || !x1.is_finite() || !y1.is_finite() {
            continue;
        }
        let dx = x1 - x0;
        let (lo, hi) = (x0.min(x1), x0.max(x1));
        if dx != 0.0 && dx.is_finite() && px >= lo && px <= hi {
            let expected = y0 + (y1 - y0) * ((px - x0) / dx);
            best_vert = best_vert.min((py - expected).abs() / sy);
        } else {
            let (ux, uy) = ((x1 - x0) / sx, (y1 - y0) / sy);
            let (qx, qy) = ((px - x0) / sx, (py - y0) / sy);
            let len2 = ux * ux + uy * uy;
            let d = if len2 == 0.0 || !len2.is_finite() {
                qx.hypot(qy)
            } else {
                let t = ((qx * ux + qy * uy) / len2).clamp(0.0, 1.0);
                (qx - t * ux).hypot(qy - t * uy)
            };
            best_euclid = best_euclid.min(d);
        }
    }
    if best_vert.is_finite() {
        best_vert
    } else if best_euclid.is_finite() {
        best_euclid
    } else {
        0.0
    }
}

/// Visibility mask and pre-clipped consecutive segments for an opening window
/// on drawn-scale coordinates `(xs, ys)`.
struct WindowMask {
    bx: (f64, f64),
    by: (f64, f64),
    in_win: Vec<bool>,
    visible: Vec<bool>,
    seg_clips: Vec<Option<SegmentClip>>,
}

impl WindowMask {
    fn new(xs: &[f64], ys: &[f64], drawable: &[bool], bx: (f64, f64), by: (f64, f64)) -> Self {
        let n = xs.len().min(ys.len());
        let in_win: Vec<bool> = (0..n)
            .map(|i| {
                drawable[i] && xs[i] >= bx.0 && xs[i] <= bx.1 && ys[i] >= by.0 && ys[i] <= by.1
            })
            .collect();
        let mut visible = in_win.clone();
        let mut seg_clips = vec![None; n.saturating_sub(1)];
        for i in 0..n.saturating_sub(1) {
            if drawable[i]
                && drawable[i + 1]
                && let Some(clip) = clip_segment_to_box(xs[i], ys[i], xs[i + 1], ys[i + 1], bx, by)
            {
                seg_clips[i] = Some(clip);
                visible[i] = true;
                visible[i + 1] = true;
            }
        }
        Self {
            bx,
            by,
            in_win,
            visible,
            seg_clips,
        }
    }

    fn contains(&self, px: f64, py: f64) -> bool {
        px.is_finite()
            && py.is_finite()
            && px >= self.bx.0
            && px <= self.bx.1
            && py >= self.by.0
            && py <= self.by.1
    }

    /// Clipped visible part of shortcut `(a, b)` inside the window, omitting
    /// zero-length touches at already-kept endpoints `a` or `b`.
    fn visible_chord(&self, x: &[f64], y: &[f64], a: usize, b: usize) -> Option<SegmentClip> {
        let (xa, ya, xb, yb) = (x[a], y[a], x[b], y[b]);
        if !xa.is_finite() || !ya.is_finite() || !xb.is_finite() || !yb.is_finite() {
            return None;
        }
        let ((cx0, cy0), (cx1, cy1)) = clip_segment_to_box(xa, ya, xb, yb, self.bx, self.by)?;
        let positive_len = cx0 != cx1 || cy0 != cy1;
        let interior_touch = (cx0, cy0) != (xa, ya) && (cx0, cy0) != (xb, yb);
        (positive_len || interior_touch).then_some(((cx0, cy0), (cx1, cy1)))
    }

    /// Whether any real curve segment in `a..b` has positive visible length
    /// inside the opening window (or touches the window away from `a` and `b`).
    fn real_has_visible_span(&self, x: &[f64], y: &[f64], a: usize, b: usize) -> bool {
        for k in a..b {
            if let Some(((cx0, cy0), (cx1, cy1))) = self.seg_clips.get(k).copied().flatten() {
                if cx0 != cx1 || cy0 != cy1 {
                    return true;
                }
                if (cx0, cy0) != (x[a], y[a]) && (cx0, cy0) != (x[b], y[b]) {
                    return true;
                }
            }
        }
        false
    }

    /// Deviation of dropped sample `i` (`a < i < b`) from segment `(a, b)` as
    /// seen inside the opening window in both directions: the real curve's
    /// visible parts against the shortcut, and the shortcut's visible part
    /// against the real curve at `i`.
    #[allow(clippy::too_many_arguments)]
    fn deviation(
        &self,
        x: &[f64],
        y: &[f64],
        sx: f64,
        sy: f64,
        a: usize,
        b: usize,
        i: usize,
        chord_visible: bool,
    ) -> f64 {
        let mut worst = 0.0_f64;
        if self.in_win[i] {
            return deviation_point(x, y, sx, sy, a, b, x[i], y[i]);
        }
        if self.visible[i] {
            for seg in [i.checked_sub(1), Some(i)] {
                let Some(s) = seg else {
                    continue;
                };
                if let Some(((cx0, cy0), (cx1, cy1))) = self.seg_clips.get(s).copied().flatten() {
                    worst = worst.max(deviation_point(x, y, sx, sy, a, b, cx0, cy0));
                    worst = worst.max(deviation_point(x, y, sx, sy, a, b, cx1, cy1));
                }
            }
        }
        if chord_visible
            && let Some((qx, qy)) = point_on_segment(x, y, sx, sy, a, b, x[i], y[i])
            && self.contains(qx, qy)
        {
            worst = worst.max(deviation_point(x, y, sx, sy, a, b, x[i], y[i]));
        }
        worst
    }
}

/// The dropped point in `(start, end)` farthest from the segment joining
/// `start` and `end`, if any stands off it.
fn worst_split(
    x: &[f64],
    y: &[f64],
    sx: f64,
    sy: f64,
    start: usize,
    end: usize,
    mask: Option<&WindowMask>,
) -> Option<Split> {
    if end <= start + 1 {
        return None;
    }
    let chord_clip = mask.and_then(|m| m.visible_chord(x, y, start, end));
    let chord_visible = chord_clip.is_some();
    let mut best_error = 0.0;
    let mut best_at = start + 1;
    let mut best_raw_error = 0.0;
    let mut best_raw_at = start + 1;
    for i in (start + 1)..end {
        let error = match mask {
            Some(m) => m.deviation(x, y, sx, sy, start, end, i, chord_visible),
            None => deviation_point(x, y, sx, sy, start, end, x[i], y[i]),
        };
        if error.is_finite() && error > best_error {
            best_error = error;
            best_at = i;
        }
        if chord_visible {
            let raw = deviation_point(x, y, sx, sy, start, end, x[i], y[i]);
            if raw.is_finite() && raw > best_raw_error {
                best_raw_error = raw;
                best_raw_at = i;
            }
        }
    }
    if let (Some(m), Some(((cx0, cy0), (cx1, cy1)))) = (mask, chord_clip) {
        // Direction 2: check the shortcut's visible endpoints and midpoint
        // against the real polyline, and treat a shortcut visible across a
        // stretch where the real curve is not visible at all as an error of at
        // least the window's full span (1.0).
        let mut chord_err: f64 = if !m.real_has_visible_span(x, y, start, end) {
            1.0
        } else {
            0.0
        };
        let mid = (0.5 * (cx0 + cx1), 0.5 * (cy0 + cy1));
        for (px, py) in [(cx0, cy0), mid, (cx1, cy1)] {
            if (px, py) == (x[start], y[start]) || (px, py) == (x[end], y[end]) {
                continue;
            }
            let d = distance_to_polyline(x, y, sx, sy, start, end, px, py);
            if d.is_finite() {
                chord_err = chord_err.max(d);
            }
        }
        if chord_err > best_error {
            best_error = chord_err;
            best_at = best_raw_at;
        }
    }
    (best_error > 0.0).then_some(Split {
        error: best_error,
        at: best_at,
        start,
        end,
    })
}

/// Whether any finite dropped point between consecutive indices of `kept`
/// stands farther than `INTERPOLATION_SHARE` of `y`'s finite span from the
/// straight line between its two kept neighbours, measured vertically on
/// `x`'s scale (caller passes `log10(x)` on a logarithmic x axis).
fn exceeds_interpolation_error(x: &[f64], y: &[f64], kept: &[usize]) -> bool {
    let (lo, hi) = y
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(v), b.max(v))
        });
    let span = hi - lo;
    if !span.is_finite() || span <= 0.0 {
        return false;
    }
    let limit = INTERPOLATION_SHARE * span;
    kept.windows(2).any(|w| {
        let (a, b) = (w[0], w[1]);
        let (xa, ya) = (x[a], y[a]);
        let (xb, yb) = (x[b], y[b]);
        if !xa.is_finite() || !ya.is_finite() || !xb.is_finite() || !yb.is_finite() {
            return false;
        }
        let dx = xb - xa;
        ((a + 1)..b).any(|i| {
            let (xi, yi) = (x[i], y[i]);
            if !xi.is_finite() || !yi.is_finite() {
                return false;
            }
            let expected = if dx != 0.0 && dx.is_finite() {
                ya + (yb - ya) * ((xi - xa) / dx)
            } else {
                ya
            };
            (yi - expected).abs() > limit
        })
    })
}

/// First non-finite index strictly inside `(a, b)`, if any.
fn first_gap(finite: &[bool], a: usize, b: usize) -> Option<usize> {
    ((a + 1)..b).find(|&i| !finite[i])
}

/// Inserts a finite index `idx` into `chosen` within `most`, also
/// inserting a separating non-finite index on either side if `idx` would
/// otherwise bridge a gap with a kept finite neighbour. Returns the newly
/// inserted indices in sorted order, or `None` if `idx` is already kept or
/// does not fit.
fn try_insert_finite(
    chosen: &mut BTreeSet<usize>,
    finite: &[bool],
    most: usize,
    all_gaps_kept: bool,
    idx: usize,
) -> Option<Vec<usize>> {
    if chosen.contains(&idx) {
        return None;
    }
    if all_gaps_kept {
        if chosen.len() >= most {
            return None;
        }
        chosen.insert(idx);
        return Some(vec![idx]);
    }
    let left_gap = chosen
        .range(..idx)
        .next_back()
        .copied()
        .filter(|&p| finite[p])
        .and_then(|p| first_gap(finite, p, idx));
    let right_gap = chosen
        .range(idx + 1..)
        .next()
        .copied()
        .filter(|&q| finite[q])
        .and_then(|q| first_gap(finite, idx, q));
    let need = 1 + usize::from(left_gap.is_some()) + usize::from(right_gap.is_some());
    if chosen.len() + need > most {
        return None;
    }
    let mut added = Vec::with_capacity(need);
    if let Some(g) = left_gap {
        chosen.insert(g);
        added.push(g);
    }
    chosen.insert(idx);
    added.push(idx);
    if let Some(g) = right_gap {
        chosen.insert(g);
        added.push(g);
    }
    Some(added)
}

/// Curve sample indices pinned by the panel's `markers` on the panel's drawn
/// scales (`log_x`, `log_y`): for each marker abscissa that lies within the
/// curve's drawable x range, the drawable samples either side of it (or the
/// sample at it, or the ends of a constant-x plateau at it), in deterministic
/// marker and curve order without duplicates. Any sample that its axis cannot
/// draw (non-finite, or non-positive on a logarithmic axis) is a gap and is
/// neither pinned nor bracketed across.
fn marker_pins(x: &[f64], y: &[f64], log_x: bool, log_y: bool, markers: &[f64]) -> Vec<usize> {
    let n = x.len().min(y.len());
    let ok = |i: usize| {
        x[i].is_finite() && (!log_x || x[i] > 0.0) && y[i].is_finite() && (!log_y || y[i] > 0.0)
    };
    let mut pins = Vec::new();
    let mut seen = BTreeSet::new();
    let mut push = |idx: usize| {
        if seen.insert(idx) {
            pins.push(idx);
        }
    };
    for &mx in markers {
        if !mx.is_finite() || (log_x && mx <= 0.0) {
            continue;
        }
        for i in 0..n {
            if !ok(i) {
                continue;
            }
            if x[i] == mx {
                let prev_same = i > 0 && ok(i - 1) && x[i - 1] == mx;
                let next_same = i + 1 < n && ok(i + 1) && x[i + 1] == mx;
                if !prev_same || !next_same {
                    push(i);
                }
            }
            if i + 1 < n && ok(i + 1) {
                let (xa, xb) = (x[i], x[i + 1]);
                if (xa < mx && mx < xb) || (xb < mx && mx < xa) {
                    push(i);
                    push(i + 1);
                }
            }
        }
    }
    pins
}

/// Every distinct non-empty collection path that `curve` belongs to:
/// `curve.collection` followed by any entries of `curve.more_collections`.
fn curve_collections(curve: &Curve) -> Vec<&str> {
    let mut out = Vec::new();
    if !curve.collection.is_empty() {
        out.push(curve.collection.as_str());
    }
    for extra in &curve.more_collections {
        if !extra.is_empty() && !out.contains(&extra.as_str()) {
            out.push(extra.as_str());
        }
    }
    out
}

/// The finite marker abscissae of `panel_markers` that apply to `curve`: a
/// curve naming a `key` and one or more collections takes markers that name
/// no member (`key.is_none()`) and markers whose field path crosses any of
/// its collections (`path_crosses_collection`) with the same `key`; an
/// unkeyed curve takes every finite marker of the panel.
fn curve_marker_xs(panel_markers: &[Marker], curve: &Curve) -> Vec<f64> {
    let cols = curve_collections(curve);
    let keyed = match curve.key.as_deref() {
        Some(k) if !cols.is_empty() => Some((cols.as_slice(), k)),
        _ => None,
    };
    panel_markers
        .iter()
        .filter(|m| m.x.is_finite())
        .filter(|m| match (keyed, m.key.as_deref()) {
            (Some((cols, ck)), Some(mk)) => {
                mk == ck
                    && cols
                        .iter()
                        .any(|col| path_crosses_collection(&m.field, col))
            }
            _ => true,
        })
        .map(|m| m.x)
        .collect()
}

/// Validated `(low, high)` bounds of an opening range on an axis with scale
/// `log`: finite, `low < high`, and positive when `log` is set.
fn open_range_bounds(range: Option<&OpenRange>, log: bool) -> Option<(f64, f64)> {
    let r = range?;
    (r.low.is_finite() && r.high.is_finite() && r.low < r.high && (!log || r.low > 0.0))
        .then_some((r.low, r.high))
}

fn open_range_json(range: Option<&OpenRange>, log: bool) -> Option<String> {
    let (lo, hi) = open_range_bounds(range, log)?;
    Some(format!("[{},{}]", num(lo), num(hi)))
}

/// The opening x range applicable to `panel` in `panel.x`'s unit: `Figure.open_x`
/// when `shared_x` is set and `panel.x` matches panel 0's unit and scale, else
/// `panel.open_x` when `shared_x` is not set.
fn panel_open_x(figure: &Figure, panel: &Panel, log_x: bool) -> Option<(f64, f64)> {
    if !figure.shared_x {
        return open_range_bounds(panel.open_x.as_option(), log_x);
    }
    let x0 = figure.panels.first().and_then(|p| p.x.as_option());
    let (lo, hi) = open_range_bounds(figure.open_x.as_option(), x0.is_some_and(|a| a.log))?;
    if let (Some(x0), Some(xp)) = (x0, panel.x.as_option())
        && (x0.unit != xp.unit || x0.log != xp.log)
    {
        return None;
    }
    Some((lo, hi))
}

/// Which points of a curve of `n` points a page keeps: all of them up to
/// `most`; of a `most` of 0 or 1 the first `most` points; else, of a
/// `most` of at least 2, what these steps add in their order, each only
/// while `most` lasts:
///
/// 1. Both ends.
/// 2. The pinned indices `pins`, in order. Pins are finite samples, as
///    `marker_pins` gives them; one that is not is ignored. A pin is taken
///    with the non-finite samples that part it from its kept neighbours,
///    and dropped where it does not fit with them, so that a gap is kept
///    before a pin.
/// 3. The gaps between finite runs. Where every gap that still lacks a
///    sample fits, each gets one non-finite sample, and then the finite
///    samples that border missing ones. Otherwise a separating non-finite
///    sample is kept between two adjacent kept finite points that would
///    join across missing data, the first such sample between them;
///    several gaps between one such pair show as one.
/// 4. The least and greatest values of equal-length stretches along the
///    curve, each axis scaled to its span, on at most half of what is left
///    of `most`.
/// 5. Dropped points that stand off the polyline of the points kept so
///    far, the farthest candidate first, as the loop at the function's end
///    finds them.
///
/// A point of steps 4 and 5 is added only if it fits with the separating
/// samples that it needs, else dropped. So a drawn segment crosses a gap
/// only where the ends and the pins leave no room for its separator, as
/// both ends of `[finite, NaN, finite]` fill a `most` of 2.
///
/// With the page's budget this keeps as many points where the curve
/// sweeps fast as where it lingers, as a gain against an output needs,
/// and holds pinned marker samples, gaps, and the peaks and corners that
/// stand farthest from the kept polyline; a budget of a few points keeps
/// the farthest of them only.
///
/// The returned indices are sorted without repeats and never exceed
/// `most`.
fn finite_runs(finite: &[bool]) -> Vec<(usize, usize)> {
    let n = finite.len();
    let mut runs = Vec::new();
    let mut i = 0;
    while i < n {
        if finite[i] {
            let start = i;
            while i + 1 < n && finite[i + 1] {
                i += 1;
            }
            runs.push((start, i));
        }
        i += 1;
    }
    runs
}

/// Shared arc-length bucket seeding and farthest-point heap refinement used by
/// both whole-curve `along` and opening-window refinement (`thinned_with_open`).
#[allow(clippy::too_many_arguments)]
fn refine_along(
    x: &[f64],
    y: &[f64],
    finite: &[bool],
    sx: f64,
    sy: f64,
    cap: usize,
    all_gaps_kept: bool,
    mask: Option<&WindowMask>,
    seed_buckets: bool,
    stop_tol: f64,
    chosen: &mut BTreeSet<usize>,
) {
    let n = x.len().min(y.len());
    if seed_buckets {
        let buckets = cap.saturating_sub(chosen.len()) / 4;
        if buckets > 0 {
            let mut length = vec![0.0; n];
            for i in 1..n {
                let step = match mask {
                    Some(m) => match m.seg_clips[i - 1] {
                        Some(((x0, y0), (x1, y1))) => ((x1 - x0) / sx).hypot((y1 - y0) / sy),
                        None => 0.0,
                    },
                    None => ((x[i] - x[i - 1]) / sx).hypot((y[i] - y[i - 1]) / sy),
                };
                length[i] = length[i - 1] + if step.is_finite() { step } else { 0.0 };
            }
            let total = length[n - 1];
            if total.is_finite() && total > 0.0 {
                let mut start = 0;
                for b in 1..=buckets {
                    if start >= n {
                        break;
                    }
                    let end_at = if b == buckets {
                        total
                    } else {
                        total * b as f64 / buckets as f64
                    };
                    if length[start] > end_at {
                        continue;
                    }
                    let mut end = start;
                    while end + 1 < n && length[end + 1] <= end_at {
                        end += 1;
                    }
                    let range = start..=end;
                    let pick = |better: fn(f64, f64) -> bool| {
                        range
                            .clone()
                            .filter(|&i| finite[i] && mask.is_none_or(|m| m.visible[i]))
                            .reduce(|a, i| if better(y[i], y[a]) { i } else { a })
                    };
                    if let Some(i) = pick(|a, b| a < b) {
                        let _ = try_insert_finite(chosen, finite, cap, all_gaps_kept, i);
                    }
                    if let Some(i) = pick(|a, b| a > b) {
                        let _ = try_insert_finite(chosen, finite, cap, all_gaps_kept, i);
                    }
                    start = end + 1;
                }
            }
        }
    }
    let seed: Vec<usize> = chosen.iter().copied().collect();
    let mut heap = BinaryHeap::new();
    for pair in seed.windows(2) {
        if let Some(split) = worst_split(x, y, sx, sy, pair[0], pair[1], mask)
            && split.error > stop_tol
        {
            heap.push(split);
        }
    }
    while chosen.len() < cap {
        let Some(split) = heap.pop() else {
            break;
        };
        if split.error <= stop_tol {
            break;
        }
        let Some(added) = try_insert_finite(chosen, finite, cap, all_gaps_kept, split.at) else {
            continue;
        };
        let mut edges = Vec::with_capacity(added.len() + 2);
        edges.push(split.start);
        edges.extend(added);
        edges.push(split.end);
        for pair in edges.windows(2) {
            if let Some(sub) = worst_split(x, y, sx, sy, pair[0], pair[1], mask)
                && sub.error > stop_tol
            {
                heap.push(sub);
            }
        }
    }
}

pub fn along(x: &[f64], y: &[f64], most: usize, pins: &[usize]) -> Vec<usize> {
    let n = x.len().min(y.len());
    if n <= most {
        return (0..n).collect();
    }
    if most <= 1 {
        return (0..most).collect();
    }
    let finite: Vec<bool> = (0..n)
        .map(|i| x[i].is_finite() && y[i].is_finite())
        .collect();
    let runs = finite_runs(&finite);
    let span = |v: &[f64]| {
        let (lo, hi) = v
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
                (a.min(v), b.max(v))
            });
        let diff = hi - lo;
        if diff.is_finite() && diff > 0.0 {
            diff
        } else {
            1.0
        }
    };
    let (sx, sy) = (span(&x[..n]), span(&y[..n]));
    let mut chosen = BTreeSet::from([0, n - 1]);
    // Pins come out of `most`, each with the gap samples that part it from
    // its kept neighbours, so that no pin joins two runs across a gap. A
    // pin that does not fit with them is dropped, and later pins that fit
    // are still taken.
    for &p in pins {
        if p < n && finite[p] {
            let _ = try_insert_finite(&mut chosen, &finite, most, false, p);
        }
    }
    // Preserve non-finite gaps between finite runs. When every gap fits,
    // keep one non-finite index per gap and then each gap-adjacent finite
    // run end that fits so drawn segments reach right up to each gap. When
    // gaps exceed the remaining budget, break any already-bridged kept pair
    // first and guard subsequent finite insertions in `try_insert_finite`.
    // A gap that a pin's separator already stands in needs no other.
    let missing: Vec<usize> = runs
        .windows(2)
        .filter(|pair| chosen.range(pair[0].1 + 1..pair[1].0).next().is_none())
        .map(|pair| pair[0].1 + 1)
        .collect();
    let all_gaps_kept = chosen.len() + missing.len() <= most;
    if all_gaps_kept {
        chosen.extend(missing);
        for &(start, end) in &runs {
            if start > 0 && chosen.len() < most {
                chosen.insert(start);
            }
            if end + 1 < n && chosen.len() < most {
                chosen.insert(end);
            }
        }
    } else {
        let snapshot: Vec<usize> = chosen.iter().copied().collect();
        for pair in snapshot.windows(2) {
            if chosen.len() >= most {
                break;
            }
            let (a, b) = (pair[0], pair[1]);
            if finite[a]
                && finite[b]
                && let Some(gap) = first_gap(&finite, a, b)
            {
                chosen.insert(gap);
            }
        }
    }
    // At most half the remaining budget seeds extremes along equal
    // arc-length stretches; the rest refines corners and peaks against the
    // polyline.
    refine_along(
        &x[..n],
        &y[..n],
        &finite,
        sx,
        sy,
        most,
        all_gaps_kept,
        None,
        true,
        0.0,
        &mut chosen,
    );
    chosen.into_iter().collect()
}

/// The sample indices that thinning a continuous curve keeps: `kept` is the
/// main grid (a shared even stride when the sweep qualifies, or `along`'s
/// own points otherwise), and `extras` holds every marker-pinned sample index
/// (`marker_pins`, including any that `kept` already contains) on the shared
/// stride so both bracketing samples of each marker are drawn at full
/// precision while the rest of the curve stays quantized. Both vectors are
/// strictly increasing; `extras` is empty whenever the curve did not take the
/// stride.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thinned {
    pub kept: Vec<usize>,
    pub extras: Vec<usize>,
}

/// Which points of a curve of abscissae `x` a page keeps, on the panel's
/// linear or logarithmic scales (`log_x`, `log_y`) with the marker abscissae
/// `markers`:
///
/// Any sample that its axis cannot draw (non-finite, or non-positive on a
/// logarithmic axis, x or y) is a gap for thinning, the stride test, and
/// pins. An evenly spaced sweep with no gaps on the panel's scales keeps its
/// shared even stride across conditions whenever every dropped point stands
/// within `INTERPOLATION_SHARE` (1 %) of the curve's drawable y span of the
/// straight line between its two kept neighbours, measured vertically on the
/// panel's scales (in `log10(x)` when `log_x` is set and `log10(y)` when
/// `log_y` is set, as the plot draws). `kept` stays independent of `markers`
/// so smooth curves keep the abscissae that they share across conditions.
/// Every marker-pinned sample (`marker_pins`) — including any that `kept`
/// already contains — is returned in `extras` so the page writes the two
/// samples either side of each marker (or the sample at it) with their grid
/// slot at full double precision and the script places them by position on
/// merge without comparing abscissae; the rest of the curve stays quantized
/// as before (non-pinned points on a sweep finer than float32 keep their
/// float32 grid abscissae, the grid's own limit). Because the stride requires
/// all samples to be drawable, no extra can sit beside a gap.
///
/// Any curve that is not evenly spaced on its x scale, has gaps on either
/// axis's scale, or exceeds that interpolation error falls back to `along`
/// (on the panel's drawn scales), pinning the curve's samples either side of
/// each marker's x (or the sample at it) and keeping its gaps as `along` does
/// within the budget, with empty `extras`.
fn scale_values(values: &[f64], log: bool) -> Vec<f64> {
    values
        .iter()
        .map(|&v| {
            if v.is_finite() && (!log || v > 0.0) {
                if log { v.log10() } else { v }
            } else {
                f64::NAN
            }
        })
        .collect()
}

fn thinned_scaled(xs: &[f64], ys: &[f64], most: usize, pins: &[usize]) -> (Thinned, bool) {
    let n = xs.len().min(ys.len());
    if n <= most {
        return (
            Thinned {
                kept: (0..n).collect(),
                extras: Vec::new(),
            },
            false,
        );
    }
    if most <= 1 {
        return (
            Thinned {
                kept: (0..most).collect(),
                extras: Vec::new(),
            },
            false,
        );
    }
    let all_drawable = xs
        .iter()
        .zip(ys)
        .all(|(xv, yv)| xv.is_finite() && yv.is_finite());
    let even = |values: &[f64]| {
        let steps: Vec<f64> = values.windows(2).map(|w| w[1] - w[0]).collect();
        let mean = steps.iter().sum::<f64>() / steps.len() as f64;
        mean.is_finite() && mean != 0.0 && steps.iter().all(|s| ((s - mean) / mean).abs() < 1e-3)
    };
    if all_drawable && even(xs) {
        let mut found: Vec<usize> = (0..most)
            .map(|i| ((i * (n - 1)) as f64 / (most - 1) as f64).round() as usize)
            .collect();
        found.dedup();
        if !exceeds_interpolation_error(xs, ys, &found) {
            let mut extras = pins.to_vec();
            extras.sort_unstable();
            extras.dedup();
            return (
                Thinned {
                    kept: found,
                    extras,
                },
                true,
            );
        }
    }
    (
        Thinned {
            kept: along(xs, ys, most, pins),
            extras: Vec::new(),
        },
        false,
    )
}

pub fn thinned(
    x: &[f64],
    y: &[f64],
    most: usize,
    log_x: bool,
    log_y: bool,
    markers: &[f64],
) -> Thinned {
    let n = x.len().min(y.len());
    if n <= most {
        return Thinned {
            kept: (0..n).collect(),
            extras: Vec::new(),
        };
    }
    if most <= 1 {
        return Thinned {
            kept: (0..most).collect(),
            extras: Vec::new(),
        };
    }
    let x_buf: Vec<f64>;
    let xs: &[f64] = if log_x {
        x_buf = scale_values(&x[..n], true);
        &x_buf
    } else {
        &x[..n]
    };
    let y_buf: Vec<f64>;
    let ys: &[f64] = if log_y {
        y_buf = scale_values(&y[..n], true);
        &y_buf
    } else {
        &y[..n]
    };
    let pins = marker_pins(&x[..n], &y[..n], log_x, log_y, markers);
    thinned_scaled(xs, ys, most, &pins).0
}

fn scaled_open(range: Option<(f64, f64)>, log: bool) -> Option<(f64, f64)> {
    let (lo, hi) = range?;
    if !lo.is_finite() || !hi.is_finite() || lo >= hi || (log && lo <= 0.0) {
        return None;
    }
    if log {
        Some((lo.log10(), hi.log10()))
    } else {
        Some((lo, hi))
    }
}

/// Like [`thinned`], holding thinning accuracy against the panel's opening
/// window `(open_x, open_y)` whenever either narrows the curve on the panel's
/// drawn scales. Pass 1 runs whole-curve thinning (`thinned`). Pass 2 runs
/// `refine_along` over the opening window, comparing the kept line with the
/// real curve in both directions (the real curve's visible parts against the
/// shortcut, and the shortcut's visible parts against the real curve) scaled
/// to `(win_sx, win_sy)` and adding at most `most` points, largest errors
/// first. Inside the opening range the drawn curve stays within 1 % of the
/// opening's span of the real curve (refined to 0.2 % when only `open_y`
/// narrows), or within the encoding's step (one part in 65534 of the curve's
/// whole y range for uint16, float32 precision in x) where that is larger,
/// and only while the `most`-point allowance lasts. Markers' neighbours stay
/// exact (`kept` + `extras`) and non-drawable gaps are never bridged.
/// Identical to [`thinned`] when neither opening range narrows the curve.
#[allow(clippy::too_many_arguments)]
pub fn thinned_with_open(
    x: &[f64],
    y: &[f64],
    most: usize,
    log_x: bool,
    log_y: bool,
    markers: &[f64],
    open_x: Option<(f64, f64)>,
    open_y: Option<(f64, f64)>,
) -> Thinned {
    let n = x.len().min(y.len());
    let win_x = scaled_open(open_x, log_x);
    let win_y = scaled_open(open_y, log_y);
    if (win_x.is_none() && win_y.is_none()) || n <= most || most <= 1 {
        return thinned(x, y, most, log_x, log_y, markers);
    }
    let x_buf: Vec<f64>;
    let xs: &[f64] = if log_x {
        x_buf = scale_values(&x[..n], true);
        &x_buf
    } else {
        &x[..n]
    };
    let y_buf: Vec<f64>;
    let ys: &[f64] = if log_y {
        y_buf = scale_values(&y[..n], true);
        &y_buf
    } else {
        &y[..n]
    };
    let pins = marker_pins(&x[..n], &y[..n], log_x, log_y, markers);
    let (whole, is_stride) = thinned_scaled(xs, ys, most, &pins);
    let drawable: Vec<bool> = (0..n)
        .map(|i| xs[i].is_finite() && ys[i].is_finite())
        .collect();
    let mut x_lo = f64::INFINITY;
    let mut x_hi = f64::NEG_INFINITY;
    let mut y_lo = f64::INFINITY;
    let mut y_hi = f64::NEG_INFINITY;
    for i in 0..n {
        if drawable[i] {
            x_lo = x_lo.min(xs[i]);
            x_hi = x_hi.max(xs[i]);
            y_lo = y_lo.min(ys[i]);
            y_hi = y_hi.max(ys[i]);
        }
    }
    if !x_lo.is_finite() || !y_lo.is_finite() {
        return whole;
    }
    let narrows_x = win_x.is_some_and(|(a, b)| x_lo < a || x_hi > b);
    let narrows_y = win_y.is_some_and(|(a, b)| y_lo < a || y_hi > b);
    if !narrows_x && !narrows_y {
        return whole;
    }
    let bx = if narrows_x {
        win_x.unwrap()
    } else {
        (f64::NEG_INFINITY, f64::INFINITY)
    };
    let by = if narrows_y {
        win_y.unwrap()
    } else {
        (f64::NEG_INFINITY, f64::INFINITY)
    };
    let mask = WindowMask::new(xs, ys, &drawable, bx, by);
    let shortcut_crosses = whole.kept.windows(2).any(|p| {
        drawable[p[0]]
            && drawable[p[1]]
            && clip_segment_to_box(xs[p[0]], ys[p[0]], xs[p[1]], ys[p[1]], bx, by).is_some()
    });
    if !mask.visible.iter().any(|&v| v) && !shortcut_crosses {
        return whole;
    }
    let pos_span = |diff: f64| {
        if diff.is_finite() && diff > 0.0 {
            diff
        } else {
            1.0
        }
    };
    let whole_sx = pos_span(x_hi - x_lo);
    let whole_sy = pos_span(y_hi - y_lo);
    let win_sx = if narrows_x {
        let (a, b) = win_x.unwrap();
        pos_span((b - a).min(whole_sx))
    } else {
        whole_sx
    };
    let win_sy = if narrows_y {
        let (a, b) = win_y.unwrap();
        pos_span((b - a).min(whole_sy))
    } else {
        // When only `open_x` narrows the view, scale vertical error to the
        // visible y span inside `open_x` (at most `whole_sy`).
        let mut vy_lo = f64::INFINITY;
        let mut vy_hi = f64::NEG_INFINITY;
        for (&in_win, &yv) in mask.in_win.iter().zip(ys) {
            if in_win {
                vy_lo = vy_lo.min(yv);
                vy_hi = vy_hi.max(yv);
            }
        }
        for &clip in &mask.seg_clips {
            if let Some(((_, cy0), (_, cy1))) = clip {
                vy_lo = vy_lo.min(cy0).min(cy1);
                vy_hi = vy_hi.max(cy0).max(cy1);
            }
        }
        let vis_diff = vy_hi - vy_lo;
        if vis_diff.is_finite() && vis_diff > 0.0 {
            vis_diff.min(whole_sy)
        } else {
            whole_sy
        }
    };
    if !narrows_x && is_stride {
        let exceeds = whole.kept.windows(2).any(|pair| {
            worst_split(xs, ys, win_sx, win_sy, pair[0], pair[1], Some(&mask))
                .is_some_and(|s| s.error > INTERPOLATION_SHARE)
        });
        if !exceeds {
            return whole;
        }
    }
    let mut chosen: BTreeSet<usize> = whole.kept.into_iter().collect();
    let cap = chosen.len() + most;
    let runs = finite_runs(&drawable);
    let all_gaps_kept = runs
        .windows(2)
        .all(|pair| chosen.range(pair[0].1 + 1..pair[1].0).next().is_some());
    if whole.extras.is_empty() {
        for &p in &pins {
            if p < n && drawable[p] && mask.visible[p] {
                let _ = try_insert_finite(&mut chosen, &drawable, cap, all_gaps_kept, p);
            }
        }
    }
    let stop_tol = if narrows_x {
        0.0
    } else {
        INTERPOLATION_SHARE / 5.0
    };
    refine_along(
        xs,
        ys,
        &drawable,
        win_sx,
        win_sy,
        cap,
        all_gaps_kept,
        Some(&mask),
        narrows_x,
        stop_tol,
        &mut chosen,
    );
    Thinned {
        kept: chosen.into_iter().collect(),
        extras: whole.extras,
    }
}

/// Unsigned LEB128 sentinel marking a non-finite gap in `"qd"` streams:
/// finite quantized values are `0..=65534`, so signed zigzag deltas lie in
/// `0..=131068` (`2 * 65534`) and `131069` is strictly disjoint.
const QD_GAP: u32 = 131_069;

fn push_uleb128(mut v: u32, out: &mut Vec<u8>) {
    while v >= 0x80 {
        out.push((v as u8 & 0x7f) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// Shortest decimal `<= value` within `rel_tol * span` of `value`, stripping
/// floating-point noise without ever moving a low bound above a sample.
fn clean_low_bound(value: f64, span: f64, rel_tol: f64) -> f64 {
    if !value.is_finite() || !span.is_finite() || span <= 0.0 {
        return value;
    }
    let tol = rel_tol * span;
    if value >= 0.0 && value <= tol {
        return 0.0;
    }
    let exp = if value == 0.0 {
        0
    } else {
        value.abs().log10().floor() as i32
    };
    for prec in 0..=11 {
        if let Ok(cand) = format!("{value:.prec$e}").parse::<f64>()
            && cand <= value
            && (value - cand) <= tol
        {
            return cand;
        }
        if value != 0.0 {
            let step = 10f64.powi(exp - prec as i32);
            if step.is_finite()
                && step <= tol
                && let Ok(cand) = format!("{:.prec$e}", value - step).parse::<f64>()
                && cand <= value
                && (value - cand) <= tol
            {
                return cand;
            }
        }
    }
    value
}

/// Shortest decimal `>= value` within `rel_tol * span` of `value`, stripping
/// floating-point noise without ever moving a high bound below a sample.
fn clean_high_bound(value: f64, span: f64, rel_tol: f64) -> f64 {
    if !value.is_finite() || !span.is_finite() || span <= 0.0 {
        return value;
    }
    let tol = rel_tol * span;
    if value <= 0.0 && (-value) <= tol {
        return 0.0;
    }
    let exp = if value == 0.0 {
        0
    } else {
        value.abs().log10().floor() as i32
    };
    for prec in 0..=11 {
        if let Ok(cand) = format!("{value:.prec$e}").parse::<f64>()
            && cand >= value
            && (cand - value) <= tol
        {
            return cand;
        }
        if value != 0.0 {
            let step = 10f64.powi(exp - prec as i32);
            if step.is_finite()
                && step <= tol
                && let Ok(cand) = format!("{:.prec$e}", value + step).parse::<f64>()
                && cand >= value
                && (cand - value) <= tol
            {
                return cand;
            }
        }
    }
    value
}

/// `values` as uint16 between their least and greatest drawable values, 0 to
/// 65534, one that isn't drawable (non-finite, or `<= 0` when `log_y`) a gap
/// (`curves::GAP`), encoded on the axis's drawn scale (`"q"` / `"qd"` linear,
/// `"ql"` / `"qdl"` in `log10` when `log_y`), picking raw little-endian uint16
/// or signed zigzag-delta LEB128 whichever is shorter after base64, or one
/// number (`"c",<value>`).
fn quantized(values: &[f64], log_y: bool) -> String {
    let drawable = |v: f64| v.is_finite() && (!log_y || v > 0.0);
    let scaled = |v: f64| if log_y { v.log10() } else { v };
    let mut raw_low = f64::INFINITY;
    let mut raw_high = f64::NEG_INFINITY;
    let mut n_drawable = 0usize;
    let mut first_raw = 0.0_f64;
    for &v in values {
        if drawable(v) {
            if n_drawable == 0 {
                first_raw = v;
            }
            n_drawable += 1;
            let s = scaled(v);
            raw_low = raw_low.min(s);
            raw_high = raw_high.max(s);
        }
    }
    if n_drawable == 0 {
        return "\"c\",null".to_string();
    }
    // One number only of values that are all it, no gap among them.
    if raw_low == raw_high && n_drawable == values.len() {
        return format!("\"c\",{}", num(first_raw));
    }
    let (low, high) = if raw_high > raw_low {
        let span = raw_high - raw_low;
        let clo = clean_low_bound(raw_low, span, 1e-9);
        let chi = clean_high_bound(raw_high, span, 1e-9);
        let log_ok = !log_y || (10f64.powf(clo) > 0.0 && 10f64.powf(chi).is_finite());
        if chi > clo && log_ok {
            (clo, chi)
        } else {
            (raw_low, raw_high)
        }
    } else {
        (raw_low, raw_high)
    };
    let qs: Vec<u16> = values
        .iter()
        .map(|&v| {
            if !drawable(v) {
                crate::curves::GAP
            } else if high > low {
                ((scaled(v) - low) / (high - low) * 65534.0)
                    .round()
                    .clamp(0.0, 65534.0) as u16
            } else {
                // Every value one, but for gaps: the low end.
                0
            }
        })
        .collect();
    let mut qd_bytes = Vec::with_capacity(qs.len() * 2);
    let mut prev: Option<u16> = None;
    for &q in &qs {
        if q == crate::curves::GAP {
            push_uleb128(QD_GAP, &mut qd_bytes);
            prev = None;
        } else if let Some(p) = prev {
            let d = i32::from(q) - i32::from(p);
            let zz = if d >= 0 {
                (d as u32) << 1
            } else {
                (((-d) as u32) << 1) - 1
            };
            push_uleb128(zz, &mut qd_bytes);
            prev = Some(q);
        } else {
            push_uleb128(u32::from(q), &mut qd_bytes);
            prev = Some(q);
        }
    }
    let raw_len = qs.len() * 2;
    let qd_b64_len = qd_bytes.len().div_ceil(3) * 4;
    let raw_b64_len = raw_len.div_ceil(3) * 4;
    let (q_tag, qd_tag) = if log_y { ("ql", "qdl") } else { ("q", "qd") };
    if qd_b64_len + 1 < raw_b64_len {
        format!(
            "\"{qd_tag}\",{},{},{}",
            num(low),
            num(high),
            js(&base64(&qd_bytes))
        )
    } else {
        let bytes: Vec<u8> = qs.into_iter().flat_map(u16::to_le_bytes).collect();
        format!(
            "\"{q_tag}\",{},{},{}",
            num(low),
            num(high),
            js(&base64(&bytes))
        )
    }
}

fn encode_f32_y(values: &[f64], log_y: bool) -> String {
    let bytes: Vec<u8> = values
        .iter()
        .flat_map(|&v| {
            let f = if v.is_finite() && (!log_y || v > 0.0) {
                v as f32
            } else {
                f32::NAN
            };
            f.to_le_bytes()
        })
        .collect();
    format!("\"f\",{}", js(&base64(&bytes)))
}

fn encode_y(values: &[f64], log_y: bool, exact_y: bool) -> String {
    if exact_y {
        encode_f32_y(values, log_y)
    } else {
        quantized(values, log_y)
    }
}

/// Decodes the exact y values that `encode_y` + `js/data.mjs::valuesOf` will
/// produce, so fidelity and marker guards judge what the reader will draw.
fn decode_y_preview(values: &[f64], log_y: bool, exact_y: bool) -> Vec<f64> {
    let drawable = |v: f64| v.is_finite() && (!log_y || v > 0.0);
    if exact_y {
        return values
            .iter()
            .map(|&v| {
                if drawable(v) {
                    f64::from(v as f32)
                } else {
                    f64::NAN
                }
            })
            .collect();
    }
    let scaled = |v: f64| if log_y { v.log10() } else { v };
    let mut raw_low = f64::INFINITY;
    let mut raw_high = f64::NEG_INFINITY;
    let mut n_drawable = 0usize;
    let mut first_raw = 0.0_f64;
    for &v in values {
        if drawable(v) {
            if n_drawable == 0 {
                first_raw = v;
            }
            n_drawable += 1;
            let s = scaled(v);
            raw_low = raw_low.min(s);
            raw_high = raw_high.max(s);
        }
    }
    if n_drawable == 0 {
        return vec![f64::NAN; values.len()];
    }
    if raw_low == raw_high && n_drawable == values.len() {
        return vec![first_raw; values.len()];
    }
    let (low, high) = if raw_high > raw_low {
        let span = raw_high - raw_low;
        let clo = clean_low_bound(raw_low, span, 1e-9);
        let chi = clean_high_bound(raw_high, span, 1e-9);
        let log_ok = !log_y || (10f64.powf(clo) > 0.0 && 10f64.powf(chi).is_finite());
        if chi > clo && log_ok {
            (clo, chi)
        } else {
            (raw_low, raw_high)
        }
    } else {
        (raw_low, raw_high)
    };
    let span = high - low;
    values
        .iter()
        .map(|&v| {
            if !drawable(v) {
                f64::NAN
            } else if high > low {
                let q = ((scaled(v) - low) / span * 65534.0)
                    .round()
                    .clamp(0.0, 65534.0) as u16;
                let s = if q == 0 {
                    low
                } else if q == 65534 {
                    high
                } else {
                    low + span * f64::from(q) / 65534.0
                };
                if log_y { 10f64.powf(s) } else { s }
            } else if log_y {
                10f64.powf(low)
            } else {
                low
            }
        })
        .collect()
}

/// Decodes packed little-endian `(u16 slot, f64 x, f64 y)` extras and merges
/// them into `(base_x, base_y)`, mirroring `js/data.mjs::mergeExtras`.
fn merge_extras_preview(
    base_x: &[f64],
    base_y: &[f64],
    extra_bytes: &[u8],
) -> (Vec<f64>, Vec<f64>) {
    if extra_bytes.is_empty() {
        return (base_x.to_vec(), base_y.to_vec());
    }
    let n = base_x.len().min(base_y.len());
    let mut replace: HashMap<usize, (f64, f64)> = HashMap::new();
    let mut after: HashMap<usize, Vec<(f64, f64)>> = HashMap::new();
    let mut count = 0usize;
    for chunk in extra_bytes.chunks_exact(18) {
        let slot = u16::from_le_bytes(chunk[..2].try_into().unwrap()) as usize;
        let ex = f64::from_le_bytes(chunk[2..10].try_into().unwrap());
        let ey = f64::from_le_bytes(chunk[10..18].try_into().unwrap());
        if !ex.is_finite() || !ey.is_finite() {
            continue;
        }
        let k = slot >> 1;
        if slot & 1 == 0 {
            if k < n && !replace.contains_key(&k) {
                replace.insert(k, (ex, ey));
                count += 1;
            }
        } else if k + 1 < n {
            after.entry(k).or_default().push((ex, ey));
            count += 1;
        }
    }
    if count == 0 {
        return (base_x.to_vec(), base_y.to_vec());
    }
    let mut mx = Vec::with_capacity(n + count);
    let mut my = Vec::with_capacity(n + count);
    for k in 0..n {
        if let Some(&(ex, ey)) = replace.get(&k) {
            mx.push(ex);
            my.push(ey);
        } else {
            mx.push(base_x[k]);
            my.push(base_y[k]);
        }
        if let Some(ins) = after.get(&k) {
            for &(ex, ey) in ins {
                mx.push(ex);
                my.push(ey);
            }
        }
    }
    (mx, my)
}

/// Grouping bucket key for `GroupKey` only (never written as a curve or axis
/// bound): collapses 1-ULP float64 subtraction noise (e.g. `t - t_clk`) within
/// `1e-11 * span` so cycles with identical time spans share a group; actual
/// encoded bounds always go through outward-only `clean_axis_bounds`.
fn group_bound_key(value: f64, span: f64) -> f64 {
    if !value.is_finite() || !span.is_finite() || span <= 0.0 {
        return value;
    }
    let tol = 1e-11 * span;
    if value.abs() <= tol {
        return 0.0;
    }
    for prec in 0..=11 {
        if let Ok(cand) = format!("{value:.prec$e}").parse::<f64>()
            && (cand - value).abs() <= tol
        {
            return cand;
        }
    }
    value
}

/// Outward-cleaned low/high bounds within `1e-11 * span`, so tiny float64
/// subtraction noise does not defeat abscissa deduplication while never moving
/// a bound across a sample (nor making a log-axis bound non-positive).
fn clean_axis_bounds(lo: f64, hi: f64, log_axis: bool) -> (f64, f64) {
    if !lo.is_finite() || !hi.is_finite() || hi <= lo {
        return (lo, hi);
    }
    let span = hi - lo;
    let clo = clean_low_bound(lo, span, 1e-11);
    let chi = clean_high_bound(hi, span, 1e-11);
    let log_ok = !log_axis || (10f64.powf(clo) > 0.0 && 10f64.powf(chi).is_finite());
    if chi > clo && log_ok {
        (clo, chi)
    } else {
        (lo, hi)
    }
}

fn encode_f32_axis(xs: &[f64]) -> String {
    let bytes: Vec<u8> = xs.iter().flat_map(|v| (*v as f32).to_le_bytes()).collect();
    js(&base64(&bytes))
}

/// Encodes one abscissa array for `fg.ax`:
/// - discrete point series (`CurveKind::POINTS`) and empty arrays keep exact
///   little-endian float32 base64 strings (`"..."`);
/// - constant or all-gap continuous abscissae encode as `["c",val,count]`;
/// - continuous abscissae quantize to uint16 (`0..=65534`, `65535` = gap) on
///   the axis's drawn scale (`"q"` linear, `"ql"` `log10`), splitting onto a
///   separate uint16 grid inside a narrower `open_x` (`"qs"` / `"qsl"`) when
///   the inside samples form one contiguous run, so deep opening zoom (up to
///   1024x) keeps full 16-bit resolution without inflating outside samples.
fn encode_axis(xs: &[f64], log_x: bool, open_x: Option<(f64, f64)>, discrete: bool) -> String {
    if discrete || xs.is_empty() {
        return encode_f32_axis(xs);
    }
    let drawable = |v: f64| v.is_finite() && (!log_x || v > 0.0);
    let scaled = |v: f64| if log_x { v.log10() } else { v };
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let mut n_drawable = 0usize;
    let mut first_raw = 0.0_f64;
    for &v in xs {
        if drawable(v) {
            if n_drawable == 0 {
                first_raw = v;
            }
            n_drawable += 1;
            let s = scaled(v);
            lo = lo.min(s);
            hi = hi.max(s);
        }
    }
    if n_drawable == 0 {
        return format!("[\"c\",null,{}]", xs.len());
    }
    if lo == hi && n_drawable == xs.len() {
        return format!("[\"c\",{},{}]", num(first_raw), xs.len());
    }
    if hi <= lo {
        let bytes: Vec<u8> = xs
            .iter()
            .flat_map(|&v| {
                let q = if drawable(v) {
                    0u16
                } else {
                    crate::curves::GAP
                };
                q.to_le_bytes()
            })
            .collect();
        let tag = if log_x { "ql" } else { "q" };
        return format!(
            "[\"{tag}\",{},{},{}]",
            num(lo),
            num(hi),
            js(&base64(&bytes))
        );
    }

    let (clo, chi) = clean_axis_bounds(lo, hi, log_x);
    let cspan = chi - clo;

    if let Some((raw_olo, raw_ohi)) = scaled_open(open_x, log_x)
        && (lo < raw_olo || hi > raw_ohi)
    {
        let (co_lo, co_hi) = clean_axis_bounds(raw_olo, raw_ohi, log_x);
        let (olo, ohi) = (co_lo.max(clo), co_hi.min(chi));
        if ohi > olo {
            let mut first_in: Option<usize> = None;
            let mut last_in = 0usize;
            for (i, &v) in xs.iter().enumerate() {
                if drawable(v) {
                    let s = scaled(v);
                    if s >= olo && s <= ohi {
                        if first_in.is_none() {
                            first_in = Some(i);
                        }
                        last_in = i;
                    }
                }
            }
            if let Some(start) = first_in {
                let end = last_in + 1;
                let contiguous = xs[start..end].iter().all(|&v| {
                    if !drawable(v) {
                        return true;
                    }
                    let s = scaled(v);
                    s >= olo && s <= ohi
                });
                if !contiguous {
                    return encode_f32_axis(xs);
                }
                let count = end - start;
                let ospan = ohi - olo;
                // Keep outside points strictly on their side of [olo, ohi] so
                // whole-grid rounding near the boundary cannot invert order.
                let mut q_max_left =
                    ((olo - clo) / cspan * 65534.0).floor().clamp(0.0, 65534.0) as u16;
                while q_max_left > 0 && clo + cspan * f64::from(q_max_left) / 65534.0 > olo {
                    q_max_left -= 1;
                }
                let mut q_min_right =
                    ((ohi - clo) / cspan * 65534.0).ceil().clamp(0.0, 65534.0) as u16;
                while q_min_right < 65534 && clo + cspan * f64::from(q_min_right) / 65534.0 < ohi {
                    q_min_right += 1;
                }
                let bytes: Vec<u8> = xs
                    .iter()
                    .enumerate()
                    .flat_map(|(i, &v)| {
                        let q = if !drawable(v) {
                            crate::curves::GAP
                        } else {
                            let s = scaled(v);
                            if i >= start && i < end {
                                ((s - olo) / ospan * 65534.0).round().clamp(0.0, 65534.0) as u16
                            } else {
                                let raw_q =
                                    ((s - clo) / cspan * 65534.0).round().clamp(0.0, 65534.0)
                                        as u16;
                                if s < olo {
                                    raw_q.min(q_max_left)
                                } else {
                                    raw_q.max(q_min_right)
                                }
                            }
                        };
                        q.to_le_bytes()
                    })
                    .collect();
                let tag = if log_x { "qsl" } else { "qs" };
                return format!(
                    "[\"{tag}\",{},{},{},{},{start},{count},{}]",
                    num(clo),
                    num(chi),
                    num(olo),
                    num(ohi),
                    js(&base64(&bytes))
                );
            }
        }
    }

    let bytes: Vec<u8> = xs
        .iter()
        .flat_map(|&v| {
            let q = if !drawable(v) {
                crate::curves::GAP
            } else {
                ((scaled(v) - clo) / cspan * 65534.0)
                    .round()
                    .clamp(0.0, 65534.0) as u16
            };
            q.to_le_bytes()
        })
        .collect();
    let tag = if log_x { "ql" } else { "q" };
    format!(
        "[\"{tag}\",{},{},{}]",
        num(clo),
        num(chi),
        js(&base64(&bytes))
    )
}

/// Packs a shared-stride curve's marker-pinned samples into little-endian
/// 18-byte records `(uint16 slot, float64 x, float64 y)`:
/// - even `slot = 2 * k` (`0 <= k < kept.len()`) names grid point `k` to
///   replace when `sample == kept[k]`;
/// - odd `slot = 2 * k + 1` (`0 <= k < kept.len() - 1`) inserts strictly
///   between grid points `k` and `k + 1` when `kept[k] < sample < kept[k + 1]`.
///
/// Because `extra_indices` is strictly increasing, multiple extras in the same
/// gap keep exact sweep order (ascending or descending alike) without float
/// comparison.
fn pack_extras(kept: &[usize], extra_indices: &[usize], x: &[f64], y: &[f64]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(extra_indices.len() * 18);
    for &i in extra_indices {
        let slot: u16 = match kept.binary_search(&i) {
            Ok(k) => u16::try_from(k * 2).expect("grid slot fits u16"),
            Err(next) => {
                debug_assert!(next > 0 && next < kept.len());
                u16::try_from((next - 1) * 2 + 1).expect("grid slot fits u16")
            }
        };
        bytes.extend_from_slice(&slot.to_le_bytes());
        bytes.extend_from_slice(&x[i].to_le_bytes());
        bytes.extend_from_slice(&y[i].to_le_bytes());
    }
    bytes
}

#[derive(Clone)]
struct PreparedCurve {
    xs: Vec<f64>,
    ys: Vec<f64>,
    extra_bytes: Vec<u8>,
    exact_x: bool,
    exact_y: bool,
}

type OpenMaskSpec = (WindowMask, f64, f64);
type RangeBounds = (f64, f64);

/// Decodes the exact `(x, y)` polyline that `js/data.mjs::figureCurve` will
/// produce for `prepared`.
fn decode_prepared_curve(
    prepared: &PreparedCurve,
    log_x: bool,
    log_y: bool,
    open_x: Option<RangeBounds>,
    discrete: bool,
) -> (Vec<f64>, Vec<f64>) {
    let bx = decode_axis_preview(&prepared.xs, log_x, open_x, discrete || prepared.exact_x);
    let by = decode_y_preview(&prepared.ys, log_y, prepared.exact_y);
    merge_extras_preview(&bx, &by, &prepared.extra_bytes)
}

/// Returns `Some(true)` if `x` is strictly ascending and all samples are
/// drawable, `Some(false)` if strictly descending and all drawable, else `None`.
fn monotonic_direction(x: &[f64], y: &[f64], log_x: bool, log_y: bool) -> Option<bool> {
    let n = x.len().min(y.len());
    if n < 2 {
        return None;
    }
    let all_ok = (0..n).all(|i| {
        x[i].is_finite() && (!log_x || x[i] > 0.0) && y[i].is_finite() && (!log_y || y[i] > 0.0)
    });
    if !all_ok {
        return None;
    }
    if x[..n].windows(2).all(|w| w[0] <= w[1]) && x[0] < x[n - 1] {
        Some(true)
    } else if x[..n].windows(2).all(|w| w[0] >= w[1]) && x[0] > x[n - 1] {
        Some(false)
    } else {
        None
    }
}

/// Verifies a single continuous curve's decoded polyline (after x and y
/// quantization) against its raw samples, falling back to float32 x and/or y
/// if uint16 quantization pushes whole error, opening error, or peak clipping
/// past `GROUP_SHARE_TOL` / `GROUP_PEAK_CLIP_TOL` (or past the unquantized
/// thinned curve where that already exceeds tolerance).
#[allow(clippy::too_many_arguments)]
fn guard_single_curve(
    raw_x: &[f64],
    raw_y: &[f64],
    mut prepared: PreparedCurve,
    log_x: bool,
    log_y: bool,
    open_x: Option<RangeBounds>,
    open_y: Option<RangeBounds>,
) -> PreparedCurve {
    let n = raw_x.len().min(raw_y.len());
    if n < 2 || prepared.xs.len() < 2 {
        return prepared;
    }
    let mono = monotonic_direction(&raw_x[..n], &raw_y[..n], log_x, log_y);
    let (unq_x, unq_y) = merge_extras_preview(&prepared.xs, &prepared.ys, &prepared.extra_bytes);
    let (uw, uo, uclip) = polyline_errors(
        &raw_x[..n],
        &raw_y[..n],
        &unq_x,
        &unq_y,
        log_x,
        log_y,
        mono,
        open_x,
        open_y,
    );
    const EPS: f64 = 1e-5;
    let w_lim = (uw + EPS).max(GROUP_SHARE_TOL);
    let o_lim = (uo + EPS).max(GROUP_SHARE_TOL);
    let c_lim = (uclip + EPS).max(GROUP_PEAK_CLIP_TOL);

    let mut best = (f64::INFINITY, false, false);
    for (ex, ey) in [(false, false), (true, false), (false, true), (true, true)] {
        prepared.exact_x = ex;
        prepared.exact_y = ey;
        let (dx, dy) = decode_prepared_curve(&prepared, log_x, log_y, open_x, false);
        let (dw, do_, dclip) = polyline_errors(
            &raw_x[..n],
            &raw_y[..n],
            &dx,
            &dy,
            log_x,
            log_y,
            mono,
            open_x,
            open_y,
        );
        if dw <= w_lim && do_ <= o_lim && dclip <= c_lim {
            return prepared;
        }
        let score = dw.max(do_).max(dclip * 2.0);
        if score < best.0 {
            best = (score, ex, ey);
        }
    }
    prepared.exact_x = best.1;
    prepared.exact_y = best.2;
    prepared
}

/// Thins and packs one continuous or discrete curve independently.
fn thin_single_curve(
    curve: &Curve,
    panel_markers: &[Marker],
    log_x: bool,
    log_y: bool,
    open_x: Option<RangeBounds>,
    open_y: Option<RangeBounds>,
) -> PreparedCurve {
    let n = curve.x.len().min(curve.y.len());
    let discrete = curve.kind.as_known() == Some(CurveKind::POINTS);
    if discrete {
        return PreparedCurve {
            xs: curve.x[..n].to_vec(),
            ys: curve.y[..n].to_vec(),
            extra_bytes: Vec::new(),
            exact_x: false,
            exact_y: false,
        };
    }
    let marker_xs = curve_marker_xs(panel_markers, curve);
    let points = thinned_with_open(
        &curve.x[..n],
        &curve.y[..n],
        MOST_POINTS,
        log_x,
        log_y,
        &marker_xs,
        open_x,
        open_y,
    );
    let xs: Vec<f64> = points.kept.iter().map(|&i| curve.x[i]).collect();
    let ys: Vec<f64> = points
        .kept
        .iter()
        .map(|&i| {
            let (xv, yv) = (curve.x[i], curve.y[i]);
            if xv.is_finite() && (!log_x || xv > 0.0) && yv.is_finite() && (!log_y || yv > 0.0) {
                yv
            } else {
                f64::NAN
            }
        })
        .collect();
    let extra_bytes = if points.extras.is_empty() {
        Vec::new()
    } else {
        pack_extras(&points.kept, &points.extras, &curve.x, &curve.y)
    };
    let prepared = PreparedCurve {
        xs,
        ys,
        extra_bytes,
        exact_x: false,
        exact_y: false,
    };
    let mut prepared = guard_single_curve(
        &curve.x[..n],
        &curve.y[..n],
        prepared,
        log_x,
        log_y,
        open_x,
        open_y,
    );
    if !marker_xs.is_empty() && !prepared.xs.is_empty() {
        prepared.extra_bytes = ensure_own_marker_extras(
            &curve.x[..n],
            &curve.y[..n],
            &points.kept,
            &points.extras,
            &prepared,
            log_x,
            log_y,
            open_x,
            open_y,
            &marker_xs,
        );
    }
    prepared
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct GroupKey {
    log_x: bool,
    ascending: bool,
    clo_bits: u64,
    chi_bits: u64,
    open_x_bits: Option<(u64, u64)>,
}

struct GroupMember<'a> {
    panel_idx: usize,
    curve_idx: usize,
    curve: &'a Curve,
    panel_markers: &'a [Marker],
    log_y: bool,
    open_y: Option<(f64, f64)>,
    marker_xs: Vec<f64>,
}

fn drawable_span(vals: &[f64]) -> (f64, f64, f64) {
    let (lo, hi) = vals
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(v), b.max(v))
        });
    let diff = hi - lo;
    let span = if diff.is_finite() && diff > 0.0 {
        diff
    } else {
        1.0
    };
    (lo, hi, span)
}

/// Linearly interpolates `raw_y` onto strictly monotonic `target_x` on the
/// panel's drawn scales (`log_x`, `log_y`), in O(raw_x.len() + target_x.len()).
fn interp_on_scales(
    raw_x: &[f64],
    raw_y: &[f64],
    target_x: &[f64],
    log_x: bool,
    log_y: bool,
    ascending: bool,
) -> Vec<f64> {
    let m = raw_x.len().min(raw_y.len());
    let tx = |v: f64| if log_x { v.log10() } else { v };
    let ty = |v: f64| if log_y { v.log10() } else { v };
    let mut out = Vec::with_capacity(target_x.len());
    let mut j = 0usize;
    for &xv in target_x {
        if ascending {
            if xv <= raw_x[0] {
                out.push(raw_y[0]);
                continue;
            }
            if xv >= raw_x[m - 1] {
                out.push(raw_y[m - 1]);
                continue;
            }
            while j + 2 < m && raw_x[j + 1] < xv {
                j += 1;
            }
        } else {
            if xv >= raw_x[0] {
                out.push(raw_y[0]);
                continue;
            }
            if xv <= raw_x[m - 1] {
                out.push(raw_y[m - 1]);
                continue;
            }
            while j + 2 < m && raw_x[j + 1] > xv {
                j += 1;
            }
        }
        let x0 = tx(raw_x[j]);
        let x1 = tx(raw_x[j + 1]);
        let dx = x1 - x0;
        let t = if dx != 0.0 && dx.is_finite() {
            ((tx(xv) - x0) / dx).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let yv = if log_y {
            10f64.powf(ty(raw_y[j]) + (ty(raw_y[j + 1]) - ty(raw_y[j])) * t)
        } else {
            raw_y[j] + (raw_y[j + 1] - raw_y[j]) * t
        };
        out.push(yv);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn seg_dist_2d(px: f64, py: f64, x0: f64, y0: f64, x1: f64, y1: f64, sx: f64, sy: f64) -> f64 {
    let ux = (x1 - x0) / sx;
    let uy = (y1 - y0) / sy;
    let vx = (px - x0) / sx;
    let vy = (py - y0) / sy;
    let l2 = ux * ux + uy * uy;
    if l2 > 0.0 && l2.is_finite() {
        let s = ((vx * ux + vy * uy) / l2).clamp(0.0, 1.0);
        (vx - s * ux).hypot(vy - s * uy)
    } else {
        vx.hypot(vy)
    }
}

/// Shortest normalized 2D distance from `(px, py)` to a weakly monotonic
/// polyline `(kx_s, ky_s)`, checking the bracketing segment `j..j+1` plus any
/// adjacent segments (including collapsed vertical segments where `dx == 0`)
/// within horizontal distance `< best * sx`.
#[allow(clippy::too_many_arguments)]
fn monotonic_polyline_dist(
    px: f64,
    py: f64,
    kx_s: &[f64],
    ky_s: &[f64],
    j: usize,
    ascending: bool,
    sx: f64,
    sy: f64,
) -> f64 {
    let m = kx_s.len();
    let mut best = if kx_s[j].is_finite()
        && ky_s[j].is_finite()
        && kx_s[j + 1].is_finite()
        && ky_s[j + 1].is_finite()
    {
        seg_dist_2d(px, py, kx_s[j], ky_s[j], kx_s[j + 1], ky_s[j + 1], sx, sy)
    } else {
        f64::INFINITY
    };
    // Scan backward across collapsed vertical segments and nearby steep edges.
    let mut k = j;
    while k > 0 {
        let x_hi = kx_s[k];
        if x_hi.is_finite() {
            let hdist = if ascending {
                (px - x_hi).max(0.0) / sx
            } else {
                (x_hi - px).max(0.0) / sx
            };
            if hdist >= best {
                break;
            }
        }
        if kx_s[k - 1].is_finite()
            && ky_s[k - 1].is_finite()
            && kx_s[k].is_finite()
            && ky_s[k].is_finite()
        {
            best = best.min(seg_dist_2d(
                px,
                py,
                kx_s[k - 1],
                ky_s[k - 1],
                kx_s[k],
                ky_s[k],
                sx,
                sy,
            ));
        }
        k -= 1;
    }
    // Scan forward across collapsed vertical segments and nearby steep edges.
    let mut k = j + 1;
    while k + 1 < m {
        let x_lo = kx_s[k];
        if x_lo.is_finite() {
            let hdist = if ascending {
                (x_lo - px).max(0.0) / sx
            } else {
                (px - x_lo).max(0.0) / sx
            };
            if hdist >= best {
                break;
            }
        }
        if kx_s[k].is_finite()
            && ky_s[k].is_finite()
            && kx_s[k + 1].is_finite()
            && ky_s[k + 1].is_finite()
        {
            best = best.min(seg_dist_2d(
                px,
                py,
                kx_s[k],
                ky_s[k],
                kx_s[k + 1],
                ky_s[k + 1],
                sx,
                sy,
            ));
        }
        k += 1;
    }
    best
}

/// Measures `(max_whole_err, max_open_err, peak_clip)` of polyline
/// `(kept_x, kept_y)` against raw `(raw_x, raw_y)` on the panel's drawn scales.
/// `monotonic` is `Some(true)` for weakly ascending x, `Some(false)` for weakly
/// descending x, or `None` for non-monotonic / gapped curves.
#[allow(clippy::too_many_arguments)]
fn polyline_errors(
    raw_x: &[f64],
    raw_y: &[f64],
    kept_x: &[f64],
    kept_y: &[f64],
    log_x: bool,
    log_y: bool,
    monotonic: Option<bool>,
    open_x: Option<(f64, f64)>,
    open_y: Option<(f64, f64)>,
) -> (f64, f64, f64) {
    let n = raw_x.len().min(raw_y.len());
    let m = kept_x.len().min(kept_y.len());
    if n < 2 || m < 2 {
        return (0.0, 0.0, 0.0);
    }
    let rx_s = scale_values(&raw_x[..n], log_x);
    let ry_s = scale_values(&raw_y[..n], log_y);
    let kx_s = scale_values(&kept_x[..m], log_x);
    let ky_s = scale_values(&kept_y[..m], log_y);
    let (xlo, xhi, whole_sx) = drawable_span(&rx_s);
    let (ylo, yhi, whole_sy) = drawable_span(&ry_s);
    let (kylo, kyhi, _) = drawable_span(&ky_s);
    let peak_clip = if yhi > ylo && kylo.is_finite() && kyhi.is_finite() {
        ((yhi - kyhi) / whole_sy)
            .max((kylo - ylo) / whole_sy)
            .max(0.0)
    } else {
        0.0
    };

    let win_x = scaled_open(open_x, log_x);
    let win_y = scaled_open(open_y, log_y);
    let narrows_x = win_x.is_some_and(|(a, b)| xlo < a || xhi > b);
    let narrows_y = win_y.is_some_and(|(a, b)| ylo < a || yhi > b);
    let has_open = narrows_x || narrows_y;
    let bx = if narrows_x {
        win_x.unwrap()
    } else {
        (f64::NEG_INFINITY, f64::INFINITY)
    };
    let by = if narrows_y {
        win_y.unwrap()
    } else {
        (f64::NEG_INFINITY, f64::INFINITY)
    };
    let win_sy = if narrows_y {
        let (a, b) = win_y.unwrap();
        let diff = (b - a).min(whole_sy);
        if diff.is_finite() && diff > 0.0 {
            diff
        } else {
            whole_sy
        }
    } else if narrows_x {
        let mut vy_lo = f64::INFINITY;
        let mut vy_hi = f64::NEG_INFINITY;
        for i in 0..n {
            if rx_s[i].is_finite() && ry_s[i].is_finite() && rx_s[i] >= bx.0 && rx_s[i] <= bx.1 {
                vy_lo = vy_lo.min(ry_s[i]);
                vy_hi = vy_hi.max(ry_s[i]);
            }
        }
        let diff = (vy_hi - vy_lo).min(whole_sy);
        if diff.is_finite() && diff > 0.0 {
            diff
        } else {
            whole_sy
        }
    } else {
        whole_sy
    };
    let win_sx = if narrows_x {
        let (a, b) = win_x.unwrap();
        let diff = (b - a).min(whole_sx);
        if diff.is_finite() && diff > 0.0 {
            diff
        } else {
            whole_sx
        }
    } else {
        whole_sx
    };

    let kept_mono = monotonic.filter(|&asc| {
        kx_s.iter()
            .zip(&ky_s)
            .all(|(x, y)| x.is_finite() && y.is_finite())
            && kx_s
                .windows(2)
                .all(|w| if asc { w[0] <= w[1] } else { w[0] >= w[1] })
    });

    let mut max_whole = 0.0_f64;
    let mut max_open = 0.0_f64;
    if let Some(ascending) = kept_mono {
        let mut j = 0usize;
        for i in 0..n {
            let (px, py) = (rx_s[i], ry_s[i]);
            if !px.is_finite() || !py.is_finite() {
                continue;
            }
            if ascending {
                while j + 2 < m && kx_s[j + 1] < px {
                    j += 1;
                }
            } else {
                while j + 2 < m && kx_s[j + 1] > px {
                    j += 1;
                }
            }
            let d_w =
                monotonic_polyline_dist(px, py, &kx_s, &ky_s, j, ascending, whole_sx, whole_sy);
            max_whole = max_whole.max(d_w);
            if has_open && px >= bx.0 && px <= bx.1 && py >= by.0 && py <= by.1 {
                let d_o =
                    monotonic_polyline_dist(px, py, &kx_s, &ky_s, j, ascending, win_sx, win_sy);
                max_open = max_open.max(d_o);
            }
        }
    } else {
        // General (non-monotonic or gapped) curve: check every finite segment
        // and isolated finite point of the decoded polyline.
        let mut segs: Vec<(f64, f64, f64, f64)> = Vec::new();
        for k in 0..m {
            if !kx_s[k].is_finite() || !ky_s[k].is_finite() {
                continue;
            }
            let next_ok = k + 1 < m && kx_s[k + 1].is_finite() && ky_s[k + 1].is_finite();
            let prev_ok = k > 0 && kx_s[k - 1].is_finite() && ky_s[k - 1].is_finite();
            if next_ok {
                segs.push((kx_s[k], ky_s[k], kx_s[k + 1], ky_s[k + 1]));
            } else if !prev_ok {
                segs.push((kx_s[k], ky_s[k], kx_s[k], ky_s[k]));
            }
        }
        if !segs.is_empty() {
            for i in 0..n {
                let (px, py) = (rx_s[i], ry_s[i]);
                if !px.is_finite() || !py.is_finite() {
                    continue;
                }
                let mut best_w = f64::INFINITY;
                for &(x0, y0, x1, y1) in &segs {
                    best_w = best_w.min(seg_dist_2d(px, py, x0, y0, x1, y1, whole_sx, whole_sy));
                }
                max_whole = max_whole.max(best_w);
                if has_open && px >= bx.0 && px <= bx.1 && py >= by.0 && py <= by.1 {
                    let mut best_o = f64::INFINITY;
                    for &(x0, y0, x1, y1) in &segs {
                        best_o = best_o.min(seg_dist_2d(px, py, x0, y0, x1, y1, win_sx, win_sy));
                    }
                    max_open = max_open.max(best_o);
                }
            }
        }
    }
    (max_whole, max_open, peak_clip)
}

/// Decodes the exact abscissa values that `encode_axis` + `js/data.mjs::decodeAxis`
/// will produce for `xs`.
fn decode_axis_preview(
    xs: &[f64],
    log_x: bool,
    open_x: Option<(f64, f64)>,
    exact_x: bool,
) -> Vec<f64> {
    if exact_x || xs.is_empty() {
        return xs.iter().map(|&v| f64::from(v as f32)).collect();
    }
    let drawable = |v: f64| v.is_finite() && (!log_x || v > 0.0);
    let scaled = |v: f64| if log_x { v.log10() } else { v };
    let unscale = |s: f64| if log_x { 10f64.powf(s) } else { s };
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let mut n_drawable = 0usize;
    let mut first_raw = 0.0_f64;
    for &v in xs {
        if drawable(v) {
            if n_drawable == 0 {
                first_raw = v;
            }
            n_drawable += 1;
            let s = scaled(v);
            lo = lo.min(s);
            hi = hi.max(s);
        }
    }
    if n_drawable == 0 {
        return vec![f64::NAN; xs.len()];
    }
    if lo == hi && n_drawable == xs.len() {
        return vec![first_raw; xs.len()];
    }
    if hi <= lo {
        let val = unscale(lo);
        return xs
            .iter()
            .map(|&v| if drawable(v) { val } else { f64::NAN })
            .collect();
    }
    let (clo, chi) = clean_axis_bounds(lo, hi, log_x);
    let cspan = chi - clo;
    if let Some((raw_olo, raw_ohi)) = scaled_open(open_x, log_x)
        && (lo < raw_olo || hi > raw_ohi)
    {
        let (co_lo, co_hi) = clean_axis_bounds(raw_olo, raw_ohi, log_x);
        let (olo, ohi) = (co_lo.max(clo), co_hi.min(chi));
        if ohi > olo {
            let mut first_in = None;
            let mut last_in = 0;
            for (i, &v) in xs.iter().enumerate() {
                if drawable(v) {
                    let s = scaled(v);
                    if s >= olo && s <= ohi {
                        if first_in.is_none() {
                            first_in = Some(i);
                        }
                        last_in = i;
                    }
                }
            }
            if let Some(start) = first_in {
                let end = last_in + 1;
                let contiguous = xs[start..end].iter().all(|&v| {
                    if !drawable(v) {
                        return true;
                    }
                    let s = scaled(v);
                    s >= olo && s <= ohi
                });
                if !contiguous {
                    return xs.iter().map(|&v| f64::from(v as f32)).collect();
                }
                let ospan = ohi - olo;
                let mut q_max_left =
                    ((olo - clo) / cspan * 65534.0).floor().clamp(0.0, 65534.0) as u16;
                while q_max_left > 0 && clo + cspan * f64::from(q_max_left) / 65534.0 > olo {
                    q_max_left -= 1;
                }
                let mut q_min_right =
                    ((ohi - clo) / cspan * 65534.0).ceil().clamp(0.0, 65534.0) as u16;
                while q_min_right < 65534 && clo + cspan * f64::from(q_min_right) / 65534.0 < ohi {
                    q_min_right += 1;
                }
                return xs
                    .iter()
                    .enumerate()
                    .map(|(i, &v)| {
                        if !drawable(v) {
                            return f64::NAN;
                        }
                        let s = scaled(v);
                        let (a, b, sp, q) = if i >= start && i < end {
                            let q =
                                ((s - olo) / ospan * 65534.0).round().clamp(0.0, 65534.0) as u16;
                            (olo, ohi, ospan, q)
                        } else {
                            let raw_q =
                                ((s - clo) / cspan * 65534.0).round().clamp(0.0, 65534.0) as u16;
                            let q = if s < olo {
                                raw_q.min(q_max_left)
                            } else {
                                raw_q.max(q_min_right)
                            };
                            (clo, chi, cspan, q)
                        };
                        let qs = if q == 0 {
                            a
                        } else if q == 65534 {
                            b
                        } else {
                            a + sp * f64::from(q) / 65534.0
                        };
                        unscale(qs)
                    })
                    .collect();
            }
        }
    }
    xs.iter()
        .map(|&v| {
            if !drawable(v) {
                return f64::NAN;
            }
            let q = ((scaled(v) - clo) / cspan * 65534.0)
                .round()
                .clamp(0.0, 65534.0) as u16;
            let qs = if q == 0 {
                clo
            } else if q == 65534 {
                chi
            } else {
                clo + cspan * f64::from(q) / 65534.0
            };
            unscale(qs)
        })
        .collect()
}

/// Evaluates `y` (on drawn scale) at `mx` on a curve `(xs, ys)` that may be
/// monotonic, non-monotonic, or gapped; where several segments cross `mx`,
/// returns the interpolated value closest to `target_ty`.
fn eval_curve_at_near(
    xs: &[f64],
    ys: &[f64],
    mx: f64,
    target_ty: f64,
    log_x: bool,
    log_y: bool,
    monotonic: Option<bool>,
) -> Option<f64> {
    if let Some(asc) = monotonic
        && xs.len() >= 2
        && xs.len() == ys.len()
        && xs.iter().zip(ys).all(|(x, y)| {
            x.is_finite() && (!log_x || *x > 0.0) && y.is_finite() && (!log_y || *y > 0.0)
        })
        && xs
            .windows(2)
            .all(|w| if asc { w[0] <= w[1] } else { w[0] >= w[1] })
    {
        // Fast path on weakly monotonic decoded curves: check any collapsed
        // vertices at `mx` as well as the bracketing segment.
        let n = xs.len();
        let tx = |v: f64| if log_x { v.log10() } else { v };
        let ty = |v: f64| if log_y { v.log10() } else { v };
        if (asc && (mx < xs[0] || mx > xs[n - 1])) || (!asc && (mx > xs[0] || mx < xs[n - 1])) {
            return None;
        }
        let pos = if asc {
            xs.partition_point(|&v| v < mx)
        } else {
            xs.partition_point(|&v| v > mx)
        };
        if pos < n && xs[pos] == mx {
            let mut best = ty(ys[pos]);
            let mut k = pos + 1;
            while k < n && xs[k] == mx {
                let cand = ty(ys[k]);
                if (cand - target_ty).abs() < (best - target_ty).abs() {
                    best = cand;
                }
                k += 1;
            }
            return Some(best);
        }
        if pos == 0 || pos >= n {
            return None;
        }
        let (a, b) = (pos - 1, pos);
        let dx = tx(xs[b]) - tx(xs[a]);
        let t = if dx != 0.0 && dx.is_finite() {
            ((tx(mx) - tx(xs[a])) / dx).clamp(0.0, 1.0)
        } else {
            0.0
        };
        return Some(ty(ys[a]) + (ty(ys[b]) - ty(ys[a])) * t);
    }
    // General fallback for non-monotonic or gapped curves.
    let n = xs.len().min(ys.len());
    let ok = |i: usize| {
        xs[i].is_finite() && (!log_x || xs[i] > 0.0) && ys[i].is_finite() && (!log_y || ys[i] > 0.0)
    };
    let tx = |v: f64| if log_x { v.log10() } else { v };
    let ty = |v: f64| if log_y { v.log10() } else { v };
    let mut best: Option<f64> = None;
    let mut consider = |cand: f64| {
        if best.is_none_or(|b| (cand - target_ty).abs() < (b - target_ty).abs()) {
            best = Some(cand);
        }
    };
    for i in 0..n {
        if !ok(i) {
            continue;
        }
        if xs[i] == mx {
            consider(ty(ys[i]));
        }
        if i + 1 < n && ok(i + 1) {
            let (xa, xb) = (xs[i], xs[i + 1]);
            if (xa < mx && mx < xb) || (xb < mx && mx < xa) {
                let dx = tx(xb) - tx(xa);
                if dx != 0.0 && dx.is_finite() {
                    let t = ((tx(mx) - tx(xa)) / dx).clamp(0.0, 1.0);
                    consider(ty(ys[i]) + (ty(ys[i + 1]) - ty(ys[i])) * t);
                }
            }
        }
    }
    best
}

/// Computes `(whole_sy, win_sy, bx, by, has_open)` for judging marker vertical
/// deviation in drawn-axis units.
fn curve_marker_spans(
    raw_x: &[f64],
    raw_y: &[f64],
    log_x: bool,
    log_y: bool,
    open_x: Option<RangeBounds>,
    open_y: Option<RangeBounds>,
) -> (f64, f64, RangeBounds, RangeBounds, bool) {
    let n = raw_x.len().min(raw_y.len());
    let rx_s = scale_values(&raw_x[..n], log_x);
    let ry_s = scale_values(&raw_y[..n], log_y);
    let (xlo, xhi, _) = drawable_span(&rx_s);
    let (ylo, yhi, whole_sy) = drawable_span(&ry_s);
    let win_x = scaled_open(open_x, log_x);
    let win_y = scaled_open(open_y, log_y);
    let narrows_x = win_x.is_some_and(|(a, b)| xlo < a || xhi > b);
    let narrows_y = win_y.is_some_and(|(a, b)| ylo < a || yhi > b);
    let has_open = narrows_x || narrows_y;
    let bx = if narrows_x {
        win_x.unwrap()
    } else {
        (f64::NEG_INFINITY, f64::INFINITY)
    };
    let by = if narrows_y {
        win_y.unwrap()
    } else {
        (f64::NEG_INFINITY, f64::INFINITY)
    };
    let win_sy = if narrows_y {
        let (a, b) = win_y.unwrap();
        let d = (b - a).min(whole_sy);
        if d.is_finite() && d > 0.0 {
            d
        } else {
            whole_sy
        }
    } else if narrows_x {
        let mut vy_lo = f64::INFINITY;
        let mut vy_hi = f64::NEG_INFINITY;
        for i in 0..n {
            if rx_s[i].is_finite() && ry_s[i].is_finite() && rx_s[i] >= bx.0 && rx_s[i] <= bx.1 {
                vy_lo = vy_lo.min(ry_s[i]);
                vy_hi = vy_hi.max(ry_s[i]);
            }
        }
        let d = (vy_hi - vy_lo).min(whole_sy);
        if d.is_finite() && d > 0.0 {
            d
        } else {
            whole_sy
        }
    } else {
        whole_sy
    };
    (whole_sy, win_sy, bx, by, has_open)
}

/// Returns the raw sample indices pinned by `marker_xs` whose decoded curve
/// `(cur_x, cur_y)` misses the raw curve's marker position by more than
/// `MARKER_PIXEL_TOL` of the effective drawn y span.
#[allow(clippy::too_many_arguments)]
fn needed_marker_pin_indices(
    raw_x: &[f64],
    raw_y: &[f64],
    cur_x: &[f64],
    cur_y: &[f64],
    log_x: bool,
    log_y: bool,
    monotonic: Option<bool>,
    open_x: Option<RangeBounds>,
    open_y: Option<RangeBounds>,
    marker_xs: &[f64],
) -> BTreeSet<usize> {
    let n = raw_x.len().min(raw_y.len());
    let mut need = BTreeSet::new();
    if n == 0 || marker_xs.is_empty() {
        return need;
    }
    let (whole_sy, win_sy, bx, by, has_open) =
        curve_marker_spans(&raw_x[..n], &raw_y[..n], log_x, log_y, open_x, open_y);
    let tx = |v: f64| if log_x { v.log10() } else { v };
    let ty = |v: f64| if log_y { v.log10() } else { v };

    for &mx in marker_xs {
        if !mx.is_finite() || (log_x && mx <= 0.0) {
            continue;
        }
        let pins = marker_pins(&raw_x[..n], &raw_y[..n], log_x, log_y, &[mx]);
        if pins.is_empty() {
            continue;
        }
        let mx_s = tx(mx);
        let on_sample = pins.iter().any(|&idx| raw_x[idx] == mx);
        if on_sample {
            for &idx in &pins {
                if raw_x[idx] != mx {
                    continue;
                }
                let rx_s = tx(raw_x[idx]);
                let ry_s = ty(raw_y[idx]);
                let in_open =
                    has_open && rx_s >= bx.0 && rx_s <= bx.1 && ry_s >= by.0 && ry_s <= by.1;
                let eff_sy = if in_open { win_sy } else { whole_sy };
                let eval_ok = eval_curve_at_near(cur_x, cur_y, mx, ry_s, log_x, log_y, monotonic)
                    .is_some_and(|cy| (cy - ry_s).abs() / eff_sy <= MARKER_PIXEL_TOL);
                if !eval_ok {
                    need.insert(idx);
                }
            }
        } else {
            // Marker sits strictly between bracketing raw samples: evaluate
            // raw vs decoded curve at `mx` on drawn scales.
            let mut raw_ty_opt = None;
            for pair in pins.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let (xa, xb) = (raw_x[a], raw_x[b]);
                if (xa < mx && mx < xb) || (xb < mx && mx < xa) {
                    let dx = tx(xb) - tx(xa);
                    if dx != 0.0 && dx.is_finite() {
                        let t = ((mx_s - tx(xa)) / dx).clamp(0.0, 1.0);
                        raw_ty_opt = Some(ty(raw_y[a]) + (ty(raw_y[b]) - ty(raw_y[a])) * t);
                        break;
                    }
                }
            }
            let Some(raw_ty) = raw_ty_opt else {
                continue;
            };
            let in_open =
                has_open && mx_s >= bx.0 && mx_s <= bx.1 && raw_ty >= by.0 && raw_ty <= by.1;
            let eff_sy = if in_open { win_sy } else { whole_sy };
            let eval_ok = eval_curve_at_near(cur_x, cur_y, mx, raw_ty, log_x, log_y, monotonic)
                .is_some_and(|cy| (cy - raw_ty).abs() / eff_sy <= MARKER_PIXEL_TOL);
            if !eval_ok {
                need.extend(pins);
            }
        }
    }
    need
}

/// Ensures every marker-pinned sample on an own-grid continuous curve decodes
/// onto its marker within `MARKER_PIXEL_TOL` of the effective drawn span,
/// emitting exact float64 `extras` placed by `kept` index whenever uint16 (or
/// float32) quantization moved the marker off its position.
#[allow(clippy::too_many_arguments)]
fn ensure_own_marker_extras(
    raw_x: &[f64],
    raw_y: &[f64],
    kept: &[usize],
    existing_extra_indices: &[usize],
    prepared: &PreparedCurve,
    log_x: bool,
    log_y: bool,
    open_x: Option<RangeBounds>,
    open_y: Option<RangeBounds>,
    marker_xs: &[f64],
) -> Vec<u8> {
    let mono = monotonic_direction(raw_x, raw_y, log_x, log_y);
    let base_x = decode_axis_preview(&prepared.xs, log_x, open_x, prepared.exact_x);
    let base_y = decode_y_preview(&prepared.ys, log_y, prepared.exact_y);
    let (cur_x, cur_y) = merge_extras_preview(&base_x, &base_y, &prepared.extra_bytes);
    let mut need = needed_marker_pin_indices(
        raw_x, raw_y, &cur_x, &cur_y, log_x, log_y, mono, open_x, open_y, marker_xs,
    );
    if need.is_empty() {
        return prepared.extra_bytes.clone();
    }
    need.extend(existing_extra_indices.iter().copied());
    // On monotonic sweeps, if replacing grid vertex `k` with exact `raw_x[idx]`
    // would cross a quantized neighbour `base_x[k-1]` or `base_x[k+1]`, include
    // that neighbour as an exact extra too so merged abscissae stay strictly
    // monotonic without kinks.
    if let Some(asc) = mono {
        let mut queue: Vec<usize> = need.iter().copied().collect();
        while let Some(idx) = queue.pop() {
            let ex = raw_x[idx];
            match kept.binary_search(&idx) {
                Ok(k) => {
                    if k > 0 && !need.contains(&kept[k - 1]) {
                        let bad = if asc {
                            base_x[k - 1] > ex
                        } else {
                            base_x[k - 1] < ex
                        };
                        if bad && need.insert(kept[k - 1]) {
                            queue.push(kept[k - 1]);
                        }
                    }
                    if k + 1 < kept.len() && !need.contains(&kept[k + 1]) {
                        let bad = if asc {
                            base_x[k + 1] < ex
                        } else {
                            base_x[k + 1] > ex
                        };
                        if bad && need.insert(kept[k + 1]) {
                            queue.push(kept[k + 1]);
                        }
                    }
                }
                Err(next) => {
                    if next > 0 && !need.contains(&kept[next - 1]) {
                        let bad = if asc {
                            base_x[next - 1] > ex
                        } else {
                            base_x[next - 1] < ex
                        };
                        if bad && need.insert(kept[next - 1]) {
                            queue.push(kept[next - 1]);
                        }
                    }
                    if next < kept.len() && !need.contains(&kept[next]) {
                        let bad = if asc {
                            base_x[next] < ex
                        } else {
                            base_x[next] > ex
                        };
                        if bad && need.insert(kept[next]) {
                            queue.push(kept[next]);
                        }
                    }
                }
            }
        }
    }
    let indices: Vec<usize> = need.into_iter().collect();
    pack_extras(kept, &indices, raw_x, raw_y)
}

/// Packs exact `(u16 slot, f64 x, f64 y)` records for ALL markers (including
/// common markers) on a shared-abscissa curve whose decoded `(dec_x, dec_y)`
/// diverges from the raw marker position past `MARKER_PIXEL_TOL`.
#[allow(clippy::too_many_arguments)]
fn pack_group_marker_extras(
    raw_x: &[f64],
    raw_y: &[f64],
    kept_x: &[f64],
    dec_x: &[f64],
    dec_y: &[f64],
    log_x: bool,
    log_y: bool,
    ascending: bool,
    open_x: Option<(f64, f64)>,
    open_y: Option<(f64, f64)>,
    tol_x: f64,
    marker_xs: &[f64],
) -> Vec<u8> {
    if marker_xs.is_empty() || kept_x.len() < 2 {
        return Vec::new();
    }
    let n = raw_x.len().min(raw_y.len());
    let need_indices = needed_marker_pin_indices(
        &raw_x[..n],
        &raw_y[..n],
        dec_x,
        dec_y,
        log_x,
        log_y,
        Some(ascending),
        open_x,
        open_y,
        marker_xs,
    );
    if need_indices.is_empty() {
        return Vec::new();
    }
    let m = dec_x.len();
    let mut records: Vec<(u16, f64, f64)> = Vec::new();
    let mut replaced: BTreeSet<usize> = BTreeSet::new();
    for idx in need_indices {
        let (ex, ey) = (raw_x[idx], raw_y[idx]);
        // Prefer replacing the matching grid vertex `k` in-place when doing so
        // preserves monotonic order with its decoded neighbours (avoids leaving
        // a shifted duplicate vertex right beside the exact marker). Never
        // overwrite an unrelated grid vertex whose quantized x collided with `ex`.
        let exact_grid = kept_x
            .iter()
            .position(|&kx| (kx - ex).abs() <= tol_x)
            .filter(|&k| {
                !replaced.contains(&k)
                    && (k == 0
                        || if ascending {
                            dec_x[k - 1] <= ex
                        } else {
                            dec_x[k - 1] >= ex
                        })
                    && (k + 1 >= m
                        || if ascending {
                            ex <= dec_x[k + 1]
                        } else {
                            ex >= dec_x[k + 1]
                        })
            });
        let slot: u16 = if let Some(k) = exact_grid {
            replaced.insert(k);
            u16::try_from(k * 2).expect("slot fits u16")
        } else {
            let pos = if ascending {
                dec_x.partition_point(|&v| v <= ex)
            } else {
                dec_x.partition_point(|&v| v >= ex)
            };
            let insert_after = pos.saturating_sub(1).min(m - 2);
            u16::try_from(insert_after * 2 + 1).expect("slot fits u16")
        };
        records.push((slot, ex, ey));
    }
    records.sort_by(|a, b| {
        a.0.cmp(&b.0).then_with(|| {
            if ascending {
                a.1.total_cmp(&b.1)
            } else {
                b.1.total_cmp(&a.1)
            }
        })
    });
    let mut bytes = Vec::with_capacity(records.len() * 18);
    for (slot, ex, ey) in records {
        bytes.extend_from_slice(&slot.to_le_bytes());
        bytes.extend_from_slice(&ex.to_le_bytes());
        bytes.extend_from_slice(&ey.to_le_bytes());
    }
    bytes
}

/// Maximum points a shared-abscissa group of `m` curves may take per pass
/// when refining past `base` (`MOST_POINTS`) to meet `GROUP_SHARE_TOL`,
/// bounded so sharing 1 abscissa still saves raw bytes over `m` separate
/// grids (`(1 + m) * cap <= 2 * m * base`).
fn shared_point_cap(base: usize, m: usize) -> usize {
    if m <= 1 {
        return base;
    }
    (base * 2 * m) / (m + 1)
}

/// Exact JSON byte length of one curve's encoded y plus optional extras.
fn encoded_curve_payload_len(ys: &[f64], log_y: bool, exact_y: bool, extra_bytes: &[u8]) -> usize {
    let y_len = encode_y(ys, log_y, exact_y).len();
    let ex_len = if extra_bytes.is_empty() {
        0
    } else {
        base64(extra_bytes).len() + 5
    };
    y_len + ex_len
}

/// Splits `members` into subgroups with matching raw abscissae (by float32
/// signature) and resolves each subgroup without union interpolation.
fn split_into_raw_x_subgroups(
    members: &[&GroupMember<'_>],
    log_x: bool,
    ascending: bool,
    open_x: Option<RangeBounds>,
    out: &mut [Vec<Option<PreparedCurve>>],
) {
    let mut subgroups: Vec<(Vec<u32>, Vec<&GroupMember<'_>>)> = Vec::new();
    for &m in members {
        let n = m.curve.x.len().min(m.curve.y.len());
        let sig: Vec<u32> = m.curve.x[..n]
            .iter()
            .map(|&v| (v as f32).to_bits())
            .collect();
        if let Some((_, list)) = subgroups.iter_mut().find(|(s, _)| *s == sig) {
            list.push(m);
        } else {
            subgroups.push((sig, vec![m]));
        }
    }
    for (_, sub) in subgroups {
        resolve_group(&sub, log_x, ascending, open_x, false, out);
    }
}

/// Jointly thins a group of continuous monotonic curves sharing an x span and
/// `open_x` within one figure so they share one abscissa array, enforcing
/// `GROUP_SHARE_TOL` (0.1 % of whole and opening spans, or each curve's own
/// individual thinning error where larger) and `GROUP_PEAK_CLIP_TOL` (0.05 %),
/// taking more than `MOST_POINTS` where needed and falling back to same-raw-x
/// subgroups or individual grids whenever tolerance or byte payoff is not met.
fn resolve_group(
    members: &[&GroupMember<'_>],
    log_x: bool,
    ascending: bool,
    open_x: Option<RangeBounds>,
    allow_union: bool,
    out: &mut [Vec<Option<PreparedCurve>>],
) {
    if members.is_empty() {
        return;
    }
    if members.len() == 1 {
        let m = members[0];
        out[m.panel_idx][m.curve_idx] = Some(thin_single_curve(
            m.curve,
            m.panel_markers,
            log_x,
            m.log_y,
            open_x,
            m.open_y,
        ));
        return;
    }

    let n0 = members[0].curve.x.len().min(members[0].curve.y.len());
    let span0 = (members[0].curve.x[n0 - 1] - members[0].curve.x[0]).abs();
    let tol_x = 1e-12 * span0.max(1e-30);
    let same_raw_x = members.iter().all(|m| {
        let n = m.curve.x.len().min(m.curve.y.len());
        n == n0
            && m.curve.x[..n]
                .iter()
                .zip(&members[0].curve.x[..n0])
                .all(|(a, b)| (a - b).abs() <= tol_x)
    });

    // If all curves share the exact same raw x and every curve already
    // qualifies for an even shared stride without opening-window refinement,
    // keep the existing shared-stride path (exact float64 stride extras).
    if same_raw_x {
        let xs0 = scale_values(&members[0].curve.x[..n0], log_x);
        let steps_even = xs0.len() > 2 && {
            let steps: Vec<f64> = xs0.windows(2).map(|w| w[1] - w[0]).collect();
            let mean = steps.iter().sum::<f64>() / steps.len() as f64;
            mean.is_finite()
                && mean != 0.0
                && steps.iter().all(|s| ((s - mean) / mean).abs() < 1e-3)
        };
        if steps_even {
            let mut stride: Vec<usize> = (0..MOST_POINTS)
                .map(|i| ((i * (n0 - 1)) as f64 / (MOST_POINTS - 1) as f64).round() as usize)
                .collect();
            stride.dedup();
            let all_stride = members.iter().all(|m| {
                let ys = scale_values(&m.curve.y[..n0], m.log_y);
                if exceeds_interpolation_error(&xs0, &ys, &stride) {
                    return false;
                }
                let t = thinned_with_open(
                    &m.curve.x[..n0],
                    &m.curve.y[..n0],
                    MOST_POINTS,
                    log_x,
                    m.log_y,
                    &m.marker_xs,
                    open_x,
                    m.open_y,
                );
                t.kept == stride
            });
            if all_stride {
                for m in members {
                    out[m.panel_idx][m.curve_idx] = Some(thin_single_curve(
                        m.curve,
                        m.panel_markers,
                        log_x,
                        m.log_y,
                        open_x,
                        m.open_y,
                    ));
                }
                return;
            }
        }
    }

    // Build shared abscissa `ux` and per-curve raw y sampled on `ux`, bounding
    // `members.len() * ux.len()` by `MAX_SHARED_UNION_CELLS` before allocating
    // the interpolated y matrix so worst-case adaptive grids stay bounded.
    let (ux, uy_raw): (Vec<f64>, Vec<Vec<f64>>) = if same_raw_x {
        if members.len().saturating_mul(n0) > MAX_SHARED_UNION_CELLS {
            for &m in members {
                out[m.panel_idx][m.curve_idx] = Some(thin_single_curve(
                    m.curve,
                    m.panel_markers,
                    log_x,
                    m.log_y,
                    open_x,
                    m.open_y,
                ));
            }
            return;
        }
        let ux = members[0].curve.x[..n0].to_vec();
        let ys = members.iter().map(|m| m.curve.y[..n0].to_vec()).collect();
        (ux, ys)
    } else {
        let mut all_x: Vec<f64> = members
            .iter()
            .flat_map(|m| {
                let n = m.curve.x.len().min(m.curve.y.len());
                m.curve.x[..n].iter().copied()
            })
            .collect();
        if ascending {
            all_x.sort_by(f64::total_cmp);
        } else {
            all_x.sort_by(|a, b| b.total_cmp(a));
        }
        let mut ux = Vec::with_capacity(all_x.len());
        if let Some(&first) = all_x.first() {
            ux.push(first);
            for &v in &all_x[1..] {
                if (v - *ux.last().unwrap()).abs() > tol_x {
                    ux.push(v);
                }
            }
            if let Some(&last) = all_x.last()
                && ux.len() >= 2
                && (*ux.last().unwrap() - last).abs() <= tol_x
            {
                *ux.last_mut().unwrap() = last;
            }
        }
        if members.len().saturating_mul(ux.len()) > MAX_SHARED_UNION_CELLS {
            if allow_union {
                split_into_raw_x_subgroups(members, log_x, ascending, open_x, out);
            } else {
                for &m in members {
                    out[m.panel_idx][m.curve_idx] = Some(thin_single_curve(
                        m.curve,
                        m.panel_markers,
                        log_x,
                        m.log_y,
                        open_x,
                        m.open_y,
                    ));
                }
            }
            return;
        }
        let ys = members
            .iter()
            .map(|m| {
                let n = m.curve.x.len().min(m.curve.y.len());
                interp_on_scales(
                    &m.curve.x[..n],
                    &m.curve.y[..n],
                    &ux,
                    log_x,
                    m.log_y,
                    ascending,
                )
            })
            .collect();
        (ux, ys)
    };

    let n_ux = ux.len();
    let ux_s = scale_values(&ux, log_x);
    let uy_s: Vec<Vec<f64>> = members
        .iter()
        .zip(&uy_raw)
        .map(|(m, y)| scale_values(y, m.log_y))
        .collect();
    let (xlo, xhi, whole_sx) = drawable_span(&ux_s);
    let whole_sys: Vec<f64> = uy_s.iter().map(|y| drawable_span(y).2).collect();

    // Common markers present in every curve of the group go directly into
    // `kept`; curve-specific markers stay out of `kept` and use `extras` if
    // the shared polyline diverges at them.
    let mut common_marker_xs: Vec<f64> = Vec::new();
    for &mx in &members[0].marker_xs {
        if members[1..]
            .iter()
            .all(|m| m.marker_xs.iter().any(|&v| (v - mx).abs() <= tol_x))
            && !common_marker_xs.iter().any(|&v| (v - mx).abs() <= tol_x)
        {
            common_marker_xs.push(mx);
        }
    }
    let common_pins = marker_pins(&ux, &uy_raw[0], log_x, members[0].log_y, &common_marker_xs);

    let mut chosen = BTreeSet::from([0usize, n_ux - 1]);
    for p in common_pins {
        if p < n_ux && chosen.len() < MOST_POINTS {
            chosen.insert(p);
        }
    }

    // Pass 1: greedy minimax worst-deviation refinement across all curves in
    // the group, up to `MOST_POINTS` unconditionally and continuing up to
    // `shared_point_cap(MOST_POINTS, members.len())` while any curve stands
    // past `GROUP_SHARE_TOL` (leaving a small margin for uint16 quantization).
    let group_worst =
        |start: usize, end: usize, masks: Option<&[Option<OpenMaskSpec>]>| -> Option<Split> {
            let mut best: Option<Split> = None;
            for c in 0..members.len() {
                let split = match masks {
                    Some(ms) => {
                        let Some((mask, wsx, wsy)) = ms[c].as_ref() else {
                            continue;
                        };
                        worst_split(&ux_s, &uy_s[c], *wsx, *wsy, start, end, Some(mask))
                    }
                    None => worst_split(&ux_s, &uy_s[c], whole_sx, whole_sys[c], start, end, None),
                };
                if let Some(s) = split
                    && best.is_none_or(|b| s > b)
                {
                    best = Some(s);
                }
            }
            best
        };

    let run_heap = |chosen: &mut BTreeSet<usize>,
                    cap: usize,
                    stop_tol: f64,
                    masks: Option<&[Option<OpenMaskSpec>]>| {
        let seed: Vec<usize> = chosen.iter().copied().collect();
        let mut heap = BinaryHeap::new();
        for pair in seed.windows(2) {
            if let Some(s) = group_worst(pair[0], pair[1], masks)
                && s.error > stop_tol
            {
                heap.push(s);
            }
        }
        while chosen.len() < cap {
            let Some(split) = heap.pop() else {
                break;
            };
            if split.error <= stop_tol {
                break;
            }
            if !chosen.insert(split.at) {
                continue;
            }
            for (a, b) in [(split.start, split.at), (split.at, split.end)] {
                if let Some(sub) = group_worst(a, b, masks)
                    && sub.error > stop_tol
                {
                    heap.push(sub);
                }
            }
        }
    };

    let target_tol = GROUP_SHARE_TOL * 0.95;
    let extra_whole_cap = shared_point_cap(MOST_POINTS, members.len());
    run_heap(&mut chosen, MOST_POINTS, 0.0, None);
    if extra_whole_cap > chosen.len() {
        run_heap(&mut chosen, extra_whole_cap, target_tol, None);
    }
    // Preserve any curve's global min/max that was clipped past 80 % of
    // `GROUP_PEAK_CLIP_TOL` (leaving headroom for uint16 y quantization).
    for ys in &uy_s {
        let mut imin = 0usize;
        let mut imax = 0usize;
        for (i, &v) in ys.iter().enumerate() {
            if v < ys[imin] {
                imin = i;
            }
            if v > ys[imax] {
                imax = i;
            }
        }
        let span = ys[imax] - ys[imin];
        if !span.is_finite() || span <= 0.0 {
            continue;
        }
        let mut klo = f64::INFINITY;
        let mut khi = f64::NEG_INFINITY;
        for &i in &chosen {
            klo = klo.min(ys[i]);
            khi = khi.max(ys[i]);
        }
        let clip_limit = GROUP_PEAK_CLIP_TOL * 0.8;
        if (ys[imax] - khi) / span > clip_limit && chosen.len() < extra_whole_cap {
            chosen.insert(imax);
        }
        if (klo - ys[imin]) / span > clip_limit && chosen.len() < extra_whole_cap {
            chosen.insert(imin);
        }
    }

    // Pass 2: opening-window refinement across all curves narrowed by
    // `(open_x, open_y[c])`, up to `MOST_POINTS` (and up to
    // `shared_point_cap(MOST_POINTS, members.len())` when `open_x` narrows and
    // any curve still stands past `GROUP_SHARE_TOL`).
    let win_x = scaled_open(open_x, log_x);
    let narrows_x = win_x.is_some_and(|(a, b)| xlo < a || xhi > b);
    let drawable_all = vec![true; n_ux];
    let mut open_masks: Vec<Option<(WindowMask, f64, f64)>> = Vec::with_capacity(members.len());
    let mut win_sys: Vec<f64> = Vec::with_capacity(members.len());
    let mut any_open = false;
    for c in 0..members.len() {
        let (ylo, yhi, whole_sy) = drawable_span(&uy_s[c]);
        let win_y = scaled_open(members[c].open_y, members[c].log_y);
        let narrows_y = win_y.is_some_and(|(a, b)| ylo < a || yhi > b);
        if !narrows_x && !narrows_y {
            open_masks.push(None);
            win_sys.push(whole_sy);
            continue;
        }
        let bx = if narrows_x {
            win_x.unwrap()
        } else {
            (f64::NEG_INFINITY, f64::INFINITY)
        };
        let by = if narrows_y {
            win_y.unwrap()
        } else {
            (f64::NEG_INFINITY, f64::INFINITY)
        };
        let mask = WindowMask::new(&ux_s, &uy_s[c], &drawable_all, bx, by);
        let pos_span = |diff: f64| {
            if diff.is_finite() && diff > 0.0 {
                diff
            } else {
                1.0
            }
        };
        let wsx = if narrows_x {
            let (a, b) = win_x.unwrap();
            pos_span((b - a).min(whole_sx))
        } else {
            whole_sx
        };
        let wsy = if narrows_y {
            let (a, b) = win_y.unwrap();
            pos_span((b - a).min(whole_sy))
        } else {
            let mut vy_lo = f64::INFINITY;
            let mut vy_hi = f64::NEG_INFINITY;
            for (&in_win, &yv) in mask.in_win.iter().zip(&uy_s[c]) {
                if in_win {
                    vy_lo = vy_lo.min(yv);
                    vy_hi = vy_hi.max(yv);
                }
            }
            for &clip in &mask.seg_clips {
                if let Some(((_, cy0), (_, cy1))) = clip {
                    vy_lo = vy_lo.min(cy0).min(cy1);
                    vy_hi = vy_hi.max(cy0).max(cy1);
                }
            }
            let vis_diff = vy_hi - vy_lo;
            if vis_diff.is_finite() && vis_diff > 0.0 {
                vis_diff.min(whole_sy)
            } else {
                whole_sy
            }
        };
        any_open = true;
        win_sys.push(wsy);
        open_masks.push(Some((mask, wsx, wsy)));
    }
    if any_open {
        let before_open = chosen.len();
        let stop_tol = if narrows_x { 0.0 } else { target_tol };
        run_heap(
            &mut chosen,
            before_open + MOST_POINTS,
            stop_tol,
            Some(&open_masks),
        );
        if narrows_x {
            let extra_open_cap = before_open + shared_point_cap(MOST_POINTS, members.len());
            if extra_open_cap > chosen.len() {
                run_heap(&mut chosen, extra_open_cap, target_tol, Some(&open_masks));
            }
        }
    }

    let kept_idx: Vec<usize> = chosen.into_iter().collect();
    let kept_x: Vec<f64> = kept_idx.iter().map(|&i| ux[i]).collect();

    // Fidelity guard: decode each curve on the quantized grids that will be
    // written and check it against its own raw samples; reject any curve that
    // exceeds `GROUP_SHARE_TOL` (0.1 %) whole/open error or
    // `GROUP_PEAK_CLIP_TOL` (0.05 %) peak clipping unless its own decoded
    // individual thinning already exceeds that error. Cache computed individual
    // curves so fallback and byte-payoff checks do not recompute them.
    let dec_x = decode_axis_preview(&kept_x, log_x, open_x, false);
    let mut kept_ys_per_curve: Vec<Vec<f64>> = Vec::with_capacity(members.len());
    let mut exact_ys: Vec<bool> = vec![false; members.len()];
    let mut indiv_cache: Vec<Option<PreparedCurve>> = vec![None; members.len()];
    let mut failed: Vec<usize> = Vec::new();
    let mut above_tol_passing: Vec<usize> = Vec::new();
    for (c, m) in members.iter().enumerate() {
        let kept_y: Vec<f64> = kept_idx.iter().map(|&i| uy_raw[c][i]).collect();
        let dec_y = decode_y_preview(&kept_y, m.log_y, false);
        let n = m.curve.x.len().min(m.curve.y.len());
        let (gw, go, gclip) = polyline_errors(
            &m.curve.x[..n],
            &m.curve.y[..n],
            &dec_x,
            &dec_y,
            log_x,
            m.log_y,
            Some(ascending),
            open_x,
            m.open_y,
        );
        let mut ok = gw <= GROUP_SHARE_TOL && go <= GROUP_SHARE_TOL && gclip <= GROUP_PEAK_CLIP_TOL;
        if !ok {
            let indiv =
                thin_single_curve(m.curve, m.panel_markers, log_x, m.log_y, open_x, m.open_y);
            let (ind_x, ind_y) = decode_prepared_curve(&indiv, log_x, m.log_y, open_x, false);
            let (iw, io, iclip) = polyline_errors(
                &m.curve.x[..n],
                &m.curve.y[..n],
                &ind_x,
                &ind_y,
                log_x,
                m.log_y,
                Some(ascending),
                open_x,
                m.open_y,
            );
            let indiv_exact_y = indiv.exact_y;
            indiv_cache[c] = Some(indiv);
            const EPS: f64 = 1e-5;
            let w_lim = (iw + EPS).max(GROUP_SHARE_TOL);
            let o_lim = (io + EPS).max(GROUP_SHARE_TOL);
            let c_lim = (iclip + EPS).max(GROUP_PEAK_CLIP_TOL);
            ok = gw <= w_lim && go <= o_lim && gclip <= c_lim;
            // If uint16 y itself cannot meet `open_y` tolerance (so the curve's
            // own grid also fell back to float32 y), check whether keeping the
            // shared uint16 x with float32 y passes before ejecting the curve.
            if !ok && indiv_exact_y {
                let dec_y_f32 = decode_y_preview(&kept_y, m.log_y, true);
                let (fw, fo, fclip) = polyline_errors(
                    &m.curve.x[..n],
                    &m.curve.y[..n],
                    &dec_x,
                    &dec_y_f32,
                    log_x,
                    m.log_y,
                    Some(ascending),
                    open_x,
                    m.open_y,
                );
                if fw <= w_lim && fo <= o_lim && fclip <= c_lim {
                    exact_ys[c] = true;
                    ok = true;
                    if fw > GROUP_SHARE_TOL || fo > GROUP_SHARE_TOL || fclip > GROUP_PEAK_CLIP_TOL {
                        above_tol_passing.push(c);
                    }
                }
            } else if ok {
                above_tol_passing.push(c);
            }
        }
        if !ok {
            failed.push(c);
        }
        kept_ys_per_curve.push(kept_y);
    }

    let split_or_eject = |eject: &[usize],
                          indiv_cache: &mut [Option<PreparedCurve>],
                          out: &mut [Vec<Option<PreparedCurve>>]| {
        if !same_raw_x && allow_union {
            split_into_raw_x_subgroups(members, log_x, ascending, open_x, out);
            return;
        }
        let mut remaining: Vec<&GroupMember<'_>> = Vec::new();
        for (c, &m) in members.iter().enumerate() {
            if eject.contains(&c) {
                out[m.panel_idx][m.curve_idx] = Some(indiv_cache[c].take().unwrap_or_else(|| {
                    thin_single_curve(m.curve, m.panel_markers, log_x, m.log_y, open_x, m.open_y)
                }));
            } else {
                remaining.push(m);
            }
        }
        if !remaining.is_empty() && remaining.len() < members.len() {
            resolve_group(&remaining, log_x, ascending, open_x, false, out);
        } else {
            for (c, &m) in members.iter().enumerate() {
                if !eject.contains(&c) {
                    out[m.panel_idx][m.curve_idx] =
                        Some(indiv_cache[c].take().unwrap_or_else(|| {
                            thin_single_curve(
                                m.curve,
                                m.panel_markers,
                                log_x,
                                m.log_y,
                                open_x,
                                m.open_y,
                            )
                        }));
                }
            }
        }
    };

    if !failed.is_empty() {
        // If a high-error curve whose own baseline exceeded `GROUP_SHARE_TOL`
        // (such as a multi-cycle switching waveform) monopolised the heap and
        // starved smoother siblings, eject the high-error curve(s) first so
        // the smoother siblings can still share one grid cleanly.
        let eject = if !above_tol_passing.is_empty() && above_tol_passing.len() < members.len() {
            &above_tol_passing
        } else {
            &failed
        };
        split_or_eject(eject, &mut indiv_cache, out);
        return;
    }

    let mut extras_per_curve: Vec<Vec<u8>> = Vec::with_capacity(members.len());
    let mut any_extras = false;
    for (c, m) in members.iter().enumerate() {
        let n = m.curve.x.len().min(m.curve.y.len());
        let dec_y = decode_y_preview(&kept_ys_per_curve[c], m.log_y, exact_ys[c]);
        let extra_bytes = pack_group_marker_extras(
            &m.curve.x[..n],
            &m.curve.y[..n],
            &kept_x,
            &dec_x,
            &dec_y,
            log_x,
            m.log_y,
            ascending,
            open_x,
            m.open_y,
            tol_x,
            &m.marker_xs,
        );
        if !extra_bytes.is_empty() {
            any_extras = true;
        }
        extras_per_curve.push(extra_bytes);
    }

    // Byte-payoff check whenever the shared grid expanded past `MOST_POINTS`
    // or added curve-specific marker extras: fall back when sharing does not
    // save encoded bytes over individual grids.
    if kept_x.len() > MOST_POINTS || any_extras {
        let shared_bytes = encode_axis(&kept_x, log_x, open_x, false).len()
            + members
                .iter()
                .enumerate()
                .map(|(c, m)| {
                    encoded_curve_payload_len(
                        &kept_ys_per_curve[c],
                        m.log_y,
                        exact_ys[c],
                        &extras_per_curve[c],
                    )
                })
                .sum::<usize>();
        let mut indiv_axes = std::collections::HashSet::new();
        let mut indiv_bytes = 0usize;
        for (c, m) in members.iter().enumerate() {
            let indiv = indiv_cache[c].get_or_insert_with(|| {
                thin_single_curve(m.curve, m.panel_markers, log_x, m.log_y, open_x, m.open_y)
            });
            let ax = encode_axis(&indiv.xs, log_x, open_x, indiv.exact_x);
            if indiv_axes.insert(ax.clone()) {
                indiv_bytes += ax.len();
            }
            indiv_bytes +=
                encoded_curve_payload_len(&indiv.ys, m.log_y, indiv.exact_y, &indiv.extra_bytes);
        }
        if shared_bytes >= indiv_bytes {
            let all: Vec<usize> = (0..members.len()).collect();
            split_or_eject(&all, &mut indiv_cache, out);
            return;
        }
    }

    for (c, m) in members.iter().enumerate() {
        out[m.panel_idx][m.curve_idx] = Some(PreparedCurve {
            xs: kept_x.clone(),
            ys: std::mem::take(&mut kept_ys_per_curve[c]),
            extra_bytes: std::mem::take(&mut extras_per_curve[c]),
            exact_x: false,
            exact_y: exact_ys[c],
        });
    }
}

/// Prepares `(xs, ys, extra_bytes)` for every curve of every panel in `figure`,
/// jointly thinning continuous monotonic curves that share `(log_x, open_x,
/// span)` within the call so they share one abscissa array.
fn prepare_figure_curves(figure: &Figure) -> Vec<Vec<PreparedCurve>> {
    let mut out: Vec<Vec<Option<PreparedCurve>>> = figure
        .panels
        .iter()
        .map(|p| vec![None; p.curves.len()])
        .collect();
    let mut members: Vec<GroupMember<'_>> = Vec::new();
    let mut group_keys: Vec<(GroupKey, Option<RangeBounds>, usize)> = Vec::new();

    for (pi, panel) in figure.panels.iter().enumerate() {
        let x_axis = panel.x.as_option().or_else(|| {
            if figure.shared_x {
                figure.panels.first().and_then(|p| p.x.as_option())
            } else {
                None
            }
        });
        let log_x = x_axis.is_some_and(|a| a.log);
        let log_y = panel.y.as_option().is_some_and(|a| a.log);
        let open_x = panel_open_x(figure, panel, log_x);
        let open_y = open_range_bounds(panel.open_y.as_option(), log_y);
        for (ci, curve) in panel.curves.iter().enumerate() {
            let n = curve.x.len().min(curve.y.len());
            let discrete = curve.kind.as_known() == Some(CurveKind::POINTS);
            let eligible = !discrete && n > MOST_POINTS && {
                let all_ok = (0..n).all(|i| {
                    let (xv, yv) = (curve.x[i], curve.y[i]);
                    xv.is_finite() && (!log_x || xv > 0.0) && yv.is_finite() && (!log_y || yv > 0.0)
                });
                if !all_ok {
                    false
                } else {
                    let asc = curve.x[..n].windows(2).all(|w| w[0] < w[1]);
                    let desc = !asc && curve.x[..n].windows(2).all(|w| w[0] > w[1]);
                    asc || desc
                }
            };
            if !eligible {
                out[pi][ci] = Some(thin_single_curve(
                    curve,
                    &panel.markers,
                    log_x,
                    log_y,
                    open_x,
                    open_y,
                ));
                continue;
            }
            let ascending = curve.x[0] < curve.x[n - 1];
            let s0 = if log_x {
                curve.x[0].log10()
            } else {
                curve.x[0]
            };
            let s1 = if log_x {
                curve.x[n - 1].log10()
            } else {
                curve.x[n - 1]
            };
            let (xlo, xhi) = (s0.min(s1), s0.max(s1));
            let span = xhi - xlo;
            let clo = group_bound_key(xlo, span);
            let chi = group_bound_key(xhi, span);
            let open_x_bits = scaled_open(open_x, log_x).map(|(a, b)| {
                (
                    group_bound_key(a, b - a).to_bits(),
                    group_bound_key(b, b - a).to_bits(),
                )
            });
            let gkey = GroupKey {
                log_x,
                ascending,
                clo_bits: clo.to_bits(),
                chi_bits: chi.to_bits(),
                open_x_bits,
            };
            let m_idx = members.len();
            members.push(GroupMember {
                panel_idx: pi,
                curve_idx: ci,
                curve,
                panel_markers: &panel.markers,
                log_y,
                open_y,
                marker_xs: curve_marker_xs(&panel.markers, curve),
            });
            group_keys.push((gkey, open_x, m_idx));
        }
    }

    let mut groups: BTreeMap<GroupKey, (Option<RangeBounds>, Vec<usize>)> = BTreeMap::new();
    for (gkey, open_x, m_idx) in group_keys {
        groups
            .entry(gkey)
            .or_insert_with(|| (open_x, Vec::new()))
            .1
            .push(m_idx);
    }
    for (gkey, (open_x, idxs)) in groups {
        let grp: Vec<&GroupMember<'_>> = idxs.iter().map(|&i| &members[i]).collect();
        resolve_group(&grp, gkey.log_x, gkey.ascending, open_x, true, &mut out);
    }

    out.into_iter()
        .map(|panel| {
            panel
                .into_iter()
                .map(|c| c.expect("every curve resolved"))
                .collect()
        })
        .collect()
}

/// A check's figures: `"fg":{"ax":[...],"h":[...],"cm":[...],"ms":[...],"rf":[...],
/// "calls":{"<test>/<index>/<measure>":{...}},"dp":{"p":[...],"c":{...}}}`,
/// each call's figure's panels, each panel's curves `[cm_idx, abscissa, values...]`
/// (or `[cm_idx, abscissa, "p", values...]` for discrete points, kept unthinned,
/// with curve metadata `[name]` or `[name, collection_or_collections, key]`
/// deduplicated in `fg.cm`, values encoded as `"q"`, `"qd"` signed zigzag-delta
/// LEB128, or `"c"`, and a final single-element array `[base64]` of packed
/// little-endian `(uint16 slot, float64 x, float64 y)` extra points, 18 bytes
/// each, where even `slot = 2 * k` replaces grid point `k` and odd
/// `slot = 2 * k + 1` inserts between grid points `k` and `k + 1` in sweep
/// order, for marker-pinned samples on shared grids), markers `[x, y, ms_idx]`
/// or `[x, y, ms_idx, value]` with shared specs `[label, field, unit?, key?]`
/// in `fg.ms`, and references `r` as an index into `fg.rf` (each omitted when
/// empty); and its frame, `h`, an index into the frames that the calls share:
/// whether its panels share their x axis, its caption, where its result's
/// fields lie, `[field, panel, side]`, and each panel's axes, `[x, y]` each
/// `[label, unit, log]`; or its error. Where the budget dropped some figures,
/// `"dp"` shares their placed axes (`"p"`, each a list of
/// `[panel, side, [label, unit, log]]`) across dropped calls (`"c"`, by
/// `<test>/<measure>` to `[[place_set_index, [condition, ...]], ...]`).
pub fn json(figures: &[proto::CallFigure], dropped: &[proto::CallFigurePlaces], out: &mut String) {
    if figures.is_empty() && dropped.is_empty() {
        return;
    }
    let mut axes: Vec<String> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut frames: Vec<String> = Vec::new();
    let mut framed: HashMap<String, usize> = HashMap::new();
    let mut curve_metas: Vec<String> = Vec::new();
    let mut curve_meta_index: HashMap<String, usize> = HashMap::new();
    let mut marker_specs: Vec<String> = Vec::new();
    let mut marker_spec_index: HashMap<String, usize> = HashMap::new();
    let mut ref_lists: Vec<String> = Vec::new();
    let mut ref_list_index: HashMap<String, usize> = HashMap::new();
    let mut calls: Vec<String> = Vec::new();
    for call in figures {
        let key = js(&format!(
            "{}/{}/{}",
            call.test, call.condition, call.measure
        ));
        let Some(figure) = call.figure.as_option() else {
            calls.push(format!("{key}:{{\"e\":{}}}", js(&call.error)));
            continue;
        };
        let mut panels = Vec::new();
        let mut panel_axes = Vec::new();
        let mut prepared = prepare_figure_curves(figure);
        for (pi, panel) in figure.panels.iter().enumerate() {
            panel_axes.push(format!(
                "[{},{}]",
                axis_json(panel.x.as_option()),
                axis_json(panel.y.as_option())
            ));
            let x_axis = panel.x.as_option().or_else(|| {
                if figure.shared_x {
                    figure.panels.first().and_then(|p| p.x.as_option())
                } else {
                    None
                }
            });
            let log_x = x_axis.is_some_and(|a| a.log);
            let log_y = panel.y.as_option().is_some_and(|a| a.log);
            let open_x_for_panel = panel_open_x(figure, panel, log_x);
            let mut curves = Vec::new();
            for (curve, prepared) in panel.curves.iter().zip(std::mem::take(&mut prepared[pi])) {
                let discrete = curve.kind.as_known() == Some(CurveKind::POINTS);
                let entry = encode_axis(
                    &prepared.xs,
                    log_x,
                    open_x_for_panel,
                    discrete || prepared.exact_x,
                );
                let at = match index.get(&entry) {
                    Some(&at) => at,
                    None => {
                        index.insert(entry.clone(), axes.len());
                        axes.push(entry);
                        axes.len() - 1
                    }
                };
                let cols = curve_collections(curve);
                let cm_entry = match (cols.as_slice(), curve.key.as_deref()) {
                    ([col], Some(k)) => format!("[{},{},{}]", js(&curve.name), js(col), js(k)),
                    (many, Some(k)) if many.len() > 1 => {
                        let list: Vec<String> = many.iter().map(|c| js(c)).collect();
                        format!("[{},[{}],{}]", js(&curve.name), list.join(","), js(k))
                    }
                    _ => format!("[{}]", js(&curve.name)),
                };
                let cm_idx = match curve_meta_index.get(&cm_entry) {
                    Some(&i) => i,
                    None => {
                        curve_meta_index.insert(cm_entry.clone(), curve_metas.len());
                        curve_metas.push(cm_entry);
                        curve_metas.len() - 1
                    }
                };
                let kind = if discrete { "\"p\"," } else { "" };
                let extra_json = if prepared.extra_bytes.is_empty() {
                    String::new()
                } else {
                    format!(",[{}]", js(&base64(&prepared.extra_bytes)))
                };
                curves.push(format!(
                    "[{cm_idx},{at},{kind}{}{extra_json}]",
                    encode_y(&prepared.ys, log_y, prepared.exact_y)
                ));
            }
            let markers: Vec<String> = panel
                .markers
                .iter()
                .map(|m| {
                    let spec_entry = match (m.value, m.key.as_deref()) {
                        (None, None) => format!("[{},{}]", js(&m.label), js(&m.field)),
                        (Some(_), None) => format!(
                            "[{},{},{}]",
                            js(&m.label),
                            js(&m.field),
                            js(&display::unit(&m.unit))
                        ),
                        (None, Some(k)) => {
                            format!("[{},{},\"\",{}]", js(&m.label), js(&m.field), js(k))
                        }
                        (Some(_), Some(k)) => format!(
                            "[{},{},{},{}]",
                            js(&m.label),
                            js(&m.field),
                            js(&display::unit(&m.unit)),
                            js(k)
                        ),
                    };
                    let ms_idx = match marker_spec_index.get(&spec_entry) {
                        Some(&i) => i,
                        None => {
                            marker_spec_index.insert(spec_entry.clone(), marker_specs.len());
                            marker_specs.push(spec_entry);
                            marker_specs.len() - 1
                        }
                    };
                    match m.value {
                        None => format!("[{},{},{ms_idx}]", num(m.x), num(m.y)),
                        Some(v) => {
                            format!("[{},{},{ms_idx},{}]", num(m.x), num(m.y), marker_value(v))
                        }
                    }
                })
                .collect();
            let markers_json = if markers.is_empty() {
                String::new()
            } else {
                format!(",\"m\":[{}]", markers.join(","))
            };
            let refs_json = if panel.references.is_empty() {
                String::new()
            } else {
                let references: Vec<String> = panel
                    .references
                    .iter()
                    .map(|r| format!("[{},{},{}]", js(side(&r.axis)), num(r.value), js(&r.label)))
                    .collect();
                let rf_entry = format!("[{}]", references.join(","));
                let rf_idx = match ref_list_index.get(&rf_entry) {
                    Some(&i) => i,
                    None => {
                        ref_list_index.insert(rf_entry.clone(), ref_lists.len());
                        ref_lists.push(rf_entry);
                        ref_lists.len() - 1
                    }
                };
                format!(",\"r\":{rf_idx}")
            };
            let ox_json = if figure.shared_x {
                String::new()
            } else {
                open_range_json(panel.open_x.as_option(), log_x)
                    .map_or_else(String::new, |r| format!(",\"ox\":{r}"))
            };
            let oy_json = open_range_json(panel.open_y.as_option(), log_y)
                .map_or_else(String::new, |r| format!(",\"oy\":{r}"));
            panels.push(format!(
                "{{\"c\":[{}]{markers_json}{refs_json}{ox_json}{oy_json}}}",
                curves.join(","),
            ));
        }
        let fields: Vec<String> = figure
            .fields
            .iter()
            .map(|f| format!("[{},{},{}]", js(&f.field), f.panel, js(side(&f.axis))))
            .collect();
        let frame = format!(
            "{{\"sx\":{},\"cap\":{},\"f\":[{}],\"a\":[{}]}}",
            u8::from(figure.shared_x),
            js(&figure.caption),
            fields.join(","),
            panel_axes.join(",")
        );
        let h = match framed.get(&frame) {
            Some(&h) => h,
            None => {
                framed.insert(frame.clone(), frames.len());
                frames.push(frame);
                frames.len() - 1
            }
        };
        let fig_ox_json = if figure.shared_x {
            let log_x0 = figure
                .panels
                .first()
                .and_then(|p| p.x.as_option())
                .is_some_and(|a| a.log);
            open_range_json(figure.open_x.as_option(), log_x0)
                .map_or_else(String::new, |r| format!(",\"ox\":{r}"))
        } else {
            String::new()
        };
        calls.push(format!(
            "{key}:{{\"e\":\"\",\"h\":{h},\"p\":[{}]{fig_ox_json}}}",
            panels.join(",")
        ));
    }
    let dropped_json = if dropped.is_empty() {
        String::new()
    } else {
        let mut place_sets: Vec<String> = Vec::new();
        let mut place_index: HashMap<String, usize> = HashMap::new();
        let mut grouped: BTreeMap<String, BTreeMap<usize, Vec<u32>>> = BTreeMap::new();
        for call in dropped {
            let mut by_place: BTreeMap<(u32, &'static str), String> = BTreeMap::new();
            for field in &call.fields {
                let s = side(&field.axis);
                if s.is_empty() {
                    continue;
                }
                by_place
                    .entry((field.panel, s))
                    .or_insert_with(|| axis_json(field.on.as_option()));
            }
            if by_place.is_empty() {
                continue;
            }
            let items: Vec<String> = by_place
                .into_iter()
                .map(|((panel, s), ax)| format!("[{panel},{},{ax}]", js(s)))
                .collect();
            let encoded = format!("[{}]", items.join(","));
            let idx = match place_index.get(&encoded) {
                Some(&i) => i,
                None => {
                    place_index.insert(encoded.clone(), place_sets.len());
                    place_sets.push(encoded);
                    place_sets.len() - 1
                }
            };
            grouped
                .entry(format!("{}/{}", call.test, call.measure))
                .or_default()
                .entry(idx)
                .or_default()
                .push(call.condition);
        }
        if place_sets.is_empty() {
            String::new()
        } else {
            let by_measure: Vec<String> = grouped
                .into_iter()
                .map(|(tm, sets)| {
                    let entries: Vec<String> = sets
                        .into_iter()
                        .map(|(idx, mut conds)| {
                            conds.sort_unstable();
                            conds.dedup();
                            let nums: Vec<String> = conds.iter().map(u32::to_string).collect();
                            format!("[{idx},[{}]]", nums.join(","))
                        })
                        .collect();
                    format!("{}:[{}]", js(&tm), entries.join(","))
                })
                .collect();
            format!(
                ",\"dp\":{{\"p\":[{}],\"c\":{{{}}}}}",
                place_sets.join(","),
                by_measure.join(",")
            )
        }
    };
    let cm_json = if curve_metas.is_empty() {
        String::new()
    } else {
        format!(",\"cm\":[{}]", curve_metas.join(","))
    };
    let ms_json = if marker_specs.is_empty() {
        String::new()
    } else {
        format!(",\"ms\":[{}]", marker_specs.join(","))
    };
    let rf_json = if ref_lists.is_empty() {
        String::new()
    } else {
        format!(",\"rf\":[{}]", ref_lists.join(","))
    };
    let _ = write!(
        out,
        ",\"fg\":{{\"ax\":[{}],\"h\":[{}]{cm_json}{ms_json}{rf_json},\"calls\":{{{}}}{dropped_json}}}",
        axes.join(","),
        frames.join(","),
        calls.join(",")
    );
}

#[cfg(test)]
#[path = "figures_tests.rs"]
mod tests;
