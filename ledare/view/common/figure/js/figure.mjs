// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// A figure drawn from its description, which is plain data: what JSON can
// hold, no function, element or closure, so that a view of any language
// can write one, and the renderer alone decides how it looks: its layout,
// its ticks, where its labels go, its stacked panels and their shared x
// axis, its legend row and caption, its crosshair and its readout, and how
// it is drawn again at another visible range (`redraw`).
//
// The description:
//
//   {
//     x: Axis,                // one x axis that every panel shares, stated
//                             // once, its labels and title under the last
//                             // panel alone; else each panel has its own
//     left: number,           // the room at the panels' left for their y
//                             // labels, one for every panel, so that they
//                             // share one plot frame; else 52. A hint:
//                             // the view knows its longest labels and
//                             // aligns its figures by it
//     panels: [Panel, ...],   // stacked top to bottom
//     notes: [string],        // sentences under the panels
//     legend: {               // a row of swatches under them, or null
//       title: string,        // its whole words, on hover
//       entries: [{swatch: "chosen" | "other" | "faint", text}],
//     },
//     caption: {text, open},  // how the figure is read, behind a
//                             // disclosure at the legend row's end; `open`
//                             // the state it is first drawn in, the
//                             // reader's kept after that
//   }
//   Panel = {
//     title: string,          // a line above it
//     height: number,         // its base height at `WIDTH`, in CSS pixels
//                             // (SVG user units); else 210 alone, of several
//                             // stacked 142, 118 of one whose x labels the
//                             // last shows; grows with width via `panelHeight`
//                             // unless `fixedHeight` is set
//     fixedHeight: bool,      // keep `height` fixed regardless of width (for
//                             // content-sized panels such as row lists)
//     x: Axis,                // its own, where the figure states none
//     y: Axis,
//     series: [Series],
//     markers: [{x, y, label, below, ring, role}],
//                             // ring: focus ring round a drawn point;
//                             // role "chosen" draws an accent selection ring
//     lines: [Line],          // across it (axis "y") or up it ("x")
//     rowLabels: [{y, text}], // a label at the left of each row
//   }
//   Axis = {
//     label: string,          // the quantity, which tells two axes apart
//     unit: string,           // its values' unit (below)
//     log: bool,
//     title: string,          // drawn: under the plot at its right of x,
//                             // above it at its left of y; none where empty
//     domain: [lo, hi],       // the axis runs from its first end to its
//                             // second, so [hi, lo] turns it round; else
//                             // from the data: of x their extent, of
//                             // y their extent padded (`fitted`); of a log
//                             // axis their positive values alone, and a
//                             // given domain that it can't place ignored
//     open: [lo, hi],         // optional opening range in the axis's unit:
//                             // when narrower than the panel's unpadded
//                             // whole range on that axis, the figure opens
//                             // zoomed to it with a title-row toggle chip
//                             // and tears edges that data or own limits pass
//     extent: "all" | "chosen", // which data a domain from them spans:
//                             // everything drawn along the axis (else),
//                             // or the chosen curves alone
//     headroom: number,       // of a linear y from the data, its share
//                             // added above, for a marker's label
//     pad: number,            // of a linear x from the data, its share
//                             // added either side, for discrete points
//     include: [number],      // values that a domain from the data spans
//                             // though nothing is drawn at them
//     ticks: {count, style: "engineering" | "number"}
//          | [[value, label]],// given ones, of those within the domain
//     thinTicks: bool,        // of x: skip colliding tick labels (they
//                             // reappear on zoom); else draw every label
//     readoutTicks: bool,     // of x: the crosshair reads a matching given
//                             // tick's label out; else formats in unit
//   }
//   Series = {kind: "curve", role, name, x: [number], y: [number], readout}
//          | {kind: "points", role, name, x: [number], y: [number], readout,
//             mark, data: {key: [value]}}
//          | {kind: "points", points: [{x, y, size, tip, on, chosen,
//                                       failing, data: {key: value}}]}
//          | {kind: "bars", bars: [{x0, x1, n, tip}]}
//     role: "chosen" (the emphasized one, which labels keep clear of),
//           "faint" (a family, shaded together where they are many),
//           "other" (dashed line or hollow point: the same at another stage)
//           or "plain";
//     readout: whether the crosshair reads this series out;
//     mark: optional index (0 circle, 1 diamond, 2 square) distinguishing
//           named discrete series on one panel;
//     data: optional map of `data-<key>` attribute values parallel to `x`,
//           making each point clickable and each agreeing column clickable
//           even where it has no finite y to plot.
//   Line = {axis: "x" | "y", at, role: "limit" | "sibling" | "ref" |
//           "bound", label, forbidden: "lower" | "upper" | null,
//           left, right, below}  // where its label prefers to stand
//
// A gap is null: a curve's value that is null, or anything but a finite
// number (NaN too, which JSON writes as null), or not positive on a log
// axis, breaks the curve there; nothing else is drawn of it, no domain
// spans it, and the crosshair doesn't read it out. A domain of no width is
// widened about its value.
//
// Units: a value is in its axis's unit, written as the reader reads it
// ("V", "mV", "µA", "Hz", "dB", "°", "°C", "µm²", "V/s"). Engineering
// ticks and the readout write a unit's own prefix anew for their size
// (0.001 mV is "1 µV", never "1 mmV"; a unit with a power, "µm²", keeps
// its own); a ratio, unit "1" or none, is its number alone, never "1 1";
// dB and degrees take no prefix. Labels, titles and tips are the view's
// own text, drawn as given. A point's or a bar's `tip` becomes its
// `data-tip`, and each of a point's `data` its `data-<key>`: attributes
// that the view hosting the figure gives a meaning, a hover text, a click.
//
// A figure's state is its host's, the element that `figure` returns, as
// its property `ledareFigure`: its description, its visible range and
// whether its caption is open, plain data, so that a script of another
// bundle can draw the host again through a renderer of its own. A view
// changes it through the renderer alone (`update`, `redraw`), never by
// swapping the host's children, so that the description and what is drawn
// can't part. What a host may rely on of its hover: drawn again under a
// pointer resting over it, a figure dispatches a bubbling, composed
// `mousemove` at the pointer's place to the element of it under the
// pointer, so that the host's own hover handler takes its readout anew; in
// the frame after the drawing, at most once a frame, never within the
// drawing nor of a drawing that the handling of that event caused, and only
// while the pointer is over the figure, which is in the document and
// shown. A range narrower than the data cuts curves, bars and bands
// to the plot area, leaves out markers, points, lines and labels outside
// it, and takes its ticks anew. A host whose panels may grow with width
// puts no vertical scroller around the figure that does not reserve its
// gutter (`scrollbar-gutter: stable`).
//
// Its reader zooms it, in every view that draws it, as the schematic and
// layout views zoom: Ctrl or ⌘ and the wheel, or a trackpad's pinch, about
// the point under the pointer on both axes; a drag over a plot area (mostly
// horizontal for x alone, mostly vertical for y alone, diagonal for both);
// a double-click all the way out. A zoomed panel pans by native scrolling:
// its wrapper scrolls over a surface of the zoomed size, its plot pinned in
// view and drawn again from the scroll position, so that a trackpad's pan
// keeps its inertia, stops at the data's edges and goes on to the page from
// there; at its domains a panel is no scroller at all. Panels on a shared x
// axis zoom and pan across together, each its own up. The range arithmetic
// is range.mjs's.

import { el } from "../../js/dom.mjs";
import { eng, num, withUnit } from "../../js/format.mjs";
import { wheelZoomFactor } from "../../js/viewport.mjs";
import {
  WIDTH,
  axisTicks,
  clearCrosshair,
  clearKeyHighlight,
  crosshair,
  crosshairDetail,
  fitted,
  frameOf,
  isValue,
  panelHeight,
  panelKeyEntries,
  panelSvg,
  panelWidth,
  seriesColors,
  setKeyHighlight,
  spanOf,
  syncHoverAfterRedraw,
  yAxisTicks,
} from "./plot.mjs";
import {
  DRAG_SLOP,
  MAX_OPEN_ZOOM,
  WHOLE,
  dragMode,
  enclosed,
  isWhole,
  leastWidth,
  rangeOfWindow,
  sameWindow,
  scrollOf,
  scrolls,
  valueAt,
  windowAtScroll,
  windowOf,
  zoomed,
} from "./range.mjs";

export { WIDTH, crosshair, crosshairDetail, panelHeight, seriesColors };

// The class of a figure's host, under which the figures' rules apply.
export const HOST = "lv-figure";

// A host's state, `{description, range, open}`, by its element.
const stateOf = (node) => (node && node.ledareFigure) || null;

// What the renderer keeps of a host's state for itself, which is no plain
// data: its axes at their domains, its last measured width and size
// observation, whether it is zoomed, and whether a drag's click is to reach
// no one.
const kept = new WeakMap();
const ownOf = (state) => {
  if (!kept.has(state)) kept.set(state, {});
  return kept.get(state);
};

// Every value that `panel` draws along `axis`, "x" or "y", and the ones
// that `of`, the axis's description, includes: of every series, or of the
// chosen curves alone where its extent says so. `logs` says which of the
// panel's axes, `{x, y}`, are logarithmic: a sample that its scales can't
// place isn't drawn, and counts to neither axis.
function valuesAlong(panel, axis, of, logs) {
  const found = [];
  const chosen = of.extent === "chosen";
  const drawn = (x, y) =>
    isValue(x) && isValue(y) && (!logs.x || x > 0) && (!logs.y || y > 0);
  for (const s of panel.series || []) {
    if (s.kind === "curve" || (s.kind === "points" && Array.isArray(s.x))) {
      if (!chosen || s.role === "chosen") {
        const xs = s.x || [];
        const ys = s.y || [];
        for (let i = 0; i < xs.length; i++)
          if (drawn(xs[i], ys[i])) found.push(axis === "x" ? xs[i] : ys[i]);
      }
    } else if (chosen) continue;
    else if (s.kind === "points") {
      // forEach, as it skips an array's holes.
      (s.points || []).forEach((p) => {
        if (drawn(p.x, p.y)) found.push(p[axis]);
      });
    } else if (s.kind === "bars") {
      (s.bars || []).forEach((b) => {
        if (axis === "x") found.push(b.x0, b.x1);
        else found.push(0, b.n);
      });
    }
  }
  if (!chosen) {
    for (const m of panel.markers || []) found.push(m[axis]);
    for (const l of panel.lines || []) if (l.axis === axis) found.push(l.at);
    for (const r of axis === "y" ? panel.rowLabels || [] : []) found.push(r.y);
  }
  for (const v of of.include || []) found.push(v);
  return found;
}

// `dom`, where an axis of scale `log` can place it: both ends values, of a
// log axis positive; else null. Its ends in either order: an axis runs
// from its first to its second, rows listed downwards as well as values
// growing upwards.
function usable(dom, log) {
  return Array.isArray(dom) &&
    dom.length === 2 &&
    dom.every(isValue) &&
    (!log || (dom[0] > 0 && dom[1] > 0))
    ? dom
    : null;
}

// A domain of no width on its scale widened, as a scale needs: of a log
// axis halved and doubled, of a linear one a tenth of its value, or 0.1,
// either side; turned round still where it was, as of a range of adjacent
// floats on an axis turned round.
export function opened(dom, log) {
  const t = log ? Math.log10 : (v) => v;
  if (t(dom[1]) - t(dom[0]) !== 0) return dom;
  const turned = dom[0] > dom[1];
  if (log) return turned ? [dom[0] * 2, dom[1] / 2] : [dom[0] / 2, dom[1] * 2];
  const a = Math.abs(dom[0]) * 0.1 || 0.1;
  return turned ? [dom[0] + a, dom[1] - a] : [dom[0] - a, dom[1] + a];
}

// The y domain of a panel from what it draws, padded, with its headroom.
function yFitted(panel, axis, logs) {
  const dom = fitted(valuesAlong(panel, "y", axis, logs), !!axis.log);
  if (!axis.log && axis.headroom) dom[1] += (dom[1] - dom[0]) * axis.headroom;
  return dom;
}

// What each panel of `description` is drawn over, at `range`, its visible
// range where it is narrower than the domains: `{x: [lo, hi], panels:
// [{x: [lo, hi], y: [lo, hi]}]}`, `x` of the shared axis, a panel's `x` of
// its own; of each panel its axes' domains, their ticks, whether its x
// labels are hidden, and its layout (for `width`, else `WIDTH`).
export function resolve(description, range = {}, width = WIDTH) {
  const panels = description.panels || [];
  const last = panels.length - 1;
  const shared = description.x || null;
  const within = (k) => (range.panels || [])[k] || {};
  const axisOf = (panel) => shared || panel.x || {};
  const fallback = (log) => (log ? [1, 10] : [0, 1]);
  const xSpan = (values, axis) => {
    const span = spanOf(values, !!axis.log);
    if (!span || axis.log || !axis.pad) return span;
    const pad = (span[1] - span[0]) * axis.pad;
    return pad > 0 ? [span[0] - pad, span[1] + pad] : span;
  };
  // Of the shared axis, one domain of every panel's data.
  const sharedDom = shared
    ? opened(
        usable(range.x, !!shared.log) ||
          usable(shared.domain, !!shared.log) ||
          xSpan(
            panels.flatMap((p) =>
              valuesAlong(p, "x", shared, {
                x: !!shared.log,
                y: !!(p.y || {}).log,
              }),
            ),
            shared,
          ) ||
          fallback(!!shared.log),
        !!shared.log,
      )
    : null;
  const left = description.left || 52;
  const resolvedWidth = panelWidth(width);
  return panels.map((panel, k) => {
    const xAxis = axisOf(panel);
    const yAxis = panel.y || {};
    const xlog = !!xAxis.log;
    const ylog = !!yAxis.log;
    const xdom =
      sharedDom ||
      opened(
        usable(within(k).x, xlog) ||
          usable(xAxis.domain, xlog) ||
          xSpan(valuesAlong(panel, "x", xAxis, { x: xlog, y: ylog }), xAxis) ||
          fallback(xlog),
        xlog,
      );
    const ydom = opened(
      usable(within(k).y, ylog) ||
        usable(yAxis.domain, ylog) ||
        yFitted(panel, yAxis, { x: xlog, y: ylog }),
      ylog,
    );
    const hide = !!shared && k < last;
    const baseHeight =
      panel.height || (panels.length > 1 ? (hide ? 118 : 142) : 210);
    const height = panel.fixedHeight
      ? baseHeight
      : panelHeight(baseHeight, resolvedWidth);
    const layout = { width: resolvedWidth, height, left };
    return {
      x: {
        dom: xdom,
        log: xlog,
        unit: xAxis.unit || "",
        title: xAxis.title || "",
        hide,
        ticks: axisTicks(xAxis, xdom),
        thinTicks: !!xAxis.thinTicks,
        readoutTicks: !!xAxis.readoutTicks,
      },
      y: {
        dom: ydom,
        log: ylog,
        unit: yAxis.unit || "",
        title: yAxis.title || "",
        ticks: yAxisTicks(yAxis, ydom, baseHeight, height, hide),
      },
      layout,
    };
  });
}

// What a figure's curves are, a row of swatches: `legend`'s entries.
const SWATCH = { chosen: "m", other: "d", faint: "f" };
function legendOf(legend) {
  if (!legend || !legend.entries || !legend.entries.length) return null;
  return el(
    "span",
    { class: "clegend", title: legend.title || null },
    legend.entries.map((e) =>
      el("span", {}, el("i", { class: SWATCH[e.swatch] || "m" }), e.text),
    ),
  );
}

// The legend row, and how the figure is read behind a small disclosure at
// its end, open where `open`.
function legendRow(description, open) {
  const legend = legendOf(description.legend);
  const caption = description.caption || {};
  if (!caption.text) return legend;
  return el(
    "details",
    { class: "howread", open: open ? "" : null },
    el(
      "summary",
      {},
      legend || el("span", { class: "clegend" }),
      el("span", { class: "hr" }, "how this is read"),
    ),
    el("div", { class: "fcap" }, caption.text),
  );
}

// Distinct named chosen series on a panel (continuous curves and discrete
// points), for its title's inline key when two or more share one axis.
function panelSeriesKeys(panel, colors = null) {
  const entries = panelKeyEntries(panel, colors);
  if (entries.length < 2) return null;
  return el(
    "span",
    { class: "pkeys" },
    entries.map((info) => {
      const slotCls = info.slot > 0 ? " s" + info.slot : "";
      const swatchCls =
        info.kind === "points"
          ? "sp" + (info.mark % 3) + slotCls
          : "ln" + slotCls;
      return el(
        "span",
        { "data-series": info.name },
        el("i", { class: swatchCls, "aria-hidden": "true" }),
        info.name,
      );
    }),
  );
}

// The host's content-box width in whole CSS pixels, or 0 when detached or
// not laid out.
function measuredWidth(host, entry = null) {
  if (!host || !host.isConnected) return 0;
  if (entry && entry.contentRect && isValue(entry.contentRect.width)) {
    const w = Math.round(entry.contentRect.width);
    return w > 0 ? w : 0;
  }
  const win = host.ownerDocument && host.ownerDocument.defaultView;
  const style =
    win && typeof win.getComputedStyle === "function"
      ? win.getComputedStyle(host)
      : null;
  const px = (name) => (style ? parseFloat(style[name]) || 0 : 0);
  const pad = px("paddingLeft") + px("paddingRight");
  const rect =
    typeof host.getBoundingClientRect === "function"
      ? host.getBoundingClientRect()
      : null;
  if (rect && isValue(rect.width) && rect.width > 0) {
    const border = px("borderLeftWidth") + px("borderRightWidth");
    const w = Math.round(rect.width - pad - border);
    return w > 0 ? w : 0;
  }
  if (isValue(host.clientWidth) && host.clientWidth > 0) {
    const w = Math.round(host.clientWidth - pad);
    return w > 0 ? w : 0;
  }
  return 0;
}

// The width at which `state`'s panels are drawn: its last measured positive
// width, else the default `WIDTH`.
function widthOf(state) {
  const w = ownOf(state).width;
  return isValue(w) && w > 0 ? w : WIDTH;
}

// Tolerance in normalized axis coordinates so floating-point round-trips on a
// boundary never trigger a false torn edge.
const EDGE_EPS = 1e-6;

// Position of `v` along `dom` (in decades for a log axis): 0 at `dom[0]`,
// 1 at `dom[1]`, negative beyond the low/left edge and > 1 beyond high/right.
function axisScalePos(dom, log, v) {
  const t = log ? Math.log10 : (u) => u;
  const a = t(dom[0]);
  return (t(v) - a) / (t(dom[1]) - a);
}

// Drawn data values of `panel` along `axis` ("x" or "y"): curves, discrete and
// scatter points, bars, markers, and row labels on y.
function panelDataAlong(panel, axis, logs) {
  const found = [];
  const drawn = (x, y) =>
    isValue(x) && isValue(y) && (!logs.x || x > 0) && (!logs.y || y > 0);
  for (const s of panel.series || []) {
    if (s.kind === "curve" || (s.kind === "points" && Array.isArray(s.x))) {
      const xs = s.x || [];
      const ys = s.y || [];
      for (let i = 0; i < xs.length; i++)
        if (drawn(xs[i], ys[i])) found.push(axis === "x" ? xs[i] : ys[i]);
    } else if (s.kind === "points") {
      (s.points || []).forEach((p) => {
        if (drawn(p.x, p.y)) found.push(p[axis]);
      });
    } else if (s.kind === "bars") {
      (s.bars || []).forEach((b) => {
        if (![b.x0, b.x1, b.n].every(isValue)) return;
        if (axis === "x") {
          if (!logs.x || (b.x0 > 0 && b.x1 > 0)) found.push(b.x0, b.x1);
        } else if (!logs.y || b.n > 0) {
          if (!logs.y) found.push(0);
          found.push(b.n);
        }
      });
    }
  }
  for (const m of panel.markers || []) if (drawn(m.x, m.y)) found.push(m[axis]);
  if (axis === "y")
    for (const r of panel.rowLabels || [])
      if (isValue(r.y) && (!logs.y || r.y > 0)) found.push(r.y);
  return found;
}

// Own limit lines of `panel` on `axis` that its scale can place.
function ownLimitsAlong(panel, axis, log) {
  const found = [];
  for (const l of panel.lines || []) {
    if (
      l.role === "limit" &&
      l.axis === axis &&
      isValue(l.at) &&
      (!log || l.at > 0)
    )
      found.push(l);
  }
  return found;
}

// Which side of `dom` (in axis data units on its scale) `v` lies beyond, or
// null when inside `[0, 1]` within `EDGE_EPS` float rounding. Used by both
// `hasBeyond` and `edgeTear` with no pixel threshold.
function beyondSide(dom, log, v) {
  const u = axisScalePos(dom, log, v);
  if (u < -EDGE_EPS) return "low";
  if (u > 1 + EDGE_EPS) return "high";
  return null;
}

// Whether anything of `panels` along `axisName` lies outside `dom` on its
// scale: a drawn datum or an own limit, or what else makes the whole range
// (an explicit `domain`, else any placeable value of `valuesAlong`: markers,
// lines of any role, row labels, and `include`).
function hasBeyond(panels, axisName, givenAxis, dom, log, sharedX) {
  const explicit = usable(givenAxis.domain, log);
  if (
    explicit &&
    (beyondSide(dom, log, explicit[0]) !== null ||
      beyondSide(dom, log, explicit[1]) !== null)
  )
    return true;
  for (const p of panels) {
    const logs = {
      x: !!(sharedX || p.x || {}).log,
      y: !!(p.y || {}).log,
    };
    for (const v of panelDataAlong(p, axisName, logs))
      if (beyondSide(dom, log, v)) return true;
    for (const l of ownLimitsAlong(p, axisName, log))
      if (beyondSide(dom, log, l.at)) return true;
    if (explicit) continue;
    for (const v of valuesAlong(p, axisName, givenAxis, logs))
      if (isValue(v) && (!log || v > 0) && beyondSide(dom, log, v)) return true;
  }
  return false;
}

// Opening window for `givenAxis.open` on `wholeAxis`: widened to at least
// `leastWidth(wholeAxis, givenAxis.ticks, MAX_OPEN_ZOOM)` centred on the
// opening so it stays inside scroll-surface limits and shows two of the axis's
// given ticks where it has two; null when absent, invalid, whole, or
// containing everything that determines the whole range along `axisName`.
function openWindowOf(panels, axisName, wholeAxis, givenAxis, sharedX) {
  const openRange = givenAxis.open;
  if (!usable(openRange, wholeAxis.log) || openRange[0] === openRange[1])
    return null;
  let w = windowOf(wholeAxis, openRange);
  const minW = leastWidth(wholeAxis, givenAxis.ticks, MAX_OPEN_ZOOM);
  if (w[1] - w[0] < minW) w = enclosed(WHOLE, w[0], w[1], minW);
  if (isWhole(w)) return null;
  const vis = [valueAt(wholeAxis, w[0]), valueAt(wholeAxis, w[1])];
  return hasBeyond(panels, axisName, givenAxis, vis, wholeAxis.log, sharedX)
    ? w
    : null;
}

// Format a data extreme or unlabelled line coordinate as `axis` formats values.
function formatExtreme(axis, panels, axisName, value) {
  if (Array.isArray(axis.ticks)) {
    // The labelled tick nearest `value`, where one stands at it.
    let hit = null;
    for (const tick of axis.ticks) {
      if (!tick) continue;
      const [tv, label] = tick;
      if (label === undefined || label === null || label === "") continue;
      const off = Math.abs(tv - value);
      if (!(off <= 1e-9 * Math.max(Math.abs(tv), Math.abs(value)))) continue;
      if (!hit || off < Math.abs(hit[0] - value)) hit = tick;
    }
    if (hit) return String(hit[1]);
  }
  if (axisName === "y" && panels.length === 1) {
    const hit = (panels[0].rowLabels || []).find(
      (r) => Math.abs(r.y - value) <= 1e-9 && r.text,
    );
    if (hit) return String(hit.text);
  }
  if ((axis.ticks || {}).style === "number")
    return axis.unit ? withUnit(num(value), axis.unit) : num(value);
  return eng(value, axis.unit || "");
}

const EDGE_ORDER = ["bottom", "top", "left", "right"];
// Maximum number of off-panel sibling/reference lines named per edge in a
// chip's tooltip and accessible name before collapsing the rest to a count.
const MAX_BEYOND_LINES = 3;

function edgeArrow(edge, body) {
  return edge === "bottom"
    ? "\u2193 " + body
    : edge === "top"
      ? "\u2191 " + body
      : edge === "left"
        ? "\u2190 " + body
        : body + " \u2192";
}

// Off-panel data extremes and own limits beyond either end of `drawnAxis`
// across `panels`: `{low, high}`, each `{torn: true, note, shortNote}` or null.
function edgeTear(panels, axisName, givenAxis, drawnAxis, wholeDom, sharedX) {
  let lowU = 0;
  let lowVal = null;
  let highU = 1;
  let highVal = null;
  const lowLimits = [];
  const highLimits = [];
  const pushUnique = (list, text) => {
    if (text && !list.includes(text)) list.push(text);
  };
  const zeroTol = drawnAxis.log
    ? 0
    : Math.abs(wholeDom[1] - wholeDom[0]) * 1e-12;
  const snapZero = (v) => (zeroTol > 0 && Math.abs(v) < zeroTol ? 0 : v);
  for (const p of panels) {
    const logs = {
      x: !!(sharedX || p.x || {}).log,
      y: !!(p.y || {}).log,
    };
    for (const v of panelDataAlong(p, axisName, logs)) {
      const side = beyondSide(drawnAxis.dom, drawnAxis.log, v);
      if (!side) continue;
      const u = axisScalePos(drawnAxis.dom, drawnAxis.log, v);
      if (side === "low" && (lowVal === null || u < lowU)) {
        lowU = u;
        lowVal = v;
      } else if (side === "high" && (highVal === null || u > highU)) {
        highU = u;
        highVal = v;
      }
    }
    for (const l of ownLimitsAlong(p, axisName, drawnAxis.log)) {
      const side = beyondSide(drawnAxis.dom, drawnAxis.log, l.at);
      if (!side) continue;
      const text =
        l.label || "limit " + formatExtreme(givenAxis, panels, axisName, l.at);
      if (side === "low") pushUnique(lowLimits, text);
      else pushUnique(highLimits, text);
    }
  }
  const make = (edge, val, limits) => {
    if (val === null && !limits.length) return null;
    const extreme =
      val !== null
        ? "continues to " +
          formatExtreme(givenAxis, panels, axisName, snapZero(val))
        : "";
    const parts = extreme ? [extreme, ...limits] : limits;
    return {
      torn: true,
      note: edgeArrow(edge, parts.join(", ")),
      shortNote: extreme && limits.length ? edgeArrow(edge, extreme) : "",
    };
  };
  return {
    low: make(axisName === "x" ? "left" : "bottom", lowVal, lowLimits),
    high: make(axisName === "x" ? "right" : "top", highVal, highLimits),
  };
}

// Off-panel sibling limits, reference lines and bounds beyond either end of
// `drawnAxis` across `panels`: `{low, high}`, each a formatted edge clause or
// "". Siblings precede references and bounds; repeated copies of the same line
// (coordinate and label) deduplicate, while distinct coordinates sharing a
// label stay separate; at most `MAX_BEYOND_LINES` entries are named per edge,
// followed by "and N more".
function edgeBeyondLines(panels, axisName, givenAxis, drawnAxis) {
  const lowSib = [];
  const lowRef = [];
  const highSib = [];
  const highRef = [];
  for (const p of panels) {
    for (const l of p.lines || []) {
      if (
        l.role === "limit" ||
        l.axis !== axisName ||
        !isValue(l.at) ||
        (drawnAxis.log && !(l.at > 0))
      )
        continue;
      const side = beyondSide(drawnAxis.dom, drawnAxis.log, l.at);
      if (!side) continue;
      const raw = typeof l.label === "string" ? l.label.trim() : "";
      const text = raw || formatExtreme(givenAxis, panels, axisName, l.at);
      if (!text) continue;
      const entry = { key: (l.at === 0 ? 0 : l.at) + "\0" + text, text };
      const isSib = l.role === "sibling";
      if (side === "low") (isSib ? lowSib : lowRef).push(entry);
      else (isSib ? highSib : highRef).push(entry);
    }
  }
  const format = (edge, sibs, refs) => {
    const seen = new Set();
    const items = [];
    for (const entry of [...sibs, ...refs]) {
      if (seen.has(entry.key)) continue;
      seen.add(entry.key);
      items.push(entry.text);
    }
    if (!items.length) return "";
    const body =
      items.length > MAX_BEYOND_LINES
        ? [
            ...items.slice(0, MAX_BEYOND_LINES),
            "and " + (items.length - MAX_BEYOND_LINES) + " more",
          ].join(", ")
        : items.join(", ");
    return edgeArrow(edge, body);
  };
  return {
    low: format(axisName === "x" ? "left" : "bottom", lowSib, lowRef),
    high: format(axisName === "x" ? "right" : "top", highSib, highRef),
  };
}

// Per-panel off-panel sibling, reference and bound clauses for `state` at
// `drawn`: null on any panel with none. On a shared x axis, left and right
// clauses speak for every panel along x, matching `tearsOf`.
function beyondOf(state, drawn, windows) {
  const panels = state.description.panels || [];
  const shared = state.description.x || null;
  let sharedX = null;
  if (shared && panels.length && !isWhole(windows[0].x))
    sharedX = edgeBeyondLines(panels, "x", shared, drawn[0].x);
  return panels.map((panel, k) => {
    const d = drawn[k];
    const w = windows[k];
    const xBeyond = shared
      ? sharedX
      : !isWhole(w.x)
        ? edgeBeyondLines([panel], "x", panel.x || {}, d.x)
        : null;
    const yBeyond = !isWhole(w.y)
      ? edgeBeyondLines([panel], "y", panel.y || {}, d.y)
      : null;
    const beyond = {};
    if (xBeyond && xBeyond.low) beyond.left = xBeyond.low;
    if (xBeyond && xBeyond.high) beyond.right = xBeyond.high;
    if (yBeyond && yBeyond.low) beyond.bottom = yBeyond.low;
    if (yBeyond && yBeyond.high) beyond.top = yBeyond.high;
    return Object.keys(beyond).length ? beyond : null;
  });
}

// Per-panel torn-edge descriptors for `state` at `drawn`: null on any panel
// with no torn edges. On a shared x axis, left/right tears appear on every
// panel and the x note once, on the last panel; every torn edge still carries
// its full `summary` so the chip always explains all tears.
function tearsOf(state, drawn, windows, axes) {
  const panels = state.description.panels || [];
  const shared = state.description.x || null;
  const last = panels.length - 1;
  let sharedX = null;
  if (shared && panels.length && !isWhole(windows[0].x))
    sharedX = edgeTear(panels, "x", shared, drawn[0].x, axes[0].x.dom, shared);
  return panels.map((panel, k) => {
    const d = drawn[k];
    const w = windows[k];
    const xTear = shared
      ? sharedX
      : !isWhole(w.x)
        ? edgeTear([panel], "x", panel.x || {}, d.x, axes[k].x.dom, null)
        : null;
    const yTear = !isWhole(w.y)
      ? edgeTear([panel], "y", panel.y || {}, d.y, axes[k].y.dom, shared)
      : null;
    const tear = {};
    if (xTear && xTear.low)
      tear.left = {
        torn: true,
        note: !shared || k === last ? xTear.low.note : "",
        shortNote: !shared || k === last ? xTear.low.shortNote : "",
        summary: xTear.low.note,
      };
    if (xTear && xTear.high)
      tear.right = {
        torn: true,
        note: !shared || k === last ? xTear.high.note : "",
        shortNote: !shared || k === last ? xTear.high.shortNote : "",
        summary: xTear.high.note,
      };
    if (yTear && yTear.low)
      tear.bottom = { ...yTear.low, summary: yTear.low.note };
    if (yTear && yTear.high)
      tear.top = { ...yTear.high, summary: yTear.high.note };
    return Object.keys(tear).length ? tear : null;
  });
}

function chipSummary(tear, beyond) {
  const parts = [];
  if (tear) {
    for (const edge of EDGE_ORDER) {
      const side = tear[edge];
      if (side && side.torn && (side.summary || side.note))
        parts.push(side.summary || side.note);
    }
  }
  if (beyond) {
    for (const edge of EDGE_ORDER) {
      if (beyond[edge]) parts.push(beyond[edge]);
    }
  }
  return parts.join("; ");
}

// Chip state for panel `k`: null when neither zoomed nor carrying an opening
// range (on a shared x axis, shared-x-only state is shown once on panel 0).
function chipStateOf(state, k, windows, axes, tear, beyond) {
  const shared = !!state.description.x;
  const w = windows[k];
  const ax = axes[k];
  const yZoomed = !isWhole(w.y);
  const yOpen = !!ax.y.open;
  const xZoomed = !isWhole(w.x);
  const xOpen = !!(shared ? axes[0].x.open : ax.x.open);
  const show =
    yZoomed ||
    yOpen ||
    (shared ? k === 0 && (xZoomed || xOpen) : xZoomed || xOpen);
  if (!show) return null;
  const zoomed = xZoomed || yZoomed;
  return {
    zoomed,
    hasOpen: xOpen || yOpen,
    summary: zoomed ? chipSummary(tear, beyond) : "",
  };
}

function chipAriaLabel(panel, chipState) {
  const note = chipState.summary ? " (" + chipState.summary + ")" : "";
  if (chipState.zoomed)
    return panel.title
      ? "Zoomed in on " + panel.title + note + ": show whole range"
      : "Zoomed in" + note + ": show whole range";
  return panel.title
    ? "Whole range of " + panel.title + ": zoom to reading"
    : "Whole range: zoom to reading";
}

function applyChip(chip, panel, chipState) {
  const prev = chip.ledareChip;
  const title = panel.title || "";
  const summary = chipState.summary || "";
  if (
    prev &&
    prev.zoomed === chipState.zoomed &&
    prev.title === title &&
    prev.summary === summary
  )
    return;
  chip.className = chipState.zoomed ? "zchip on" : "zchip";
  chip.setAttribute("aria-label", chipAriaLabel(panel, chipState));
  if (summary) chip.setAttribute("title", summary);
  else chip.removeAttribute("title");
  if (chipState.zoomed)
    chip.replaceChildren(el("b", {}, "Zoomed in"), " \u00b7 show all");
  else
    chip.replaceChildren("Whole range \u00b7 ", el("b", {}, "zoom to reading"));
  chip.ledareChip = { zoomed: chipState.zoomed, title, summary };
}

function makeChip(panel, chipState) {
  const chip = el("button", { type: "button", class: "zchip" });
  applyChip(chip, panel, chipState);
  return chip;
}

function buildTitle(panel, chipState, colors = null) {
  const keys = panelSeriesKeys(panel, colors);
  if (!panel.title && !keys && !chipState) return null;
  if (panel.title && !keys && !chipState)
    return el("div", { class: "ptitle" }, panel.title);
  const parts = [];
  if (panel.title) parts.push(el("span", {}, panel.title));
  if (keys) parts.push(keys);
  if (chipState) parts.push(makeChip(panel, chipState));
  return el("div", { class: "ptitle" }, parts);
}

// Keep each panel's title row and zoom chip in sync without replacing an
// existing chip button so keyboard focus stays on it across toggles.
function syncTitles(host, state, windows, axes, tears, beyond, colors) {
  const panels = state.description.panels || [];
  const wrappers = wrappersOf(host);
  panels.forEach((panel, k) => {
    const wrapper = wrappers[k];
    if (!wrapper) return;
    const chipState = chipStateOf(state, k, windows, axes, tears[k], beyond[k]);
    const prev = wrapper.previousElementSibling;
    let titleEl = prev && prev.classList.contains("ptitle") ? prev : null;
    if (!chipState) {
      if (!titleEl) return;
      const chip = titleEl.querySelector(":scope > button.zchip");
      if (!chip) return;
      chip.remove();
      const keys = titleEl.querySelector(":scope > .pkeys");
      if (!panel.title && !keys) titleEl.remove();
      else if (panel.title && !keys) titleEl.textContent = panel.title;
      return;
    }
    if (!titleEl) {
      titleEl = buildTitle(panel, chipState, colors);
      host.insertBefore(titleEl, wrapper);
      return;
    }
    let chip = titleEl.querySelector(":scope > button.zchip");
    if (!chip) {
      if (
        panel.title &&
        titleEl.childNodes.length === 1 &&
        titleEl.firstChild.nodeType === 3
      )
        titleEl.replaceChildren(el("span", {}, panel.title));
      chip = makeChip(panel, chipState);
      titleEl.appendChild(chip);
    } else {
      applyChip(chip, panel, chipState);
    }
  });
}

// The nodes of a host's state: each panel's title and its plot, in a
// wrapper of its own that holds it when it is zoomed (`lv-plot`, a
// scroller then, its plot pinned over a surface of the zoomed size), the
// notes, the legend row.
function nodesOf(state) {
  const { description, open } = state;
  const nodes = [];
  const axes = axesOf(state);
  const windows = windowsOf(state);
  const drawn = resolve(description, state.range, widthOf(state));
  const tears = tearsOf(state, drawn, windows, axes);
  const beyond = beyondOf(state, drawn, windows);
  const panels = description.panels || [];
  const colors = seriesColors(panels);
  panels.forEach((panel, k) => {
    const title = buildTitle(
      panel,
      chipStateOf(state, k, windows, axes, tears[k], beyond[k]),
      colors,
    );
    if (title) nodes.push(title);
    nodes.push(
      el(
        "div",
        { class: "lv-plot" },
        el(
          "div",
          { class: "lv-surface" },
          panelSvg(
            panel,
            drawn[k].x,
            drawn[k].y,
            drawn[k].layout,
            tears[k],
            colors,
            k,
          ),
        ),
      ),
    );
  });
  for (const note of description.notes || [])
    nodes.push(el("div", { class: "fcap" }, note));
  const row = legendRow(description, open);
  if (row) nodes.push(row);
  return nodes;
}

// The reader's intent, even if a view keeps the caption visibly open
// while animating it closed.
function captionOpen(details) {
  return details.ledareCaptionTransition?.open ?? details.open;
}

// A view that animates a caption records its intent at once. The
// transition lives on the replaceable element, apart from the host's data.
export function setCaptionOpen(details, open, finish = null) {
  const state = stateOf(details.parentNode);
  if (state && details.matches("details.howread")) state.open = open;
  if (finish) details.ledareCaptionTransition = { open, finish };
  else delete details.ledareCaptionTransition;
}

// A host's panels' wrappers, in order.
const wrappersOf = (host) =>
  Array.from(host.children).filter((n) => n.classList.contains("lv-plot"));
const svgOf = (wrapper) => wrapper.querySelector(":scope > .lv-surface > svg");

// A host drawn again from its state: whole, its caption's animation
// finished before it is replaced, so that the new caption takes the
// reader's intent; or, where its panels' wrappers stand, their plots alone,
// the caption left as it is, so that a scroller that pans keeps its place
// and its momentum.
function draw(host, state, whole = true, measure = true) {
  if (ownOf(state).press) ownOf(state).press.cancel();
  if (measure) {
    const measured = measuredWidth(host);
    if (measured > 0) ownOf(state).width = measured;
  }
  const panels = state.description.panels || [];
  const wrappers = wrappersOf(host);
  if (whole || wrappers.length !== panels.length) {
    const shown = host.querySelector(":scope > details.howread");
    if (shown) {
      shown.ledareCaptionTransition?.finish();
      state.open = shown.open;
    }
    const nodes = host.ownerDocument.createDocumentFragment();
    for (const node of nodesOf(state)) nodes.append(node);
    host.replaceChildren(nodes);
  } else {
    const axes = axesOf(state);
    const windows = windowsOf(state);
    const drawn = resolve(state.description, state.range, widthOf(state));
    const tears = tearsOf(state, drawn, windows, axes);
    const beyond = beyondOf(state, drawn, windows);
    const colors = seriesColors(panels);
    syncTitles(host, state, windows, axes, tears, beyond, colors);
    panels.forEach((panel, k) => {
      const old = svgOf(wrappers[k]);
      const svg = panelSvg(
        panel,
        drawn[k].x,
        drawn[k].y,
        drawn[k].layout,
        tears[k],
        colors,
        k,
      );
      // Sized as the plot it replaces, which `layoutZoom` measures the
      // panel by before it sizes it anew.
      const style = old && old.getAttribute("style");
      if (style) svg.setAttribute("style", style);
      wrappers[k].querySelector(":scope > .lv-surface").replaceChildren(svg);
    });
  }
  layoutZoom(host, state);
  syncHoverAfterRedraw(host);
  readAgain(host, state);
}

// Where a pointer rests over a host drawn again under it, its readout and
// hover text taken anew, or gone: a `mousemove` at the pointer's place,
// dispatched to what is under it now, which a host's own hover handler
// reads as it reads the pointer's own (the header says what a host may
// rely on). After the drawing, in the next frame, once however many times
// the host was drawn in it; never of a drawing that its own dispatch
// caused; and only where the pointer is over the host still, in the
// document and shown.
function readAgain(host, state) {
  const own = ownOf(state);
  const win = host.ownerDocument && host.ownerDocument.defaultView;
  if (!win || own.reading || own.readQueued || !own.pointer) return;
  own.readQueued = true;
  const later =
    typeof win.requestAnimationFrame === "function"
      ? (f) => win.requestAnimationFrame(f)
      : (f) => win.setTimeout(f, 16);
  later(() => {
    own.readQueued = false;
    const at = own.pointer;
    if (!at || !host.isConnected || !shown(host)) return;
    const root = host.getRootNode();
    if (!root || typeof root.elementFromPoint !== "function") return;
    const under = root.elementFromPoint(at[0], at[1]);
    if (!under || !host.contains(under)) return;
    own.reading = true;
    try {
      under.dispatchEvent(
        new win.MouseEvent("mousemove", {
          bubbles: true,
          composed: true,
          clientX: at[0],
          clientY: at[1],
        }),
      );
    } finally {
      own.reading = false;
    }
  });
}

// Whether `host` is shown: laid out, and visible where the browser says.
function shown(host) {
  if (!host.getClientRects().length) return false;
  return typeof host.checkVisibility === "function"
    ? host.checkVisibility({ visibilityProperty: true, opacityProperty: false })
    : true;
}

// Per-axis zoom mode: "open" follows each condition's opening range (or whole
// where none narrows), "whole" stays on the whole range, "user" keeps a
// manual zoom across condition changes.
function defaultMode(description) {
  return {
    x: description.x ? "open" : null,
    panels: (description.panels || []).map(() => ({ x: "open", y: "open" })),
  };
}

function modeOf(state) {
  const own = ownOf(state);
  const panels = state.description.panels || [];
  if (
    !own.mode ||
    own.mode.panels.length !== panels.length ||
    (!!state.description.x && !own.mode.x)
  )
    own.mode = defaultMode(state.description);
  return own.mode;
}

function setAllModes(state, mode) {
  ownOf(state).mode = {
    x: state.description.x ? mode : null,
    panels: (state.description.panels || []).map(() => ({ x: mode, y: mode })),
  };
}

function openWindowsOf(state) {
  return axesOf(state).map((a) => ({
    x: a.x.open || WHOLE,
    y: a.y.open || WHOLE,
  }));
}

// `description` drawn into a host of its own, `div.lv-figure`, at `range`,
// else at each axis's opening range where one narrows its whole range, else
// at its domains; zoomed and panned by its reader (`listen`).
export function figure(description, range) {
  const state = {
    description,
    range: range || {},
    open: !!(description.caption && description.caption.open),
  };
  if (range === undefined) {
    ownOf(state).mode = defaultMode(description);
    state.range = rangeOfWindows(state, openWindowsOf(state));
  } else {
    const windows = windowsOf(state, state.range);
    ownOf(state).mode = {
      x: description.x
        ? windows.length && !isWhole(windows[0].x)
          ? "user"
          : "whole"
        : null,
      panels: windows.map((w) => ({
        x: isWhole(w.x) ? "whole" : "user",
        y: isWhole(w.y) ? "whole" : "user",
      })),
    };
  }
  const host = el("div", { class: HOST }, nodesOf(state));
  host.ledareFigure = state;
  layoutZoom(host, state);
  listen(host, state);
  watchClicks(host.ownerDocument && host.ownerDocument.defaultView);
  return host;
}

// Whether `node` is a figure's host.
export const isFigure = (node) => !!stateOf(node);

// What tells a figure's axes apart: each one's quantity, unit and scale.
const axisKey = (axis) =>
  axis ? [axis.label || "", axis.unit || "", !!axis.log].join("|") : "";
function axesKey(description) {
  return JSON.stringify([
    axisKey(description.x),
    (description.panels || []).map((p) => [
      description.x ? "" : axisKey(p.x),
      axisKey(p.y),
    ]),
  ]);
}

// The figure `host` drawn of `description`, its caption open as its reader
// left it: where its axes are the same quantities in the same units and
// scales, each axis keeps its reader's intent — following the new condition's
// opening range when still opened, staying on the whole range after "show
// all", or keeping a manual zoom cut to the new domains; else each axis opens
// on the new description's opening range or domains. Of a node that is no
// figure's host, nothing.
export function update(host, description) {
  const state = stateOf(host);
  if (!state) return;
  const keep = axesKey(state.description) === axesKey(description);
  const prevRange = state.range;
  const prevMode = ownOf(state).mode;
  state.description = description;
  state.range = {};
  const axes = axesOf(state);
  if (!keep) {
    ownOf(state).mode = defaultMode(description);
    state.range = rangeOfWindows(state, openWindowsOf(state));
    draw(host, state);
    return;
  }
  const prevWindows = windowsOf(state, prevRange || {});
  const shared = !!description.x;
  const resolveAxis = (m, prevW, ax) => {
    if (m === "whole") return [WHOLE, "whole"];
    if (m === "user") {
      const w = enclosed(prevW, 0, 1, ax.least);
      return isWhole(w) ? [WHOLE, "whole"] : [w, "user"];
    }
    return [ax.open || WHOLE, "open"];
  };
  let sharedXWindow = WHOLE;
  let sharedXMode = null;
  if (shared && axes.length) {
    const prevM = (prevMode && prevMode.x) || "open";
    [sharedXWindow, sharedXMode] = resolveAxis(
      prevM,
      prevWindows[0].x,
      axes[0].x,
    );
  }
  const nextPanelsMode = [];
  const nextWindows = axes.map((ax, k) => {
    const pm = (prevMode && prevMode.panels && prevMode.panels[k]) || {};
    const [xW, xM] = shared
      ? [sharedXWindow, sharedXMode]
      : resolveAxis(pm.x || "open", prevWindows[k].x, ax.x);
    const [yW, yM] = resolveAxis(pm.y || "open", prevWindows[k].y, ax.y);
    nextPanelsMode.push({ x: xM, y: yM });
    return { x: xW, y: yW };
  });
  ownOf(state).mode = { x: sharedXMode, panels: nextPanelsMode };
  state.range = rangeOfWindows(state, nextWindows);
  draw(host, state);
}

// The figure `host` drawn again at `range`, its visible range, of its own
// description; at its domains where `range` is none. A redraw with the range
// the figure already has keeps each axis's mode.
export function redraw(host, range) {
  const state = stateOf(host);
  if (!state) return;
  const prevWindows = windowsOf(state);
  const prevMode = modeOf(state);
  state.range = range || {};
  const windows = windowsOf(state, state.range);
  const axisMode = (prevW, nextW, pm) =>
    sameWindow(prevW, nextW) ? pm : isWhole(nextW) ? "whole" : "user";
  ownOf(state).mode = {
    x: state.description.x
      ? windows.length
        ? axisMode(prevWindows[0].x, windows[0].x, prevMode.x || "open")
        : "whole"
      : null,
    panels: windows.map((w, k) => {
      const pm = (prevMode.panels && prevMode.panels[k]) || {};
      return {
        x: axisMode(prevWindows[k].x, w.x, pm.x || "open"),
        y: axisMode(prevWindows[k].y, w.y, pm.y || "open"),
      };
    }),
  };
  draw(host, state, false);
}

// The description that `host`, a figure's, was last drawn of.
export const descriptionOf = (host) => {
  const state = stateOf(host);
  return state ? state.description : null;
};

// The visible range that `host` is drawn at, `{}` at its domains.
export const rangeOf = (host) => {
  const state = stateOf(host);
  return state ? state.range : null;
};

// Zoom and pan.
//
// Each panel's axes at its domains, `{x, y}`, each `{dom, log, open, least}`,
// its opening window (or null) and narrowest reader-zoom window (`leastWidth`),
// kept for the description they are of.
function axesOf(state) {
  const own = ownOf(state);
  if (own.axesOf !== state.description) {
    const drawn = resolve(state.description, {});
    const panels = state.description.panels || [];
    const shared = state.description.x || null;
    const sharedOpen =
      shared && panels.length
        ? openWindowOf(panels, "x", drawn[0].x, shared, shared)
        : null;
    own.axes = panels.map((panel, k) => {
      const xGiven = shared || panel.x || {};
      const yGiven = panel.y || {};
      const xOpen = shared
        ? sharedOpen
        : openWindowOf([panel], "x", drawn[k].x, xGiven, null);
      const yOpen = openWindowOf([panel], "y", drawn[k].y, yGiven, shared);
      return {
        x: {
          dom: drawn[k].x.dom,
          log: drawn[k].x.log,
          open: xOpen,
          least: leastWidth(drawn[k].x, xGiven.ticks),
        },
        y: {
          dom: drawn[k].y.dom,
          log: drawn[k].y.log,
          open: yOpen,
          least: leastWidth(drawn[k].y, yGiven.ticks),
        },
      };
    });
    own.axesOf = state.description;
  }
  return own.axes;
}

// Each panel's windows, `{x, y}`, of `range` (else the host's), a shared x
// axis's the same in every panel.
function windowsOf(state, range = state.range || {}) {
  const shared = !!state.description.x;
  const within = (k) => (range.panels || [])[k] || {};
  return axesOf(state).map((axes, k) => ({
    x: windowOf(axes.x, shared ? range.x : within(k).x),
    y: windowOf(axes.y, within(k).y),
  }));
}

// The range of each panel's `windows`, as `resolve` takes it: `{}` at the
// domains.
function rangeOfWindows(state, windows) {
  const axes = axesOf(state);
  const shared = !!state.description.x;
  const range = {};
  if (shared && windows.length) {
    const x = rangeOfWindow(axes[0].x, windows[0].x);
    if (x) range.x = x;
  }
  let any = false;
  const panels = windows.map((w, k) => {
    const own = {};
    const x = shared ? null : rangeOfWindow(axes[k].x, w.x);
    const y = rangeOfWindow(axes[k].y, w.y);
    if (x) own.x = x;
    if (y) own.y = y;
    if (x || y) any = true;
    return x || y ? own : null;
  });
  if (any) range.panels = panels;
  return range;
}

// A panel's plot area in CSS pixels, across and up, as its wrapper shows
// it; zeros where it isn't laid out.
function pixelsOf(wrapper) {
  const svg = svgOf(wrapper);
  const frame = svg && frameOf(svg);
  if (!frame) return [0, 0];
  const box = svg.getBoundingClientRect();
  return [
    (box.width * (frame.right - frame.left)) / frame.W,
    (box.height * (frame.bottom - frame.top)) / frame.H,
  ];
}

// The figure's panels drawn at `windows`: a zoom too slight to scroll
// stands all the same, so that a slow pinch's small steps add up.
function zoomTo(host, state, windows) {
  state.range = rangeOfWindows(state, windows);
  draw(host, state, false);
}

// Each panel's wrapper as its windows show it: no scroller at the domains,
// so that a wheel over it scrolls the page from its first gesture; zoomed,
// a scroller over a surface of the zoomed size, in shares of its own size
// so that it follows a resize, its plot pinned in view and its scroll
// position the window's.
//
// Laid out whenever it is drawn, of a gesture, a resize, an update or a
// redraw: an axis whose scroll range would be under two pixels at the
// panel's size now isn't scrolled (`scrolls`), and a panel with neither
// axis scrolled is no scroller, though its range stands.
function layoutZoom(host, state) {
  const windows = windowsOf(state);
  const zoomed = windows.some((w) => !isWhole(w.x) || !isWhole(w.y));
  wrappersOf(host).forEach((wrapper, k) => {
    const w = windows[k];
    const svg = svgOf(wrapper);
    const frame = svg && frameOf(svg);
    if (!w || !frame) return;
    const surface = wrapper.querySelector(":scope > .lv-surface");
    const [px, py] = pixelsOf(wrapper);
    const sx = scrolls(w.x, px);
    const sy = scrolls(w.y, py);
    const on = sx || sy;
    wrapper.classList.toggle("zoomed", on);
    if (!on) {
      for (const node of [wrapper, surface, svg]) node.removeAttribute("style");
      // As at its domains: no tab stop of its own.
      wrapper.removeAttribute("tabindex");
      wrapper.scrolls = null;
      wrapper.expected = null;
      return;
    }
    const zx = sx ? 1 / (w.x[1] - w.x[0]) : 1;
    const zy = sy ? 1 / (w.y[1] - w.y[0]) : 1;
    const across =
      100 * (1 + ((zx - 1) * (frame.right - frame.left)) / frame.W);
    const up = 100 * (1 + ((zy - 1) * (frame.bottom - frame.top)) / frame.H);
    wrapper.style.aspectRatio = frame.W + " / " + frame.H;
    // A browser makes every scroller a tab stop of its own; a zoomed panel
    // keeps the page's tab order as it was.
    wrapper.setAttribute("tabindex", "-1");
    surface.style.width = across + "%";
    surface.style.height = up + "%";
    svg.style.width = (100 * 100) / across + "%";
    const left = sx ? scrollOf(w.x, px).at : 0;
    const top = sy ? scrollOf(w.y, py, true).at : 0;
    wrapper.scrolls = [sx, sy];
    wrapper.expected = [left, top];
    if (Math.abs(wrapper.scrollLeft - left) >= 0.5) wrapper.scrollLeft = left;
    if (Math.abs(wrapper.scrollTop - top) >= 0.5) wrapper.scrollTop = top;
  });
  ownOf(state).zoomed = zoomed;
  watchSize(host, state);
}

const wrapRef = (host) =>
  typeof WeakRef === "function" ? new WeakRef(host) : { deref: () => host };

function pruneWatched(shared) {
  for (const ref of Array.from(shared.watched)) {
    const host = ref.deref();
    if (!host || !host.isConnected) {
      shared.watched.delete(ref);
      if (host) shared.ro.unobserve(host);
      const state = host && stateOf(host);
      if (state) ownOf(state).watch = null;
    }
  }
}

// One ResizeObserver per window's ResizeObserver constructor, so a page with
// many figures keeps one observer and drops detached hosts.
const sizeObservers = new WeakMap();
function sharedObserver(win) {
  const RO = win && win.ResizeObserver;
  if (typeof RO !== "function") return null;
  let shared = sizeObservers.get(RO);
  if (!shared) {
    const watched = new Set();
    const ro = new RO((entries) => {
      if (entries && entries.length) {
        for (const item of entries) {
          const host = item.target;
          const state = stateOf(host);
          if (!host.isConnected || !state) {
            unwatchHost(host, state, shared);
            continue;
          }
          syncSize(host, item, true);
        }
        if (typeof WeakRef !== "function") pruneWatched(shared);
        return;
      }
      // Fallback for test harnesses that invoke callbacks with an empty list.
      for (const ref of Array.from(watched)) {
        const host = ref.deref();
        const state = host && stateOf(host);
        if (!host || !host.isConnected || !state) {
          watched.delete(ref);
          if (host) ro.unobserve(host);
          if (state) ownOf(state).watch = null;
          continue;
        }
        syncSize(host, null, true);
      }
    });
    shared = { ro, watched };
    sizeObservers.set(RO, shared);
  }
  return shared;
}

function unwatchHost(host, state, shared = null) {
  const own = state ? ownOf(state) : null;
  const target = shared || (own && own.watch && own.watch.shared);
  if (target) {
    target.ro.unobserve(host);
    if (own && own.watch && own.watch.ref) target.watched.delete(own.watch.ref);
  }
  if (own) own.watch = null;
}

// Defer any redraw or zoomed relayout triggered inside ResizeObserver to the
// next task so mutating SVG or wrapper geometry never invalidates observed
// elements within the same ResizeObserver delivery turn. Multiple observer
// notifications before the task runs coalesce into one redraw for the latest
// laid-out width; a host still out of the document when it runs is no longer
// watched, as one that the observer finds removed: whoever puts it back
// calls `resize`.
function scheduleSync(host, state) {
  const own = ownOf(state);
  if (own.syncQueued) return;
  const win = host.ownerDocument && host.ownerDocument.defaultView;
  if (!win || typeof win.setTimeout !== "function") {
    syncSize(host);
    return;
  }
  own.syncQueued = true;
  win.setTimeout(() => {
    own.syncQueued = false;
    if (stateOf(host) !== state) return;
    if (!host.isConnected) {
      unwatchHost(host, state);
      return;
    }
    syncSize(host);
  }, 0);
}

// Redraw `host`'s panels when its effective width changes; at `WIDTH` and
// below, the 470-unit SVG scales proportionally by CSS without redrawing.
// Observer-driven calls (`fromObserver = true`) always defer DOM mutations;
// direct `resize(host)` calls run synchronously.
function syncSize(host, entry = null, fromObserver = false) {
  const state = stateOf(host);
  if (!state) return;
  const panels = state.description.panels || [];
  if (!panels.length) return;
  const own = ownOf(state);
  const w = measuredWidth(host, entry);
  const prevMeasured = own.width;
  if (w > 0) {
    const prevW = panelWidth(prevMeasured);
    const nextW = panelWidth(w);
    if (nextW !== prevW) {
      if (fromObserver) {
        scheduleSync(host, state);
        return;
      }
      own.width = w;
      draw(host, state, false, false);
      return;
    }
    if (own.zoomed && fromObserver && w !== prevMeasured) {
      scheduleSync(host, state);
      return;
    }
    own.width = w;
  }
  if (!fromObserver && own.zoomed) layoutZoom(host, state);
}

// Measure `host` now and redraw its panels if its width changed. Useful right
// after attaching or showing a figure (before a height animation measures it)
// and as a fallback where ResizeObserver is absent.
export function resize(host) {
  const state = stateOf(host);
  if (!state) return;
  watchSize(host, state);
  syncSize(host);
}

// Follow `host`'s width whenever it has panels, so its panels lay out for the
// width their container gives them and zoomed scroll positions stay aligned.
function watchSize(host, state) {
  const panels = state.description.panels || [];
  const own = ownOf(state);
  const win = host.ownerDocument && host.ownerDocument.defaultView;
  const shared = panels.length ? sharedObserver(win) : null;
  if (!shared) {
    unwatchHost(host, state);
    return;
  }
  if (own.watch && own.watch.shared === shared) return;
  unwatchHost(host, state);
  if (shared.watched.size > 32 || typeof WeakRef !== "function")
    pruneWatched(shared);
  const ref = wrapRef(host);
  shared.watched.add(ref);
  shared.ro.observe(host);
  own.watch = { shared, ref };
}

// A panel's plot area in viewport CSS pixels; null when not laid out.
function plotBounds(wrapper) {
  const svg = svgOf(wrapper);
  const frame = svg && frameOf(svg);
  if (!frame) return null;
  const box = svg.getBoundingClientRect();
  if (!box.width || !box.height) return null;
  const sx = box.width / frame.W;
  const sy = box.height / frame.H;
  return {
    left: box.left + frame.left * sx,
    right: box.left + frame.right * sx,
    top: box.top + frame.top * sy,
    bottom: box.top + frame.bottom * sy,
  };
}

// Where a pointer stands on a panel: its shares across and down the plot
// area, which may lie outside 0 to 1.
function shareAt(wrapper, clientX, clientY) {
  const bounds = plotBounds(wrapper);
  if (!bounds) return null;
  return [
    (clientX - bounds.left) / (bounds.right - bounds.left),
    (clientY - bounds.top) / (bounds.bottom - bounds.top),
  ];
}
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
const clamp01 = (v) => clamp(v, 0, 1);

// Toggle panel `k` from its chip: if zoomed, show the whole range of panel
// `k` (and shared x); else return to its opening range.
function toggleChip(host, state, k) {
  const axes = axesOf(state);
  const windows = windowsOf(state);
  const w = windows[k];
  const ax = axes[k];
  if (!w || !ax) return;
  const shared = !!state.description.x;
  const mode = modeOf(state);
  const isZoomed = !isWhole(w.x) || !isWhole(w.y);
  if (isZoomed) {
    w.y = WHOLE;
    mode.panels[k].y = "whole";
    if (shared) {
      for (const each of windows) each.x = WHOLE;
      mode.x = "whole";
      for (const pm of mode.panels) pm.x = "whole";
    } else {
      w.x = WHOLE;
      mode.panels[k].x = "whole";
    }
  } else {
    if (ax.y.open) {
      w.y = ax.y.open;
      mode.panels[k].y = "open";
    }
    if (shared && axes[0].x.open) {
      for (const each of windows) each.x = axes[0].x.open;
      mode.x = "open";
      for (const pm of mode.panels) pm.x = "open";
    } else if (!shared && ax.x.open) {
      w.x = ax.x.open;
      mode.panels[k].x = "open";
    }
  }
  zoomTo(host, state, windows);
}

// The figure's panel `k` zoomed by `factor` about the pointer's share
// `from`, which then stands at `to`: across, every panel of a shared x
// axis; up, the panel's own. Down the plot area is towards the lesser
// values of a y axis that runs upwards.
function zoomAbout(host, state, k, factor, from, to = from) {
  const windows = windowsOf(state);
  const axes = axesOf(state);
  const w = windows[k];
  if (!w) return;
  const x = zoomed(
    w.x,
    factor,
    clamp01(from[0]),
    clamp01(to[0]),
    axes[k].x.least,
  );
  const y = zoomed(
    w.y,
    factor,
    1 - clamp01(from[1]),
    1 - clamp01(to[1]),
    axes[k].y.least,
  );
  const mode = modeOf(state);
  const xm = isWhole(x) ? "whole" : "user";
  const ym = isWhole(y) ? "whole" : "user";
  if (state.description.x) {
    for (const each of windows) each.x = x;
    mode.x = xm;
    for (const pm of mode.panels) pm.x = xm;
  } else {
    w.x = x;
    mode.panels[k].x = xm;
  }
  w.y = y;
  mode.panels[k].y = ym;
  zoomTo(host, state, windows);
}

// Listeners of the host for its reader's zoom: Ctrl or ⌘ and the wheel, a
// trackpad's pinch as Chromium and Firefox send it,
// a dragged rectangle, a double-click; and for its pan, its wrappers'
// native scrolling. A click that ends a drag reaches no one.
function listen(host, state) {
  // Its caption opened or closed by its reader, kept in its state at once.
  // A toggle doesn't bubble: caught on its way down.
  host.addEventListener(
    "toggle",
    (event) => {
      const it = event.target;
      if (it.parentNode === host && it.matches("details.howread"))
        state.open = captionOpen(it);
    },
    true,
  );
  const wrapperOf = (target) => {
    const found = target && target.closest && target.closest(".lv-plot");
    return found && found.parentNode === host ? found : null;
  };
  const indexOf = (wrapper) => wrappersOf(host).indexOf(wrapper);
  // Whether a pointer's shares of a plot area (`shareAt`) are inside it:
  // the frame of its axes, where a zoom acts; its margins, the tick labels
  // and titles, are the page's.
  const inside = (at) =>
    !!at && at[0] >= 0 && at[0] <= 1 && at[1] >= 0 && at[1] <= 1;

  // Where the pointer rests over the host, to take its readout again where
  // the host is drawn again under it (`readAgain`).
  host.addEventListener(
    "pointermove",
    (event) => {
      if (event.pointerType === "touch") return;
      ownOf(state).pointer = [event.clientX, event.clientY];
    },
    { passive: true },
  );
  // The pointer gone from the host, its crosshair goes too, which a host's
  // hover handler, called no more over it, wouldn't hide.
  host.addEventListener("pointerleave", () => {
    ownOf(state).pointer = null;
    clearCrosshair(host);
  });

  // Hovering an inline series key in a panel's title row emphasises that
  // curve on its panel without dimming the others, sharing one hover state
  // with the crosshair so moving from plot to key keeps the key highlighted.
  const keyItemOf = (target) => {
    const item =
      target &&
      typeof target.closest === "function" &&
      target.closest(".ptitle > .pkeys > span[data-series]");
    if (!item) return null;
    const titleEl = item.closest(".ptitle");
    if (!titleEl || titleEl.parentNode !== host) return null;
    const wrapper = titleEl.nextElementSibling;
    const panelIndex =
      wrapper && wrapper.classList.contains("lv-plot") ? indexOf(wrapper) : -1;
    return panelIndex >= 0
      ? { panelIndex, name: item.getAttribute("data-series"), item }
      : null;
  };
  host.addEventListener("pointerover", (event) => {
    if (event.pointerType === "touch") return;
    const hit = keyItemOf(event.target);
    if (hit) setKeyHighlight(host, hit.panelIndex, hit.name);
  });
  host.addEventListener("pointerout", (event) => {
    if (event.pointerType === "touch") return;
    const hit = keyItemOf(event.target);
    if (!hit) return;
    const into = keyItemOf(event.relatedTarget);
    if (into && into.panelIndex === hit.panelIndex && into.name === hit.name)
      return;
    clearKeyHighlight(host);
  });

  // Ctrl or ⌘ and the wheel inside a plot area zooms it, a trackpad's
  // pinch too, as Chromium and Firefox send it; over its margins, or taken
  // by another listener already, it is left to the page.
  host.addEventListener(
    "wheel",
    (event) => {
      if (event.defaultPrevented || (!event.ctrlKey && !event.metaKey)) return;
      const wrapper = wrapperOf(event.target);
      if (!wrapper) return;
      const at = shareAt(wrapper, event.clientX, event.clientY);
      if (!inside(at)) return;
      event.preventDefault();
      zoomAbout(host, state, indexOf(wrapper), wheelZoomFactor(event), at);
    },
    { passive: false },
  );

  // Toggle between zoomed and whole range from a panel's title-row chip.
  host.addEventListener("click", (event) => {
    const chip =
      event.target &&
      event.target.closest &&
      event.target.closest("button.zchip");
    if (!chip) return;
    const titleEl = chip.parentNode;
    if (!titleEl || titleEl.parentNode !== host) return;
    const k = wrappersOf(host).indexOf(titleEl.nextElementSibling);
    if (k < 0) return;
    event.stopPropagation();
    toggleChip(host, state, k);
  });

  // A pan: a wrapper scrolled, the window of each axis whose scroll
  // position moved from it, the other's as it was; a shared x axis's every
  // panel's. A scroll that the host itself placed is none.
  host.addEventListener(
    "scroll",
    (event) => {
      const wrapper = wrapperOf(event.target);
      if (!wrapper || event.target !== wrapper || !wrapper.scrolls) return;
      const [left, top] = wrapper.expected;
      const [sx, sy] = wrapper.scrolls;
      const across = sx && Math.abs(wrapper.scrollLeft - left) >= 0.75;
      const up = sy && Math.abs(wrapper.scrollTop - top) >= 0.75;
      if (!across && !up) return;
      const k = indexOf(wrapper);
      const windows = windowsOf(state);
      const w = windows[k];
      const [px, py] = pixelsOf(wrapper);
      if (!w || !px || !py) return;
      const mode = modeOf(state);
      if (across) {
        const x = windowAtScroll(wrapper.scrollLeft, w.x[1] - w.x[0], px);
        const xm = isWhole(x) ? "whole" : "user";
        if (state.description.x) {
          for (const each of windows) each.x = x;
          mode.x = xm;
          for (const pm of mode.panels) pm.x = xm;
        } else {
          w.x = x;
          mode.panels[k].x = xm;
        }
      }
      if (up) {
        w.y = windowAtScroll(wrapper.scrollTop, w.y[1] - w.y[0], py, true);
        mode.panels[k].y = isWhole(w.y) ? "whole" : "user";
      }
      state.range = rangeOfWindows(state, windows);
      draw(host, state, false);
    },
    true,
  );

  // What the last press on the figure was of, a mouse, a pen or a touch.
  let lastPress = "";
  // A drag over a plot area zooms to what it spans: mostly horizontal zooms
  // x alone, mostly vertical zooms y alone, diagonal zooms both; a press that
  // moves less than `DRAG_SLOP` stays a click. A drag is one pointer's with
  // its first button held: it ends, zooming nothing, on Escape, a cancelled
  // pointer, the window's blur, a move with the button no longer held, a
  // redraw of the figure's panels, or the host leaving the document; every
  // end takes away the drag indicator, the host's `data-dragging` and the
  // listeners.
  host.addEventListener("pointerdown", (event) => {
    // What the last press on the figure was of: a touch's double tap is
    // no double-click of the figure's (below).
    lastPress = event.pointerType || "";
    if (event.pointerType === "touch" || event.button !== 0) return;
    if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey)
      return;
    const own = ownOf(state);
    if (own.press) return;
    const wrapper = wrapperOf(event.target);
    const at = wrapper && shareAt(wrapper, event.clientX, event.clientY);
    if (!inside(at)) return;
    const win = host.ownerDocument.defaultView;
    const press = {
      id: event.pointerId,
      wrapper,
      x: event.clientX,
      y: event.clientY,
      at,
      dragging: false,
      mode: null,
      to: null,
      spanX: 0,
      spanY: 0,
      indicators: new Map(),
      frame: 0,
      cancel: () => finish(null),
    };
    own.press = press;
    const mine = (e) => e.pointerId === press.id;
    const move = (e) => {
      if (!mine(e)) return;
      // Its button released unseen, or another pressed with it: the drag
      // ends. Of the mouse's Back or Forward button, the browser then goes
      // back or forward as it does anywhere: that is the browser's, which
      // the figure doesn't take.
      if (!host.isConnected || e.buttons !== 1) return finish(null, e);
      if (
        !press.dragging &&
        Math.hypot(e.clientX - press.x, e.clientY - press.y) < DRAG_SLOP
      )
        return;
      const bounds = plotBounds(wrapper);
      if (!bounds) return;
      const to = [
        (e.clientX - bounds.left) / (bounds.right - bounds.left),
        (e.clientY - bounds.top) / (bounds.bottom - bounds.top),
      ];
      // Said on the host while the drag is active: the crosshair reads
      // nothing out then and a point's hover text stays away, as either
      // would stand over the drag indicator.
      press.dragging = true;
      press.mode = dragMode(
        e.clientX - press.x,
        e.clientY - press.y,
        press.mode,
      );
      press.to = to;
      press.spanX = Math.abs(
        clamp(e.clientX, bounds.left, bounds.right) -
          clamp(press.x, bounds.left, bounds.right),
      );
      press.spanY = Math.abs(
        clamp(e.clientY, bounds.top, bounds.bottom) -
          clamp(press.y, bounds.top, bounds.bottom),
      );
      host.setAttribute("data-dragging", "");
      clearCrosshair(host);
      drawIndicators(host, state, press, to);
    };
    const up = (e) => {
      if (mine(e)) finish(e);
    };
    const cancel = (e) => {
      if (mine(e)) finish(null, e);
    };
    const blur = () => finish(null);
    const key = (e) => {
      if (e.key !== "Escape") return;
      // Escape ends the drag alone, not what the host's page does of it.
      if (press.dragging) {
        e.stopPropagation();
        e.preventDefault();
      }
      finish(null);
    };
    // Each frame, whether the host is still in the document.
    const frame = (f) =>
      typeof win.requestAnimationFrame === "function"
        ? win.requestAnimationFrame(f)
        : 0;
    const watch = () => {
      if (!host.isConnected) return finish(null);
      press.frame = frame(watch);
    };
    // Its end: `e`, the release that zooms, else none; `last`, the event
    // that ended it otherwise, of which the buttons still held are read.
    function finish(e, last = e) {
      if (own.press !== press) return;
      own.press = null;
      win.removeEventListener("pointermove", move);
      win.removeEventListener("pointerup", up);
      win.removeEventListener("pointercancel", cancel);
      win.removeEventListener("blur", blur);
      win.removeEventListener("keydown", key, true);
      if (press.frame) win.cancelAnimationFrame(press.frame);
      host.removeAttribute("data-dragging");
      clearIndicators(press);
      if (!press.dragging) return;
      swallowClicks(win, last);
      if (!e || !press.to) return;
      const k = indexOf(wrapper);
      const windows = windowsOf(state);
      const axes = axesOf(state);
      const w = windows[k];
      if (!w) return;
      // Commit the mode and extent of the last preview drawn; in a two-axis
      // drag each axis whose clamped CSS-pixel span clears `DRAG_SLOP` zooms.
      const drag = press.mode || "both";
      const to = press.to;
      const zoomX = drag !== "y" && press.spanX >= DRAG_SLOP;
      const zoomY = drag !== "x" && press.spanY >= DRAG_SLOP;
      if (!zoomX && !zoomY) return;
      const mode = modeOf(state);
      const shared = !!state.description.x;
      const prev = state.range || {};
      let nextX;
      if (zoomX) {
        const x = enclosed(
          w.x,
          press.at[0],
          to[0],
          Math.min(w.x[1] - w.x[0], axes[k].x.least),
        );
        const xm = isWhole(x) ? "whole" : "user";
        if (shared) {
          mode.x = xm;
          for (const pm of mode.panels) pm.x = xm;
        } else {
          mode.panels[k].x = xm;
        }
        nextX = rangeOfWindow(axes[k].x, x);
      }
      let nextY;
      if (zoomY) {
        const y = enclosed(
          w.y,
          1 - press.at[1],
          1 - to[1],
          Math.min(w.y[1] - w.y[0], axes[k].y.least),
        );
        mode.panels[k].y = isWhole(y) ? "whole" : "user";
        nextY = rangeOfWindow(axes[k].y, y);
      }
      // Carry every untouched axis's range verbatim rather than round-tripping
      // through fractions and back.
      const nextRange = {};
      if (shared) {
        const x = zoomX ? nextX : prev.x;
        if (x) nextRange.x = x;
      }
      let any = false;
      const nextPanels = axes.map((_, j) => {
        const prevP = (prev.panels && prev.panels[j]) || null;
        const ownRange = {};
        const x = shared ? null : zoomX && j === k ? nextX : prevP && prevP.x;
        const y = zoomY && j === k ? nextY : prevP && prevP.y;
        if (x) ownRange.x = x;
        if (y) ownRange.y = y;
        if (x || y) any = true;
        return x || y ? ownRange : null;
      });
      if (any) nextRange.panels = nextPanels;
      state.range = nextRange;
      draw(host, state, false);
    }
    win.addEventListener("pointermove", move);
    win.addEventListener("pointerup", up);
    win.addEventListener("pointercancel", cancel);
    win.addEventListener("blur", blur);
    win.addEventListener("keydown", key, true);
    press.frame = frame(watch);
  });
  // A double-click zooms all the way out. Not a touchscreen's double
  // tap, which is the page's, as a figure does nothing by touch.
  host.addEventListener("dblclick", (event) => {
    if (lastPress === "touch") return;
    if (!wrapperOf(event.target)) return;
    if (Object.keys(state.range || {}).length) {
      setAllModes(state, "whole");
      zoomTo(host, state, windowsOf(state, {}));
    }
  });

  // Safari's trackpad pinch inside a plot area zooms the figure, by the
  // Ctrl-wheel that it sends, and not the page as well, as Safari's own
  // gestures would: guarded as the schematic and layout views guard
  // theirs. A touch does on a figure what it does anywhere on the page.
  for (const type of ["gesturestart", "gesturechange"])
    host.addEventListener(
      type,
      (event) => {
        const wrapper = wrapperOf(event.target);
        if (!wrapper) return;
        const placed = typeof event.clientX === "number";
        if (placed && !inside(shareAt(wrapper, event.clientX, event.clientY)))
          return;
        event.preventDefault();
      },
      { passive: false },
    );
}

function clearIndicators(press) {
  for (const entry of press.indicators.values()) entry.g.remove();
  press.indicators.clear();
}

function removeIndicator(press, wrapper) {
  const entry = press.indicators.get(wrapper);
  if (!entry) return;
  entry.g.remove();
  press.indicators.delete(wrapper);
}

// One panel's drag indicator, cut to its plot area: two full-height vertical
// lines (and their faint band) for `"x"`, two full-width horizontal lines for
// `"y"`, or a rectangle for `"both"`. Switching modes replaces the group's
// children in one step.
function drawPanelIndicator(press, wrapper, mode, u0, u1, v0, v1) {
  const svg = svgOf(wrapper);
  const frame = svg && frameOf(svg);
  if (!frame) {
    removeIndicator(press, wrapper);
    return;
  }
  const place = (u, lo, hi) => lo + clamp01(u) * (hi - lo);
  const x0 = place(u0, frame.left, frame.right);
  const x1 = place(u1, frame.left, frame.right);
  const y0 = place(v0, frame.top, frame.bottom);
  const y1 = place(v1, frame.top, frame.bottom);
  let entry = press.indicators.get(wrapper);
  if (!entry || entry.g.parentNode !== svg) {
    if (entry) entry.g.remove();
    const g = el("svg:g", { class: "zdrag" });
    svg.appendChild(g);
    entry = { g, mode: null, nodes: null };
    press.indicators.set(wrapper, entry);
  }
  if (entry.mode !== mode) {
    entry.g.setAttribute("data-mode", mode);
    entry.mode = mode;
    if (mode === "both") {
      const box = el("svg:rect", { class: "zbox" });
      entry.g.replaceChildren(box);
      entry.nodes = { box };
    } else {
      const band = el("svg:rect", { class: "zband" });
      const a = el("svg:line", { class: "zline" });
      const b = el("svg:line", { class: "zline" });
      entry.g.replaceChildren(band, a, b);
      entry.nodes = { band, a, b };
    }
  }
  if (mode === "both") {
    const { box } = entry.nodes;
    box.setAttribute("x", Math.min(x0, x1));
    box.setAttribute("y", Math.min(y0, y1));
    box.setAttribute("width", Math.abs(x1 - x0));
    box.setAttribute("height", Math.abs(y1 - y0));
  } else if (mode === "x") {
    const { band, a, b } = entry.nodes;
    band.setAttribute("x", Math.min(x0, x1));
    band.setAttribute("y", frame.top);
    band.setAttribute("width", Math.abs(x1 - x0));
    band.setAttribute("height", frame.bottom - frame.top);
    a.setAttribute("x1", x0);
    a.setAttribute("x2", x0);
    a.setAttribute("y1", frame.top);
    a.setAttribute("y2", frame.bottom);
    b.setAttribute("x1", x1);
    b.setAttribute("x2", x1);
    b.setAttribute("y1", frame.top);
    b.setAttribute("y2", frame.bottom);
  } else {
    const { band, a, b } = entry.nodes;
    band.setAttribute("x", frame.left);
    band.setAttribute("y", Math.min(y0, y1));
    band.setAttribute("width", frame.right - frame.left);
    band.setAttribute("height", Math.abs(y1 - y0));
    a.setAttribute("x1", frame.left);
    a.setAttribute("x2", frame.right);
    a.setAttribute("y1", y0);
    a.setAttribute("y2", y0);
    b.setAttribute("x1", frame.left);
    b.setAttribute("x2", frame.right);
    b.setAttribute("y1", y1);
    b.setAttribute("y2", y1);
  }
}

// Update the drag indicators on the dragged panel and, when the figure shares
// an x axis and the drag zooms x (`"x"` or `"both"`), the x extent on every
// sibling panel in the same frame.
function drawIndicators(host, state, press, to) {
  if (!to) return;
  const mode = press.mode || "both";
  const wrappers = wrappersOf(host);
  const showSiblings = !!state.description.x && mode !== "y";
  const current = new Set(wrappers);
  for (const wrapper of Array.from(press.indicators.keys())) {
    if (!current.has(wrapper)) removeIndicator(press, wrapper);
  }
  for (const wrapper of wrappers) {
    if (wrapper === press.wrapper) {
      drawPanelIndicator(
        press,
        wrapper,
        mode,
        press.at[0],
        to[0],
        press.at[1],
        to[1],
      );
    } else if (showSiblings) {
      drawPanelIndicator(press, wrapper, "x", press.at[0], to[0], 0, 1);
    } else {
      removeIndicator(press, wrapper);
    }
  }
}

// After a drag, the clicks that its buttons' releases make reach no one,
// wherever on the page they are released: caught at the window in its
// capture phase, by a listener of each window that a figure is drawn in,
// added with its first figure (`watchClicks`), so that it comes before
// what the page adds after that; from the drag's end until no button of it
// is held (of a release seen at its end, that release's alone); gone at
// the next press, so that a click of no release of the drag, as after a
// blur that ended it with its button released elsewhere, is a click.
// A listener that a host put on the window's capture phase before its
// first figure was drawn comes first and still sees such a click: a host
// that listens there draws a figure first, or tells a drag's click by
// its target.
const swallowing = new WeakMap();
function watchClicks(win) {
  if (!win || swallowing.has(win)) return;
  const watch = { pending: 0 };
  swallowing.set(win, watch);
  const eat = (event) => {
    if (!watch.pending) return;
    event.stopImmediatePropagation();
    event.preventDefault();
  };
  for (const type of ["click", "auxclick"])
    win.addEventListener(type, eat, true);
}
function swallowClicks(win, last) {
  watchClicks(win);
  const watch = swallowing.get(win);
  watch.pending += 1;
  let done = false;
  const stop = () => {
    if (done) return;
    done = true;
    watch.pending -= 1;
    win.removeEventListener("pointerup", released, true);
    win.removeEventListener("pointermove", released, true);
    win.removeEventListener("pointerdown", stop, true);
  };
  // No button held any more: the release's click comes in this task.
  const released = (event) => {
    if (event.buttons) return;
    win.removeEventListener("pointerup", released, true);
    win.removeEventListener("pointermove", released, true);
    win.setTimeout(stop, 0);
  };
  win.addEventListener("pointerdown", stop, true);
  const held = !last || last.type === "pointercancel" ? 1 : last.buttons;
  if (!held) win.setTimeout(stop, 0);
  else {
    win.addEventListener("pointerup", released, true);
    win.addEventListener("pointermove", released, true);
  }
}
