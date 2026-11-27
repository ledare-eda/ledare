// The Samples tab: a Monte Carlo line's samples as a histogram, its marks,
// and their figures; the histogram a figure's description that the shared
// renderer draws (ledare/view/common/figure). `sampleMarks` and `binWidth` are
// exported for their tests.

import { figure } from "../../common/figure/js/figure.mjs";
import {
  num,
  prefixOf,
  sig,
  unprefixed,
  withUnit,
} from "../../common/js/format.mjs";
import { padded } from "../../common/figure/js/plot.mjs";
import { STAGES } from "./context.mjs";
import { el } from "./dom.mjs";
import { conditionName, limitOf, measured } from "./model.mjs";
import { R, quiet } from "./state.mjs";

// The role of a mark's line in the figure: the samples' mean or the
// estimate, the bound that is judged, a limit.
const ROLE = { ref: "ref", refh: "bound", lim: "limit" };

// The width of a histogram's bins: a round step that makes about 12 to
// 18 of them over `span`.
export function binWidth(span) {
  let best = null;
  const magnitude = Math.pow(10, Math.floor(Math.log10(span / 15)));
  for (const k of [0.1, 1, 10]) {
    for (const q of [1, 1.5, 2, 2.5, 3, 4, 5, 6, 8]) {
      const step = q * k * magnitude;
      const count = Math.ceil(span / step);
      const off = count < 12 ? 12 - count : count > 18 ? count - 18 : 0;
      const score = off * 100 + Math.abs(count - 15);
      if (!best || score < best[0]) best = [score, step];
    }
  }
  return best[1];
}

// The marks of a sampled line's histogram, of its samples' `found` and its
// cell at the condition, `cell`, scaled by `s`: the samples' mean always;
// the report's estimate, bound and limit only where its value maps onto
// the samples' axis (`found.ax`, results.rs's `sample_axis`, with `found.mk`
// holding them converted to `found.u` where the line's unit differs): of a
// bare mean where they are, of abs(mean) either side of 0, the bound on the
// mean's side, of a spread either side of the samples' mean, each limit
// that the line has, lower and upper; of any other none, `drawn` false.
export function sampleMarks(found, cell, s) {
  const mean = s(found.m);
  const spread = found.ax === "spread";
  const mark = found.mk
    ? {
        v: found.mk[0],
        est: found.mk[1] === null ? undefined : found.mk[1],
        lo: found.mk[2],
        hi: found.mk[3],
        conf: cell.conf,
      }
    : cell;
  const marks = [];
  if (spread) {
    // Either side of the mean, labelled on the upper side.
    marks.push({ x: mean, label: "mean", cls: "ref", row: 0 });
    const either = (width, label, cls, row) => {
      marks.push({ x: mean - width, label: "", cls, row });
      marks.push({ x: mean + width, label, cls, row, left: true });
    };
    if (mark.est !== undefined && mark.est !== null)
      either(s(mark.est), "estimate", "ref", 1);
    if (mark.v !== undefined && mark.v !== null)
      either(
        s(mark.v),
        mark.conf ? sig(mark.conf * 100) + "% bound" : "bound",
        "refh",
        2,
      );
    for (const bound of [mark.lo, mark.hi])
      if (bound !== null && bound !== undefined)
        either(s(bound), "limit", "lim", 3);
    return { marks, spread, drawn: true };
  }
  marks.push({ x: mean, label: "mean " + found.mt, cls: "ref", row: 0 });
  if (found.ax !== "mean" && found.ax !== "abs")
    return { marks, spread, drawn: false };
  const mirrored = found.ax === "abs";
  const sign = mirrored && mean < 0 ? -1 : 1;
  if (mark.v !== undefined && mark.v !== null)
    marks.push({
      x: sign * s(mark.v),
      label: mark.conf ? sig(mark.conf * 100) + "% bound" : "bound",
      cls: "refh",
      row: 1,
    });
  for (const bound of [mark.lo, mark.hi]) {
    if (bound === null || bound === undefined) continue;
    const x = s(bound);
    marks.push({ x, label: "limit", cls: "lim", row: 2 });
    if (mirrored) marks.push({ x: -x, label: "", cls: "lim", row: 2 });
  }
  return { marks, spread, drawn: true };
}

// How the line's figures stand on the samples' axis, of each form of its
// value, `statistic` (`ax`, results.rs's `sample_axis`), for "how this is
// read". Where `fromUnit` and `axisUnit` are given and differ, states the
// conversion onto the samples' axis.
export function readingOf(ax, statistic, fromUnit, axisUnit) {
  const mapped =
    fromUnit && axisUnit && fromUnit !== axisUnit
      ? axisUnit === "°C"
        ? "Its figures in " + fromUnit + " are converted to this axis. "
        : "Its figures in " +
          fromUnit +
          " are converted to " +
          axisUnit +
          " on this axis. "
      : "";
  if (ax === "mean")
    return (
      "The line judges " +
      statistic +
      ", the samples' mean, so its estimate, bound and limit stand where they are on this axis. " +
      mapped
    );
  if (ax === "abs")
    return (
      "The line judges " +
      statistic +
      ", the mean's distance from 0: its bound stands on the mean's side of 0, and its limit either side of 0. " +
      mapped
    );
  if (ax === "spread")
    return (
      "The line judges " +
      statistic +
      ", a distance from the mean: the lines stand at the mean, and either side of it at the estimate, the bound and the limit. " +
      mapped
    );
  if (ax === "unmapped")
    return fromUnit && axisUnit
      ? "No line stands for the line's figures: they are in " +
          fromUnit +
          ", which does not convert onto this axis in " +
          axisUnit +
          "; they are the figures beside. "
      : "No line stands for the line's figures: their unit does not map onto this axis; they are the figures beside. ";
  return (
    "No line stands for the line's figures: its value, " +
    statistic +
    ", is no bare mean, abs(mean), sigma or k * sigma of one sample's figure, so its estimate, bound and limit are of no point of this axis; they are the figures beside. "
  );
}

// A sampled line's samples at the chosen condition: their histogram with
// the mean, the estimate, the bound that is judged and the limit, where
// they stand on its axis (`sampleMarks`).
export function samples(row, pick, found) {
  const cell = row.c.cells[pick];
  if (found.e) return [el("p", { class: "bad" }, found.e)];
  if (found.nt) return [el("p", { class: "dim" }, found.nt)];
  if (!found.v.length || !measured(cell))
    return [el("p", { class: "dim" }, "No samples.")];
  // The samples in the unit that reads best for their range, by the
  // page's own prefixes: mV, not ±6000 µV; units that take no SI prefix
  // (dB, degrees, LSB, %, ppm, sq, 1) keep theirs.
  const [given, base] = unprefixed(found.u);
  const prefixable =
    base &&
    base !== "1" &&
    !/^(dB|°)|^(LSB|%|ppm|sq)(?:$|[^a-zA-Z])/.test(base);
  const markV = found.mk ? found.mk[0] : cell.v;
  const largest =
    Math.max(
      ...found.v.map(Math.abs),
      found.ax &&
        found.ax !== "unmapped" &&
        markV !== null &&
        markV !== undefined
        ? Math.abs(markV)
        : 0,
    ) * Math.pow(10, given);
  const [power, symbol] = prefixable ? prefixOf(largest) : [given, ""];
  const k = Math.pow(10, given - power);
  const u = prefixable ? symbol + base : found.u;
  const s = (x) => (x === null || x === undefined ? x : x * k);
  const v = found.v.map(s);
  const { marks, spread } = sampleMarks(found, cell, s);
  const lo = Math.min(...v);
  const hi = Math.max(...v);
  const width = binWidth(hi - lo || Math.abs(hi) || 1);
  const start = Math.floor(lo / width) * width;
  const counts = [];
  for (const x of v) {
    const k = Math.min(
      Math.floor((x - start) / width + 1e-9),
      Math.max(0, Math.ceil((hi - start) / width) - 1),
    );
    counts[k] = (counts[k] || 0) + 1;
  }
  const bars = [];
  counts.forEach((n, k) => {
    if (!n) return;
    const a = start + k * width;
    bars.push({
      x0: a,
      x1: a + width,
      n,
      tip:
        n +
        " of " +
        v.length +
        " samples from " +
        num(a) +
        " to " +
        withUnit(num(a + width), u),
    });
  });
  const xd = padded(
    v.concat(
      marks.map((m) => m.x),
      [start, start + counts.length * width],
    ),
    0.04,
  );
  const top = Math.max(...counts.filter(Boolean)) * 1.5;
  const statistic = found.s;
  const argument = /\(([^()]+)\)/.exec(statistic);
  const note = cell.ev
    ? "Samples of " + cell.ev + "."
    : typeof cell.ek === "string"
      ? "Samples at [" + cell.ek + "]."
      : "";
  return [
    figure({
      panels: [
        {
          x: {
            label: argument ? argument[1] : "a figure",
            unit: u,
            title:
              (argument ? argument[1] : "a figure") + " of one sample, " + u,
            domain: xd,
            ticks: { count: 8, style: "number" },
          },
          y: {
            label: "samples",
            title: "samples",
            domain: [0, top],
            ticks: { count: 5, style: "number" },
          },
          series: [{ kind: "bars", bars }],
          lines: marks.map((m) => ({
            axis: "x",
            at: m.x,
            role: ROLE[m.cls],
            label: m.label,
            left: m.left,
          })),
        },
      ],
      notes: note ? [note] : [],
      caption: {
        open: !!quiet().read,
        text:
          (spread && cell.est !== undefined
            ? statistic +
              " of these " +
              v.length +
              " samples is " +
              cell.estt +
              ". "
            : "The mean of these " +
              v.length +
              " samples is " +
              found.mt +
              ". ") +
          "The line is judged at " +
          withUnit(cell.t, row.c.unit) +
          (cell.conf ? ", its " + sig(cell.conf * 100) + "% bound," : "") +
          " against " +
          (limitOf(cell, row.c.unit) || "its limit") +
          ". " +
          readingOf(
            found.ax,
            statistic,
            found.mk || found.ax === "unmapped" ? row.c.unit : "",
            u,
          ) +
          v.length +
          " Monte Carlo samples at " +
          conditionName(row.test, pick) +
          ", " +
          STAGES[R.stage] +
          ".",
      },
    }),
  ];
}

// The samples' figures in short.
export function sampleFigures(row, pick, found) {
  const cell = row.c.cells[pick];
  const line = (k, v) => el("tr", {}, el("th", {}, k), el("td", {}, v));
  return el(
    "table",
    { class: "cgrid stat" },
    el("caption", {}, STAGES[R.stage]),
    el(
      "tbody",
      {},
      measured(cell) && typeof cell.ek === "string"
        ? line("member", "[" + cell.ek + "]")
        : null,
      line("samples", String(found.v.length)),
      line("mean", found.mt),
      line("σ", found.sdt),
      measured(cell) && cell.est !== undefined
        ? line("estimate", cell.estt)
        : null,
      measured(cell)
        ? line(
            cell.conf ? sig(cell.conf * 100) + "% bound" : "judged",
            withUnit(cell.t, row.c.unit),
          )
        : null,
      measured(cell) ? line("limit", limitOf(cell, row.c.unit)) : null,
    ),
  );
}
