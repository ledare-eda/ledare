// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// A figure's zoom as arithmetic: a visible range as a window of fractions
// of its axis's domain, [u0, u1] with 0 ≤ u0 < u1 ≤ 1 along the domain's
// own direction (of a log axis in decades), so that a linear axis, a log
// one and one turned round are zoomed alike; a window zoomed about a point,
// to a dragged rectangle, kept within its limits, and turned into a native
// scroller's position and back.

import { isValue } from "./plot.mjs";

// How far a figure zooms in, in times its domain on each axis. The spec
// view's curves are quantized to 16 bits of their range: at 64 times,
// 65534 steps leave a thousand across the visible span, a step well under a
// pixel, and the scroller's surface stays under 30000 px.
export const MAX_ZOOM = 64;
// How far a declared opening range may narrow an axis, in times its domain.
// At 4000 px container width, 4000 * 1024 = 4,096,000 px, safely inside
// browser scroll-surface limits (33,554,432 px in Chrome, ~17.89M px in
// Firefox) so scroll positions are never clamped into spurious pans.
export const MAX_OPEN_ZOOM = 1024;
// How far a mouse moves before its press is a drag, not a click, as the
// schematic view's.
export const DRAG_SLOP = 3;
// One-axis drag classification in CSS pixels: a drag stays one-axis when its
// perpendicular extent is within `DRAG_AXIS_BAND` px or within slope
// `DRAG_AXIS_SLOPE` (~4.6°), whichever is more generous, while still longer
// along its major axis than `1 / DRAG_AXIS_MAX_SLOPE` (~19.3°) so a short
// diagonal drag never enters one-axis. Once in a one-axis mode, exiting to
// two-axis uses the wider `*_EXIT` thresholds (1.5× band and slope) so pointer
// wander around the boundary does not flicker.
export const DRAG_AXIS_BAND = 12;
export const DRAG_AXIS_SLOPE = 0.08;
export const DRAG_AXIS_MAX_SLOPE = 0.35;
export const DRAG_AXIS_EXIT_BAND = 18;
export const DRAG_AXIS_EXIT_SLOPE = 0.12;
export const DRAG_AXIS_EXIT_MAX_SLOPE = 0.55;
// A panel's axis whose scroll range would be shorter than this, in CSS
// pixels, isn't scrolled: a scroll range of a pixel or so would swallow a
// gesture that should scroll the page. Its zoom stands all the same.
export const LEAST_SCROLL = 2;

const forward = (log) => (log ? Math.log10 : (v) => v);
const back = (log) => (log ? (u) => Math.pow(10, u) : (u) => u);
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

// The whole domain.
export const WHOLE = Object.freeze([0, 1]);

// The fraction of `axis`, `{dom, log}`, at which `value` stands.
export function fractionOf(axis, value) {
  const t = forward(axis.log);
  const a = t(axis.dom[0]);
  return (t(value) - a) / (t(axis.dom[1]) - a);
}

// The value of `axis` at the fraction `u`; its domain's own ends exactly.
export function valueAt(axis, u) {
  if (u === 0) return axis.dom[0];
  if (u === 1) return axis.dom[1];
  const t = forward(axis.log);
  const a = t(axis.dom[0]);
  return back(axis.log)(a + u * (t(axis.dom[1]) - a));
}

// Whether `window` is the whole domain.
// Whether `window` is the whole domain, within a rounding error of it, as
// equal and opposite steps of a zoom leave it.
export const isWhole = (window) => window[0] <= 1e-9 && window[1] >= 1 - 1e-9;

// The window of `range`, values in the domain's direction, on `axis`; the
// whole of none, of a range that the axis can't place, or of one that
// lies outside the domain. Cut to the domain.
export function windowOf(axis, range) {
  if (!range || !range.every(isValue) || (axis.log && !(range[0] > 0)))
    return WHOLE;
  if (axis.log && !(range[1] > 0)) return WHOLE;
  const a = fractionOf(axis, range[0]);
  const b = fractionOf(axis, range[1]);
  const u0 = clamp(Math.min(a, b), 0, 1);
  const u1 = clamp(Math.max(a, b), 0, 1);
  return isValue(u0) && isValue(u1) && u1 > u0 ? [u0, u1] : WHOLE;
}

// The range of `window` on `axis`, in the domain's direction; none of the
// whole domain.
export function rangeOfWindow(axis, window) {
  if (isWhole(window)) return null;
  return [valueAt(axis, window[0]), valueAt(axis, window[1])];
}

// The narrowest window of `axis`, as a fraction of its domain: of `maxZoom`
// (default `MAX_ZOOM`); of one whose ticks are given (`ticks`, `[[value,
// label]]`, as a list's corners or temperatures), never so narrow that,
// wherever it stands in the domain, zoomed or panned, it shows fewer than
// two of them: from the domain's start to its second tick, from its last
// but one to its end, and from each tick to the next but one.
export function leastWidth(axis, ticks, maxZoom = MAX_ZOOM) {
  let least = 1 / maxZoom;
  if (Array.isArray(ticks)) {
    const at = ticks
      .map(([v]) => fractionOf(axis, v))
      .filter((u) => isValue(u) && u >= -1e-9 && u <= 1 + 1e-9)
      .sort((a, b) => a - b);
    if (at.length >= 2) {
      least = Math.max(least, at[1], 1 - at[at.length - 2]);
      for (let i = 0; i + 2 < at.length; i++)
        least = Math.max(least, at[i + 2] - at[i]);
    }
  }
  return Math.min(1, least);
}

// `window` of width `width`, as near its start as the domain allows.
function placed(start, width) {
  const u0 = clamp(start, 0, 1 - width);
  return [u0, u0 + width];
}

// `window` zoomed by `factor` (more than 1 in, less out) about the point
// at the fraction `from` of its own width, which then stands at `to`, as
// a pinch's fingers move; within the domain and no narrower than `least`
// (never jumping outward when `window` is already narrower from an opening).
export function zoomed(window, factor, from, to = from, least = 1 / MAX_ZOOM) {
  if (!(factor > 0) || !isValue(factor)) return window;
  const width = window[1] - window[0];
  const at = window[0] + from * width;
  const floor = Math.min(width, least, 1);
  const next = clamp(width / factor, floor, 1);
  if (next >= 1) return WHOLE;
  return placed(at - to * next, next);
}

// The window that a rectangle from the fraction `p0` to `p1` of `window`'s
// width encloses, no narrower than `least`, about its middle where it is.
export function enclosed(window, p0, p1, least = 1 / MAX_ZOOM) {
  const width = window[1] - window[0];
  const a = window[0] + clamp(Math.min(p0, p1), 0, 1) * width;
  const b = window[0] + clamp(Math.max(p0, p1), 0, 1) * width;
  const next = Math.max(b - a, Math.min(least, 1));
  if (next >= 1) return WHOLE;
  return placed((a + b) / 2 - next / 2, next);
}

function oneAxisLimit(major, band, slope, maxSlope) {
  return Math.min(major * maxSlope, Math.max(band, major * slope));
}

// Which axes a drag of `(dx, dy)` CSS pixels from its press zooms: `"x"`
// (mostly horizontal), `"y"` (mostly vertical), or `"both"` (two-axis).
// `current` is the drag's previous mode, held until the pointer crosses the
// wider exit threshold so wandering near the boundary does not flicker.
// Non-finite or zero displacement holds `current` (or `"both"` when none).
export function dragMode(dx, dy, current = null) {
  if (!isValue(dx) || !isValue(dy)) return current || "both";
  const ax = Math.abs(dx);
  const ay = Math.abs(dy);
  const major = Math.max(ax, ay);
  const minor = Math.min(ax, ay);
  if (major === 0) return current || "both";
  const axis = ax >= ay ? "x" : "y";
  if (current === axis) {
    const exit = oneAxisLimit(
      major,
      DRAG_AXIS_EXIT_BAND,
      DRAG_AXIS_EXIT_SLOPE,
      DRAG_AXIS_EXIT_MAX_SLOPE,
    );
    return minor <= exit ? axis : "both";
  }
  const enter = oneAxisLimit(
    major,
    DRAG_AXIS_BAND,
    DRAG_AXIS_SLOPE,
    DRAG_AXIS_MAX_SLOPE,
  );
  return minor <= enter ? axis : "both";
}

// Whether `window` over a plot area of `pixels` is scrolled: whether its
// scroll range is `LEAST_SCROLL` or more, with half a pixel to spare for
// the browser's rounding of the scroller's sizes.
export function scrolls(window, pixels) {
  const width = window[1] - window[0];
  return pixels > 0 && (1 / width - 1) * pixels >= LEAST_SCROLL + 0.5;
}

// How a native scroller shows `window` over a plot area of `pixels`: the
// zoomed plot's length, `size`, of which the scroller's range is `size -
// pixels`; and the scroll position, `at`, from the start of the domain, as
// across, or from its end, `reversed`, as down a y axis, whose top is its
// greatest value.
export function scrollOf(window, pixels, reversed = false) {
  const width = window[1] - window[0];
  const size = pixels / width;
  const at = (reversed ? 1 - window[1] : window[0]) * size;
  return { size, at };
}

// The window of width `width` that a scroll position `at` over a plot
// area of `pixels` shows, as `scrollOf` places it.
export function windowAtScroll(at, width, pixels, reversed = false) {
  const start = (at * width) / pixels;
  return placed(reversed ? 1 - width - start : start, width);
}

// Whether two windows differ by less than `slack` of their widths.
export function sameWindow(a, b, slack = 1e-6) {
  const width = Math.max(a[1] - a[0], b[1] - b[0]);
  return (
    Math.abs(a[0] - b[0]) <= slack * width &&
    Math.abs(a[1] - b[1]) <= slack * width
  );
}
