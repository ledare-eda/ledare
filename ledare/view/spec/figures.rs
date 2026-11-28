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

pub use figure_rust_proto::ledare::measurements::{Axis, Curve, CurveKind, Figure, Marker, Side};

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

/// How far point `i` stands from the segment joining `a` and `b`, scaled
/// to the curve's spans `(sx, sy)`: vertical distance in `y / sy` where
/// `x[i]` lies between distinct `x[a]` and `x[b]`, else normalized
/// Euclidean distance to the segment, or distance to the finite end beside
/// a gap. Non-finite points have deviation 0.
fn deviation(x: &[f64], y: &[f64], sx: f64, sy: f64, a: usize, b: usize, i: usize) -> f64 {
    let (xi, yi) = (x[i], y[i]);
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

/// The dropped point in `(start, end)` farthest from the segment joining
/// `start` and `end`, if any stands off it.
fn worst_split(x: &[f64], y: &[f64], sx: f64, sy: f64, start: usize, end: usize) -> Option<Split> {
    if end <= start + 1 {
        return None;
    }
    let mut best_error = 0.0;
    let mut best_at = start + 1;
    for i in (start + 1)..end {
        let error = deviation(x, y, sx, sy, start, end, i);
        if error.is_finite() && error > best_error {
            best_error = error;
            best_at = i;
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

/// The finite marker abscissae of `panel_markers` that apply to `curve`: a
/// curve naming both `collection` and `key` takes markers that name no member
/// (`key.is_none()`) and markers whose field path crosses its `collection`
/// (`path_crosses_collection`) with the same `key`; an unkeyed curve takes
/// every finite marker of the panel.
fn curve_marker_xs(panel_markers: &[Marker], curve: &Curve) -> Vec<f64> {
    let keyed = match (curve.collection.as_str(), curve.key.as_deref()) {
        (col, Some(k)) if !col.is_empty() => Some((col, k)),
        _ => None,
    };
    panel_markers
        .iter()
        .filter(|m| m.x.is_finite())
        .filter(|m| match (keyed, m.key.as_deref()) {
            (Some((col, ck)), Some(mk)) => path_crosses_collection(&m.field, col) && mk == ck,
            _ => true,
        })
        .map(|m| m.x)
        .collect()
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
    let mut runs: Vec<(usize, usize)> = Vec::new();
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
    let mut length = vec![0.0; n];
    for i in 1..n {
        let step = ((x[i] - x[i - 1]) / sx).hypot((y[i] - y[i - 1]) / sy);
        length[i] = length[i - 1] + if step.is_finite() { step } else { 0.0 };
    }
    let total = length[n - 1];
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
    let buckets = most.saturating_sub(chosen.len()) / 4;
    if total.is_finite() && total > 0.0 && buckets > 0 {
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
                    .filter(|&i| finite[i])
                    .reduce(|a, i| if better(y[i], y[a]) { i } else { a })
            };
            if let Some(i) = pick(|a, b| a < b) {
                let _ = try_insert_finite(&mut chosen, &finite, most, all_gaps_kept, i);
            }
            if let Some(i) = pick(|a, b| a > b) {
                let _ = try_insert_finite(&mut chosen, &finite, most, all_gaps_kept, i);
            }
            start = end + 1;
        }
    }
    let seed: Vec<usize> = chosen.iter().copied().collect();
    let mut heap = BinaryHeap::new();
    for pair in seed.windows(2) {
        if let Some(split) = worst_split(&x[..n], &y[..n], sx, sy, pair[0], pair[1]) {
            heap.push(split);
        }
    }
    while chosen.len() < most {
        let Some(split) = heap.pop() else {
            break;
        };
        let Some(added) = try_insert_finite(&mut chosen, &finite, most, all_gaps_kept, split.at)
        else {
            continue;
        };
        let mut edges = Vec::with_capacity(added.len() + 2);
        edges.push(split.start);
        edges.extend(added);
        edges.push(split.end);
        for pair in edges.windows(2) {
            if let Some(sub) = worst_split(&x[..n], &y[..n], sx, sy, pair[0], pair[1]) {
                heap.push(sub);
            }
        }
    }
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
    let scale = |values: &[f64], log: bool| -> Vec<f64> {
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
    };
    let x_buf: Vec<f64>;
    let xs: &[f64] = if log_x {
        x_buf = scale(&x[..n], true);
        &x_buf
    } else {
        &x[..n]
    };
    let y_buf: Vec<f64>;
    let ys: &[f64] = if log_y {
        y_buf = scale(&y[..n], true);
        &y_buf
    } else {
        &y[..n]
    };
    let all_drawable = xs
        .iter()
        .zip(ys)
        .all(|(xv, yv)| xv.is_finite() && yv.is_finite());
    let even = |values: &[f64]| {
        let steps: Vec<f64> = values.windows(2).map(|w| w[1] - w[0]).collect();
        let mean = steps.iter().sum::<f64>() / steps.len() as f64;
        mean.is_finite() && mean != 0.0 && steps.iter().all(|s| ((s - mean) / mean).abs() < 1e-3)
    };
    let pins = marker_pins(&x[..n], &y[..n], log_x, log_y, markers);
    if all_drawable && even(xs) {
        let mut found: Vec<usize> = (0..most)
            .map(|i| ((i * (n - 1)) as f64 / (most - 1) as f64).round() as usize)
            .collect();
        found.dedup();
        if !exceeds_interpolation_error(xs, ys, &found) {
            let mut extras = pins;
            extras.sort_unstable();
            extras.dedup();
            return Thinned {
                kept: found,
                extras,
            };
        }
    }
    Thinned {
        kept: along(xs, ys, most, &pins),
        extras: Vec::new(),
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
            let mut curves = Vec::new();
            for curve in &panel.curves {
                let n = curve.x.len().min(curve.y.len());
                let discrete = curve.kind.as_known() == Some(CurveKind::POINTS);
                let (xs, ys, extra_bytes): (Vec<f64>, Vec<f64>, Vec<u8>) = if discrete {
                    (curve.x[..n].to_vec(), curve.y[..n].to_vec(), Vec::new())
                } else {
                    let marker_xs = curve_marker_xs(&panel.markers, curve);
                    let points = thinned(
                        &curve.x[..n],
                        &curve.y[..n],
                        MOST_POINTS,
                        log_x,
                        log_y,
                        &marker_xs,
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
                let member = match (curve.collection.as_str(), curve.key.as_deref()) {
                    (col, Some(k)) if !col.is_empty() => format!(",{},{}", js(col), js(k)),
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
            panels.push(format!(
                "{{\"c\":[{}],\"m\":[{}],\"r\":[{}]}}",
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
        calls.push(format!(
            "{key}:{{\"e\":\"\",\"h\":{h},\"p\":[{}]}}",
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
