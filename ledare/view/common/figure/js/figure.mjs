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
//     height: number,         // its height, in the width's 470 units;
//                             // else 210 alone, of several stacked 142,
//                             // 118 of one whose x labels the last shows
//     x: Axis,                // its own, where the figure states none
//     y: Axis,
//     series: [Series],
//     markers: [{x, y, label, below}],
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
//     extent: "all" | "chosen", // which data a domain from them spans:
//                             // everything drawn along the axis (else),
//                             // or the chosen curves alone
//     headroom: number,       // of a linear y from the data, its share
//                             // added above, for a marker's label
//     include: [number],      // values that a domain from the data spans
//                             // though nothing is drawn at them
//     ticks: {count, style: "engineering" | "number"}
//          | [[value, label]],// given ones, of those within the domain
//   }
//   Series = {kind: "curve", role, x: [number], y: [number], readout}
//          | {kind: "points", points: [{x, y, size, tip, on, chosen,
//                                       failing, data: {key: value}}]}
//          | {kind: "bars", bars: [{x0, x1, n, tip}]}
//     role: "chosen" (the emphasized one, which labels keep clear of),
//           "faint" (a family, shaded together where they are many),
//           "other" (dashed: the same at another stage) or "plain";
//     readout: whether the crosshair reads this curve out.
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
// can't part. A range narrower than the data cuts curves, bars and bands
// to the plot area, leaves out markers, points, lines and labels outside
// it, and takes its ticks anew.

import { el } from "../../js/dom.mjs";
import {
  WIDTH,
  axisTicks,
  crosshair,
  fitted,
  isValue,
  panelSvg,
  spanOf,
} from "./plot.mjs";

export { crosshair, WIDTH };

// The class of a figure's host, under which the figures' rules apply.
export const HOST = "lv-figure";

// A host's state, `{description, range, open}`, by its element.
const stateOf = (node) => (node && node.ledareFigure) || null;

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
    if (s.kind === "curve") {
      if (!chosen || s.role === "chosen") {
        const xs = s.x || [];
        const ys = s.y || [];
        for (let i = 0; i < xs.length; i++)
          if (drawn(xs[i], ys[i])) found.push(axis === "x" ? xs[i] : ys[i]);
      }
    } else if (chosen) continue;
    else if (s.kind === "points")
      found.push(
        ...(s.points || []).filter((p) => drawn(p.x, p.y)).map((p) => p[axis]),
      );
    else if (s.kind === "bars")
      found.push(
        ...(axis === "x"
          ? (s.bars || []).flatMap((b) => [b.x0, b.x1])
          : (s.bars || []).flatMap((b) => [0, b.n])),
      );
  }
  if (!chosen) {
    for (const m of panel.markers || []) found.push(m[axis]);
    for (const l of panel.lines || []) if (l.axis === axis) found.push(l.at);
    for (const r of axis === "y" ? panel.rowLabels || [] : []) found.push(r.y);
  }
  found.push(...(of.include || []));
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
// either side.
function opened(dom, log) {
  const t = log ? Math.log10 : (v) => v;
  if (t(dom[1]) - t(dom[0]) !== 0) return dom;
  if (log) return [dom[0] / 2, dom[1] * 2];
  const a = Math.abs(dom[0]) * 0.1 || 0.1;
  return [dom[0] - a, dom[1] + a];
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
// labels are hidden, and its layout.
export function resolve(description, range = {}) {
  const panels = description.panels || [];
  const last = panels.length - 1;
  const shared = description.x || null;
  const within = (k) => (range.panels || [])[k] || {};
  const axisOf = (panel) => shared || panel.x || {};
  const fallback = (log) => (log ? [1, 10] : [0, 1]);
  // Of the shared axis, one domain of every panel's data.
  const sharedDom = shared
    ? opened(
        usable(range.x, !!shared.log) ||
          usable(shared.domain, !!shared.log) ||
          spanOf(
            panels.flatMap((p) =>
              valuesAlong(p, "x", shared, {
                x: !!shared.log,
                y: !!(p.y || {}).log,
              }),
            ),
            !!shared.log,
          ) ||
          fallback(!!shared.log),
        !!shared.log,
      )
    : null;
  const left = description.left || 52;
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
          spanOf(valuesAlong(panel, "x", xAxis, { x: xlog, y: ylog }), xlog) ||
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
    const height =
      panel.height || (panels.length > 1 ? (hide ? 118 : 142) : 210);
    return {
      x: {
        dom: xdom,
        log: xlog,
        unit: xAxis.unit || "",
        title: xAxis.title || "",
        hide,
        ticks: axisTicks(xAxis, xdom),
      },
      y: {
        dom: ydom,
        log: ylog,
        unit: yAxis.unit || "",
        title: yAxis.title || "",
        ticks: axisTicks(yAxis, ydom),
      },
      layout: { height, left },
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

// The nodes of a host's state: each panel's title and its plot, the notes,
// the legend row.
function nodesOf({ description, range, open }) {
  const nodes = [];
  const drawn = resolve(description, range);
  (description.panels || []).forEach((panel, k) => {
    if (panel.title) nodes.push(el("div", { class: "ptitle" }, panel.title));
    nodes.push(panelSvg(panel, drawn[k].x, drawn[k].y, drawn[k].layout));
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

// A host drawn again from its state. Finish its caption's animation
// before replacing it, so the new caption takes the reader's intent.
function draw(host, state) {
  const shown = host.querySelector(":scope > details.howread");
  if (shown) {
    shown.ledareCaptionTransition?.finish();
    state.open = shown.open;
  }
  host.replaceChildren(...nodesOf(state));
}

// `description` drawn into a host of its own, `div.lv-figure`, at `range`,
// else at its domains.
export function figure(description, range) {
  const state = {
    description,
    range: range || {},
    open: !!(description.caption && description.caption.open),
  };
  const host = el("div", { class: HOST }, nodesOf(state));
  host.ledareFigure = state;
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
  return host;
}

// Whether `node` is a figure's host.
export const isFigure = (node) => !!stateOf(node);

// The figure `host` drawn of `description`, at its domains, its caption
// open as its reader left it. Of a node that is no figure's host, nothing.
export function update(host, description) {
  const state = stateOf(host);
  if (!state) return;
  state.description = description;
  state.range = {};
  draw(host, state);
}

// The figure `host` drawn again at `range`, its visible range, of its own
// description; at its domains where `range` is none.
export function redraw(host, range) {
  const state = stateOf(host);
  if (!state) return;
  state.range = range || {};
  draw(host, state);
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
