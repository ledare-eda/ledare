// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// One panel of a figure (figure.mjs) drawn as an SVG: its grid, ticks and
// titles, its bars, lines across and up it with their forbidden sides, its
// curves, points and markers, its labels where they collide least, and its
// crosshair's readout; everything that it draws kept within its plot area,
// so that a domain narrower than the data shows its part alone. And the
// domains and ticks of its axes.

import { el } from "../../js/dom.mjs";
import { eng, num } from "../../js/format.mjs";
import { candidates, placed, placedFitting, textBox } from "./labels.mjs";

// Default panel width in SVG user units (CSS pixels when unscaled), used
// when no laid-out container width is available.
export const WIDTH = 470;
// Ordered, colour-blind-safe curve palette matching figure.css (`--lv-hue`
// through `--lv-hue-6`): slot 0 keeps today's blue so single-curve panels do
// not change.
export const PALETTE_SIZE = 6;
const PALETTE_CSS = [
  "var(--chart-1, var(--primary, #2563eb))",
  "var(--chart-3, light-dark(#c25500, #fb923c))",
  "var(--chart-2, light-dark(#0f766e, #2dd4bf))",
  "var(--chart-4, light-dark(#a21caf, #e879f9))",
  "var(--chart-6, light-dark(#4d7c0f, #a3e635))",
  "var(--chart-5, light-dark(#be185d, #f472b6))",
];
// Screen-distance threshold in CSS pixels from the pointer to the drawn
// polyline or discrete point for crosshair readout.
export const HOVER_RADIUS_PX = 20;

const hueClass = (slot) => (slot > 0 ? " s" + (slot % PALETTE_SIZE) : "");
const isDiscreteSeries = (s) => s.kind === "points" && Array.isArray(s.x);

// Distinct named chosen series on `panel` (continuous curves and discrete
// points), in panel order, with their colour slots. Used by both the inline
// panel key and the crosshair readout so tooltip naming/swatches follow the
// panel's displayed series, not the count of hover-eligible ones.
export function panelKeyEntries(panel, colors = null) {
  const seen = new Map();
  for (const s of (panel && panel.series) || []) {
    if (
      (s.kind === "curve" || isDiscreteSeries(s)) &&
      s.role === "chosen" &&
      s.name &&
      !seen.has(s.name)
    ) {
      const slot =
        colors && colors.byName.has(s.name)
          ? colors.byName.get(s.name)
          : s.kind === "points"
            ? (s.mark || 0) % PALETTE_SIZE
            : seen.size % PALETTE_SIZE;
      seen.set(s.name, { name: s.name, kind: s.kind, mark: s.mark || 0, slot });
    }
  }
  return Array.from(seen.values());
}

// Assigns stable colour slots (`0 .. PALETTE_SIZE - 1`) to every chosen and
// before-layout (`other`) curve and discrete series across `panels`. Names
// appearing alone on any panel are coloured first so solo-panel series keep
// slot 0 (today's blue; when two such names also share a panel, the first in
// figure order keeps blue). Remaining chosen series come next, then
// before-layout series with no after-layout counterpart of their name so they
// receive a non-colliding slot where one is free. Each series picks the first
// palette slot that collides least with its already-coloured neighbours, a
// collision counting more the smaller the smallest panel that the two share:
// where a panel has more curves than colours, the repeat stays on that panel
// and off a small one.
export function seriesColors(panels) {
  const order = [];
  const chosenKeys = new Set();
  const soloKeys = new Set();
  const neighbors = new Map();
  const keyMap = new Map();
  const addNode = (key) => {
    if (!neighbors.has(key)) {
      neighbors.set(key, new Map());
      order.push(key);
    }
  };
  (panels || []).forEach((panel, pIdx) => {
    const list = panel.series || [];
    const chosenCurves = [];
    const chosenDiscretes = [];
    for (let i = 0; i < list.length; i++) {
      const s = list[i];
      if (s.role !== "chosen") continue;
      if (s.kind === "curve") chosenCurves.push(i);
      else if (isDiscreteSeries(s)) chosenDiscretes.push(i);
    }
    const chosenInPanel = new Set();
    const allInPanel = [];
    const seenInPanel = new Set();
    for (let i = 0; i < list.length; i++) {
      const s = list[i];
      const disc = isDiscreteSeries(s);
      if (
        (s.role !== "chosen" && s.role !== "other") ||
        (s.kind !== "curve" && !disc)
      )
        continue;
      let key;
      if (s.name) {
        key = "n:" + s.name;
      } else if (s.role === "chosen") {
        key = "u:" + pIdx + ":" + i;
      } else {
        const sameKind = disc ? chosenDiscretes : chosenCurves;
        if (sameKind.length === 1) {
          const solo = list[sameKind[0]];
          key = solo.name ? "n:" + solo.name : "u:" + pIdx + ":" + sameKind[0];
        } else {
          key = "o:" + pIdx + ":" + i;
        }
      }
      keyMap.set(pIdx + ":" + i, key);
      addNode(key);
      if (s.role === "chosen") {
        chosenKeys.add(key);
        chosenInPanel.add(key);
      }
      if (!seenInPanel.has(key)) {
        seenInPanel.add(key);
        allInPanel.push(key);
      }
    }
    if (chosenInPanel.size === 1) {
      for (const only of chosenInPanel) soloKeys.add(only);
    }
    for (let a = 0; a < allInPanel.length; a++) {
      for (let b = a + 1; b < allInPanel.length; b++) {
        const [ka, kb] = [allInPanel[a], allInPanel[b]];
        const size = Math.min(
          allInPanel.length,
          neighbors.get(ka).get(kb) ?? Infinity,
        );
        neighbors.get(ka).set(kb, size);
        neighbors.get(kb).set(ka, size);
      }
    }
  });
  const colourOrder = [
    ...order.filter((k) => soloKeys.has(k)),
    ...order.filter((k) => chosenKeys.has(k) && !soloKeys.has(k)),
    ...order.filter((k) => !chosenKeys.has(k)),
  ];
  const slots = new Map();
  for (const key of colourOrder) {
    const counts = new Array(PALETTE_SIZE).fill(0);
    for (const [nb, size] of neighbors.get(key)) {
      if (slots.has(nb)) counts[slots.get(nb)] += 1 / size;
    }
    let best = 0;
    for (let slot = 1; slot < PALETTE_SIZE; slot++) {
      // The margin keeps a tie a tie whatever order its weights were added in.
      if (counts[slot] < counts[best] - 1e-9) best = slot;
    }
    slots.set(key, best);
  }
  const byName = new Map();
  for (const [key, slot] of slots.entries()) {
    if (key.startsWith("n:")) byName.set(key.slice(2), slot);
  }
  const forSeries = (panelIndex, s, seriesIndex) => {
    const mapped = keyMap.get(panelIndex + ":" + seriesIndex);
    if (mapped && slots.has(mapped)) return slots.get(mapped);
    if (s.name && byName.has(s.name)) return byName.get(s.name);
    if (isDiscreteSeries(s) && s.mark > 0) return s.mark % PALETTE_SIZE;
    return 0;
  };
  const forOther = (panelIndex, s, seriesIndex) =>
    forSeries(panelIndex, s, seriesIndex);
  return { byName, forSeries, forOther };
}
// Width at which panel heights reach their ceiling (`HEIGHT_MAX_SCALE` times
// their base height, e.g. 210 -> 360 px for a single panel).
const HEIGHT_CEIL_WIDTH = 1600;
const HEIGHT_MAX_SCALE = 12 / 7;
const HEIGHT_EXP =
  Math.log(HEIGHT_MAX_SCALE) / Math.log(HEIGHT_CEIL_WIDTH / WIDTH);
// Minimum vertical spacing in CSS pixels between linear y-axis tick labels
// when scaling a requested tick count up for a taller panel.
const MIN_Y_TICK_GAP = 24;
const RIGHT_MARGIN = 12;
// The room above a plot that its y axis's title takes.
const TITLE_ROOM = 14;
// The band of a line's forbidden side, beside the line.
const BAND = 10;

// Effective panel width in SVG user units: `WIDTH` up to `WIDTH` (scaled down
// proportionally by CSS), else `width`.
export function panelWidth(width) {
  return isValue(width) && width > WIDTH ? width : WIDTH;
}

// Effective panel height in SVG user units for a panel of `baseHeight` laid
// out at `width`: unchanged up to `WIDTH`, then growing smoothly with width
// up to `HEIGHT_MAX_SCALE` at `HEIGHT_CEIL_WIDTH` and above, never below
// `baseHeight`.
export function panelHeight(baseHeight, width) {
  const w = isValue(width) && width > WIDTH ? width : WIDTH;
  if (w <= WIDTH) return baseHeight;
  const scale = Math.min(HEIGHT_MAX_SCALE, Math.pow(w / WIDTH, HEIGHT_EXP));
  return Math.max(baseHeight, Math.round(baseHeight * scale));
}

// Whether `v` is a value that an axis can place: a finite number. Anything
// else, null above all, which is how a description that JSON holds writes
// a gap, is none.
export const isValue = (v) => typeof v === "number" && isFinite(v);

// The least and greatest of `values`, found in one pass over them rather
// than by spreading them into arguments, which V8 refuses of a large series:
// `[Infinity, -Infinity]` of none, and `[NaN, NaN]` where any value is NaN.
export function extent(values) {
  let lo = Infinity;
  let hi = -Infinity;
  for (const v of values) {
    lo = Math.min(lo, v);
    hi = Math.max(hi, v);
  }
  return [lo, hi];
}

// Ticks between `lo` and `hi`, about `n` of them, at round numbers; at most
// four times as many, and none past a step too small to move a number of
// the range's size, as of a range whose ends are adjacent floats.
export function nice(lo, hi, n) {
  if (!isValue(lo) || !isValue(hi)) return [];
  const raw = (hi - lo) / Math.max(1, n);
  if (!(raw > 0)) return [lo];
  const magnitude = Math.pow(10, Math.floor(Math.log10(raw)));
  const q = raw / magnitude;
  const step = (q < 1.5 ? 1 : q < 3.5 ? 2 : q < 7.5 ? 5 : 10) * magnitude;
  const ticks = [];
  const cap = Math.max(1, n) * 4 + 4;
  for (
    let x = Math.ceil(lo / step - 1e-9) * step;
    x <= hi + step * 1e-9 && ticks.length < cap;
    x += step
  ) {
    ticks.push(Math.abs(x) < step * 1e-9 ? 0 : x);
    if (x + step === x) break;
  }
  return ticks;
}

// The domain of `values`, with `pad` of its span on each side; of one
// value, a tenth of it, or 0.1, either side before that.
export function padded(values, pad) {
  let [lo, hi] = extent(values);
  if (lo === hi) {
    const a = Math.abs(lo) || 1;
    lo -= a * 0.1;
    hi += a * 0.1;
  }
  const p = (hi - lo) * pad;
  return [lo - p, hi + p];
}

// The extent of the finite values of `values`, of a log axis the positive
// ones; null of none.
export function spanOf(values, log) {
  const kept = values.filter((v) => isValue(v) && (!log || v > 0));
  return kept.length ? extent(kept) : null;
}

// The domain of values to be drawn up an axis: of a linear one their
// extent and 5% of it either side; of a log one their extent widened by
// 1.3 either way; of none, 0 to 1 or 1 to 10.
export function fitted(values, log) {
  const all = values.filter((v) => isValue(v) && (!log || v > 0));
  if (!all.length) return log ? [1, 10] : [0, 1];
  if (log) {
    const [lo, hi] = extent(all);
    return lo === hi ? [lo / 2, hi * 2] : [lo / 1.3, hi * 1.3];
  }
  return padded(all, 0.05);
}

// An axis's ticks in engineering units: of a logarithmic one each decade,
// or every so many where they are many, at most 7, none of a domain that
// isn't positive; of one that holds fewer than two decades, 1, 2 and 5 of
// each, or failing two of those, round numbers as of a linear one; else
// about `count` at round numbers, all written with one prefix.
export function ticksOf(given, log, unit, count) {
  // Of an axis that runs the other way, the same ticks.
  const dom = extent(given);
  if (log) {
    const ticks = [];
    const lo = Math.log10(dom[0]);
    const hi = Math.log10(dom[1]);
    if (!isValue(lo) || !isValue(hi)) return ticks;
    const step = Math.max(1, Math.ceil((hi - lo) / 6));
    for (
      let k = Math.ceil(lo - 1e-9);
      k <= hi + 1e-9 && ticks.length < 7;
      k += step
    )
      ticks.push([Math.pow(10, k), eng(Math.pow(10, k), unit)]);
    if (ticks.length >= 2) return ticks;
    const within = (v) => v >= dom[0] * (1 - 1e-9) && v <= dom[1] * (1 + 1e-9);
    const steps = [];
    for (let k = Math.floor(lo); k <= Math.ceil(hi) && steps.length < 8; k++)
      for (const q of [1, 2, 5]) {
        const v = q * Math.pow(10, k);
        if (within(v)) steps.push(v);
      }
    if (steps.length >= 2) return steps.map((v) => [v, eng(v, unit)]);
  }
  const values = nice(dom[0], dom[1], count);
  if (!values.length) return [];
  const [lo, hi] = extent(values);
  const top = Math.max(Math.abs(lo), Math.abs(hi));
  return values.map((v) => [v, eng(v, unit, top)]);
}

// An axis's ticks over `dom` as its description asks (figure.mjs): given
// ones, of those within it; else about `count` of `style`, "engineering"
// in its unit with one prefix, or "number", plain.
export function axisTicks(axis, dom) {
  const t = axis.ticks || {};
  if (Array.isArray(t)) {
    const [lo, hi] = dom[0] < dom[1] ? dom : [dom[1], dom[0]];
    const slack = (hi - lo) * 1e-9;
    return t.filter(([v]) => v >= lo - slack && v <= hi + slack);
  }
  const count = t.count || 5;
  if ((t.style || "engineering") === "engineering")
    return ticksOf(dom, !!axis.log, axis.unit || "", count);
  const [lo, hi] = extent(dom);
  return nice(lo, hi, count).map((v) => [v, num(v)]);
}

// Y-axis ticks over `dom`, scaling a requested linear tick count up with the
// panel's plot-area height when `height > baseHeight` while keeping adjacent
// labels at least `MIN_Y_TICK_GAP` CSS pixels apart. Given tick arrays, log
// axes, and panels at or below `baseHeight` keep their exact base ticks.
export function yAxisTicks(axis, dom, baseHeight, height, hide) {
  const t = axis.ticks || {};
  if (
    Array.isArray(t) ||
    axis.log ||
    !isValue(baseHeight) ||
    !isValue(height) ||
    height <= baseHeight
  )
    return axisTicks(axis, dom);
  const chrome = (axis.title ? 8 + TITLE_ROOM : 8) + (hide ? 6 : 30);
  const basePh = baseHeight - chrome;
  const ph = height - chrome;
  if (!(basePh > 0) || !(ph > basePh)) return axisTicks(axis, dom);
  const baseCount = t.count || 5;
  const target = Math.min(
    Math.round(baseCount * (ph / basePh)),
    Math.floor(ph / MIN_Y_TICK_GAP),
  );
  if (target <= baseCount) return axisTicks(axis, dom);
  const span = Math.abs(dom[1] - dom[0]);
  if (!(span > 0)) return axisTicks(axis, dom);
  for (let count = target; count > baseCount; count--) {
    const ticks = axisTicks({ ...axis, ticks: { ...t, count } }, dom);
    if (ticks.length <= 1) return ticks;
    let minGap = Infinity;
    for (let i = 1; i < ticks.length; i++) {
      const gap = (Math.abs(ticks[i][0] - ticks[i - 1][0]) / span) * ph;
      if (gap < minGap) minGap = gap;
    }
    if (minGap >= MIN_Y_TICK_GAP) return ticks;
  }
  return axisTicks(axis, dom);
}

// How a family of `n` faint curves is shaded: null of a few, each at its
// CSS's .32; of more, each at an opacity within a group's, so that one
// curve alone fades no more than to about half of that as they grow many,
// and where all of them overlap they add up to at most the group's,
// rather than to the ink's full strength, as 45 curves at .32 would.
export function familyShade(n) {
  if (n <= 4) return null;
  const group = 0.6;
  const each = (0.32 * Math.pow(4 / n, 0.25)) / group;
  return { group, each: Number(each.toFixed(3)) };
}

// The class of a series' or a line's role: a curve chosen, faint, the
// other check's (dashed) or plain; a line a limit, a sibling's limit, a
// reference or a bound.
const CURVE_CLASS = {
  chosen: "main",
  faint: "fam",
  other: "oth",
  plain: "cor",
};
const LINE_CLASS = {
  limit: "lim",
  sibling: "lim sib",
  ref: "ref",
  bound: "refh",
};

// The parameter interval `[t0, t1]` in `[0, 1]` of segment p–q within `box`
// `[left, top, right, bottom]`, as Liang and Barsky clip it; null if none.
function clipParams(box, p, q) {
  let t0 = 0;
  let t1 = 1;
  const dx = q[0] - p[0];
  const dy = q[1] - p[1];
  for (const [d, e] of [
    [-dx, p[0] - box[0]],
    [dx, box[2] - p[0]],
    [-dy, p[1] - box[1]],
    [dy, box[3] - p[1]],
  ]) {
    if (d === 0) {
      if (e < 0) return null;
    } else {
      const t = e / d;
      if (d < 0) t0 = Math.max(t0, t);
      else t1 = Math.min(t1, t);
      if (t0 > t1) return null;
    }
  }
  return [t0, t1];
}

// Clips a contiguous run of `{p, at}` samples to `box` `[left, top, right,
// bottom]`, returning the drawn polyline runs (`runs`, each of length >= 2) and
// the exact visible hit-test segments (`segments`) that compose those drawn
// polylines. Runs of one sample or segments that only graze the box emit
// neither a polyline nor a hit segment.
function clipCurveRun(samples, box) {
  if (samples.length < 2) return { runs: [], segments: [] };
  const inside = (s) =>
    s.at[0] >= box[0] &&
    s.at[0] <= box[2] &&
    s.at[1] >= box[1] &&
    s.at[1] <= box[3];
  if (samples.every(inside)) {
    const segments = [];
    for (let i = 1; i < samples.length; i++) {
      const a = samples[i - 1];
      const b = samples[i];
      segments.push({
        a,
        b,
        t0: 0,
        t1: 1,
        ax: a.at[0],
        ay: a.at[1],
        bx: b.at[0],
        by: b.at[1],
        xLo: Math.min(a.at[0], b.at[0]),
        xHi: Math.max(a.at[0], b.at[0]),
        yLo: Math.min(a.at[1], b.at[1]),
        yHi: Math.max(a.at[1], b.at[1]),
      });
    }
    return { runs: [samples.map((s) => s.at)], segments };
  }
  const runs = [];
  const segments = [];
  let run = [];
  let runSegs = [];
  // An end cut at the box's edge stands on it, though rounding of a point
  // far outside, as at a range of adjacent floats, would put it beside.
  const on = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
  const commit = () => {
    if (run.length > 1) {
      runs.push(run);
      for (const seg of runSegs) segments.push(seg);
    }
    run = [];
    runSegs = [];
  };
  for (let i = 1; i < samples.length; i++) {
    const a = samples[i - 1];
    const b = samples[i];
    const span = clipParams(box, a.at, b.at);
    if (!span) {
      commit();
      continue;
    }
    const [t0, t1] = span;
    const dx = b.at[0] - a.at[0];
    const dy = b.at[1] - a.at[1];
    const p0 =
      t0 === 0
        ? a.at
        : [
            on(a.at[0] + dx * t0, box[0], box[2]),
            on(a.at[1] + dy * t0, box[1], box[3]),
          ];
    const p1 =
      t1 === 1
        ? b.at
        : [
            on(a.at[0] + dx * t1, box[0], box[2]),
            on(a.at[1] + dy * t1, box[1], box[3]),
          ];
    const last = run[run.length - 1];
    if (!last || last[0] !== p0[0] || last[1] !== p0[1]) {
      commit();
      run = [p0];
    }
    // A segment that only touches the box adds no point or hit segment.
    const end = run[run.length - 1];
    if (end[0] !== p1[0] || end[1] !== p1[1]) {
      run.push(p1);
      runSegs.push({
        a,
        b,
        t0,
        t1,
        ax: p0[0],
        ay: p0[1],
        bx: p1[0],
        by: p1[1],
        xLo: Math.min(p0[0], p1[0]),
        xHi: Math.max(p0[0], p1[0]),
        yLo: Math.min(p0[1], p1[1]),
        yHi: Math.max(p0[1], p1[1]),
      });
    }
    if (p1 !== b.at) commit();
  }
  commit();
  return { runs, segments };
}

// The runs of `points`, screen points, within `box`: each segment cut at
// its edges, a run ended where the curve leaves it.
export function clipRun(points, box) {
  return clipCurveRun(
    points.map((at) => ({ at })),
    box,
  ).runs;
}

// The plots that read out their chosen series under the pointer, each its
// scales, cached clipped segments and DOM nodes.
const readouts = new WeakMap();
// Chosen SVG elements per plot, keyed by series name, for hover and key
// emphasis without extra DOM attributes.
const seriesElements = new WeakMap();
// Last hovered plot per root node, so moving within one plot avoids a whole-
// root querySelectorAll on every pointer move.
const activeByRoot = new WeakMap();
// Unified hover highlight state per figure host (or bare plot svg in unit
// tests): `{ source: "crosshair" | "key", svg, panelIndex, name, nodes }`.
const figureHover = new WeakMap();

// Distance in SVG user units from point `(px, py)` to segment `(ax, ay)–(bx, by)`.
function distToSegment(px, py, ax, ay, bx, by) {
  const vx = bx - ax;
  const vy = by - ay;
  const lenSq = vx * vx + vy * vy;
  const s =
    lenSq > 0
      ? Math.max(0, Math.min(1, ((px - ax) * vx + (py - ay) * vy) / lenSq))
      : 0;
  return Math.hypot(px - (ax + vx * s), py - (ay + vy * s));
}

// Picks the colour slot for a solid marker dot: explicit `marker.series`, else
// the sole chosen colour on a single-colour panel, else the unique chosen
// series whose drawn geometry passes through `(mx, my)`.
function markerSlot(marker, mx, my, palette, chosenSlots, chosenGeoms) {
  if (marker.series && palette.byName.has(marker.series))
    return palette.byName.get(marker.series);
  if (chosenSlots.size <= 1) {
    for (const slot of chosenSlots) return slot;
    return 0;
  }
  const distBySlot = new Map();
  for (const geom of chosenGeoms) {
    let minD = Infinity;
    if (geom.kind === "curve") {
      for (const run of geom.runs) {
        if (run.length === 1) {
          minD = Math.min(minD, Math.hypot(mx - run[0][0], my - run[0][1]));
        }
        for (let i = 1; i < run.length; i++) {
          minD = Math.min(
            minD,
            distToSegment(
              mx,
              my,
              run[i - 1][0],
              run[i - 1][1],
              run[i][0],
              run[i][1],
            ),
          );
        }
      }
    } else {
      for (const pt of geom.points) {
        minD = Math.min(minD, Math.hypot(mx - pt[0], my - pt[1]));
      }
    }
    const prev = distBySlot.get(geom.slot);
    if (prev === undefined || minD < prev) distBySlot.set(geom.slot, minD);
  }
  let bestSlot = 0;
  let bestD = Infinity;
  let secondD = Infinity;
  for (const [slot, d] of distBySlot.entries()) {
    if (d < bestD) {
      secondD = bestD;
      bestD = d;
      bestSlot = slot;
    } else if (d < secondD) {
      secondD = d;
    }
  }
  return bestD <= 4 && secondD - bestD > 0.5 ? bestSlot : 0;
}

// Each plot's plot area, in its viewBox's units: `{W, H, left, top, right,
// bottom}`, which a figure's zoom reads the pointer against.
const frames = new WeakMap();
export const frameOf = (svg) => frames.get(svg) || null;

// A zigzag path along one frame edge, oscillating ±2.5 px perpendicular to it.
function tearPath(x1, y1, x2, y2) {
  const horizontal = y1 === y2;
  const len = horizontal ? x2 - x1 : y2 - y1;
  const n = Math.max(4, Math.round(len / 7.5));
  const step = len / n;
  const amp = 2.5;
  let d = "M" + x1.toFixed(1) + " " + y1.toFixed(1);
  for (let i = 1; i <= n; i++) {
    const end = step * i;
    const mid = end - step / 2;
    const off = i % 2 ? amp : -amp;
    d += horizontal
      ? " L" +
        (x1 + mid).toFixed(1) +
        " " +
        (y1 + off).toFixed(1) +
        " L" +
        (x1 + end).toFixed(1) +
        " " +
        y1.toFixed(1)
      : " L" +
        (x1 + off).toFixed(1) +
        " " +
        (y1 + mid).toFixed(1) +
        " L" +
        x1.toFixed(1) +
        " " +
        (y1 + end).toFixed(1);
  }
  return d;
}

// One panel: `panel`, its description (figure.mjs), drawn over the
// domains `x` and `y`, each `{dom, ticks, title, hide, log, unit}`, its
// layout `{width, height, left}` (`width` defaults to `WIDTH`), optional
// `tear` (`{left, right, top, bottom}`, each `{torn, note}` for edges data
// continues past), and optional figure-wide `colors` (`seriesColors`) and
// `panelIndex`.
export function panelSvg(
  panel,
  x,
  y,
  layout,
  tear = null,
  colors = null,
  panelIndex = 0,
) {
  const W = panelWidth(layout.width);
  const H = layout.height;
  // Of a y axis with a title, room above the plot for it (`TITLE_ROOM`).
  const m = {
    l: layout.left,
    r: RIGHT_MARGIN,
    t: y.title ? 8 + TITLE_ROOM : 8,
    b: x.hide ? 6 : 30,
  };
  const pw = W - m.l - m.r;
  const ph = H - m.t - m.b;
  const frame = [m.l, m.t, m.l + pw, m.t + ph];
  const tx = (v) => (x.log ? Math.log10(v) : v);
  const ty = (v) => (y.log ? Math.log10(v) : v);
  const X = (v) =>
    m.l + ((tx(v) - tx(x.dom[0])) / (tx(x.dom[1]) - tx(x.dom[0]))) * pw;
  const Y = (v) =>
    m.t + ph - ((ty(v) - ty(y.dom[0])) / (ty(y.dom[1]) - ty(y.dom[0]))) * ph;
  // Whether a value's place on an axis is on its scale and within its
  // plot area, a hair's width either side.
  const placeable = (p) =>
    isValue(p[0]) &&
    isValue(p[1]) &&
    (!x.log || p[0] > 0) &&
    (!y.log || p[1] > 0);
  const onX = (v) =>
    isValue(v) &&
    (!x.log || v > 0) &&
    X(v) >= m.l - 0.5 &&
    X(v) <= m.l + pw + 0.5;
  const onY = (v) =>
    isValue(v) &&
    (!y.log || v > 0) &&
    Y(v) >= m.t - 0.5 &&
    Y(v) <= m.t + ph + 0.5;
  const attrs = {
    class: "plot",
    viewBox: "0 0 " + W + " " + H,
    role: "img",
  };
  if (W > WIDTH) attrs.height = H;
  const svg = el("svg:svg", attrs);
  const add = (node) => svg.appendChild(node);
  const tornTop = !!(tear && tear.top && tear.top.torn);
  const tornBottom = !!(tear && tear.bottom && tear.bottom.torn);
  const tornLeft = !!(tear && tear.left && tear.left.torn);
  const tornRight = !!(tear && tear.right && tear.right.torn);
  for (const [v, label] of y.ticks) {
    const py = Y(v);
    if (
      !(tornTop && Math.abs(py - m.t) <= 1.5) &&
      !(tornBottom && Math.abs(py - (m.t + ph)) <= 1.5)
    )
      add(
        el("svg:line", {
          class: "gridl",
          x1: m.l,
          x2: W - m.r,
          y1: py,
          y2: py,
        }),
      );
    add(
      el("svg:text", { x: m.l - 6, y: py + 3.5, "text-anchor": "end" }, label),
    );
  }
  const placedX = [];
  for (const [v, label] of x.ticks) {
    const px = X(v);
    if (
      !(tornLeft && Math.abs(px - m.l) <= 1.5) &&
      !(tornRight && Math.abs(px - (m.l + pw)) <= 1.5)
    )
      add(
        el("svg:line", {
          class: "gridl",
          x1: px,
          x2: px,
          y1: m.t,
          y2: m.t + ph,
        }),
      );
    // A label at the frame's right end ends there. When the axis opts in
    // (`thinTicks`), colliding x labels are skipped and reappear when zoomed in.
    if (label && !x.hide) {
      const lx = Math.min(px, W - 2);
      const anchor = px > W - m.r - 24 ? "end" : "middle";
      if (x.thinTicks) {
        const box = textBox(label, lx, m.t + ph + 14, anchor);
        if (placedX.some(([a, b]) => box[0] < b + 4 && a < box[2] + 4))
          continue;
        placedX.push([box[0], box[2]]);
      }
      add(
        el(
          "svg:text",
          {
            x: lx,
            y: m.t + ph + 14,
            "text-anchor": anchor,
          },
          label,
        ),
      );
    }
  }
  if (x.title && !x.hide)
    add(
      el("svg:text", { x: W - m.r, y: H - 3, "text-anchor": "end" }, x.title),
    );
  const series = panel.series || [];
  // The bars, a unit in from their edges and a unit wide at least, so
  // that a bin narrower than two units still shows; then cut to the plot
  // area, a unit of one that reaches into it kept at its edge, and one
  // wholly outside it left out. A label keeps clear of them.
  const blocks = [];
  for (const s of series.filter((s) => s.kind === "bars"))
    for (const b of s.bars) {
      if (![b.x0, b.x1, b.n].every(isValue)) continue;
      // A unit in from its start and its end, and a unit wide at least
      // from its start towards its end, whichever way the axis runs, so
      // that a narrow bin stands at its mirror place on an axis turned
      // round; then cut to the plot area.
      const a = X(b.x0);
      const c = X(b.x1);
      if (!(Math.max(a, c) >= m.l && Math.min(a, c) <= m.l + pw)) continue;
      const dir = c >= a ? 1 : -1;
      const s = a + dir;
      const e = dir * (c - dir - s) >= 1 ? c - dir : s + dir;
      let x0 = Math.max(m.l, Math.min(s, e));
      let x1 = Math.min(m.l + pw, Math.max(s, e));
      if (x1 - x0 < 1) {
        if (x1 >= m.l + pw) x0 = x1 - 1;
        else x1 = x0 + 1;
      }
      // From 0 to its count, whichever way the axis runs.
      const top = Math.max(m.t, Math.min(Y(b.n), Y(0)));
      const bottom = Math.min(m.t + ph, Math.max(Y(b.n), Y(0)));
      if (!(x1 > x0) || !(bottom >= top)) continue;
      blocks.push([x0, top, x1, bottom]);
      add(
        el("svg:rect", {
          class: "barx",
          x: x0,
          y: top,
          width: x1 - x0,
          height: bottom - top,
          rx: 2,
          "data-tip": b.tip,
        }),
      );
    }
  // The lines across the plot, then those up it, a limit's, a reference's
  // or a bound's, each within the domain; their labels are placed with the
  // others, after every curve.
  const lines = panel.lines || [];
  const labels = [];
  for (const h of lines.filter((l) => l.axis === "y")) {
    if (!onY(h.at)) continue;
    const cls = LINE_CLASS[h.role] || "ref";
    add(
      el("svg:line", {
        class: cls,
        x1: m.l,
        x2: W - m.r,
        y1: Y(h.at),
        y2: Y(h.at),
      }),
    );
    if (h.label)
      labels.push({ kind: "h", at: Y(h.at), text: h.label, cls, prefer: h });
  }
  for (const v of lines.filter((l) => l.axis === "x")) {
    if (!onX(v.at)) continue;
    const cls = LINE_CLASS[v.role] || "ref";
    add(
      el("svg:line", {
        class: cls,
        x1: X(v.at),
        x2: X(v.at),
        y1: m.t,
        y2: m.t + ph,
      }),
    );
    if (v.label)
      labels.push({ kind: "v", at: X(v.at), text: v.label, cls, prefer: v });
  }
  // A line's forbidden side, a band of 10 px beside it, lightly tinted
  // and hatched by diagonal strokes clipped to it, drawn of geometry alone,
  // as an SVG pattern would need an id that the page's own may not have;
  // the part of it in the plot area where its line is just outside.
  // The bands, which a label keeps clear of as of another label.
  const bands = [];
  for (const z of lines.filter((l) => l.forbidden)) {
    const log = z.axis === "x" ? x.log : y.log;
    if (!isValue(z.at) || (log && !(z.at > 0))) continue;
    const lower = z.forbidden === "lower";
    let x0 = m.l;
    let x1 = m.l + pw;
    let y0 = m.t;
    let y1 = m.t + ph;
    // The side of its lesser values, or of its greater: at its left and
    // below it where the axis runs left to right and bottom to top, the
    // other side of an axis turned round.
    if (z.axis === "x") {
      const at = X(z.at);
      const left = lower === x.dom[0] < x.dom[1];
      [x0, x1] = left ? [at - BAND, at] : [at, at + BAND];
    } else {
      const at = Y(z.at);
      const below = lower === y.dom[0] < y.dom[1];
      [y0, y1] = below ? [at, at + BAND] : [at - BAND, at];
    }
    x0 = Math.max(m.l, x0);
    x1 = Math.min(m.l + pw, x1);
    y0 = Math.max(m.t, y0);
    y1 = Math.min(m.t + ph, y1);
    if (!(x1 > x0 && y1 > y0)) continue;
    bands.push([x0, y0, x1, y1]);
    add(
      el("svg:rect", {
        class: "zonef",
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
      }),
    );
    for (let k = x0 - y1; k < x1 - y0; k += 5) {
      const ya = Math.max(y0, x0 - k);
      const yb = Math.min(y1, x1 - k);
      if (yb > ya)
        add(
          el("svg:line", {
            class: "hatch",
            x1: ya + k,
            y1: ya,
            x2: yb + k,
            y2: yb,
          }),
        );
    }
  }
  // Each curve's points that its scales can place, each run of them a
  // polyline cut to the plot area; the chosen ones' kept as points, which
  // the labels keep clear of.
  const palette = colors || seriesColors([panel]);
  const pIdx = colors ? panelIndex : 0;
  const seriesIndexMap = new Map();
  series.forEach((s, idx) => seriesIndexMap.set(s, idx));
  const curves = series.filter((s) => s.kind === "curve");
  const highlighted = [];
  const chosenSlots = new Set();
  const chosenGeoms = [];
  const nodesBySeries = new Map();
  const nodesByName = new Map();
  const curveHitsBySeries = new Map();
  const discreteHitsBySeries = new Map();
  const inFrame = (cx, cy) =>
    cx >= m.l - 1e-9 &&
    cx <= m.l + pw + 1e-9 &&
    cy >= m.t - 1e-9 &&
    cy <= m.t + ph + 1e-9;
  const recordNode = (s, node) => {
    if (!nodesBySeries.has(s)) nodesBySeries.set(s, []);
    nodesBySeries.get(s).push(node);
    if (s.role === "chosen" && s.name) {
      if (!nodesByName.has(s.name)) nodesByName.set(s.name, []);
      nodesByName.get(s.name).push(node);
    }
  };
  // The faint family's shade by how many it is (`familyShade`): of many,
  // its curves in a group whose opacity caps what they add up to.
  const shade = familyShade(curves.filter((c) => c.role === "faint").length);
  const family = shade
    ? add(el("svg:g", { class: "famg", opacity: shade.group }))
    : null;
  for (const curve of curves) {
    const baseCls = CURVE_CLASS[curve.role] || "cor";
    const sIdx = seriesIndexMap.get(curve);
    const slot =
      curve.role === "chosen" || curve.role === "other"
        ? palette.forSeries(pIdx, curve, sIdx)
        : 0;
    const cls =
      baseCls +
      (curve.role === "chosen" || curve.role === "other" ? hueClass(slot) : "");
    if (curve.role === "chosen") chosenSlots.add(slot);
    const curveRuns = [];
    const sampleRuns = [];
    const hitSegments = [];
    let run = [];
    const flush = () => {
      if (run.length) {
        sampleRuns.push(run);
        const { runs: clippedRuns, segments } = clipCurveRun(run, frame);
        for (const part of clippedRuns) {
          const drawn = el("svg:polyline", {
            class: cls,
            points: part
              .map((p) => p[0].toFixed(1) + "," + p[1].toFixed(1))
              .join(" "),
          });
          if (family && curve.role === "faint") {
            drawn.style.opacity = shade.each;
            family.appendChild(drawn);
          } else add(drawn);
          if (curve.role === "chosen") {
            highlighted.push(part);
            curveRuns.push(part);
            recordNode(curve, drawn);
          }
        }
        if (curve.readout) {
          for (const seg of segments) hitSegments.push(seg);
        }
      }
      run = [];
    };
    for (let i = 0; i < curve.x.length; i++) {
      const p = [curve.x[i], curve.y[i]];
      if (!placeable(p)) {
        flush();
        continue;
      }
      run.push({ p, at: [X(p[0]), Y(p[1])] });
    }
    flush();
    if (curve.readout)
      curveHitsBySeries.set(curve, { runs: sampleRuns, segments: hitSegments });
    if (curve.role === "chosen" && curveRuns.length)
      chosenGeoms.push({ slot, kind: "curve", runs: curveRuns });
  }
  // Each discrete points series (with x and y arrays and a role), drawn
  // without connecting segments: faint family shaded as curves are, other
  // check hollow in its curve's colour, chosen solid in its mark shape and
  // hue, and kept in `highlighted` so labels avoid its points.
  const isDiscrete = isDiscreteSeries;
  const discretes = series.filter(isDiscrete);
  const ptShade = familyShade(
    discretes.filter((d) => d.role === "faint").length,
  );
  const ptFamily = ptShade
    ? el("svg:g", { class: "famg", opacity: ptShade.group })
    : null;
  const discreteNodes = [];
  const columns = new Map();
  let discreteReaches = false;
  const markShape = (cx, cy, r, mark, cls) => {
    const kind = (mark || 0) % 3;
    if (kind === 1) {
      const d = r * 1.25;
      return el("svg:polygon", {
        class: cls,
        points: [
          [cx, cy - d],
          [cx + d, cy],
          [cx, cy + d],
          [cx - d, cy],
        ]
          .map((q) => q[0].toFixed(1) + "," + q[1].toFixed(1))
          .join(" "),
      });
    }
    if (kind === 2) {
      const a = r * 0.9;
      return el("svg:rect", {
        class: cls,
        x: (cx - a).toFixed(1),
        y: (cy - a).toFixed(1),
        width: (2 * a).toFixed(1),
        height: (2 * a).toFixed(1),
      });
    }
    return el("svg:circle", {
      class: cls,
      cx: cx.toFixed(1),
      cy: cy.toFixed(1),
      r,
    });
  };
  for (const s of discretes) {
    const roleCls = CURVE_CLASS[s.role] || "cor";
    const mark = s.mark || 0;
    const sIdx = seriesIndexMap.get(s);
    const slot =
      s.role === "chosen" || s.role === "other"
        ? palette.forSeries(pIdx, s, sIdx)
        : 0;
    if (s.role === "chosen") chosenSlots.add(slot);
    const hue = s.role === "chosen" || s.role === "other" ? hueClass(slot) : "";
    const dataKeys = s.data ? Object.keys(s.data) : [];
    const clickable = dataKeys.length > 0;
    const cls = "sp " + roleCls + hue + (clickable ? " click" : "");
    const r =
      s.role === "chosen" || s.role === "other"
        ? 3.2
        : s.role === "faint"
          ? 2
          : 2.5;
    const painted = r * 1.25 + 1;
    const xs = s.x || [];
    const ys = s.y || [];
    const chosenPts = [];
    const hitPoints = [];
    for (let i = 0; i < xs.length; i++) {
      const p = [xs[i], ys[i]];
      const xOk = isValue(p[0]) && (!x.log || p[0] > 0) && onX(p[0]);
      if (!xOk) continue;
      const yFinite = isValue(p[1]) && (!y.log || p[1] > 0);
      const yOk = yFinite && onY(p[1]);
      const cx = X(p[0]);
      let attrs = null;
      if (clickable) {
        attrs = [];
        for (const key of dataKeys) {
          const val = s.data[key]?.[i];
          if (val !== undefined && val !== null) attrs.push([key, String(val)]);
        }
        if (attrs.length) {
          const sig = JSON.stringify(attrs);
          const existing = columns.get(p[0]);
          if (!existing)
            columns.set(p[0], {
              px: cx,
              attrs,
              sig,
              ok: true,
              hasDrawn: yOk,
              hasFiniteY: yFinite,
            });
          else {
            if (existing.sig !== sig) existing.ok = false;
            if (yOk) existing.hasDrawn = true;
            if (yFinite) existing.hasFiniteY = true;
          }
        }
      }
      if (!yOk) continue;
      const cy = Y(p[1]);
      discreteReaches =
        discreteReaches ||
        cx - painted < m.l ||
        cx + painted > m.l + pw ||
        cy - painted < m.t ||
        cy + painted > m.t + ph;
      const shape = markShape(cx, cy, r, mark, cls);
      if (attrs) {
        for (const [key, text] of attrs)
          shape.setAttribute("data-" + key, text);
      }
      if (ptFamily && s.role === "faint") {
        shape.style.opacity = ptShade.each;
        ptFamily.appendChild(shape);
      } else discreteNodes.push(shape);
      if (s.readout && inFrame(cx, cy)) hitPoints.push({ p, at: [cx, cy] });
      if (s.role === "chosen") {
        chosenPts.push([cx, cy]);
        recordNode(s, shape);
        highlighted.push([
          [cx - 3.5, cy - 3.5],
          [cx + 3.5, cy + 3.5],
        ]);
      }
    }
    if (s.readout)
      discreteHitsBySeries.set(s, {
        runs: hitPoints.length ? [hitPoints] : [],
        points: hitPoints,
      });
    if (s.role === "chosen" && chosenPts.length)
      chosenGeoms.push({ slot, kind: "points", points: chosenPts });
  }
  const hitCols = Array.from(columns.values())
    .filter((c) => c.ok && (c.hasDrawn || !c.hasFiniteY))
    .sort((a, b) => a.px - b.px);
  for (let j = 0; j < hitCols.length; j++) {
    const c = hitCols[j];
    const leftHalf =
      hitCols.length === 1
        ? Math.min(18, pw / 2)
        : j > 0
          ? (c.px - hitCols[j - 1].px) / 2
          : (hitCols[1].px - c.px) / 2;
    const rightHalf =
      hitCols.length === 1
        ? Math.min(18, pw / 2)
        : j + 1 < hitCols.length
          ? (hitCols[j + 1].px - c.px) / 2
          : (c.px - hitCols[j - 1].px) / 2;
    const x0 = Math.max(m.l, c.px - Math.min(leftHalf, 18));
    const x1 = Math.min(m.l + pw, c.px + Math.min(rightHalf, 18));
    if (!(x1 > x0)) continue;
    const dataAttrs = {};
    for (const [key, text] of c.attrs) dataAttrs["data-" + key] = text;
    add(
      el("svg:rect", {
        class: "sphit",
        x: x0.toFixed(1),
        y: m.t,
        width: (x1 - x0).toFixed(1),
        height: ph,
        ...dataAttrs,
      }),
    );
  }
  if (ptFamily && ptFamily.childNodes.length) discreteNodes.unshift(ptFamily);
  if (discreteNodes.length) {
    if (discreteReaches) {
      const clip = el("svg:svg", {
        class: "pts",
        x: m.l,
        y: m.t,
        width: pw,
        height: ph,
        viewBox: m.l + " " + m.t + " " + pw + " " + ph,
        overflow: "hidden",
      });
      for (const node of discreteNodes) clip.appendChild(node);
      add(clip);
    } else discreteNodes.forEach(add);
  }
  // What the labels keep clear of beside the curves: the bands and the
  // bars.
  const taken = bands.concat(blocks);
  for (const p of panel.rowLabels || [])
    if (onY(p.y))
      add(
        el(
          "svg:text",
          { x: m.l - 6, y: Y(p.y) + 3.5, "text-anchor": "end", class: "lab" },
          p.text,
        ),
      );
  // The y axis's title above the plot, left-aligned over its tick
  // labels, outside the plot's area as the x axis's is below it, where
  // nothing that the plot draws can cross it.
  if (y.title)
    add(
      el(
        "svg:text",
        { class: "ytitle", x: 2, y: m.t - TITLE_ROOM + 7 },
        y.title,
      ),
    );
  for (const k of panel.markers || []) {
    if (!placeable([k.x, k.y]) || !onX(k.x) || !onY(k.y)) continue;
    const mx = X(k.x);
    const my = Y(k.y);
    const chosenRing = k.ring && k.role === "chosen";
    const slot = k.ring
      ? chosenRing && k.series && palette.byName.has(k.series)
        ? palette.byName.get(k.series)
        : 0
      : markerSlot(k, mx, my, palette, chosenSlots, chosenGeoms);
    add(
      el("svg:circle", {
        class:
          (chosenRing ? "mk ring pick" : k.ring ? "mk ring" : "mk") +
          hueClass(slot),
        cx: mx,
        cy: my,
        r: chosenRing ? 6.5 : k.ring ? 6 : 4.5,
      }),
    );
    if (k.label)
      labels.push({
        kind: "m",
        x: mx,
        y: my,
        text: k.label,
        cls: "lab",
        prefer: k,
      });
  }
  // The points; where one reaches past the plot area, as zoomed in, all
  // of them in a viewport of their own the plot area's size, which clips
  // them, so that no part of one is drawn, nor can be clicked, outside it.
  // Within it, as at the domains, drawn as they are, which a viewport
  // would draw a shade otherwise.
  const area = el("svg:svg", {
    class: "pts",
    x: m.l,
    y: m.t,
    width: pw,
    height: ph,
    viewBox: m.l + " " + m.t + " " + pw + " " + ph,
    overflow: "hidden",
  });
  const dots = [];
  let reaches = false;
  for (const s of series.filter((s) => s.kind === "points" && !isDiscrete(s)))
    for (const p of s.points) {
      if (!onX(p.x) || !onY(p.y)) continue;
      const data = {};
      for (const [key, value] of Object.entries(p.data || {}))
        data["data-" + key] = value;
      const r = p.size || 4;
      const [cx, cy] = [X(p.x), Y(p.y)];
      // What is painted of it: its radius and half its stroke, of 2 at most
      // (figure.css, `.pt.pick`).
      const painted = r + 1;
      reaches =
        reaches ||
        cx - painted < m.l ||
        cx + painted > m.l + pw ||
        cy - painted < m.t ||
        cy + painted > m.t + ph;
      dots.push(
        el("svg:circle", {
          class: ["pt", p.on && "on", p.chosen && "pick", p.failing && "out"]
            .filter(Boolean)
            .join(" "),
          cx: X(p.x),
          cy: Y(p.y),
          r: p.size || 4,
          ...data,
          "data-tip": p.tip,
        }),
      );
    }
  if (reaches) {
    for (const dot of dots) area.appendChild(dot);
    add(area);
  } else dots.forEach(add);
  // Torn frame edges where data or the line's own limit continues off-panel,
  // drawn over the curves and before labels so halos stay crisp.
  if (tear) {
    for (const [edge, coords] of [
      ["bottom", [m.l, m.t + ph, m.l + pw, m.t + ph]],
      ["top", [m.l, m.t, m.l + pw, m.t]],
      ["right", [m.l + pw, m.t, m.l + pw, m.t + ph]],
      ["left", [m.l, m.t, m.l, m.t + ph]],
    ]) {
      const side = tear[edge];
      if (!side || !side.torn) continue;
      add(
        el("svg:path", {
          class: "torn torn-" + edge,
          "data-edge": edge,
          d: tearPath(coords[0], coords[1], coords[2], coords[3]),
        }),
      );
      if (side.note)
        labels.push({
          kind: "e",
          edge,
          text: side.note,
          shortText: side.shortNote || "",
          cls: "torn-note",
          prefer: {},
        });
    }
  }
  // The labels last, over every curve, each where it collides least: a
  // line's own limit first, then the markers and the bounds, the torn-edge
  // notes, the references, and a sibling's limit.
  const rank = (l) =>
    /\blim\b/.test(l.cls) && !/\bsib\b/.test(l.cls)
      ? 0
      : l.kind === "m" || /\brefh\b/.test(l.cls)
        ? 1
        : l.kind === "e"
          ? 2
          : /\bsib\b/.test(l.cls)
            ? 4
            : 3;
  for (const l of labels.slice().sort((a, b) => rank(a) - rank(b))) {
    const opts = candidates(l, frame);
    let text = l.text;
    let pos;
    if (l.kind === "e") {
      pos = placedFitting(opts, l.text, frame, highlighted, taken);
      if (!pos && l.shortText) {
        text = l.shortText;
        pos = placedFitting(opts, text, frame, highlighted, taken);
      }
      if (!pos) continue;
    } else {
      pos = placed(opts, l.text, frame, highlighted, taken);
    }
    const [lx, ly, anchor] = pos;
    taken.push(textBox(text, lx, ly, anchor));
    const attrs = {
      class:
        (l.kind === "e"
          ? "torn-note"
          : /\blim\b/.test(l.cls)
            ? "badt"
            : "lab") + " halo",
      x: lx,
      y: ly,
      "text-anchor": anchor,
    };
    if (l.kind === "e") attrs["data-edge"] = l.edge;
    add(el("svg:text", attrs, text));
  }
  seriesElements.set(svg, { nodesByName, hotNodes: [], hotKey: null });
  const readable = series.filter(
    (s) => (s.kind === "curve" || isDiscrete(s)) && s.readout,
  );
  if (readable.length) {
    const line = add(el("svg:line", { class: "ch", y1: m.t, y2: m.t + ph }));
    const dot = add(el("svg:circle", { class: "chd", r: 4 }));
    // Each readout series reuses the exact clipped segments or in-frame point
    // centres recorded during drawing so hover never reads undrawn geometry.
    const entries = readable.map((read) => {
      const discrete = isDiscrete(read);
      const sIdx = seriesIndexMap.get(read);
      const slot =
        read.role === "chosen" || read.role === "other"
          ? palette.forSeries(pIdx, read, sIdx)
          : 0;
      const hit = discrete
        ? discreteHitsBySeries.get(read) || { runs: [], points: [] }
        : curveHitsBySeries.get(read) || { runs: [], segments: [] };
      return {
        runs: hit.runs,
        segments: discrete ? [] : hit.segments,
        points: discrete ? hit.points : [],
        discrete,
        name: read.name || "",
        slot,
        nodes: nodesBySeries.get(read) || [],
      };
    });
    readouts.set(svg, {
      W,
      H,
      frame,
      X,
      Y,
      line,
      dot,
      runs: entries[0].runs,
      entries,
      // Tooltip names the curve and shows a swatch under the same condition
      // that gives the panel an inline key (two or more distinct named chosen
      // series), regardless of how many series are hover-eligible.
      multi: panelKeyEntries(panel, palette).length >= 2,
      // A value between two samples, on the axes' own scales.
      between: (p, q, u) => [
        between(x.log, p[0], q[0], u),
        between(y.log, p[1], q[1], u),
      ],
      fx: x.readoutTicks
        ? (v) => {
            const hit = x.ticks.find(([tv]) => Math.abs(tv - v) <= 1e-9);
            return hit &&
              hit[1] !== undefined &&
              hit[1] !== null &&
              hit[1] !== ""
              ? String(hit[1])
              : eng(v, x.unit || "");
          }
        : (v) => eng(v, x.unit || ""),
      fy: (v) => eng(v, y.unit || ""),
    });
  }
  frames.set(svg, {
    W,
    H,
    left: m.l,
    top: m.t,
    right: m.l + pw,
    bottom: m.t + ph,
  });
  return svg;
}

// The value a share `u` of the way from `a` to `b` on a scale, of a log
// one in decades.
function between(log, a, b, u) {
  if (!log) return a + (b - a) * u;
  return Math.pow(10, Math.log10(a) + (Math.log10(b) - Math.log10(a)) * u);
}

// Interpolated data value along a pre-clipped segment at fraction `s` in [0, 1].
function segmentData(read, seg, s) {
  const u = seg.t0 + (seg.t1 - seg.t0) * s;
  if (u <= 1e-9) return seg.a.p;
  if (u >= 1 - 1e-9) return seg.b.p;
  return read.between(seg.a.p, seg.b.p, u);
}

// What a plot's crosshair reads out at `(at, atY)` in viewBox units: nearest
// point on any drawn chosen polyline segment (or discrete sample) in CSS
// pixels within `HOVER_RADIUS_PX`, scaling distances by `(opts.sx, opts.sy)`:
// `{p: [x, y], cx, cy, name, slot, entry}`, or null. On an exact distance tie
// between a point mark and a continuous line, the point mark wins.
export function readoutAt(read, at, atY = null, opts = {}) {
  const [left, top, right, bottom] = read.frame;
  if (!(at >= left && at <= right)) return null;
  if (atY === null || !isValue(atY) || atY < top || atY > bottom) return null;
  const sx = isValue(opts.sx) && opts.sx > 0 ? opts.sx : 1;
  const sy = isValue(opts.sy) && opts.sy > 0 ? opts.sy : 1;
  const limitSq = HOVER_RADIUS_PX * HOVER_RADIUS_PX;
  const padX = HOVER_RADIUS_PX / sx;
  const padY = HOVER_RADIUS_PX / sy;
  let best = null;
  let bestD2 = Infinity;
  let bestDiscrete = false;
  for (const entry of read.entries) {
    if (entry.discrete) {
      for (const s of entry.points) {
        const dx = (s.at[0] - at) * sx;
        const dy = (s.at[1] - atY) * sy;
        const d2 = dx * dx + dy * dy;
        if (
          d2 <= limitSq &&
          (d2 < bestD2 - 1e-9 || (!bestDiscrete && d2 <= bestD2 + 1e-9))
        ) {
          bestD2 = d2;
          bestDiscrete = true;
          best = {
            p: s.p,
            cx: s.at[0],
            cy: s.at[1],
            name: entry.name,
            slot: entry.slot,
            entry,
          };
        }
      }
      continue;
    }
    for (const seg of entry.segments) {
      if (
        at < seg.xLo - padX ||
        at > seg.xHi + padX ||
        atY < seg.yLo - padY ||
        atY > seg.yHi + padY
      )
        continue;
      const vx = (seg.bx - seg.ax) * sx;
      const vy = (seg.by - seg.ay) * sy;
      const wx = (at - seg.ax) * sx;
      const wy = (atY - seg.ay) * sy;
      const lenSq = vx * vx + vy * vy;
      let s =
        lenSq > 0 ? Math.max(0, Math.min(1, (wx * vx + wy * vy) / lenSq)) : 0;
      if (s <= 1e-9) s = 0;
      else if (s >= 1 - 1e-9) s = 1;
      const cx =
        s === 0 ? seg.ax : s === 1 ? seg.bx : seg.ax + (seg.bx - seg.ax) * s;
      const cy =
        s === 0 ? seg.ay : s === 1 ? seg.by : seg.ay + (seg.by - seg.ay) * s;
      const dx = (cx - at) * sx;
      const dy = (cy - atY) * sy;
      const d2 = dx * dx + dy * dy;
      if (
        d2 <= limitSq &&
        (d2 < bestD2 - 1e-9 || (!bestDiscrete && d2 < bestD2))
      ) {
        bestD2 = d2;
        bestDiscrete = false;
        best = {
          p: segmentData(read, seg, s),
          cx,
          cy,
          name: entry.name,
          slot: entry.slot,
          entry,
        };
      }
    }
  }
  return best;
}

function figureHostOf(node) {
  return node && typeof node.closest === "function"
    ? node.closest(".lv-figure")
    : null;
}

function panelTitleForSvg(svg) {
  const wrapper =
    svg && typeof svg.closest === "function" ? svg.closest(".lv-plot") : null;
  const prev = wrapper && wrapper.previousElementSibling;
  return prev && prev.classList && prev.classList.contains("ptitle")
    ? prev
    : null;
}

function keySpanForSvg(svg, name) {
  if (!name) return null;
  const titleEl = panelTitleForSvg(svg);
  if (!titleEl) return null;
  for (const span of titleEl.querySelectorAll(".pkeys > span[data-series]"))
    if (span.getAttribute("data-series") === name) return span;
  return null;
}

function sameNodeList(a, b) {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
  return true;
}

function clearStaleTitleKeys(container, keepSpan = null) {
  if (!container || typeof container.querySelectorAll !== "function") return;
  for (const span of container.querySelectorAll(".ptitle > .pkeys > span.hot"))
    if (span !== keepSpan) span.classList.remove("hot");
}

function hideSvgCrosshairOnly(svg) {
  if (!svg) return;
  const read = readouts.get(svg);
  if (read) {
    read.line.style.display = "none";
    read.dot.style.display = "none";
  } else if (svg.querySelectorAll) {
    for (const node of svg.querySelectorAll(".ch, .chd"))
      node.style.display = "none";
  }
}

// Applies `.hot` to `svg`'s target series elements and matching `.ptitle` key
// span, skipping DOM writes when the highlighted nodes and key are unchanged.
function applyVisualHighlight(svg, name = null, nodes = null) {
  const rec = svg && seriesElements.get(svg);
  if (!rec) return null;
  const targetNodes =
    nodes && nodes.length ? nodes : name ? rec.nodesByName.get(name) || [] : [];
  const targetKey = keySpanForSvg(svg, name);
  if (sameNodeList(rec.hotNodes, targetNodes) && rec.hotKey === targetKey)
    return rec.hotKey;
  for (const node of rec.hotNodes) node.classList.remove("hot");
  rec.hotNodes = [];
  for (const node of targetNodes) {
    node.classList.add("hot");
    rec.hotNodes.push(node);
  }
  if (rec.hotKey !== targetKey) {
    if (rec.hotKey) rec.hotKey.classList.remove("hot");
    if (targetKey) targetKey.classList.add("hot");
    rec.hotKey = targetKey;
  }
  return rec.hotKey;
}

// Emphasises `name`'s drawn elements on `svg` (and its inline key in `.ptitle`)
// by stroke weight and label colour without dimming other curves; clears when
// `name` is null or empty.
export function highlightSeries(svg, name = null, nodes = null) {
  if (!svg) return;
  const keySpan = applyVisualHighlight(svg, name, nodes);
  const host = figureHostOf(svg);
  if (host) {
    clearStaleTitleKeys(host, keySpan);
    if (!name && (!nodes || !nodes.length)) figureHover.delete(host);
  }
}

// Writes the figure's unified hover state from an inline series key hover,
// hiding any active crosshair line/dot without letting the following bubbling
// `mousemove` on the key cancel the highlight.
export function setKeyHighlight(host, panelIndex, name) {
  if (!host || !name) return;
  const plots = Array.from(host.querySelectorAll("svg.plot"));
  const svg = plots[panelIndex] || null;
  const prev = figureHover.get(host);
  if (prev && prev.svg && prev.svg !== svg) {
    hideSvgCrosshairOnly(prev.svg);
    applyVisualHighlight(prev.svg, null, null);
  }
  if (svg) hideSvgCrosshairOnly(svg);
  const root =
    typeof host.getRootNode === "function" ? host.getRootNode() : null;
  const rootPrev = root && activeByRoot.get(root);
  if (rootPrev) {
    if (host.contains && host.contains(rootPrev)) {
      hideSvgCrosshairOnly(rootPrev);
      if (rootPrev !== svg) applyVisualHighlight(rootPrev, null, null);
    } else {
      hideSvgReadout(rootPrev);
    }
    activeByRoot.delete(root);
  }
  figureHover.set(host, {
    source: "key",
    svg,
    panelIndex,
    name,
    nodes: null,
  });
  const keySpan = svg ? applyVisualHighlight(svg, name, null) : null;
  clearStaleTitleKeys(host, keySpan);
}

// Clears the figure's unified hover state when leaving an inline series key
// (leaving crosshair-driven highlights untouched).
export function clearKeyHighlight(host) {
  if (!host) return;
  const prev = figureHover.get(host);
  if (!prev || prev.source !== "key") return;
  if (prev.svg) applyVisualHighlight(prev.svg, null, null);
  clearStaleTitleKeys(host, null);
  figureHover.delete(host);
}

// Reconciles the figure's unified hover state after `draw` replaces plot SVGs:
// re-applies an active key hover onto the replacement SVG if its series still
// exists, and strips any stale crosshair highlight from preserved `.ptitle`
// keys so leaving before or during a redraw never leaves a key stuck `.hot`.
export function syncHoverAfterRedraw(host) {
  if (!host) return;
  const root =
    typeof host.getRootNode === "function" ? host.getRootNode() : null;
  const rootPrev = root && activeByRoot.get(root);
  if (
    rootPrev &&
    (!rootPrev.isConnected || (host.contains && host.contains(rootPrev)))
  )
    activeByRoot.delete(root);
  const prev = figureHover.get(host);
  if (prev && prev.source === "key") {
    const plots = Array.from(host.querySelectorAll("svg.plot"));
    const svg = plots[prev.panelIndex] || null;
    const keySpan = svg ? keySpanForSvg(svg, prev.name) : null;
    if (svg && keySpan) {
      figureHover.set(host, {
        source: "key",
        svg,
        panelIndex: prev.panelIndex,
        name: prev.name,
        nodes: null,
      });
      applyVisualHighlight(svg, prev.name, null);
      clearStaleTitleKeys(host, keySpan);
      return;
    }
  }
  figureHover.delete(host);
  clearStaleTitleKeys(host, null);
}

function hideSvgReadout(svg) {
  if (!svg) return;
  hideSvgCrosshairOnly(svg);
  applyVisualHighlight(svg, null, null);
  const host = figureHostOf(svg);
  if (host) {
    const cur = figureHover.get(host);
    if (!cur || cur.svg === svg) {
      figureHover.delete(host);
      clearStaleTitleKeys(host, null);
    }
  } else {
    figureHover.delete(svg);
  }
}

// Hides any active crosshair, dot and curve emphasis inside `container`.
export function clearCrosshair(container) {
  if (!container || !container.querySelectorAll) return;
  for (const svg of container.querySelectorAll("svg.plot")) {
    hideSvgCrosshairOnly(svg);
    applyVisualHighlight(svg, null, null);
    figureHover.delete(svg);
  }
  clearStaleTitleKeys(container, null);
  figureHover.delete(container);
  for (const fig of container.querySelectorAll(".lv-figure"))
    figureHover.delete(fig);
  const root =
    typeof container.getRootNode === "function"
      ? container.getRootNode()
      : null;
  const prev = root && activeByRoot.get(root);
  if (prev && container.contains && container.contains(prev))
    activeByRoot.delete(root);
}

// Updates a plot's crosshair and returns `{text, name, slot, swatch}` when the
// pointer is close to a readout series, or null when off-frame, dragging, over
// an inline key, or away from every curve (keeping the vertical cursor line
// inside the plot area when away from curves).
export function crosshairDetail(event) {
  const target = event.target;
  const root = target && target.getRootNode ? target.getRootNode() : null;
  const keySpan =
    target &&
    typeof target.closest === "function" &&
    target.closest(".ptitle > .pkeys > span[data-series]");
  const keyHost = keySpan && figureHostOf(keySpan);
  const prev = root && activeByRoot.get(root);
  if (keyHost && figureHover.get(keyHost)?.source === "key") {
    if (prev) {
      if (keyHost.contains && keyHost.contains(prev)) {
        hideSvgCrosshairOnly(prev);
      } else {
        hideSvgReadout(prev);
      }
      activeByRoot.delete(root);
    }
    return null;
  }
  const svg = target && target.closest && target.closest("svg.plot");
  if (prev && prev !== svg) {
    hideSvgReadout(prev);
    activeByRoot.delete(root);
  }
  // No readout while a zoom drag is active over its figure (figure.mjs):
  // it would stand over the drag indicator.
  if (svg && svg.closest("[data-dragging]")) {
    hideSvgReadout(svg);
    return null;
  }
  const read = svg && readouts.get(svg);
  if (!read) {
    if (svg) hideSvgReadout(svg);
    return null;
  }
  const box = svg.getBoundingClientRect();
  if (!box.width || !box.height) {
    hideSvgReadout(svg);
    return null;
  }
  const at = (event.clientX - box.left) * (read.W / box.width);
  const atY =
    typeof event.clientY === "number"
      ? (event.clientY - box.top) * (read.H / box.height)
      : null;
  if (
    at < read.frame[0] ||
    at > read.frame[2] ||
    atY === null ||
    atY < read.frame[1] ||
    atY > read.frame[3]
  ) {
    hideSvgReadout(svg);
    return null;
  }
  if (root) activeByRoot.set(root, svg);
  const found = readoutAt(read, at, atY, {
    sx: box.width / read.W,
    sy: box.height / read.H,
  });
  const host = figureHostOf(svg);
  const owner = host || svg;
  if (!found) {
    read.line.setAttribute("x1", at);
    read.line.setAttribute("x2", at);
    read.line.style.display = "block";
    read.dot.style.display = "none";
    applyVisualHighlight(svg, null, null);
    if (host) clearStaleTitleKeys(host, null);
    figureHover.delete(owner);
    return null;
  }
  read.line.setAttribute("x1", found.cx);
  read.line.setAttribute("x2", found.cx);
  read.line.style.display = "block";
  read.dot.setAttribute("class", "chd" + hueClass(found.slot));
  read.dot.setAttribute("cx", found.cx);
  read.dot.setAttribute("cy", found.cy);
  read.dot.style.display = "block";
  const panelIndex = host
    ? Array.from(host.querySelectorAll("svg.plot")).indexOf(svg)
    : 0;
  figureHover.set(owner, {
    source: "crosshair",
    svg,
    panelIndex,
    name: found.name || null,
    nodes: found.entry.nodes,
  });
  const keySpanHot = applyVisualHighlight(
    svg,
    found.name || null,
    found.entry.nodes,
  );
  if (host) clearStaleTitleKeys(host, keySpanHot);
  const label = read.multi && found.name ? found.name + " " : "";
  return {
    text: read.fx(found.p[0]) + ": " + label + read.fy(found.p[1]),
    name: found.name,
    slot: found.slot,
    swatch: read.multi ? PALETTE_CSS[found.slot % PALETTE_SIZE] : "",
  };
}

// A plot's crosshair at the point of its readout's series nearest the
// pointer (`readoutAt`), of the event's plot, the other plots' of its root
// hidden; and its readout, "x: y" (or "x: name y" where a panel reads out
// more than one series) in its axes' units; or none.
export function crosshair(event) {
  const detail = crosshairDetail(event);
  return detail ? detail.text : null;
}

// The readout of a plot, for its tests.
export const readoutOf = (svg) => readouts.get(svg) || null;
