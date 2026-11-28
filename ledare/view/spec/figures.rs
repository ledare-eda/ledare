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
//! (`CurveKind::POINTS`) are never thinned and keep every point; each abscissa
//! float32 once a table and its values uint16 between their least and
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
/// falls back to `along`: 1 %, about one or two pixels of a panel.
const INTERPOLATION_SHARE: f64 = 0.01;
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

/// `values` as uint16 between their least and greatest finite values, 0 to
/// 65534, one that isn't finite a gap (`curves::GAP`),
/// `["q",<low>,<high>,<base64>]`, or one number, `["c",<value>]`.
fn quantized(values: &[f64]) -> String {
    let finite: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    let low = finite.iter().copied().fold(f64::INFINITY, f64::min);
    let high = finite.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if finite.is_empty() {
        return "\"c\",null".to_string();
    }
    // One number only of values that are all it, no gap among them.
    if low == high && finite.len() == values.len() {
        return format!("\"c\",{}", num(low));
    }
    let bytes: Vec<u8> = values
        .iter()
        .flat_map(|v| {
            let q = if !v.is_finite() {
                crate::curves::GAP
            } else if high > low {
                ((v - low) / (high - low) * 65534.0)
                    .round()
                    .clamp(0.0, 65534.0) as u16
            } else {
                // Every value one, but for gaps: the low end.
                0
            };
            q.to_le_bytes()
        })
        .collect();
    format!("\"q\",{},{},{}", num(low), num(high), js(&base64(&bytes)))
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

/// A check's figures: `"fg":{"ax":[...],"h":[...],"calls":{"<test>/<index>/
/// <measure>":{...}},"dp":{"p":[...],"c":{...}}}`, each call's figure's
/// panels, each panel's curves `[name, abscissa, values...]` (or
/// `[name, abscissa, "p", values...]` for discrete points, kept unthinned,
/// with trailing collection and member key strings only when both
/// `Curve.collection` and `Curve.key` are set, and a final single-element
/// array `[base64]` of packed little-endian `(uint16 slot, float64 x,
/// float64 y)` extra points, 18 bytes each, where even `slot = 2 * k` replaces
/// grid point `k` and odd `slot = 2 * k + 1` inserts between grid points `k`
/// and `k + 1` in sweep order, only when a shared-stride curve has
/// marker-pinned samples), markers `[x, y, label, field]` and references
/// `[side, value, label]`; and its frame, `h`, an index into the frames that
/// the calls share: whether its panels share their x axis, its caption, where
/// its result's fields lie, `[field, panel, side]`, and each panel's axes,
/// `[x, y]` each `[label, unit, log]`; or its error. A marker of a field
/// that is no position on its panel's axes has its value and unit after its
/// field; a marker of a collection member adds its key (possibly empty) as
/// the seventh element (`[x, y, label, field, value_or_null, unit, key]`).
/// Where the budget dropped some figures, `"dp"` shares their placed axes
/// (`"p"`, each a list of `[panel, side, [label, unit, log]]`) across
/// dropped calls (`"c"`, by `<test>/<measure>` to
/// `[[place_set_index, [condition, ...]], ...]`).
pub fn json(figures: &[proto::CallFigure], dropped: &[proto::CallFigurePlaces], out: &mut String) {
    if figures.is_empty() && dropped.is_empty() {
        return;
    }
    let mut axes: Vec<String> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut frames: Vec<String> = Vec::new();
    let mut framed: HashMap<String, usize> = HashMap::new();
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
        for panel in &figure.panels {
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
            let open_y_for_panel = open_range_bounds(panel.open_y.as_option(), log_y);
            let mut curves = Vec::new();
            for curve in &panel.curves {
                let n = curve.x.len().min(curve.y.len());
                let discrete = curve.kind.as_known() == Some(CurveKind::POINTS);
                let (xs, ys, extra_bytes): (Vec<f64>, Vec<f64>, Vec<u8>) = if discrete {
                    (curve.x[..n].to_vec(), curve.y[..n].to_vec(), Vec::new())
                } else {
                    let marker_xs = curve_marker_xs(&panel.markers, curve);
                    let points = thinned_with_open(
                        &curve.x[..n],
                        &curve.y[..n],
                        MOST_POINTS,
                        log_x,
                        log_y,
                        &marker_xs,
                        open_x_for_panel,
                        open_y_for_panel,
                    );
                    let xs: Vec<f64> = points.kept.iter().map(|&i| curve.x[i]).collect();
                    let ys: Vec<f64> = points
                        .kept
                        .iter()
                        .map(|&i| {
                            let (xv, yv) = (curve.x[i], curve.y[i]);
                            if xv.is_finite()
                                && (!log_x || xv > 0.0)
                                && yv.is_finite()
                                && (!log_y || yv > 0.0)
                            {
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
                    (xs, ys, extra_bytes)
                };
                let bytes: Vec<u8> = xs.iter().flat_map(|v| (*v as f32).to_le_bytes()).collect();
                let text = base64(&bytes);
                let at = match index.get(&text) {
                    Some(&at) => at,
                    None => {
                        index.insert(text.clone(), axes.len());
                        axes.push(js(&text));
                        axes.len() - 1
                    }
                };
                let kind = if discrete { "\"p\"," } else { "" };
                let cols = curve_collections(curve);
                let member = match (cols.as_slice(), curve.key.as_deref()) {
                    ([col], Some(k)) => format!(",{},{}", js(col), js(k)),
                    (many, Some(k)) if many.len() > 1 => {
                        let list: Vec<String> = many.iter().map(|c| js(c)).collect();
                        format!(",[{}],{}", list.join(","), js(k))
                    }
                    _ => String::new(),
                };
                let extra_json = if extra_bytes.is_empty() {
                    String::new()
                } else {
                    format!(",[{}]", js(&base64(&extra_bytes)))
                };
                curves.push(format!(
                    "[{},{},{}{}{member}{extra_json}]",
                    js(&curve.name),
                    at,
                    kind,
                    quantized(&ys)
                ));
            }
            let markers: Vec<String> = panel
                .markers
                .iter()
                .map(|m| {
                    let extra = match (m.value, m.key.as_deref()) {
                        (None, None) => String::new(),
                        (Some(v), None) => {
                            format!(",{},{}", marker_value(v), js(&display::unit(&m.unit)))
                        }
                        (None, Some(k)) => format!(",null,\"\",{}", js(k)),
                        (Some(v), Some(k)) => {
                            format!(",{},{}", marker_value(v), js(&display::unit(&m.unit)))
                                + &format!(",{}", js(k))
                        }
                    };
                    format!(
                        "[{},{},{},{}{extra}]",
                        num(m.x),
                        num(m.y),
                        js(&m.label),
                        js(&m.field)
                    )
                })
                .collect();
            let references: Vec<String> = panel
                .references
                .iter()
                .map(|r| format!("[{},{},{}]", js(side(&r.axis)), num(r.value), js(&r.label)))
                .collect();
            let ox_json = if figure.shared_x {
                String::new()
            } else {
                open_range_json(panel.open_x.as_option(), log_x)
                    .map_or_else(String::new, |r| format!(",\"ox\":{r}"))
            };
            let oy_json = open_range_json(panel.open_y.as_option(), log_y)
                .map_or_else(String::new, |r| format!(",\"oy\":{r}"));
            panels.push(format!(
                "{{\"c\":[{}],\"m\":[{}],\"r\":[{}]{ox_json}{oy_json}}}",
                curves.join(","),
                markers.join(","),
                references.join(",")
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
    let _ = write!(
        out,
        ",\"fg\":{{\"ax\":[{}],\"h\":[{}],\"calls\":{{{}}}{dropped_json}}}",
        axes.join(","),
        frames.join(","),
        calls.join(",")
    );
}

#[cfg(test)]
#[path = "figures_tests.rs"]
mod tests;
