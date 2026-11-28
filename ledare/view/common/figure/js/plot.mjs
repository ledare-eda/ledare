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

// The parts of segment p–q within `box` [left, top, right, bottom], as
// Liang and Barsky clip it: its ends, or null where none is.
function clipped(box, p, q) {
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
  // An end cut at the box's edge stands on it, though rounding of a point
  // far outside, as at a range of adjacent floats, would put it beside.
  const on = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
  const at = (t) => [
    on(p[0] + dx * t, box[0], box[2]),
    on(p[1] + dy * t, box[1], box[3]),
  ];
  return [t0 === 0 ? p : at(t0), t1 === 1 ? q : at(t1)];
}

// The runs of `points`, screen points, within `box`: each segment cut at
// its edges, a run ended where the curve leaves it.
export function clipRun(points, box) {
  const inside = (p) =>
    p[0] >= box[0] && p[0] <= box[2] && p[1] >= box[1] && p[1] <= box[3];
  if (points.every(inside)) return points.length > 1 ? [points] : [];
  const runs = [];
  let run = [];
  for (let i = 1; i < points.length; i++) {
    const part = clipped(box, points[i - 1], points[i]);
    if (!part) {
      if (run.length > 1) runs.push(run);
      run = [];
      continue;
    }
    const last = run[run.length - 1];
    if (!last || last[0] !== part[0][0] || last[1] !== part[0][1]) {
      if (run.length > 1) runs.push(run);
      run = [part[0]];
    }
    // A segment that only touches the box adds no point.
    const end = run[run.length - 1];
    if (end[0] !== part[1][0] || end[1] !== part[1][1]) run.push(part[1]);
    if (part[1] !== points[i]) {
      if (run.length > 1) runs.push(run);
      run = [];
    }
  }
  if (run.length > 1) runs.push(run);
  return runs;
}

// The plots that read out their main curve under the pointer, each its
// scales and points.
const readouts = new WeakMap();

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
// layout `{width, height, left}` (`width` defaults to `WIDTH`), and
// optional `tear` (`{left, right, top, bottom}`, each `{torn, note}` for
// edges data continues past).
export function panelSvg(panel, x, y, layout, tear = null) {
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
  const curves = series.filter((s) => s.kind === "curve");
  const highlighted = [];
  // The faint family's shade by how many it is (`familyShade`): of many,
  // its curves in a group whose opacity caps what they add up to.
  const shade = familyShade(curves.filter((c) => c.role === "faint").length);
  const family = shade
    ? add(el("svg:g", { class: "famg", opacity: shade.group }))
    : null;
  for (const curve of curves) {
    const cls = CURVE_CLASS[curve.role] || "cor";
    let run = [];
    const flush = () => {
      for (const part of clipRun(run, frame)) {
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
        if (curve.role === "chosen") highlighted.push(part);
      }
      run = [];
    };
    for (let i = 0; i < curve.x.length; i++) {
      const p = [curve.x[i], curve.y[i]];
      if (!placeable(p)) {
        flush();
        continue;
      }
      run.push([X(p[0]), Y(p[1])]);
    }
    flush();
  }
  // Each discrete points series (with x and y arrays and a role), drawn
  // without connecting segments: faint family shaded as curves are, other
  // check hollow, chosen solid in its series mark shape and hue, and kept
  // in `highlighted` so labels avoid its points.
  const isDiscrete = (s) => s.kind === "points" && Array.isArray(s.x);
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
    const hue = s.role === "chosen" && mark % 3 > 0 ? " s" + (mark % 3) : "";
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
      if (s.role === "chosen")
        highlighted.push([
          [cx - 3.5, cy - 3.5],
          [cx + 3.5, cy + 3.5],
        ]);
    }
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
    const chosenRing = k.ring && k.role === "chosen";
    add(
      el("svg:circle", {
        class: chosenRing ? "mk ring pick" : k.ring ? "mk ring" : "mk",
        cx: X(k.x),
        cy: Y(k.y),
        r: chosenRing ? 6.5 : k.ring ? 6 : 4.5,
      }),
    );
    if (k.label)
      labels.push({
        kind: "m",
        x: X(k.x),
        y: Y(k.y),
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
  const readable = series.filter(
    (s) => (s.kind === "curve" || isDiscrete(s)) && s.readout,
  );
  if (readable.length) {
    add(el("svg:line", { class: "ch", y1: m.t, y2: m.t + ph }));
    add(el("svg:circle", { class: "chd", r: 4 }));
    // Each readout series's runs of placeable samples, each sample's values
    // and place; discrete series never interpolate between samples.
    const entries = readable.map((read) => {
      const runs = [];
      let run = [];
      for (let i = 0; i <= read.x.length; i++) {
        const p = [read.x[i], read.y[i]];
        if (i < read.x.length && placeable(p)) {
          const at = [X(p[0]), Y(p[1])];
          run.push({ p, at, shown: onX(p[0]) && onY(p[1]) });
        } else {
          if (run.length) runs.push(run);
          run = [];
        }
      }
      return { runs, discrete: isDiscrete(read), name: read.name || "" };
    });
    readouts.set(svg, {
      W,
      H,
      frame,
      X,
      Y,
      runs: entries[0].runs,
      entries,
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

// What a plot's crosshair reads out at `at`, a place across its plot area
// in its viewBox's units (and optionally `atY` down it to break ties at one
// x): of a segment of a continuous curve that spans `at` with both its
// samples out of view, as zoomed in between them, the curve's own value
// there, where that is in view; else the sample in view nearest across
// among all readout series; `{p: [x, y], cx, cy, name}`, or null.
export function readoutAt(read, at, atY = null) {
  const [left, top, right, bottom] = read.frame;
  const entries = read.entries || [
    { runs: read.runs, discrete: false, name: "" },
  ];
  // Of a segment out of view up the axis, nothing: another run of the
  // curve may be in view at the same place. Discrete points never
  // interpolate between samples.
  for (const entry of entries) {
    if (entry.discrete) continue;
    for (const run of entry.runs)
      for (let i = 1; i < run.length; i++) {
        const a = run[i - 1];
        const b = run[i];
        if (a.shown || b.shown) continue;
        const lo = Math.min(a.at[0], b.at[0]);
        const hi = Math.max(a.at[0], b.at[0]);
        if (!(at >= lo && at <= hi) || hi === lo) continue;
        const u = (at - a.at[0]) / (b.at[0] - a.at[0]);
        const cy = a.at[1] + (b.at[1] - a.at[1]) * u;
        if (cy < top || cy > bottom) continue;
        return { p: read.between(a.p, b.p, u), cx: at, cy, name: entry.name };
      }
  }
  let best = null;
  let bestName = "";
  let bestDiscrete = false;
  let bestDx = Infinity;
  let bestDy = Infinity;
  for (const entry of entries)
    for (const run of entry.runs)
      for (const s of run) {
        if (!s.shown) continue;
        const dx = Math.abs(s.at[0] - at);
        const dy = atY === null ? 0 : Math.abs(s.at[1] - atY);
        const tieBreak = entry.discrete && bestDiscrete && atY !== null;
        if (
          !best ||
          dx < bestDx - (tieBreak ? 1e-6 : 0) ||
          (tieBreak && Math.abs(dx - bestDx) <= 1e-6 && dy < bestDy)
        ) {
          best = s;
          bestName = entry.name;
          bestDiscrete = entry.discrete;
          bestDx = dx;
          bestDy = dy;
        }
      }
  if (!best || !(at >= left && at <= right)) return null;
  return { p: best.p, cx: best.at[0], cy: best.at[1], name: bestName };
}

// A plot's crosshair at the point of its readout's series nearest the
// pointer (`readoutAt`), of the event's plot, the other plots' of its root
// hidden; and its readout, "x: y" (or "x: name y" where a panel reads out
// more than one series) in its axes' units; or none.
export function crosshair(event) {
  const target = event.target;
  const root = target && target.getRootNode ? target.getRootNode() : null;
  if (root && root.querySelectorAll)
    for (const node of root.querySelectorAll(".plot .ch, .plot .chd"))
      node.style.display = "none";
  const svg = target && target.closest && target.closest("svg.plot");
  // No readout while a zoom's rectangle is dragged over its figure
  // (figure.mjs): it would stand over the rectangle.
  if (svg && svg.closest("[data-dragging]")) return null;
  const read = svg && readouts.get(svg);
  if (!read) return null;
  const box = svg.getBoundingClientRect();
  if (!box.width) return null;
  const at = ((event.clientX - box.left) / box.width) * read.W;
  if (at < read.frame[0] || at > read.frame[2]) return null;
  const atY =
    box.height && typeof event.clientY === "number"
      ? ((event.clientY - box.top) / box.height) * read.H
      : null;
  const found = readoutAt(read, at, atY);
  if (!found) return null;
  const line = svg.querySelector(".ch");
  const dot = svg.querySelector(".chd");
  line.setAttribute("x1", found.cx);
  line.setAttribute("x2", found.cx);
  line.style.display = "block";
  dot.setAttribute("cx", found.cx);
  dot.setAttribute("cy", found.cy);
  dot.style.display = "block";
  const label = read.entries.length > 1 && found.name ? found.name + " " : "";
  return read.fx(found.p[0]) + ": " + label + read.fy(found.p[1]);
}

// The readout of a plot, for its tests.
export const readoutOf = (svg) => readouts.get(svg) || null;
