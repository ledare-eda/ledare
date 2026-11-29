// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// A figure drawn from its description: every part of the description, the
// domains it takes from the data, panels on a shared x axis, gaps, the
// figure's state on its host, and drawing again at a narrower range.
// Of figure.mjs, in jsdom.
import assert from "node:assert/strict";
import test from "node:test";
import { JSDOM } from "jsdom";

import {
  HOST,
  WIDTH,
  crosshair,
  crosshairDetail,
  descriptionOf,
  figure,
  isFigure,
  opened,
  panelHeight,
  rangeOf,
  redraw,
  resize,
  resolve,
  setCaptionOpen,
  update,
} from "./figure.mjs";
import { panelSvg, readoutOf } from "./plot.mjs";

globalThis.document = new JSDOM(
  "<!DOCTYPE html><html><body></body></html>",
).window.document;

const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, a + " ≠ " + b);
const nearAll = (a, b) => {
  assert.equal(a.length, b.length, a + " ≠ " + b);
  a.forEach((v, i) => near(v, b[i]));
};
const curve = (x, y, role = "chosen", more = {}) => ({
  kind: "curve",
  role,
  x,
  y,
  ...more,
});
const texts = (node, selector = "text") =>
  [...node.querySelectorAll(selector)].map((t) => t.textContent);
const pointsOf = (node) =>
  node
    .getAttribute("points")
    .split(" ")
    .map((p) => p.split(",").map(Number));
// The plot area of a panel alone, 210 high, 52 at its left, of no y title.
const FRAME = [52, 8, 458, 180];
const within = (p, frame = FRAME) =>
  p[0] >= frame[0] - 0.05 &&
  p[0] <= frame[2] + 0.05 &&
  p[1] >= frame[1] - 0.05 &&
  p[1] <= frame[3] + 0.05;

// A description with every part.
const EVERY = {
  x: { label: "frequency", unit: "Hz", log: true, title: "frequency" },
  left: 60,
  panels: [
    {
      title: "gain, dB",
      y: { label: "gain", unit: "dB", headroom: 0.08, ticks: { count: 4 } },
      series: [
        curve([1, 10, 100, 1000], [40, 38, 20, 0], "faint"),
        curve([1, 10, 100, 1000], [41, 39, 21, 1], "other"),
        curve([1, 10, 100, 1000], [42, 40, 22, 2], "chosen", {
          readout: true,
        }),
      ],
      markers: [{ x: 200, y: 0, label: "unity gain", below: true }],
      lines: [
        {
          axis: "y",
          at: 30,
          role: "limit",
          label: "limit ≥ 30 dB",
          forbidden: "lower",
        },
        { axis: "y", at: 25, role: "sibling", label: "theirs" },
      ],
    },
    {
      title: "phase, °",
      y: { label: "phase", unit: "°", ticks: { count: 4 } },
      series: [curve([1, 10, 100, 1000], [0, -10, -60, -110])],
      lines: [{ axis: "x", at: 200, role: "ref", label: "f₀" }],
    },
  ],
  notes: ["No curve was kept."],
  legend: {
    title: "the chosen condition, the other stage and the other conditions",
    entries: [
      { swatch: "chosen", text: "tt, 27 °C" },
      { swatch: "other", text: "pre-layout" },
      { swatch: "faint", text: "the others" },
    ],
  },
  caption: { text: "How this is read.", open: false },
};

test("a description is plain data: it is drawn the same after a trip through JSON", () => {
  const copy = JSON.parse(JSON.stringify(EVERY));
  assert.deepEqual(copy, EVERY);
  assert.equal(figure(copy).outerHTML, figure(EVERY).outerHTML);
});

test("a figure is each panel's title and plot, top to bottom, its notes, then its legend row", () => {
  const node = figure(EVERY);
  assert.equal(node.getAttribute("class"), "lv-figure");
  assert.equal(HOST, "lv-figure");
  assert.ok(isFigure(node));
  assert.ok(!isFigure(node.firstElementChild));
  assert.deepEqual(
    [...node.children].map((c) => c.localName + "." + c.getAttribute("class")),
    [
      "div.ptitle",
      "div.lv-plot",
      "div.ptitle",
      "div.lv-plot",
      "div.fcap",
      "details.howread",
    ],
  );
  assert.deepEqual(texts(node, ".ptitle"), ["gain, dB", "phase, °"]);
  assert.equal(node.children[4].textContent, "No curve was kept.");
  // Every part of each panel drawn: its curves by role, its marker, its
  // lines, the forbidden band, the crosshair of the curve read out.
  const [gain, phase] = node.querySelectorAll("svg");
  assert.deepEqual(
    [...gain.querySelectorAll("polyline")].map((p) => p.getAttribute("class")),
    ["fam", "oth", "main"],
  );
  assert.equal(gain.querySelectorAll("circle.mk").length, 1);
  assert.equal(gain.querySelectorAll("line.lim").length, 2);
  assert.equal(gain.querySelectorAll("line.lim.sib").length, 1);
  assert.equal(gain.querySelectorAll("rect.zonef").length, 1);
  assert.equal(gain.querySelectorAll(".ch, .chd").length, 2);
  assert.equal(phase.querySelectorAll("line.ref").length, 1);
  assert.equal(phase.querySelectorAll(".ch").length, 0);
  for (const label of ["unity gain", "limit ≥ 30 dB", "theirs"])
    assert.ok(texts(gain).includes(label), label);
  assert.ok(texts(phase).includes("f₀"));
});

test("the legend row: a swatch for each entry, its whole words on hover; how the figure is read behind a disclosure at its end", () => {
  const row = figure(EVERY).querySelector("details.howread");
  assert.equal(row.hasAttribute("open"), false);
  const summary = row.querySelector("summary");
  const legend = summary.querySelector(".clegend");
  assert.equal(legend.getAttribute("title"), EVERY.legend.title);
  assert.deepEqual(
    [...legend.children].map((s) => [
      s.querySelector("i").getAttribute("class"),
      s.textContent,
    ]),
    [
      ["m", "tt, 27 °C"],
      ["d", "pre-layout"],
      ["f", "the others"],
    ],
  );
  assert.equal(summary.querySelector(".hr").textContent, "how this is read");
  assert.equal(
    row.querySelector(":scope > .fcap").textContent,
    "How this is read.",
  );
  // Open as the caller keeps it.
  const open = figure({ ...EVERY, caption: { text: "Read.", open: true } });
  assert.equal(open.querySelector("details.howread").getAttribute("open"), "");
});

test("a legend without a caption stands alone; a caption without a legend has an empty row; of neither, no row", () => {
  const alone = figure({ ...EVERY, caption: null });
  const last = alone.lastElementChild;
  assert.equal(last.localName, "span");
  assert.equal(last.getAttribute("class"), "clegend");
  assert.equal(alone.querySelector("details"), null);
  const bare = figure({ ...EVERY, legend: null });
  const summary = bare.querySelector("details.howread > summary");
  assert.equal(summary.querySelector(".clegend").children.length, 0);
  const empty = figure({
    ...EVERY,
    legend: { entries: [] },
    caption: { text: "" },
  });
  assert.equal(empty.lastElementChild.getAttribute("class"), "fcap");
  assert.equal(empty.querySelector(".clegend"), null);
});

test("a figure of no panels is its legend row alone; of nothing, empty", () => {
  const row = figure({
    panels: [],
    legend: EVERY.legend,
    caption: EVERY.caption,
  });
  assert.deepEqual(
    [...row.children].map((c) => c.localName),
    ["details"],
  );
  assert.equal(figure({}).children.length, 0);
});

// The domains.

test("domains from the data: x the extent of what is drawn up it, y that padded, with headroom above", () => {
  const [drawn] = resolve({
    panels: [
      {
        x: { include: [-2] },
        y: { headroom: 0.1 },
        series: [
          curve([1, 3], [0, 10]),
          { kind: "points", points: [{ x: 4, y: 2 }] },
          { kind: "bars", bars: [{ x0: 0, x1: 0.5, n: 12 }] },
        ],
        markers: [{ x: 5, y: -1 }],
        lines: [
          { axis: "x", at: 6 },
          { axis: "y", at: 20 },
        ],
      },
    ],
  });
  assert.deepEqual(drawn.x.dom, [-2, 6]);
  // -1 to 20, 5% either side, then a tenth more above.
  nearAll(drawn.y.dom, [-2.05, 21.05 + 2.31]);
  assert.deepEqual(drawn.layout, { width: WIDTH, height: 210, left: 52 });
});

test("a row's labels count to y's domain; values that a scale can't place don't", () => {
  const [rows] = resolve({
    panels: [
      {
        rowLabels: [{ y: 0 }, { y: 3 }],
        series: [curve([0, NaN], [1, Infinity])],
      },
    ],
  });
  assert.deepEqual(rows.x.dom, [-0.1, 0.1]);
  nearAll(rows.y.dom, [-0.15, 3.15]);
});

test("a log axis from the data: its positive values, widened by 1.3, no headroom; its ticks its decades", () => {
  const [drawn] = resolve({
    panels: [
      {
        x: { log: true, unit: "Hz" },
        y: { log: true, unit: "V", headroom: 0.5 },
        series: [curve([0, 10, 1000], [0, 0.01, 1])],
      },
    ],
  });
  assert.deepEqual(drawn.x.dom, [10, 1000]);
  nearAll(drawn.y.dom, [0.01 / 1.3, 1.3]);
  assert.deepEqual(
    drawn.x.ticks.map(([, label]) => label),
    ["10 Hz", "100 Hz", "1 kHz"],
  );
  assert.deepEqual(
    drawn.y.ticks.map(([, label]) => label),
    ["10 mV", "100 mV", "1 V"],
  );
});

test("a given domain is kept; given ticks are those within it; a panel of nothing has 0 to 1, of a log axis 1 to 10", () => {
  const [given, nothing, logNothing] = resolve({
    panels: [
      {
        x: {
          domain: [0, 2],
          ticks: [
            [0, "tt"],
            [1, "ss"],
            [3, "ff"],
          ],
        },
        y: { domain: [5, -1], ticks: [] },
        series: [curve([0, 10], [0, 10])],
      },
      {},
      { x: { log: true }, y: { log: true } },
    ],
  });
  assert.deepEqual(given.x.dom, [0, 2]);
  assert.deepEqual(given.y.dom, [5, -1]);
  assert.deepEqual(given.x.ticks, [
    [0, "tt"],
    [1, "ss"],
  ]);
  assert.deepEqual(given.y.ticks, []);
  assert.deepEqual(nothing.x.dom, [0, 1]);
  assert.deepEqual(nothing.y.dom, [0, 1]);
  assert.deepEqual(logNothing.x.dom, [1, 10]);
  assert.deepEqual(logNothing.y.dom, [1, 10]);
});

test("resolve fits domains of 500 000-sample curves, points and bars without exceeding the call stack", () => {
  const n = 500_000;
  const cx = new Array(n);
  const cy = new Array(n);
  for (let i = 0; i < n; i++) {
    cx[i] = i;
    cy[i] = i * 2 - 100;
  }
  const [fromCurve] = resolve({
    panels: [{ series: [curve(cx, cy)] }],
  });
  assert.deepEqual(fromCurve.x.dom, [0, n - 1]);
  nearAll(fromCurve.y.dom, [
    -100 - 2 * (n - 1) * 0.05,
    2 * (n - 1) - 100 + 2 * (n - 1) * 0.05,
  ]);
  const m = 200_000;
  const pts = new Array(m);
  const bars = new Array(m);
  for (let i = 0; i < m; i++) {
    pts[i] = { x: i, y: i + 1 };
    bars[i] = { x0: i, x1: i + 0.5, n: i };
  }
  const [fromPoints, fromBars] = resolve({
    panels: [
      { series: [{ kind: "points", points: pts }] },
      { series: [{ kind: "bars", bars }] },
    ],
  });
  assert.deepEqual(fromPoints.x.dom, [0, m - 1]);
  assert.deepEqual(fromBars.x.dom, [0, m - 0.5]);
});

test("resolve skips holes in a series' points and bars", () => {
  const pts = [, { x: 1, y: 2 }, { x: 4, y: 5 }]; // eslint-disable-line no-sparse-arrays
  const bars = [, { x0: 1, x1: 4, n: 2 }]; // eslint-disable-line no-sparse-arrays
  const [fromPoints, fromBars] = resolve({
    panels: [
      { series: [{ kind: "points", points: pts }] },
      { series: [{ kind: "bars", bars }] },
    ],
  });
  assert.deepEqual(fromPoints.x.dom, [1, 4]);
  assert.deepEqual(fromBars.x.dom, [1, 4]);
});

test("a panel of nothing, or of a degenerate curve, is drawn: its frame and ticks, no curve", () => {
  const node = figure({
    panels: [
      { series: [] },
      { series: [curve([], [])] },
      { series: [curve([2, 2], [5, 5])] },
    ],
  });
  const plots = node.querySelectorAll("svg.plot");
  assert.equal(plots.length, 3);
  assert.equal(plots[0].querySelectorAll("polyline").length, 0);
  assert.equal(plots[1].querySelectorAll("polyline").length, 0);
  // A curve of one place: its x domain, of no width, widened by a tenth
  // either side, its y domain its value padded; drawn at the middle of
  // its plot area, of three panels stacked 142 high.
  const [one] = resolve({ panels: [{ series: [curve([2, 2], [5, 5])] }] });
  nearAll(one.x.dom, [1.8, 2.2]);
  nearAll(one.y.dom, [4.45, 5.55]);
  assert.equal(
    plots[2].querySelector("polyline").getAttribute("points"),
    "255.0,60.0 255.0,60.0",
  );
  // Of a log axis halved and doubled; of 0, ±0.1.
  const [log, zero] = resolve({
    panels: [
      { x: { log: true }, series: [curve([10], [1])] },
      { x: { domain: [0, 0] }, y: { domain: [3, 3] } },
    ],
  });
  assert.deepEqual(log.x.dom, [5, 20]);
  assert.deepEqual(zero.x.dom, [-0.1, 0.1]);
  nearAll(zero.y.dom, [2.7, 3.3]);
  assert.ok(texts(plots[0]).length > 0);
});

test("panels on a shared x axis: one axis, stated once, one domain of every panel's data; its labels and title under the last alone, the others lower", () => {
  const description = {
    x: { title: "time", unit: "s" },
    panels: [
      { series: [curve([1, 2], [0, 1])] },
      // A panel's own x is no part of a shared axis's figure.
      {
        x: { unit: "ms", domain: [0, 1000] },
        series: [curve([0.5, 1.5], [3, 4])],
      },
      { series: [curve([1.2, 1.4], [3, 4])] },
    ],
  };
  const drawn = resolve(description);
  for (const d of drawn) {
    assert.deepEqual(d.x.dom, [0.5, 2]);
    assert.equal(d.x.unit, "s");
  }
  assert.deepEqual(
    drawn.map((d) => [d.x.hide, d.layout.height]),
    [
      [true, 118],
      [true, 118],
      [false, 142],
    ],
  );
  const plots = figure(description).querySelectorAll("svg");
  assert.equal(texts(plots[0]).includes("time"), false);
  assert.equal(texts(plots[2]).includes("time"), true);
  assert.ok(texts(plots[2]).includes("2 s"));
  // Not shared: each its own, every one labelled, 142 high.
  const { x, ...apart } = description;
  assert.ok(x);
  const own = resolve(apart);
  assert.deepEqual(own[0].x.dom, [1, 2]);
  assert.deepEqual(own[1].x.dom, [0, 1000]);
  assert.equal(own[1].x.unit, "ms");
  assert.deepEqual(
    own.map((d) => [d.x.hide, d.layout.height]),
    [
      [false, 142],
      [false, 142],
      [false, 142],
    ],
  );
});

test("every panel of a figure stands in one plot frame: the figure's left room, whatever their heights", () => {
  const description = {
    x: {},
    left: 76,
    panels: [
      { height: 100, series: [curve([0, 1], [0, 1])] },
      { y: { title: "a title" }, series: [curve([0, 1], [5, 9])] },
    ],
  };
  for (const d of resolve(description)) assert.equal(d.layout.left, 76);
  // The same x at the same place in each.
  const [top, bottom] = figure(description).querySelectorAll("svg");
  const ends = (svg) =>
    pointsOf(svg.querySelector("polyline")).map((p) => p[0]);
  assert.deepEqual(ends(top), [76, 458]);
  assert.deepEqual(ends(bottom), [76, 458]);
  assert.equal(resolve({ panels: [{}] })[0].layout.left, 52);
});

test("a log axis from the data spans its positive values; a given log domain it can't place is fitted instead", () => {
  const sweep = [0, 1, 10, 100];
  const [shared] = resolve({
    x: { log: true, extent: "chosen" },
    panels: [{ series: [curve(sweep, [1, 2, 3, 4])] }],
  });
  assert.deepEqual(shared.x.dom, [1, 100]);
  const [given] = resolve({
    panels: [
      {
        x: { log: true, domain: [0, 100] },
        series: [curve(sweep, [1, 2, 3, 4])],
      },
    ],
  });
  assert.deepEqual(given.x.dom, [1, 100]);
  // Of the shared axis too, across its panels.
  const logs = resolve({
    x: { log: true },
    panels: [
      { series: [curve([0, 10], [0, 1])] },
      { series: [curve([100, 1000], [0, 1])] },
    ],
  });
  assert.deepEqual(logs[0].x.dom, [10, 1000]);
});

test("an extent of the chosen curves alone: the faint and dashed ones, wider, are cut to it", () => {
  const description = {
    x: { extent: "chosen" },
    panels: [
      {
        series: [
          curve([-5, 5], [0, 1], "faint"),
          curve([-2, 3], [0, 1], "other"),
          curve([0, 1], [0, 1], "chosen"),
        ],
        lines: [{ axis: "x", at: 4, role: "ref" }],
      },
    ],
  };
  assert.deepEqual(resolve(description)[0].x.dom, [0, 1]);
  const svg = figure(description).querySelector("svg");
  for (const line of svg.querySelectorAll("polyline"))
    for (const p of pointsOf(line)) assert.ok(within(p), p);
  assert.equal(svg.querySelectorAll("line.ref").length, 0);
  // Of everything drawn, by default.
  assert.deepEqual(resolve({ ...description, x: {} })[0].x.dom, [-5, 5]);
});

test("a panel's height and the figure's left room as given", () => {
  const [drawn] = resolve({ left: 128, panels: [{ height: 300 }] });
  assert.deepEqual(drawn.layout, { width: WIDTH, height: 300, left: 128 });
  const svg = figure({ left: 128, panels: [{ height: 300 }] }).querySelector(
    "svg",
  );
  assert.equal(svg.getAttribute("viewBox"), "0 0 470 300");
});

// Drawn again at a narrower range.

const WIDE = {
  panels: [
    {
      x: { ticks: { count: 5, style: "number" } },
      y: { domain: [0, 10], ticks: { count: 5, style: "number" } },
      series: [
        curve([0, 2, 4, 6, 8, 10], [0, 2, 4, 6, 8, 10], "chosen", {
          readout: true,
        }),
        curve([0, 10], [10, 0], "faint"),
        {
          kind: "bars",
          bars: [
            { x0: 1, x1: 3, n: 5, tip: "1 to 3" },
            { x0: 7, x1: 9, n: 5, tip: "7 to 9" },
          ],
        },
        {
          kind: "points",
          points: [
            { x: 3, y: 3, tip: "in" },
            { x: 9, y: 9, tip: "out" },
          ],
        },
      ],
      markers: [
        { x: 3, y: 3, label: "kept" },
        { x: 8, y: 8, label: "dropped" },
      ],
      lines: [
        {
          axis: "x",
          at: 3.5,
          role: "limit",
          label: "in view",
          forbidden: "upper",
        },
        {
          axis: "x",
          at: 9,
          role: "limit",
          label: "out of view",
          forbidden: "lower",
        },
      ],
      rowLabels: [
        { y: 2, text: "low row" },
        { y: 9, text: "high row" },
      ],
    },
  ],
};

test("drawn again at a narrower range: curves and bars cut to the plot area, what is outside left out, ticks taken anew", () => {
  const node = figure(WIDE);
  const before = node.querySelector("svg");
  assert.deepEqual(texts(before, "text").slice(6, 12), [
    "0",
    "2",
    "4",
    "6",
    "8",
    "10",
  ]);
  redraw(node, { panels: [{ x: [2, 4], y: [2, 4] }] });
  assert.deepEqual(rangeOf(node), { panels: [{ x: [2, 4], y: [2, 4] }] });
  const svg = node.querySelector("svg");
  assert.notEqual(svg, before);
  assert.equal(node.querySelectorAll("svg.plot").length, 1);
  const all = texts(svg);
  // Both axes' ticks at 0.5 apart.
  for (const tick of ["2", "2.5", "3", "3.5", "4"])
    assert.ok(all.includes(tick), tick);
  for (const tick of ["0", "6", "10"]) assert.ok(!all.includes(tick), tick);
  for (const line of svg.querySelectorAll("polyline"))
    for (const p of pointsOf(line)) assert.ok(within(p), p);
  // The chosen curve runs corner to corner, its points outside left out;
  // the faint one, never within the range, is not drawn.
  assert.deepEqual(pointsOf(svg.querySelector("polyline.main")), [
    [52, 180],
    [458, 8],
  ]);
  assert.equal(svg.querySelector("polyline.fam"), null);
  for (const bar of svg.querySelectorAll("rect.barx")) {
    const x = Number(bar.getAttribute("x"));
    const w = Number(bar.getAttribute("width"));
    assert.ok(x >= 52 && x + w <= 458);
  }
  assert.deepEqual(
    [...svg.querySelectorAll("rect.barx")].map((b) =>
      b.getAttribute("data-tip"),
    ),
    ["1 to 3"],
  );
  assert.deepEqual(
    [...svg.querySelectorAll("circle.pt")].map((p) =>
      p.getAttribute("data-tip"),
    ),
    ["in"],
  );
  assert.equal(svg.querySelectorAll("circle.mk").length, 1);
  assert.equal(svg.querySelectorAll("line.lim").length, 1);
  assert.equal(svg.querySelectorAll("rect.zonef").length, 1);
  assert.ok(
    all.includes("kept") && all.includes("in view") && all.includes("low row"),
  );
  for (const gone of ["dropped", "out of view", "high row"])
    assert.ok(!all.includes(gone), gone);
  for (const t of svg.querySelectorAll("text.halo"))
    assert.ok(
      within([Number(t.getAttribute("x")), Number(t.getAttribute("y"))]),
    );
});

test("drawn again without a range, at its domains; the description kept, unchanged", () => {
  const node = figure(WIDE);
  const html = node.outerHTML;
  redraw(node, { panels: [{ x: [2, 4] }] });
  assert.notEqual(node.outerHTML, html);
  redraw(node);
  assert.equal(node.outerHTML, html);
  assert.deepEqual(rangeOf(node), {});
  assert.equal(descriptionOf(node), WIDE);
  assert.equal(descriptionOf(document.createElement("div")), null);
  // A node that is no figure is left as it is.
  const other = document.createElement("div");
  other.textContent = "mine";
  redraw(other, { x: [0, 1] });
  update(other, WIDE);
  assert.equal(other.textContent, "mine");
});

test("a range's x is the shared axis's, its panels' each a panel's y by its index; the others keep their domains", () => {
  const description = {
    x: {},
    panels: [
      { series: [curve([0, 10], [0, 10])] },
      { series: [curve([0, 10], [100, 200])] },
    ],
  };
  const drawn = resolve(description, {
    x: [4, 6],
    panels: [null, { y: [140, 160] }],
  });
  assert.deepEqual(drawn[0].x.dom, [4, 6]);
  assert.deepEqual(drawn[1].x.dom, [4, 6]);
  nearAll(drawn[0].y.dom, [-0.5, 10.5]);
  assert.deepEqual(drawn[1].y.dom, [140, 160]);
  // A figure may be drawn at a range from the first.
  const node = figure(description, { x: [4, 6] });
  assert.ok(texts(node.querySelectorAll("svg")[1]).includes("5"));
});

test("the crosshair reads out a figure's curve, at a narrower range of its points in view alone", () => {
  document.body.replaceChildren();
  const node = figure(WIDE);
  document.body.appendChild(node);
  const svg = () => {
    const found = node.querySelector("svg");
    found.getBoundingClientRect = () => ({
      left: 0,
      top: 0,
      width: WIDTH,
      height: 210,
    });
    return found;
  };
  const s0 = svg();
  assert.equal(
    crosshair({ target: s0, clientX: 458, clientY: readoutOf(s0).Y(10) }),
    "10: 10",
  );
  redraw(node, { panels: [{ x: [2, 4] }] });
  const s1 = svg();
  assert.equal(
    crosshair({ target: s1, clientX: 458, clientY: readoutOf(s1).Y(4) }),
    "4: 4",
  );
});

// Gaps.

test("a gap is null: a description with gaps is drawn the same after JSON, each a break, no 0", () => {
  const description = {
    panels: [
      {
        series: [
          curve([0, 1, 2, 3, 4], [1, 2, NaN, 3, 4], "chosen", {
            readout: true,
          }),
          curve([0, 1, 2], [5, null, 6], "faint"),
        ],
        markers: [{ x: 2, y: null, label: "nowhere" }],
      },
    ],
  };
  const copy = JSON.parse(JSON.stringify(description));
  assert.equal(copy.panels[0].series[0].y[2], null);
  const drawn = figure(copy);
  assert.equal(drawn.outerHTML, figure(description).outerHTML);
  const svg = drawn.querySelector("svg");
  assert.deepEqual(
    [...svg.querySelectorAll("polyline.main")].map((l) => pointsOf(l).length),
    [2, 2],
  );
  assert.equal(svg.querySelectorAll("polyline.fam").length, 0);
  assert.equal(svg.querySelectorAll("circle.mk").length, 0);
  // The y domain spans 1 to 6, not 0.
  nearAll(resolve(copy)[0].y.dom, [0.75, 6.25]);
  document.body.replaceChildren(drawn);
  svg.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: WIDTH,
    height: 210,
  });
  // At the gap x = 2 (px 255), nothing is read out; at x = 1, y = 2 reads out.
  assert.equal(crosshair({ target: svg, clientX: 255, clientY: 120 }), null);
  const gapRead = readoutOf(svg);
  assert.equal(
    crosshair({ target: svg, clientX: gapRead.X(1), clientY: gapRead.Y(2) }),
    "1: 2",
  );
});

// The figure's state on its host.

const OF = (y, caption = { text: "Read me.", open: false }) => ({
  panels: [
    {
      x: { ticks: { count: 5, style: "number" } },
      series: [
        curve([0, 1, 2], y, "chosen", { readout: true }),
        {
          kind: "points",
          points: [{ x: 1, y: y[1], tip: "at " + y[1], data: { cond: y[1] } }],
        },
      ],
    },
  ],
  caption,
});

test("a figure updated is drawn of its new description, and drawn again of it, never of the one before", () => {
  const host = figure(OF([0, 1, 2]));
  const fresh = OF([5, 6, 7]);
  update(host, fresh);
  assert.equal(descriptionOf(host), fresh);
  const point = () => host.querySelector("circle.pt");
  assert.equal(point().getAttribute("data-cond"), "6");
  redraw(host, { panels: [{ x: [0.5, 1.5] }] });
  assert.equal(point().getAttribute("data-cond"), "6");
  assert.equal(point().getAttribute("data-tip"), "at 6");
  // Updated of the same axes, it keeps its range; of others, it is drawn
  // at the new description's domains.
  update(host, OF([0, 1, 2]));
  assert.deepEqual(rangeOf(host), { panels: [{ x: [0.5, 1.5] }] });
  assert.equal(point().getAttribute("data-cond"), "1");
  const other = OF([0, 1, 2]);
  other.panels[0].x.unit = "s";
  update(host, other);
  assert.deepEqual(rangeOf(host), {});
});

test("a caption that the reader opened stays open across a redraw and an update, one closed stays closed", () => {
  const host = figure(OF([0, 1, 2]));
  const details = () => host.querySelector(":scope > details.howread");
  assert.equal(details().hasAttribute("open"), false);
  details().setAttribute("open", "");
  redraw(host, { panels: [{ x: [0, 1] }] });
  assert.equal(details().hasAttribute("open"), true);
  update(host, OF([5, 6, 7]));
  assert.equal(details().hasAttribute("open"), true);
  details().removeAttribute("open");
  update(host, OF([5, 6, 7], { text: "Read me.", open: true }));
  assert.equal(details().hasAttribute("open"), false);
  // A new figure opens as its description says.
  assert.ok(
    figure(OF([0, 1, 2], { text: "Read.", open: true }))
      .querySelector("details")
      .hasAttribute("open"),
  );
});

test("a sample with a gap in either coordinate counts to neither axis's domain, nor a curve of gaps alone", () => {
  const of = (series) => resolve({ panels: [{ series }] })[0];
  const plain = of([curve([1, 2], [5, 6])]);
  for (const series of [
    // Its y a gap at x 99; its x a gap at y 92.
    [curve([1, 2, 99], [5, 6, null])],
    [curve([1, undefined, 2], [5, 92, 6])],
    // A curve of gaps alone beside it, and a point with a gap.
    [curve([1, 2], [5, 6]), curve([50, 60], [null, NaN], "faint")],
    [
      curve([1, 2], [5, 6]),
      {
        kind: "points",
        points: [
          { x: 70, y: null },
          { x: "a", y: 80 },
        ],
      },
    ],
  ]) {
    const drawn = of(series);
    assert.deepEqual(drawn.x.dom, plain.x.dom, JSON.stringify(series));
    assert.deepEqual(drawn.y.dom, plain.y.dom, JSON.stringify(series));
  }
});

test("a domain given the other way round turns its axis: its bars as wide, mirrored, its ticks the same values", () => {
  const of = (domain, log) => ({
    panels: [
      {
        x: { domain, log, unit: "V" },
        y: { domain: [0, 4] },
        series: [
          log
            ? curve([1, 10, 100], [1, 2, 3])
            : { kind: "bars", bars: [{ x0: 0.3, x1: 0.4, n: 3 }] },
        ],
      },
    ],
  });
  const values = (d, range) =>
    resolve(d, range)[0]
      .x.ticks.map(([v]) => v)
      .sort((a, b) => a - b);
  assert.deepEqual(resolve(of([1, 0]))[0].x.dom, [1, 0]);
  assert.ok(values(of([1, 0])).length >= 3);
  assert.deepEqual(values(of([1, 0])), values(of([0, 1])));
  const bar = (d) => {
    const r = figure(d).querySelector("rect.barx");
    return [Number(r.getAttribute("x")), Number(r.getAttribute("width"))];
  };
  const [x, width] = bar(of([0, 1]));
  const [turnedX, turnedWidth] = bar(of([1, 0]));
  assert.ok(width > 30);
  near(turnedWidth, width);
  // Mirrored in the plot area, 52 to 458.
  near(turnedX + turnedWidth, 52 + 458 - x);
  // A log axis too.
  assert.ok(values(of([100, 1], true)).length >= 3);
  assert.deepEqual(values(of([100, 1], true)), values(of([1, 100], true)));
});

test("an axis turned round: a limit's forbidden side stays the side of its lesser or greater values, and a bar runs from 0 to its count", () => {
  const of = (x, y) => ({
    panels: [
      {
        x: { domain: x },
        y: { domain: y },
        series: [{ kind: "bars", bars: [{ x0: 2.5, x1: 3.5, n: 3 }] }],
        lines: [
          { axis: "x", at: 3, role: "limit", forbidden: "lower" },
          { axis: "y", at: 2, role: "limit", forbidden: "upper" },
        ],
      },
    ],
  });
  const boxes = (d, cls) =>
    [...figure(d).querySelectorAll("rect." + cls)].map((r) =>
      ["x", "y", "width", "height"].map((a) => Number(r.getAttribute(a))),
    );
  const right = of([2, 5], [0, 4]);
  const turned = of([5, 2], [4, 0]);
  // The plot area, 52 to 458 across and 8 to 180 down, mirrored.
  const mirror = ([x, y, w, h]) => [52 + 458 - x - w, 8 + 180 - y - h, w, h];
  for (const cls of ["zonef", "barx"]) {
    const a = boxes(right, cls);
    const b = boxes(turned, cls);
    assert.equal(a.length, cls === "zonef" ? 2 : 1, cls);
    assert.equal(b.length, a.length, cls);
    a.forEach((box, i) => nearAll(b[i], mirror(box)));
  }
  // The band of x's lower side at the left of its line, of the axis the
  // right way round; at its right, turned.
  const lineX = (d) =>
    Number(
      [...figure(d).querySelectorAll("line.lim")]
        .find((l) => l.getAttribute("x1") === l.getAttribute("x2"))
        .getAttribute("x1"),
    );
  assert.ok(boxes(right, "zonef")[0][0] < lineX(right));
  assert.ok(boxes(turned, "zonef")[0][0] >= lineX(turned) - 1e-9);
});

test("a sample that a log axis can't place counts to neither axis's domain", () => {
  const of = (series) =>
    resolve({ panels: [{ x: { log: true }, y: {}, series }] })[0];
  const plain = of([curve([1, 10], [5, 6])]);
  for (const series of [
    [curve([1, 10, 0], [5, 6, 100])],
    [curve([-3, 1, 10], [-50, 5, 6])],
    [curve([1, 10], [5, 6]), { kind: "points", points: [{ x: 0, y: 100 }] }],
  ]) {
    assert.deepEqual(of(series).x.dom, plain.x.dom, JSON.stringify(series));
    assert.deepEqual(of(series).y.dom, plain.y.dom, JSON.stringify(series));
  }
});

test("a caption opened or closed by its reader is in the host's state at once, before any redraw", () => {
  const host = figure(OF([0, 1, 2]));
  const details = host.querySelector(":scope > details.howread");
  const toggle = (open) => {
    if (open) details.setAttribute("open", "");
    else details.removeAttribute("open");
    details.dispatchEvent(new document.defaultView.Event("toggle"));
  };
  assert.equal(host.ledareFigure.open, false);
  toggle(true);
  assert.equal(host.ledareFigure.open, true);
  toggle(false);
  assert.equal(host.ledareFigure.open, false);
});

test("an update finishes a caption's closing transition before replacing it; a redraw, of the plots alone, leaves it closing", () => {
  const closing = () => {
    const host = figure(OF([0, 1, 2], { text: "Read me.", open: true }));
    const details = host.querySelector("details.howread");
    const run = { host, details, finished: false };
    setCaptionOpen(details, false, () => {
      run.finished = true;
      details.open = false;
      setCaptionOpen(details, false);
    });
    details.dispatchEvent(new document.defaultView.Event("toggle"));
    assert.ok(details.open);
    assert.equal(host.ledareFigure.open, false);
    return run;
  };
  const updated = closing();
  update(updated.host, OF([1, 2, 3]));
  assert.ok(updated.finished);
  assert.ok(!updated.host.querySelector("details.howread").open);
  // A redraw, as a zoom or a pan draws, replaces the plots alone: the same
  // caption goes on closing, the reader's intent in the host's state.
  const redrawn = closing();
  redraw(redrawn.host, { panels: [{ x: [0.5, 1.5] }] });
  assert.equal(redrawn.host.querySelector("details.howread"), redrawn.details);
  assert.ok(!redrawn.finished);
  assert.equal(redrawn.host.ledareFigure.open, false);
  update(redrawn.host, OF([1, 2, 3]));
  assert.ok(redrawn.finished);
  assert.ok(!redrawn.host.querySelector("details.howread").open);
});

test("a range whose ends are adjacent floats is drawn at once, of a linear and of a log axis", () => {
  for (const log of [false, true]) {
    const host = figure({
      panels: [{ x: { log }, series: [curve([0.5, 1, 2], [0, 1, 2])] }],
    });
    redraw(host, { panels: [{ x: [1, 1 + Number.EPSILON] }] });
    const svg = host.querySelector("svg");
    for (const line of svg.querySelectorAll("polyline"))
      for (const p of pointsOf(line)) assert.ok(p.every(Number.isFinite), p);
    assert.ok(svg.querySelectorAll("text").length < 40);
  }
});

// Zoom and pan, by the reader's own input, in jsdom: each plot as wide and
// tall on screen as its viewBox, at the page's top left.

const win = document.defaultView;
win.SVGElement.prototype.getBoundingClientRect = function () {
  const box = (this.getAttribute("viewBox") || "0 0 0 0").split(" ");
  const [width, height] = [Number(box[2]), Number(box[3])];
  return { left: 0, top: 0, width, height, right: width, bottom: height };
};

// One panel of 0 to 10 on both axes, its plot area 52 to 458 across and 8
// to 180 down; or two on a shared x axis.
const ZOOMABLE = () => ({
  panels: [
    {
      x: { domain: [0, 10] },
      y: { domain: [0, 10] },
      series: [
        curve([0, 5, 10], [0, 5, 10], "chosen", { readout: true }),
        {
          kind: "points",
          points: [{ x: 5, y: 5, tip: "the middle", data: { cond: 3 } }],
        },
      ],
    },
  ],
  caption: { text: "Read me.", open: false },
});
const X = (v) => 52 + v * 40.6;
const Y = (v) => 180 - v * 17.2;
const mounted = (description) => {
  const host = figure(description);
  document.body.replaceChildren(host);
  return host;
};
const plotOf = (host, k = 0) => host.querySelectorAll("svg.plot")[k];
const wheel = (target, x, y, more) =>
  target.dispatchEvent(
    new win.WheelEvent("wheel", {
      clientX: x,
      clientY: y,
      bubbles: true,
      cancelable: true,
      ...more,
    }),
  );
// A mouse's event, its first button held while it is pressed and moved.
const mouse = (target, type, x, y, more = {}) =>
  target.dispatchEvent(
    new win.MouseEvent(type, {
      clientX: x,
      clientY: y,
      button: 0,
      buttons: type === "pointerdown" || type === "pointermove" ? 1 : 0,
      bubbles: true,
      cancelable: true,
      ...more,
    }),
  );
// The share of a range at which `value` stands.
const share = (range, value) => (value - range[0]) / (range[1] - range[0]);

test("at its domains, a panel's wrapper is no scroller: no zoomed class, no style", () => {
  const host = mounted(ZOOMABLE());
  const wrapper = host.querySelector(".lv-plot");
  assert.ok(!wrapper.classList.contains("zoomed"));
  for (const node of [wrapper, wrapper.firstChild, plotOf(host)])
    assert.equal(node.getAttribute("style"), null);
});

test("Ctrl or ⌘ and the wheel zoom both axes about the point under the pointer; the wheel alone does nothing", () => {
  const host = mounted(ZOOMABLE());
  assert.ok(wheel(plotOf(host), X(2.5), Y(7.5), { deltaY: -100 }));
  assert.deepEqual(rangeOf(host), {});
  assert.ok(
    !wheel(plotOf(host), X(2.5), Y(7.5), { deltaY: -100, ctrlKey: true }),
  );
  const { x, y } = rangeOf(host).panels[0];
  // By e^0.5, the values under the pointer where they were.
  near(10 / (x[1] - x[0]), Math.exp(0.5));
  near(share(x, 2.5), 0.25);
  near(share(y, 7.5), 0.75);
  const wrapper = host.querySelector(".lv-plot");
  assert.ok(wrapper.classList.contains("zoomed"));
  assert.equal(wrapper.style.aspectRatio, "470 / 210");
  // The surface's size in shares of the wrapper's, the plot as wide as it.
  const across = 100 * (1 + ((Math.exp(0.5) - 1) * 406) / 470);
  assert.ok(
    Math.abs(parseFloat(wrapper.firstChild.style.width) - across) < 1e-3,
  );
  assert.ok(
    Math.abs(parseFloat(plotOf(host).style.width) - 10000 / across) < 1e-3,
  );
  // ⌘ the same; and out again, past the domains, at them.
  wheel(plotOf(host), X(5), Y(5), { deltaY: -100, metaKey: true });
  wheel(plotOf(host), X(5), Y(5), { deltaY: 400, ctrlKey: true });
  assert.deepEqual(rangeOf(host), {});
  assert.ok(!wrapper.classList.contains("zoomed"));
});

test("a zoom stops at its most, 64 times; one of under two pixels' scroll range stands, its panel no scroller", () => {
  const host = mounted(ZOOMABLE());
  for (let i = 0; i < 40; i++)
    wheel(plotOf(host), X(5), Y(5), { deltaY: -300, ctrlKey: true });
  const { x, y } = rangeOf(host).panels[0];
  near(x[1] - x[0], 10 / 64);
  near(y[1] - y[0], 10 / 64);
  const other = mounted(ZOOMABLE());
  // e^0.001: a scroll range of 0.4 px across, 0.17 down.
  wheel(plotOf(other), X(5), Y(5), { deltaY: -0.2, ctrlKey: true });
  const slight = rangeOf(other).panels[0];
  near(10 / (slight.x[1] - slight.x[0]), Math.exp(0.001));
  const wrapper = other.querySelector(".lv-plot");
  assert.ok(!wrapper.classList.contains("zoomed"));
  assert.equal(wrapper.getAttribute("style"), null);
  assert.equal(wrapper.getAttribute("tabindex"), null);
});

test("a slow pinch's many small steps add up: each stands, and their sum zooms", () => {
  const host = mounted(ZOOMABLE());
  // Sixty steps of e^0.001 each: e^0.06 in all.
  for (let i = 0; i < 60; i++)
    assert.ok(
      !wheel(plotOf(host), X(5), Y(5), { deltaY: -0.2, ctrlKey: true }),
    );
  const { x } = rangeOf(host).panels[0];
  near(10 / (x[1] - x[0]), Math.exp(0.06));
  const wrapper = host.querySelector(".lv-plot");
  assert.ok(wrapper.classList.contains("zoomed"));
  // A scroller, but no tab stop of its own.
  assert.equal(wrapper.getAttribute("tabindex"), "-1");
});

test("an axis whose ticks are given zooms no narrower than to show two of them", () => {
  const description = ZOOMABLE();
  description.panels[0].x = {
    domain: [-0.5, 4.5],
    ticks: [0, 1, 2, 3, 4].map((v) => [v, "c" + v]),
  };
  const host = mounted(description);
  for (let i = 0; i < 20; i++)
    wheel(plotOf(host), 255, Y(5), { deltaY: -300, ctrlKey: true });
  const { x, y } = rangeOf(host).panels[0];
  near(x[1] - x[0], 2);
  near(y[1] - y[0], 10 / 64);
  const labels = texts(plotOf(host)).filter((t) => /^c\d$/.test(t));
  assert.ok(labels.length >= 2, String(labels));
});

test("panels on a shared x axis zoom across together, up each its own, and stay aligned", () => {
  const host = mounted({
    x: {},
    panels: [
      { series: [curve([0, 10], [0, 10])] },
      { series: [curve([0, 10], [100, 200])] },
    ],
  });
  const second = plotOf(host, 1);
  const frame = { top: 8, bottom: 142 - 30 };
  wheel(second, X(2.5), (frame.top + frame.bottom) / 2, {
    deltaY: -100,
    ctrlKey: true,
  });
  const range = rangeOf(host);
  near(share(range.x, 2.5), 0.25);
  assert.equal(range.panels[0], null);
  assert.ok(range.panels[1].y);
  // The same x at the same place in both.
  const across = (svg) =>
    [...svg.querySelectorAll("line.gridl")]
      .filter((l) => l.getAttribute("x1") === l.getAttribute("x2"))
      .map((l) => l.getAttribute("x1"));
  assert.ok(across(plotOf(host, 0)).length >= 2);
  assert.deepEqual(across(plotOf(host, 0)), across(plotOf(host, 1)));
});

test("a native scroll of a zoomed panel pans it: its range from its scroll position, of a shared x axis every panel's", () => {
  const host = mounted({
    x: {},
    panels: [
      { series: [curve([0, 10], [0, 10])] },
      { series: [curve([0, 10], [100, 200])] },
    ],
  });
  wheel(plotOf(host, 0), X(5), 60, { deltaY: -139, ctrlKey: true });
  const before = rangeOf(host).x;
  const width = before[1] - before[0];
  const wrapper = host.querySelectorAll(".lv-plot")[0];
  // jsdom lays nothing out: the scroll position as the browser would set it.
  const left = 100;
  Object.defineProperty(wrapper, "scrollLeft", {
    value: left,
    configurable: true,
  });
  Object.defineProperty(wrapper, "scrollTop", {
    value: wrapper.expected[1],
    configurable: true,
  });
  wrapper.dispatchEvent(new win.Event("scroll"));
  const after = rangeOf(host).x;
  near(after[1] - after[0], width);
  // 100 px of a plot area of 406 px, of the zoomed domain's 406 / width·10.
  near(after[0], (left / 406) * width);
  const across = (svg) =>
    [...svg.querySelectorAll("line.gridl")]
      .filter((l) => l.getAttribute("x1") === l.getAttribute("x2"))
      .map((l) => l.getAttribute("x1"));
  assert.ok(across(plotOf(host, 0)).length >= 2);
  assert.deepEqual(across(plotOf(host, 0)), across(plotOf(host, 1)));
  // A scroll that the host placed itself is none.
  const drawn = plotOf(host, 0);
  wrapper.dispatchEvent(new win.Event("scroll"));
  assert.equal(plotOf(host, 0), drawn);
});

test("a dragged rectangle zooms to what it encloses; its click reaches no one", () => {
  const host = mounted(ZOOMABLE());
  const clicks = [];
  document.body.addEventListener("click", (e) => clicks.push(e.target));
  mouse(plotOf(host), "pointerdown", X(2.5), Y(7.5));
  mouse(win, "pointermove", X(4), Y(4));
  mouse(win, "pointermove", X(5), Y(2.5));
  // While it is dragged the host says so, and the crosshair reads
  // nothing out, as its text would stand over the rectangle.
  assert.ok(host.hasAttribute("data-dragging"));
  assert.equal(
    crosshair({ target: plotOf(host), clientX: X(4), clientY: Y(4) }),
    null,
  );
  // The rectangle drawn while it is dragged.
  const box = plotOf(host).querySelector("rect.zbox");
  near(Number(box.getAttribute("x")), X(2.5));
  near(Number(box.getAttribute("width")), X(5) - X(2.5));
  mouse(win, "pointerup", X(5), Y(2.5));
  mouse(plotOf(host), "click", X(5), Y(2.5));
  const { x, y } = rangeOf(host).panels[0];
  nearAll(x, [2.5, 5]);
  nearAll(y, [2.5, 7.5]);
  assert.equal(clicks.length, 0);
  assert.equal(host.querySelector("rect.zbox"), null);
  // Released: the readout again (on the zoomed curve at x = 3.75, y = 3.75 ->
  // mid-x, 25% up the zoomed y range [2.5, 7.5] -> py = 137).
  assert.ok(!host.hasAttribute("data-dragging"));
  assert.notEqual(
    crosshair({ target: plotOf(host), clientX: 255, clientY: 137 }),
    null,
  );
  // A drag across alone zooms across alone.
  const across = mounted(ZOOMABLE());
  mouse(plotOf(across), "pointerdown", X(2), Y(5));
  mouse(win, "pointermove", X(6), Y(5) + 1);
  mouse(win, "pointerup", X(6), Y(5) + 1);
  const only = rangeOf(across).panels[0];
  nearAll(only.x, [2, 6]);
  assert.equal(only.y, undefined);
});

test("a press that moves less than 3 px stays a click: a point is chosen, nothing zooms", () => {
  const host = mounted(ZOOMABLE());
  const clicks = [];
  document.body.addEventListener("click", (e) =>
    clicks.push(e.target.getAttribute("data-cond")),
  );
  const point = plotOf(host).querySelector("circle.pt");
  mouse(point, "pointerdown", X(5), Y(5));
  mouse(win, "pointermove", X(5) + 2, Y(5));
  // No drag yet: the readout stays.
  assert.ok(!host.hasAttribute("data-dragging"));
  mouse(win, "pointerup", X(5) + 2, Y(5));
  mouse(point, "click", X(5) + 2, Y(5));
  assert.deepEqual(clicks, ["3"]);
  assert.deepEqual(rangeOf(host), {});
  // Zoomed, its point still there to be clicked.
  wheel(plotOf(host), X(5), Y(5), { deltaY: -200, ctrlKey: true });
  mouse(plotOf(host).querySelector("circle.pt"), "click", X(5), Y(5));
  assert.deepEqual(clicks, ["3", "3"]);
});

test("a double-click zooms all the way out, to the figure's domains, as it was drawn", () => {
  const host = mounted(ZOOMABLE());
  const html = host.outerHTML;
  wheel(plotOf(host), X(3), Y(3), { deltaY: -300, ctrlKey: true });
  assert.notEqual(host.outerHTML, html);
  mouse(plotOf(host), "dblclick", X(3), Y(3));
  assert.deepEqual(rangeOf(host), {});
  assert.equal(host.outerHTML, html);
  // A touchscreen's double tap is the page's: the zoom stays.
  wheel(plotOf(host), X(3), Y(3), { deltaY: -300, ctrlKey: true });
  const zoomed = JSON.stringify(rangeOf(host));
  const touch = (type) => {
    const event = new win.MouseEvent(type, {
      clientX: X(3),
      clientY: Y(3),
      bubbles: true,
      cancelable: true,
    });
    Object.defineProperty(event, "pointerType", { value: "touch" });
    plotOf(host).dispatchEvent(event);
  };
  touch("pointerdown");
  mouse(plotOf(host), "dblclick", X(3), Y(3));
  assert.equal(JSON.stringify(rangeOf(host)), zoomed);
  // A mouse's press after it: its double-click zooms out again.
  mouse(plotOf(host), "pointerdown", X(3), Y(3));
  mouse(win, "pointerup", X(3), Y(3));
  mouse(plotOf(host), "dblclick", X(3), Y(3));
  assert.deepEqual(rangeOf(host), {});
});

test("the crosshair reads out at any zoom, between samples out of view too", () => {
  const host = mounted(ZOOMABLE());
  for (let i = 0; i < 3; i++)
    wheel(plotOf(host), X(2.5), Y(2.5), { deltaY: -300, ctrlKey: true });
  const read = crosshair({
    target: plotOf(host),
    clientX: X(2.5),
    clientY: Y(2.5),
  });
  const [x, y] = read.split(": ").map(Number);
  near(x, 2.5);
  near(y, 2.5);
});

test("a caption opened by its reader stays open through a zoom, a pan and a zoom out", () => {
  const host = mounted(ZOOMABLE());
  const details = () => host.querySelector(":scope > details.howread");
  details().setAttribute("open", "");
  details().dispatchEvent(new win.Event("toggle"));
  wheel(plotOf(host), X(5), Y(5), { deltaY: -300, ctrlKey: true });
  assert.ok(details().hasAttribute("open"));
  mouse(plotOf(host), "dblclick", X(5), Y(5));
  assert.ok(details().hasAttribute("open"));
});

test("a turned domain of no width on its scale is widened its own way round", () => {
  const turned = opened([1e15 + 0.125, 1e15], true);
  assert.ok(turned[0] > turned[1], String(turned));
  nearAll(opened([1e15, 1e15], true), [5e14, 2e15]);
  const linear = opened([3, 3], false);
  nearAll(linear, [2.7, 3.3]);
});

// The review's cases.

test("a panel is laid out anew where it is drawn: an axis whose scroll range is now under two pixels isn't scrolled", () => {
  const host = mounted(ZOOMABLE());
  // Up alone, by a fiftieth: 3.4 px of a 172 px plot area.
  host.ledareFigure.range = { panels: [{ y: [0.1, 9.9] }] };
  redraw(host, rangeOf(host));
  const wrapper = host.querySelector(".lv-plot");
  assert.ok(wrapper.classList.contains("zoomed"));
  assert.deepEqual(wrapper.scrolls, [false, true]);
  // At a third of the width, the same range: 1.1 px, none.
  const before = win.SVGElement.prototype.getBoundingClientRect;
  win.SVGElement.prototype.getBoundingClientRect = function () {
    const box = before.call(this);
    return { ...box, width: box.width / 3, height: box.height / 3 };
  };
  try {
    redraw(host, rangeOf(host));
    assert.ok(!wrapper.classList.contains("zoomed"));
    assert.equal(wrapper.getAttribute("style"), null);
    // Its range stands.
    nearAll(rangeOf(host).panels[0].y, [0.1, 9.9]);
  } finally {
    win.SVGElement.prototype.getBoundingClientRect = before;
  }
});

test("drawn again under a resting pointer, its host is told by a mousemove there, after the drawing, once a frame, never of its own handling, and only while it is shown", async () => {
  const host = mounted(ZOOMABLE());
  // jsdom lays nothing out: what is under the pointer is the plot, and
  // the host is laid out, unless it is hidden.
  const svg = () => plotOf(host);
  document.elementFromPoint = () => svg();
  let hidden = false;
  host.getClientRects = () => (hidden ? [] : [{ width: 470, height: 210 }]);
  const frame = () => new Promise((r) => setTimeout(r, 40));
  const seen = [];
  let depth = 0;
  let deepest = 0;
  let redrawing = false;
  const hear = (e) => {
    if (e.isTrusted !== false && e.clientX === undefined) return;
    seen.push([e.clientX, e.clientY, e.target.localName]);
    depth += 1;
    deepest = Math.max(deepest, depth);
    // A host whose hover handler draws the figure again.
    if (redrawing) redraw(host, rangeOf(host));
    depth -= 1;
  };
  document.body.addEventListener("mousemove", hear);
  try {
    mouse(svg(), "pointermove", X(3), Y(3), { buttons: 0 });
    wheel(svg(), X(3), Y(3), { deltaY: -100, ctrlKey: true });
    // Not within the drawing.
    assert.deepEqual(seen, []);
    // Three drawings in one frame: one mousemove after them.
    redraw(host, rangeOf(host));
    redraw(host, rangeOf(host));
    await frame();
    assert.deepEqual(seen, [[X(3), Y(3), "svg"]]);
    // A handler that draws again: no nesting, no loop.
    redrawing = true;
    redraw(host, {});
    await frame();
    await frame();
    assert.equal(seen.length, 2);
    assert.equal(deepest, 1);
    redrawing = false;
    // Hidden: none.
    hidden = true;
    redraw(host, { panels: [{ x: [1, 2] }] });
    await frame();
    assert.equal(seen.length, 2);
    hidden = false;
    // Off the figure, or the pointer gone: none.
    document.elementFromPoint = () => document.body;
    redraw(host, {});
    await frame();
    assert.equal(seen.length, 2);
    document.elementFromPoint = () => svg();
    host.dispatchEvent(new win.MouseEvent("pointerleave"));
    redraw(host, { panels: [{ x: [1, 2] }] });
    await frame();
    assert.equal(seen.length, 2);
  } finally {
    document.body.removeEventListener("mousemove", hear);
    delete document.elementFromPoint;
  }
});

test("a drag ends without zooming on Escape, which reaches nothing else, and its listeners go with it", () => {
  const host = mounted(ZOOMABLE());
  const keys = [];
  document.body.addEventListener("keydown", (e) => keys.push(e.key));
  mouse(plotOf(host), "pointerdown", X(2), Y(8));
  mouse(win, "pointermove", X(5), Y(4));
  assert.ok(host.hasAttribute("data-dragging"));
  document.body.dispatchEvent(
    new win.KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
  );
  assert.deepEqual(keys, []);
  assert.ok(!host.hasAttribute("data-dragging"));
  assert.equal(host.querySelector("rect.zbox"), null);
  // Its release afterwards zooms nothing.
  mouse(win, "pointerup", X(5), Y(4));
  assert.deepEqual(rangeOf(host), {});
  // Without a rectangle, Escape goes on as ever.
  mouse(plotOf(host), "pointerdown", X(2), Y(8));
  document.body.dispatchEvent(
    new win.KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
  );
  assert.deepEqual(keys, ["Escape"]);
});

test("a drag ends without zooming on a cancelled pointer, the window's blur, a move with the button no longer held, or its host leaving", () => {
  const ends = [
    () => mouse(win, "pointercancel", X(5), Y(4)),
    () => win.dispatchEvent(new win.Event("blur")),
    () => mouse(win, "pointermove", X(6), Y(3), { buttons: 0 }),
    (host) => {
      host.remove();
      mouse(win, "pointermove", X(6), Y(3));
    },
  ];
  for (const end of ends) {
    const host = mounted(ZOOMABLE());
    mouse(plotOf(host), "pointerdown", X(2), Y(8));
    mouse(win, "pointermove", X(5), Y(4));
    assert.ok(host.querySelector("rect.zbox"));
    end(host);
    assert.ok(!host.hasAttribute("data-dragging"));
    assert.equal(host.querySelector("rect.zbox"), null);
    // Nothing of it is left: a later move draws nothing, a release zooms
    // nothing.
    mouse(win, "pointermove", X(7), Y(2));
    mouse(win, "pointerup", X(7), Y(2));
    assert.equal(host.querySelector("rect.zbox"), null);
    assert.deepEqual(rangeOf(host), {});
  }
});

test("a second pointer's events are not the drag's", () => {
  const host = mounted(ZOOMABLE());
  // jsdom's MouseEvent has no pointer id: one is set on each event.
  const at = (type, x, y, id) => {
    const e = new win.MouseEvent(type, {
      clientX: x,
      clientY: y,
      button: 0,
      buttons: type === "pointerup" ? 0 : 1,
      bubbles: true,
    });
    Object.defineProperty(e, "pointerId", { value: id });
    return e;
  };
  plotOf(host).dispatchEvent(at("pointerdown", X(2), Y(8), 1));
  win.dispatchEvent(at("pointermove", X(5), Y(4), 1));
  // Another pointer's release ends nothing.
  win.dispatchEvent(at("pointerup", X(9), Y(1), 2));
  assert.ok(host.hasAttribute("data-dragging"));
  win.dispatchEvent(at("pointerup", X(5), Y(4), 1));
  const { x } = rangeOf(host).panels[0];
  nearAll(x, [2, 5]);
});

test("input that is not over a plot area, or that another listener took, is left alone", () => {
  const host = mounted(ZOOMABLE());
  // A Ctrl-wheel already cancelled zooms nothing.
  const take = (e) => e.preventDefault();
  document.body.addEventListener("wheel", take, {
    capture: true,
    passive: false,
  });
  wheel(plotOf(host), X(5), Y(5), { deltaY: -100, ctrlKey: true });
  document.body.removeEventListener("wheel", take, { capture: true });
  assert.deepEqual(rangeOf(host), {});
  // Safari's gesture on the caption is not cancelled; on a plot, it is.
  const gesture = (target) => {
    const e = new win.Event("gesturechange", {
      bubbles: true,
      cancelable: true,
    });
    target.dispatchEvent(e);
    return e.defaultPrevented;
  };
  assert.equal(gesture(host.querySelector("summary")), false);
  assert.equal(gesture(plotOf(host)), true);
  // A Ctrl-wheel on the caption: neither zooms nor is cancelled.
  assert.ok(
    wheel(host.querySelector("summary"), 5, 5, { deltaY: -100, ctrlKey: true }),
  );
});

test("an update of the same axes keeps its range within the new axes' limits", () => {
  const host = mounted(ZOOMABLE());
  for (let i = 0; i < 40; i++)
    wheel(plotOf(host), X(5), Y(5), { deltaY: -300, ctrlKey: true });
  near(rangeOf(host).panels[0].x[1] - rangeOf(host).panels[0].x[0], 10 / 64);
  const wider = ZOOMABLE();
  wider.panels[0].x.domain = [0, 1000];
  update(host, wider);
  const { x } = rangeOf(host).panels[0];
  near(x[1] - x[0], 1000 / 64);
});

test("the pointer gone from a figure, its crosshair goes too", () => {
  const host = mounted(ZOOMABLE());
  const svg = plotOf(host);
  svg.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: 470,
    height: 210,
  });
  assert.ok(crosshair({ target: svg, clientX: X(5), clientY: Y(5) }));
  assert.equal(svg.querySelector(".ch").style.display, "block");
  host.dispatchEvent(new win.MouseEvent("pointerleave"));
  assert.equal(svg.querySelector(".ch").style.display, "none");
  assert.equal(svg.querySelector(".chd").style.display, "none");
});

test("a Ctrl-wheel over a plot's margins is the page's: nothing zooms, nothing is cancelled", () => {
  const host = mounted(ZOOMABLE());
  // Over the tick labels at the left, and under the plot area.
  assert.ok(wheel(plotOf(host), 20, Y(5), { deltaY: -100, ctrlKey: true }));
  assert.ok(wheel(plotOf(host), X(5), 200, { deltaY: -100, ctrlKey: true }));
  assert.deepEqual(rangeOf(host), {});
});

test("a second button during a drag ends it, zooming nothing; no click of its releases reaches the page until no button is held", async () => {
  const host = mounted(ZOOMABLE());
  const clicks = [];
  const count = (e) => clicks.push(e.type);
  document.body.addEventListener("click", count);
  document.body.addEventListener("auxclick", count);
  try {
    mouse(plotOf(host), "pointerdown", X(2), Y(8));
    mouse(win, "pointermove", X(5), Y(4));
    assert.ok(host.hasAttribute("data-dragging"));
    // The right button pressed with the left: a move with both held.
    mouse(win, "pointermove", X(5), Y(4), { buttons: 3 });
    assert.ok(!host.hasAttribute("data-dragging"));
    assert.equal(host.querySelector("rect.zbox"), null);
    // The left released first, then the right: their clicks reach no one.
    mouse(win, "pointermove", X(5), Y(4), { buttons: 2 });
    mouse(plotOf(host), "click", X(5), Y(4));
    mouse(win, "pointerup", X(5), Y(4), { buttons: 0 });
    mouse(plotOf(host), "auxclick", X(5), Y(4), { button: 2 });
    assert.deepEqual(clicks, []);
    assert.deepEqual(rangeOf(host), {});
    // After a moment, a click is a click again.
    await new Promise((r) => setTimeout(r, 5));
    mouse(plotOf(host), "click", X(5), Y(4));
    assert.deepEqual(clicks, ["click"]);
  } finally {
    document.body.removeEventListener("click", count);
    document.body.removeEventListener("auxclick", count);
  }
});

test("equal and opposite small steps end exactly at the domains", () => {
  const host = mounted(ZOOMABLE());
  for (let i = 0; i < 7; i++) {
    wheel(plotOf(host), X(5.3), Y(4.1), { deltaY: -0.37, ctrlKey: true });
    wheel(plotOf(host), X(5.3), Y(4.1), { deltaY: 0.37, ctrlKey: true });
  }
  assert.deepEqual(rangeOf(host), {});
});

test("the click that a drag's release makes reaches no one wherever it lands, even a listener at the window", () => {
  // The page's window listeners, added after the figures came.
  const host = mounted(ZOOMABLE());
  const heard = [];
  const capture = (e) => heard.push(["capture", e.target.localName]);
  const bubble = (e) => heard.push(["bubble", e.target.localName]);
  win.addEventListener("click", capture, true);
  win.addEventListener("click", bubble);
  try {
    mouse(plotOf(host), "pointerdown", X(2), Y(8));
    mouse(win, "pointermove", X(5), Y(4));
    document.body.dispatchEvent(
      new win.KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
    );
    // Released over the page, the click that this makes lands on its body.
    mouse(document.body, "pointerup", 900, 900);
    mouse(document.body, "click", 900, 900);
    assert.deepEqual(heard, []);
  } finally {
    win.removeEventListener("click", capture, true);
    win.removeEventListener("click", bubble);
  }
});

test("after a blur ends a drag, its button released elsewhere, the next press's click is a click", () => {
  const host = mounted(ZOOMABLE());
  const heard = [];
  const hear = (e) => heard.push(e.target.localName);
  win.addEventListener("click", hear);
  try {
    mouse(plotOf(host), "pointerdown", X(2), Y(8));
    mouse(win, "pointermove", X(5), Y(4));
    win.dispatchEvent(new win.Event("blur"));
    // Back a moment later: a press and its click.
    mouse(plotOf(host), "pointerdown", X(5), Y(5));
    mouse(win, "pointerup", X(5), Y(5));
    mouse(plotOf(host), "click", X(5), Y(5));
    assert.deepEqual(heard, ["svg"]);
  } finally {
    win.removeEventListener("click", hear);
  }
});

test("discrete points series support x padding, extent: chosen, panel title keys and zoom redraw", () => {
  const description = {
    x: { label: "code", unit: "1", title: "code", pad: 0.03 },
    panels: [
      {
        title: "linearity, LSB",
        y: { label: "linearity", unit: "LSB" },
        series: [
          {
            kind: "points",
            role: "faint",
            name: "DNL",
            x: [0.5, 6.5],
            y: [0.01, -0.01],
            mark: 0,
          },
          {
            kind: "points",
            role: "chosen",
            name: "DNL",
            x: [0.5, 1.5, 2.5, 3.5, 4.5, 5.5, 6.5],
            y: [0.01, -0.01, 0, 0.02, -0.01, 0, 0],
            mark: 0,
            readout: true,
          },
          {
            kind: "points",
            role: "chosen",
            name: "INL",
            x: [0, 1, 2, 3, 4, 5, 6, 7],
            y: [0, 0.01, 0, 0, 0.02, 0.01, 0.01, 0],
            mark: 1,
            readout: true,
          },
        ],
      },
    ],
  };
  const copy = JSON.parse(JSON.stringify(description));
  assert.deepEqual(copy, description);
  const [drawn] = resolve(copy);
  nearAll(drawn.x.dom, [-0.21, 7.21]);
  assert.deepEqual(
    drawn.x.ticks.map(([, label]) => label),
    ["0", "1", "2", "3", "4", "5", "6", "7"],
  );
  // extent: "chosen" spans only chosen discrete points.
  const [chosenOnly] = resolve({
    x: { extent: "chosen" },
    panels: [
      {
        series: [
          { kind: "points", role: "faint", x: [-5, 15], y: [0, 0] },
          { kind: "points", role: "chosen", x: [0, 7], y: [0, 1] },
        ],
      },
    ],
  });
  assert.deepEqual(chosenOnly.x.dom, [0, 7]);
  // Panel title carries inline keys for two named discrete series.
  const node = figure(description);
  assert.deepEqual(texts(node, ".ptitle .pkeys > span"), ["DNL", "INL"]);
  assert.equal(node.querySelectorAll("circle.sp.main").length, 7);
  assert.equal(node.querySelectorAll("polygon.sp.main.s1").length, 8);
  // Narrower range leaves out points outside it.
  redraw(node, { x: [2, 4] });
  assert.equal(node.querySelectorAll("circle.sp.main").length, 2);
  assert.equal(node.querySelectorAll("polygon.sp.main.s1").length, 3);
});

test("thinTicks and readoutTicks are opt-in: crowded given ticks keep all labels without thinTicks, and thin/reappear on zoom with it", () => {
  const names = Array.from({ length: 12 }, (_, i) => "branch_" + i);
  const desc = {
    panels: [
      {
        x: {
          label: "member",
          title: "member",
          domain: [-0.5, names.length - 0.5],
          ticks: names.map((name, i) => [i, name]),
          thinTicks: true,
          readoutTicks: true,
        },
        y: { label: "v", unit: "V" },
        series: [
          {
            kind: "points",
            role: "chosen",
            name: "bound",
            x: names.map((_, i) => i),
            y: names.map((_, i) => 0.2 + i * 0.05),
            readout: true,
            data: { member: names },
          },
        ],
      },
    ],
  };
  const [drawn] = resolve(desc);
  assert.equal(drawn.x.thinTicks, true);
  assert.equal(drawn.x.readoutTicks, true);
  const host = figure(desc);
  const fullLabels = texts(host, "svg.plot text").filter((t) =>
    t.startsWith("branch_"),
  );
  assert.ok(fullLabels.length < names.length, fullLabels.join("|"));
  // Zooming into three members reveals every visible name.
  redraw(host, { panels: [{ x: [1.5, 4.5], y: [0, 1] }] });
  const zoomedLabels = texts(host, "svg.plot text").filter((t) =>
    t.startsWith("branch_"),
  );
  assert.deepEqual(zoomedLabels, ["branch_2", "branch_3", "branch_4"]);

  // Reviewer case: Across conditions supply ticks at 0.75, 0.997, 0.998, 0.999
  // and 1 WITHOUT thinTicks/readoutTicks draw all five labels unchanged.
  const supplyTicks = [
    [0.75, "0.75x supply"],
    [0.997, "0.997x supply"],
    [0.998, "0.998x supply"],
    [0.999, "0.999x supply"],
    [1, "nominal"],
  ];
  const acrossDesc = {
    panels: [
      {
        x: {
          label: "supply",
          title: "supply",
          domain: [0.72, 1.03],
          ticks: supplyTicks,
        },
        y: { label: "gain", unit: "dB", domain: [30, 40] },
        series: [
          {
            kind: "curve",
            role: "chosen",
            x: [0.75, 0.997, 0.998, 0.999, 1],
            y: [32, 35, 36, 37, 38],
            readout: true,
          },
        ],
      },
    ],
  };
  const [acrossDrawn] = resolve(acrossDesc);
  assert.equal(acrossDrawn.x.thinTicks, false);
  assert.equal(acrossDrawn.x.readoutTicks, false);
  const acrossHost = figure(acrossDesc);
  const acrossLabels = texts(acrossHost, "svg.plot text");
  for (const [, label] of supplyTicks)
    assert.ok(acrossLabels.includes(label), acrossLabels.join("|"));

  // Existing figures with object ticks stay opted out and emit no .sphit.
  const [plain] = resolve(EVERY);
  assert.equal(plain.x.thinTicks, false);
  assert.equal(plain.x.readoutTicks, false);
  assert.equal(figure(EVERY).querySelectorAll("rect.sphit").length, 0);
});

test("a figure lays out for its container width, relays out on resize without redrawing on height-only changes, and keeps zoom and caption state", async () => {
  const prevRO = win.ResizeObserver;
  const observers = [];
  win.ResizeObserver = class {
    constructor(cb) {
      this.cb = cb;
      this.targets = [];
      observers.push(this);
    }
    observe(target) {
      if (!this.targets.includes(target)) this.targets.push(target);
    }
    unobserve(target) {
      this.targets = this.targets.filter((t) => t !== target);
    }
    disconnect() {
      this.targets = [];
    }
  };
  try {
    const host = mounted(ZOOMABLE());
    const details = host.querySelector(":scope > details.howread");
    details.setAttribute("open", "");
    details.dispatchEvent(new win.Event("toggle"));
    assert.equal(observers.length, 1);
    assert.ok(observers[0].targets.includes(host));

    let boxWidth = 470;
    Object.defineProperty(host, "clientWidth", {
      configurable: true,
      get: () => boxWidth,
    });
    const flush = () => new Promise((r) => win.setTimeout(r, 0));
    const deliverWidth = async (width, height = 210) => {
      boxWidth = width;
      observers[0].cb([{ target: host, contentRect: { width, height } }]);
      await flush();
    };

    // Laid out at two widths: viewBox widens and panel height grows with width
    // via panelHeight while point radius stays unchanged and caption state is preserved.
    await deliverWidth(520);
    const h520 = panelHeight(210, 520);
    assert.equal(plotOf(host).getAttribute("viewBox"), `0 0 520 ${h520}`);
    assert.equal(plotOf(host).getAttribute("height"), String(h520));
    const narrowRadius = plotOf(host)
      .querySelector("circle.pt")
      .getAttribute("r");
    const narrowPtX = Number(
      plotOf(host).querySelector("circle.pt").getAttribute("cx"),
    );
    near(narrowPtX, 52 + (520 - 52 - 12) * 0.5);

    await deliverWidth(1200);
    const h1200 = panelHeight(210, 1200);
    const wideSvg = plotOf(host);
    assert.equal(wideSvg.getAttribute("viewBox"), `0 0 1200 ${h1200}`);
    assert.equal(wideSvg.getAttribute("height"), String(h1200));
    assert.equal(
      wideSvg.querySelector("circle.pt").getAttribute("r"),
      narrowRadius,
    );
    const widePtX = Number(
      wideSvg.querySelector("circle.pt").getAttribute("cx"),
    );
    const widePtY = Number(
      wideSvg.querySelector("circle.pt").getAttribute("cy"),
    );
    near(widePtX, 52 + (1200 - 52 - 12) * 0.5);
    near(widePtY, 8 + (h1200 - 8 - 30) * 0.5);
    assert.ok(details.hasAttribute("open"));
    assert.equal(host.querySelector(":scope > details.howread"), details);

    // Below WIDTH (e.g. 320 or 120 px), the figure keeps the 470-unit viewBox
    // with no `height` attribute so CSS scales it proportionally, and does not
    // redraw on narrow-to-narrow resizes (300 -> 150 px).
    await deliverWidth(300);
    const narrowSvg = plotOf(host);
    assert.equal(narrowSvg.getAttribute("viewBox"), "0 0 470 210");
    assert.equal(narrowSvg.getAttribute("height"), null);
    await deliverWidth(150);
    assert.equal(plotOf(host), narrowSvg);
    await deliverWidth(1200);
    const wideSvg2 = plotOf(host);
    assert.equal(wideSvg2.getAttribute("viewBox"), `0 0 1200 ${h1200}`);
    assert.equal(wideSvg2.getAttribute("height"), String(h1200));

    // Height-only resize at the same width does not replace the SVG (no loop).
    await deliverWidth(1200, 340);
    assert.equal(plotOf(host), wideSvg2);

    // Crosshair and point clicks work at the wider, taller layout.
    assert.equal(
      crosshair({ target: wideSvg2, clientX: widePtX, clientY: widePtY }),
      "5: 5",
    );
    const clicked = [];
    const onClick = (e) => clicked.push(e.target.getAttribute("data-cond"));
    document.body.addEventListener("click", onClick);
    try {
      mouse(wideSvg2.querySelector("circle.pt"), "click", widePtX, widePtY);
      assert.deepEqual(clicked, ["3"]);
    } finally {
      document.body.removeEventListener("click", onClick);
    }

    // Zoomed, resizing relays out at the new width and height while keeping
    // the zoom range and updating the wrapper's aspect ratio.
    wheel(plotOf(host), widePtX, widePtY, { deltaY: -100, ctrlKey: true });
    const zoomedRange = JSON.stringify(rangeOf(host));
    const wrapper = host.querySelector(".lv-plot");
    assert.equal(wrapper.style.aspectRatio, `1200 / ${h1200}`);
    await deliverWidth(760);
    const h760 = panelHeight(210, 760);
    assert.equal(plotOf(host).getAttribute("viewBox"), `0 0 760 ${h760}`);
    assert.equal(wrapper.style.aspectRatio, `760 / ${h760}`);
    assert.equal(JSON.stringify(rangeOf(host)), zoomedRange);

    // Explicit resize() reads host.clientWidth synchronously without observer entries.
    boxWidth = 940;
    resize(host);
    assert.equal(
      plotOf(host).getAttribute("viewBox"),
      `0 0 940 ${panelHeight(210, 940)}`,
    );
    boxWidth = 640;
    observers[0].cb([]);
    await flush();
    assert.equal(
      plotOf(host).getAttribute("viewBox"),
      `0 0 640 ${panelHeight(210, 640)}`,
    );

    // Removing the host unregisters it from observation.
    host.remove();
    await deliverWidth(800);
    assert.ok(!observers[0].targets.includes(host));
  } finally {
    win.ResizeObserver = prevRO;
  }
});

test("resolve scales single, stacked, and explicit-height panels with width up to a ceiling, while fixedHeight panels stay constant", () => {
  const widths = [470, 700, 1100, 1600, 1900];
  const single = {
    panels: [
      {
        y: { domain: [0, 10], unit: "V", ticks: { count: 4 } },
        series: [curve([0, 1], [0, 10])],
      },
    ],
  };
  assert.deepEqual(
    widths.map((w) => resolve(single, {}, w)[0].layout.height),
    [210, 250, 305, 360, 360],
  );
  // Taller single panels grow linear y tick counts without crowding.
  const narrowTicks = resolve(single, {}, 470)[0].y.ticks;
  const wideTicks = resolve(single, {}, 1600)[0].y.ticks;
  assert.ok(wideTicks.length > narrowTicks.length);
  const ph = 360 - 8 - 30;
  for (let i = 1; i < wideTicks.length; i++) {
    const gap = ((wideTicks[i][0] - wideTicks[i - 1][0]) / 10) * ph;
    assert.ok(gap >= 24 - 1e-9, `gap=${gap}`);
  }

  // Stacked panels on a shared x axis: 118 / 142 base -> 202 / 243 ceiling.
  const stacked = {
    x: {},
    panels: [
      { series: [curve([0, 1], [0, 1])] },
      { series: [curve([0, 1], [0, 1])] },
    ],
  };
  assert.deepEqual(
    widths.map((w) => resolve(stacked, {}, w).map((p) => p.layout.height)),
    [
      [118, 142],
      [141, 169],
      [172, 206],
      [202, 243],
      [202, 243],
    ],
  );

  // Samples-style explicit heights (175 / 185) grow in the same proportion.
  const samples = {
    panels: [{ height: 175 }, { height: 185 }],
  };
  assert.deepEqual(
    widths.map((w) => resolve(samples, {}, w).map((p) => p.layout.height)),
    [
      [175, 185],
      [209, 220],
      [254, 269],
      [300, 317],
      [300, 317],
    ],
  );

  // Content-sized fixedHeight panels (e.g. Across row list) keep exact height
  // and base y ticks at every width.
  const fixed = {
    left: 128,
    panels: [
      {
        height: 24 + 5 * 16 + 30,
        fixedHeight: true,
        y: { domain: [5, -1], ticks: [] },
      },
    ],
  };
  assert.deepEqual(
    widths.map((w) => resolve(fixed, {}, w)[0].layout.height),
    [134, 134, 134, 134, 134],
  );
  assert.deepEqual(resolve(fixed, {}, 1600)[0].y.ticks, []);
});

test("figure layout is a pure function of current width, every ResizeObserver redraw defers and coalesces, and WeakRef fallback works", async () => {
  const prevRO = win.ResizeObserver;
  const observers = [];
  win.ResizeObserver = class {
    constructor(cb) {
      this.cb = cb;
      this.targets = [];
      observers.push(this);
    }
    observe(target) {
      if (!this.targets.includes(target)) this.targets.push(target);
    }
    unobserve(target) {
      this.targets = this.targets.filter((t) => t !== target);
    }
    disconnect() {
      this.targets = [];
    }
  };
  const flush = () => new Promise((r) => win.setTimeout(r, 0));
  const layoutSequence = async (widths) => {
    const host = mounted(ZOOMABLE());
    let boxW = widths[0];
    Object.defineProperty(host, "clientWidth", {
      configurable: true,
      get: () => boxW,
    });
    for (const w of widths) {
      boxW = w;
      observers[0].cb([
        { target: host, contentRect: { width: w, height: 210 } },
      ]);
      await flush();
    }
    const html = host.outerHTML;
    host.remove();
    return html;
  };
  try {
    // 1. History independence: different width sequences ending at the same
    // width produce identical DOM, including shrinking back below WIDTH.
    assert.equal(
      await layoutSequence([480, 465]),
      await layoutSequence([300, 465]),
    );
    assert.equal(
      await layoutSequence([900, 885]),
      await layoutSequence([600, 885]),
    );
    assert.equal(
      await layoutSequence([1400, 700]),
      await layoutSequence([400, 700]),
    );

    // Confirm 480 -> 465 restores the narrow 470-unit SVG with no `height`
    // attribute so CSS scales it proportionally (matching `main`).
    const narrowCheck = mounted(ZOOMABLE());
    let narrowW = 480;
    Object.defineProperty(narrowCheck, "clientWidth", {
      configurable: true,
      get: () => narrowW,
    });
    resize(narrowCheck);
    assert.equal(plotOf(narrowCheck).getAttribute("viewBox"), "0 0 480 212");
    assert.equal(plotOf(narrowCheck).getAttribute("height"), "212");
    narrowW = 465;
    resize(narrowCheck);
    assert.equal(plotOf(narrowCheck).getAttribute("viewBox"), "0 0 470 210");
    assert.equal(plotOf(narrowCheck).getAttribute("height"), null);
    narrowCheck.remove();

    // 2. Every observer-driven redraw defers out of the ResizeObserver
    // callback, even when panel height does not change (`fixedHeight: true`)
    // and when zoomed.
    const fixedHost = mounted({
      panels: [
        { height: 102, fixedHeight: true, series: [curve([0, 1], [0, 1])] },
      ],
    });
    let fixedW = 600;
    Object.defineProperty(fixedHost, "clientWidth", {
      configurable: true,
      get: () => fixedW,
    });
    resize(fixedHost);
    const fixedBeforeWide = plotOf(fixedHost);
    assert.equal(fixedBeforeWide.getAttribute("viewBox"), "0 0 600 102");
    assert.equal(fixedBeforeWide.getAttribute("height"), "102");
    fixedW = 900;
    observers[0].cb([
      { target: fixedHost, contentRect: { width: 900, height: 102 } },
    ]);
    assert.equal(
      plotOf(fixedHost),
      fixedBeforeWide,
      "same-height ResizeObserver redraw must still defer",
    );
    await flush();
    const fixedAt900 = plotOf(fixedHost);
    assert.equal(fixedAt900.getAttribute("viewBox"), "0 0 900 102");
    assert.equal(fixedAt900.getAttribute("height"), "102");
    fixedW = 400;
    observers[0].cb([
      { target: fixedHost, contentRect: { width: 400, height: 102 } },
    ]);
    assert.equal(
      plotOf(fixedHost),
      fixedAt900,
      "crossing WIDTH inside ResizeObserver must defer",
    );
    await flush();
    assert.equal(plotOf(fixedHost).getAttribute("viewBox"), "0 0 470 102");
    assert.equal(plotOf(fixedHost).getAttribute("height"), null);
    fixedHost.remove();

    // Zoomed panel resized 900 -> 885 inside ResizeObserver defers both SVG
    // replacement and wrapper aspect-ratio update until the next task.
    const zoomedHost = mounted(ZOOMABLE());
    let zoomW = 900;
    Object.defineProperty(zoomedHost, "clientWidth", {
      configurable: true,
      get: () => zoomW,
    });
    resize(zoomedHost);
    const h900 = panelHeight(210, 900);
    wheel(plotOf(zoomedHost), 450, 120, { deltaY: -100, ctrlKey: true });
    const wrapper = zoomedHost.querySelector(".lv-plot");
    assert.equal(wrapper.style.aspectRatio, `900 / ${h900}`);
    const zoomedSvg900 = plotOf(zoomedHost);
    zoomW = 885;
    observers[0].cb([
      { target: zoomedHost, contentRect: { width: 885, height: h900 } },
    ]);
    assert.equal(plotOf(zoomedHost), zoomedSvg900);
    assert.equal(wrapper.style.aspectRatio, `900 / ${h900}`);
    await flush();
    const h885 = panelHeight(210, 885);
    assert.equal(plotOf(zoomedHost).getAttribute("viewBox"), `0 0 885 ${h885}`);
    assert.equal(wrapper.style.aspectRatio, `885 / ${h885}`);
    zoomedHost.remove();

    // 3. Multiple observer notifications before the deferred task runs
    // coalesce into one redraw for the latest width, and a host removed
    // before the task runs is skipped.
    const coalHost = mounted(ZOOMABLE());
    let coalW = 470;
    Object.defineProperty(coalHost, "clientWidth", {
      configurable: true,
      get: () => coalW,
    });
    const surface = coalHost.querySelector(".lv-surface");
    const origReplace = surface.replaceChildren.bind(surface);
    let redrawCount = 0;
    surface.replaceChildren = (...args) => {
      redrawCount += 1;
      return origReplace(...args);
    };
    const svgBefore = plotOf(coalHost);
    for (const w of [600, 800, 1000]) {
      coalW = w;
      observers[0].cb([
        { target: coalHost, contentRect: { width: w, height: 210 } },
      ]);
    }
    assert.equal(redrawCount, 0);
    assert.equal(plotOf(coalHost), svgBefore);
    await flush();
    assert.equal(redrawCount, 1);
    assert.equal(
      plotOf(coalHost).getAttribute("viewBox"),
      `0 0 1000 ${panelHeight(210, 1000)}`,
    );
    // Remove host while a deferred sync is queued: the task redraws nothing
    // and stops watching the host.
    const svgAt1000 = plotOf(coalHost);
    coalW = 1200;
    observers[0].cb([
      { target: coalHost, contentRect: { width: 1200, height: 210 } },
    ]);
    assert.ok(observers[0].targets.includes(coalHost));
    coalHost.remove();
    await flush();
    assert.equal(redrawCount, 1);
    assert.equal(plotOf(coalHost), svgAt1000);
    assert.ok(!observers[0].targets.includes(coalHost));

    // 4. Without WeakRef, ResizeObserver still works and drops detached hosts.
    const prevWeakRef = globalThis.WeakRef;
    globalThis.WeakRef = undefined;
    try {
      const noWeak = mounted(ZOOMABLE());
      let nw = 700;
      Object.defineProperty(noWeak, "clientWidth", {
        configurable: true,
        get: () => nw,
      });
      observers[0].cb([
        { target: noWeak, contentRect: { width: 700, height: 210 } },
      ]);
      await flush();
      assert.equal(plotOf(noWeak).getAttribute("viewBox"), "0 0 700 250");
      nw = 1100;
      observers[0].cb([]);
      await flush();
      assert.equal(plotOf(noWeak).getAttribute("viewBox"), "0 0 1100 305");
      noWeak.remove();
      observers[0].cb([]);
      assert.ok(!observers[0].targets.includes(noWeak));
    } finally {
      globalThis.WeakRef = prevWeakRef;
    }
  } finally {
    win.ResizeObserver = prevRO;
  }
});

test("a panel with a narrowing opening range opens zoomed, tears edges data continues past, and toggles with focus kept", () => {
  const desc = {
    panels: [
      {
        title: "output, V",
        x: { label: "time", unit: "ns", title: "time" },
        y: {
          label: "output",
          unit: "V",
          open: [-0.02, 0.03],
        },
        series: [curve([0, 5, 10, 30], [0, -0.93, 0.011, 0.01])],
        markers: [{ x: 10, y: 0.011, label: "first 11 mV" }],
        lines: [{ axis: "y", at: 0.005, role: "limit", label: "limit ≥ 5 mV" }],
      },
    ],
  };
  const host = mounted(desc);
  // Opens on the stated y range; x stays whole.
  nearAll(rangeOf(host).panels[0].y, [-0.02, 0.03]);
  assert.equal(rangeOf(host).panels[0].x, undefined);

  // Chip is a focusable button with an accessible name in the title row.
  const chip = host.querySelector(":scope > .ptitle > button.zchip");
  assert.ok(chip);
  assert.equal(chip.getAttribute("type"), "button");
  assert.ok(chip.classList.contains("on"));
  assert.equal(chip.textContent, "Zoomed in · show all");
  assert.ok(chip.getAttribute("aria-label").includes("show whole range"));

  // Only the bottom edge is torn (data goes down to -0.93 V, max is 0.011 < 0.03).
  const svg = plotOf(host);
  assert.deepEqual(
    [...svg.querySelectorAll("path.torn")].map((p) =>
      p.getAttribute("data-edge"),
    ),
    ["bottom"],
  );
  assert.deepEqual(
    [...svg.querySelectorAll("text.torn-note")].map((t) => [
      t.getAttribute("data-edge"),
      t.textContent,
    ]),
    [["bottom", "↓ continues to −930 mV"]],
  );

  // Clicking the chip returns to whole range, removes tears, and keeps the
  // same button element so keyboard focus stays on it.
  chip.focus();
  assert.equal(document.activeElement, chip);
  chip.click();
  assert.deepEqual(rangeOf(host), {});
  assert.equal(host.querySelector(":scope > .ptitle > button.zchip"), chip);
  assert.equal(document.activeElement, chip);
  assert.ok(!chip.classList.contains("on"));
  assert.equal(chip.textContent, "Whole range · zoom to reading");
  assert.equal(plotOf(host).querySelectorAll("path.torn").length, 0);
  assert.equal(plotOf(host).querySelectorAll("text.torn-note").length, 0);

  // Clicking again returns to the opening range and tears return.
  chip.click();
  nearAll(rangeOf(host).panels[0].y, [-0.02, 0.03]);
  assert.ok(chip.classList.contains("on"));
  assert.equal(document.activeElement, chip);
  assert.deepEqual(
    [...plotOf(host).querySelectorAll("path.torn")].map((p) =>
      p.getAttribute("data-edge"),
    ),
    ["bottom"],
  );

  // An opening range containing all data and own limits is treated as no zoom,
  // with resting DOM identical to omitting `open`.
  const noZoom = {
    panels: [
      {
        title: "output, V",
        x: { label: "time", unit: "ns", title: "time" },
        y: { label: "output", unit: "V", open: [-1.0, 0.05] },
        series: [curve([0, 5, 10, 30], [0, -0.93, 0.011, 0.01])],
        lines: [{ axis: "y", at: 0.005, role: "limit", label: "limit ≥ 5 mV" }],
      },
    ],
  };
  const plain = structuredClone(noZoom);
  delete plain.panels[0].y.open;
  const hostNoZoom = mounted(noZoom);
  const hostPlain = mounted(plain);
  assert.deepEqual(rangeOf(hostNoZoom), {});
  assert.equal(hostNoZoom.querySelector("button.zchip"), null);
  assert.equal(plotOf(hostNoZoom).querySelectorAll("path.torn").length, 0);
  assert.equal(hostNoZoom.outerHTML, hostPlain.outerHTML);
});

test("user zoom on a figure without an opening range shows chip and tears, and resets to identical resting DOM", () => {
  const host = mounted(ZOOMABLE());
  const html = host.outerHTML;
  assert.equal(host.querySelector("button.zchip"), null);
  assert.equal(plotOf(host).querySelectorAll("path.torn").length, 0);

  // Zoom in by wheel: chip and torn edges appear.
  wheel(plotOf(host), X(5), Y(5), { deltaY: -300, ctrlKey: true });
  const chip = host.querySelector("button.zchip");
  assert.ok(chip);
  assert.equal(chip.textContent, "Zoomed in · show all");
  assert.ok(plotOf(host).querySelectorAll("path.torn").length > 0);
  assert.ok(plotOf(host).querySelectorAll("text.torn-note").length > 0);

  // Clicking the chip restores the exact resting DOM (no chip, no tears).
  chip.click();
  assert.deepEqual(rangeOf(host), {});
  assert.equal(host.querySelector("button.zchip"), null);
  assert.equal(host.outerHTML, html);
});

test("shared x tears appear on every panel, the note once on the last, and off-panel own limits are named", () => {
  const desc = {
    x: { label: "time", unit: "ns", title: "time", open: [-1, 5] },
    panels: [
      {
        title: "error, LSB",
        y: { label: "error", unit: "LSB" },
        series: [curve([-2, 0.8, 5, 600], [0.3, 0.1, 0.02, 0])],
        markers: [{ x: 0.8, y: 0.1, label: "settling 0.8 ns" }],
        lines: [
          { axis: "x", at: 500, role: "limit", label: "limit ≤ 500 ns" },
          { axis: "x", at: 400, role: "sibling", label: "other ≤ 400 ns" },
        ],
      },
      {
        title: "code, 1",
        y: { label: "code", unit: "1" },
        series: [curve([-2, 5, 600], [0, 1, 1])],
      },
    ],
  };
  const host = mounted(desc);
  // Opening range narrower than 1/64 (6 / 602 = 1/100.3) is preserved.
  nearAll(rangeOf(host).x, [-1, 5]);
  // One chip on panel 0 alone (not duplicated on panel 1).
  assert.equal(host.querySelectorAll("button.zchip").length, 1);

  const [svg0, svg1] = host.querySelectorAll("svg.plot");
  // Both panels have left and right tears.
  assert.deepEqual(
    [...svg0.querySelectorAll("path.torn")]
      .map((p) => p.getAttribute("data-edge"))
      .sort(),
    ["left", "right"],
  );
  assert.deepEqual(
    [...svg1.querySelectorAll("path.torn")]
      .map((p) => p.getAttribute("data-edge"))
      .sort(),
    ["left", "right"],
  );
  // Notes appear once, on the last panel, naming own limit and not sibling.
  assert.equal(svg0.querySelectorAll("text.torn-note").length, 0);
  const notes1 = [...svg1.querySelectorAll("text.torn-note")].map((t) => [
    t.getAttribute("data-edge"),
    t.textContent,
  ]);
  assert.deepEqual(notes1, [
    ["right", "continues to 600 ns, limit ≤ 500 ns →"],
    ["left", "← continues to −2 ns"],
  ]);

  // Survives resize and redraw.
  host.getBoundingClientRect = () => ({ width: 800, height: 300 });
  resize(host);
  nearAll(rangeOf(host).x, [-1, 5]);
  assert.equal(host.querySelectorAll("button.zchip").length, 1);
  assert.equal(plotOf(host, 1).querySelectorAll("text.torn-note").length, 2);

  redraw(host, rangeOf(host));
  nearAll(rangeOf(host).x, [-1, 5]);
  assert.equal(plotOf(host, 1).querySelectorAll("text.torn-note").length, 2);

  // Toggle chip resets shared x on both panels, then reopens both.
  const chip = host.querySelector("button.zchip");
  chip.click();
  assert.deepEqual(rangeOf(host), {});
  assert.equal(plotOf(host, 0).querySelectorAll("path.torn").length, 0);
  assert.equal(plotOf(host, 1).querySelectorAll("path.torn").length, 0);
  chip.click();
  nearAll(rangeOf(host).x, [-1, 5]);
  assert.equal(plotOf(host, 0).querySelectorAll("path.torn").length, 2);
});

test("condition update follows new opening ranges while opened, stays whole after show all, and keeps manual zoom", () => {
  const make = (openY) => ({
    panels: [
      {
        title: "output, V",
        x: { label: "time", unit: "ns" },
        y: { label: "output", unit: "V", open: openY },
        series: [curve([0, 10, 20], [0, -1.0, 0.01])],
      },
    ],
  });
  const host = mounted(make([-0.02, 0.03]));
  nearAll(rangeOf(host).panels[0].y, [-0.02, 0.03]);

  // Opened: condition change follows the new condition's opening range.
  update(host, make([-0.04, 0.05]));
  nearAll(rangeOf(host).panels[0].y, [-0.04, 0.05]);

  // Click show all: condition change stays on the whole range, chip still offers reopen.
  host.querySelector("button.zchip").click();
  assert.deepEqual(rangeOf(host), {});
  update(host, make([-0.01, 0.02]));
  assert.deepEqual(rangeOf(host), {});
  assert.equal(
    host.querySelector("button.zchip").textContent,
    "Whole range · zoom to reading",
  );

  // Reopen, then zoom manually: condition change keeps manual zoom.
  host.querySelector("button.zchip").click();
  nearAll(rangeOf(host).panels[0].y, [-0.01, 0.02]);
  redraw(host, { panels: [{ y: [-0.5, 0.0] }] });
  update(host, make([-0.04, 0.05]));
  nearAll(rangeOf(host).panels[0].y, [-0.5, 0.0]);
});

test("torn edges work on reversed and logarithmic axes and when only an own limit lies off-panel", () => {
  // Reversed y axis: domain [10, 0], opened on [8, 2].
  const rev = mounted({
    panels: [
      {
        title: "rows",
        x: { label: "x", unit: "1" },
        y: { label: "row", unit: "1", domain: [10, 0], open: [8, 2] },
        series: [curve([0, 1], [10, 0])],
      },
    ],
  });
  const revNotes = [...plotOf(rev).querySelectorAll("text.torn-note")].map(
    (t) => [t.getAttribute("data-edge"), t.textContent],
  );
  assert.deepEqual(revNotes, [
    ["bottom", "↓ continues to 10"],
    ["top", "↑ continues to 0"],
  ]);

  // Logarithmic x axis with only an own limit past the right edge.
  const logFig = mounted({
    panels: [
      {
        title: "gain, dB",
        x: { label: "frequency", unit: "Hz", log: true, open: [10, 1e4] },
        y: { label: "gain", unit: "dB" },
        series: [curve([10, 1e3, 1e4], [40, 20, 0])],
        lines: [{ axis: "x", at: 1e6, role: "limit", label: "limit ≥ 1 MHz" }],
      },
    ],
  });
  const logNotes = [...plotOf(logFig).querySelectorAll("text.torn-note")].map(
    (t) => [t.getAttribute("data-edge"), t.textContent],
  );
  assert.deepEqual(logNotes, [["right", "limit ≥ 1 MHz →"]]);

  // Sub-1e-12 numerical zero on a linear axis formats as 0 rather than fV noise.
  const zeroNoise = mounted({
    panels: [
      {
        title: "output, V",
        x: { label: "time", unit: "ns" },
        y: { label: "output", unit: "V", open: [1.0, 2.0] },
        series: [curve([0, 1, 2], [6.733e-20, 1.5, 3.63])],
      },
    ],
  });
  const znNotes = [...plotOf(zeroNoise).querySelectorAll("text.torn-note")].map(
    (t) => [t.getAttribute("data-edge"), t.textContent],
  );
  assert.deepEqual(znNotes, [
    ["bottom", "↓ continues to 0 V"],
    ["top", "↑ continues to 3.63 V"],
  ]);
});

test("very narrow opening widens to MAX_OPEN_ZOOM centred on it while reader zoom stays at 64x", () => {
  const desc = {
    panels: [
      {
        title: "pulse, V",
        x: { label: "time", unit: "s", open: [0.5e-3, 0.500001e-3] },
        y: { label: "v", unit: "V" },
        series: [curve([0, 0.5e-3, 0.500001e-3, 1e-3], [0, 1, 1, 0])],
      },
    ],
  };
  const host = mounted(desc);
  const [x0, x1] = rangeOf(host).panels[0].x;
  const span = x1 - x0;
  near(span, 1e-3 / 1024, 1e-6);
  near((x0 + x1) / 2, 0.5000005e-3, 1e-6);
  assert.ok(x0 <= 0.5e-3 && x1 >= 0.500001e-3);
  // Reader's own zoom from whole range still stops at 1 / 64.
  host.querySelector("button.zchip").click();
  assert.deepEqual(rangeOf(host), {});
  for (let i = 0; i < 40; i++)
    wheel(plotOf(host), X(5), Y(5), { deltaY: -400, ctrlKey: true });
  const [ux0, ux1] = rangeOf(host).panels[0].x;
  near(ux1 - ux0, 1e-3 / 64, 1e-4);
});

test("opening range on an axis with given ticks widens to show at least two ticks", () => {
  // Three ticks [0, 0.5, 1] with opening [0.45, 0.55]: leastWidth is 1, so it
  // opens on the whole range showing all three ticks.
  const three = mounted({
    panels: [
      {
        title: "corners",
        x: {
          label: "corner",
          domain: [0, 1],
          ticks: [
            [0, "a"],
            [0.5, "b"],
            [1, "c"],
          ],
          open: [0.45, 0.55],
        },
        y: { label: "v", unit: "V" },
        series: [curve([0, 0.5, 1], [1, 2, 3])],
      },
    ],
  });
  assert.deepEqual(rangeOf(three), {});
  const labels3 = texts(plotOf(three), "text").filter((t) =>
    ["a", "b", "c"].includes(t),
  );
  assert.deepEqual(labels3, ["a", "b", "c"]);

  // Five ticks [0, 0.25, 0.5, 0.75, 1] with opening [0.45, 0.55]: widens to
  // [0.25, 0.75] (width 0.5), containing [0.45, 0.55] and showing >= 2 ticks.
  const five = mounted({
    panels: [
      {
        title: "corners",
        x: {
          label: "corner",
          domain: [0, 1],
          ticks: [
            [0, "c0"],
            [0.25, "c1"],
            [0.5, "c2"],
            [0.75, "c3"],
            [1, "c4"],
          ],
          open: [0.45, 0.55],
        },
        y: { label: "v", unit: "V" },
        series: [curve([0, 0.25, 0.5, 0.75, 1], [1, 2, 3, 2, 1])],
      },
    ],
  });
  nearAll(rangeOf(five).panels[0].x, [0.25, 0.75]);
  const labels5 = texts(plotOf(five), "text").filter((t) => t.startsWith("c"));
  assert.ok(labels5.length >= 2, labels5.join("|"));
});

test("redraw with the figure's current range keeps open mode for later condition updates", () => {
  const make = (openY) => ({
    panels: [
      {
        title: "output, V",
        x: { label: "time", unit: "ns" },
        y: { label: "output", unit: "V", open: openY },
        series: [curve([0, 10, 20], [0, -1.0, 0.01])],
      },
    ],
  });
  const host = mounted(make([-0.02, 0.03]));
  nearAll(rangeOf(host).panels[0].y, [-0.02, 0.03]);
  redraw(host, rangeOf(host));
  update(host, make([-0.05, 0.06]));
  nearAll(rangeOf(host).panels[0].y, [-0.05, 0.06]);
});

test("edge notes shorten or drop when crowded while chip accessible name and title always carry full notes", () => {
  const longLimit =
    "very_long_specification_limit_name_exceeding_frame ≤ 500 ns";
  const desc = {
    x: { label: "time", unit: "ns", title: "time", open: [0, 5] },
    panels: [
      {
        title: "error, LSB",
        y: { label: "error", unit: "LSB" },
        series: [curve([0, 5, 600], [0.2, 0.1, 0])],
        lines: [{ axis: "x", at: 500, role: "limit", label: longLimit }],
      },
      {
        title: "code, 1",
        y: { label: "code", unit: "1" },
        series: [curve([0, 5, 600], [0, 1, 1])],
      },
    ],
  };
  const host = mounted(desc);
  // Full note is wider than 470 px frame, so SVG shortens to drop the limit
  // name while keeping the right tear on both panels.
  const [svg0, svg1] = host.querySelectorAll("svg.plot");
  assert.equal(svg0.querySelectorAll("path.torn").length, 1);
  assert.equal(svg1.querySelectorAll("path.torn").length, 1);
  const notes1 = [...svg1.querySelectorAll("text.torn-note")].map(
    (t) => t.textContent,
  );
  assert.deepEqual(notes1, ["continues to 600 ns →"]);
  // Panel 0's chip carries the full note (extreme + own limit) in both
  // aria-label and title even though the SVG note shortened it.
  const chip = host.querySelector("button.zchip");
  assert.ok(chip.getAttribute("title").includes("continues to 600 ns"));
  assert.ok(chip.getAttribute("title").includes(longLimit));
  assert.ok(chip.getAttribute("aria-label").includes("continues to 600 ns"));
  assert.ok(chip.getAttribute("aria-label").includes(longLimit));
  // Returning to whole range clears the chip title.
  chip.click();
  assert.equal(chip.getAttribute("title"), null);
});

test("off-panel own-limit tear uses one data-unit predicate independent of panel pixel width", () => {
  const desc = {
    panels: [
      {
        title: "output, V",
        x: { label: "time", unit: "s", open: [0, 1] },
        y: { label: "v", unit: "V" },
        series: [curve([0, 0.5, 1], [0, 0.5, 1])],
        // 0.0008 beyond x = 1: 0.32 px at 470 px width (< 0.5 px), 0.75 px at
        // 1000 px width (> 0.5 px); must tear identically at both widths.
        lines: [
          { axis: "x", at: 1.0008, role: "limit", label: "limit ≤ 1.0008 s" },
        ],
      },
    ],
  };
  const narrow = mounted(desc);
  assert.deepEqual(
    [...plotOf(narrow).querySelectorAll("path.torn")].map((p) =>
      p.getAttribute("data-edge"),
    ),
    ["right"],
  );
  narrow.getBoundingClientRect = () => ({ width: 1000, height: 300 });
  Object.defineProperty(narrow, "clientWidth", {
    configurable: true,
    get: () => 1000,
  });
  resize(narrow);
  assert.deepEqual(
    [...plotOf(narrow).querySelectorAll("path.torn")].map((p) =>
      p.getAttribute("data-edge"),
    ),
    ["right"],
  );
});

test("an opening that only another condition's curve passes stays active, with its tears", () => {
  // The x domain spans the chosen curve alone; a faint curve drawn beyond the
  // opening tears both edges, though it is no part of the whole range.
  const host = mounted({
    x: { extent: "chosen", pad: 0.1, open: [0, 10] },
    panels: [
      {
        series: [
          curve([0, 5, 10], [0, 1, 0]),
          curve([-0.8, 5, 10.8], [0, 0.5, 0], "faint"),
        ],
      },
    ],
  });
  nearAll(rangeOf(host).x, [0, 10]);
  assert.ok(host.querySelector(":scope > .ptitle > button.zchip.on"));
  assert.equal(host.querySelectorAll("path.torn").length, 2);
});

// As `nearAll`, at the scale of picojoules.
const tight = (a, b) => {
  assert.equal(a.length, b.length, a + " ≠ " + b);
  a.forEach((v, i) => assert.ok(Math.abs(v - b[i]) < 1e-18, a + " ≠ " + b));
};

test("opening range activates when only a sibling limit or reference line lies beyond, with chip and no tears", () => {
  // Sibling limit alone beyond open_y: opens on open_y, shows chip with no
  // torn edge or note, and "show all" reveals the sibling limit.
  const withSibling = mounted({
    panels: [
      {
        title: "driver energy, J",
        x: { label: "time", unit: "ns", title: "time" },
        y: {
          label: "driver energy",
          unit: "J",
          headroom: 0.08,
          open: [0, 1.46e-12],
        },
        series: [curve([0, 100, 600], [0, 1.15e-12, 1.17e-12])],
        markers: [{ x: 600, y: 1.17e-12, label: "drive energy 1.17 pJ" }],
        lines: [
          { axis: "y", at: 0, role: "sibling", label: "drive_energy ≥ 0 J" },
          {
            axis: "y",
            at: 16.5e-12,
            role: "sibling",
            label: "drive_energy_budget ≤ 16.5 pJ",
          },
        ],
      },
    ],
  });
  tight(rangeOf(withSibling).panels[0].y, [0, 1.46e-12]);
  const sibChip = withSibling.querySelector(":scope > .ptitle > button.zchip");
  assert.ok(sibChip);
  assert.ok(sibChip.classList.contains("on"));
  assert.equal(sibChip.textContent, "Zoomed in · show all");
  assert.equal(
    sibChip.getAttribute("title"),
    "↑ drive_energy_budget ≤ 16.5 pJ",
  );
  assert.equal(
    sibChip.getAttribute("aria-label"),
    "Zoomed in on driver energy, J (↑ drive_energy_budget ≤ 16.5 pJ): show whole range",
  );
  assert.equal(plotOf(withSibling).querySelectorAll("path.torn").length, 0);
  assert.equal(
    plotOf(withSibling).querySelectorAll("text.torn-note").length,
    0,
  );
  assert.equal(plotOf(withSibling).querySelectorAll("line.lim.sib").length, 1);

  // Clicking "show all" reveals the off-panel sibling limit and clears the
  // chip title; clicking again returns to the opening range and tooltip.
  sibChip.click();
  assert.deepEqual(rangeOf(withSibling), {});
  assert.equal(sibChip.textContent, "Whole range · zoom to reading");
  assert.equal(sibChip.getAttribute("title"), null);
  assert.equal(
    sibChip.getAttribute("aria-label"),
    "Whole range of driver energy, J: zoom to reading",
  );
  assert.equal(plotOf(withSibling).querySelectorAll("line.lim.sib").length, 2);
  sibChip.click();
  tight(rangeOf(withSibling).panels[0].y, [0, 1.46e-12]);
  assert.equal(
    sibChip.getAttribute("title"),
    "↑ drive_energy_budget ≤ 16.5 pJ",
  );
  assert.equal(plotOf(withSibling).querySelectorAll("path.torn").length, 0);

  // Reference line alone beyond open_y: opens on open_y with chip naming it,
  // no tear or note, and "show all" reveals the reference line.
  const withRef = mounted({
    panels: [
      {
        title: "output, V",
        x: { label: "time", unit: "ns", title: "time" },
        y: { label: "output", unit: "V", headroom: 0.08, open: [0, 1.5] },
        series: [curve([0, 10, 20], [0, 0.8, 1.0])],
        lines: [{ axis: "y", at: 5.0, role: "ref", label: "supply" }],
      },
    ],
  });
  nearAll(rangeOf(withRef).panels[0].y, [0, 1.5]);
  const refChip = withRef.querySelector(":scope > .ptitle > button.zchip");
  assert.ok(refChip);
  assert.equal(refChip.textContent, "Zoomed in · show all");
  assert.equal(refChip.getAttribute("title"), "↑ supply");
  assert.equal(
    refChip.getAttribute("aria-label"),
    "Zoomed in on output, V (↑ supply): show whole range",
  );
  assert.equal(plotOf(withRef).querySelectorAll("path.torn").length, 0);
  assert.equal(plotOf(withRef).querySelectorAll("text.torn-note").length, 0);
  assert.equal(plotOf(withRef).querySelectorAll("line.ref").length, 0);
  refChip.click();
  assert.deepEqual(rangeOf(withRef), {});
  assert.equal(refChip.getAttribute("title"), null);
  assert.equal(plotOf(withRef).querySelectorAll("line.ref").length, 1);

  // When nothing (data, own limits, sibling limits, reference lines) lies
  // beyond `open`, the panel stays unzoomed with no chip or tear even though
  // y-axis padding and headroom extend past `open`.
  const nothingBeyond = {
    panels: [
      {
        title: "driver energy, J",
        x: { label: "time", unit: "ns", title: "time" },
        y: {
          label: "driver energy",
          unit: "J",
          headroom: 0.08,
          open: [0, 1.46e-12],
        },
        series: [curve([0, 100, 600], [0, 1.15e-12, 1.17e-12])],
        lines: [
          { axis: "y", at: 0, role: "sibling", label: "drive_energy ≥ 0 J" },
          { axis: "y", at: 1.2e-12, role: "ref", label: "target" },
        ],
      },
    ],
  };
  const plainNothing = structuredClone(nothingBeyond);
  delete plainNothing.panels[0].y.open;
  const hostNothing = mounted(nothingBeyond);
  const hostPlain = mounted(plainNothing);
  assert.deepEqual(rangeOf(hostNothing), {});
  assert.equal(hostNothing.querySelector("button.zchip"), null);
  assert.equal(plotOf(hostNothing).querySelectorAll("path.torn").length, 0);
  assert.equal(hostNothing.outerHTML, hostPlain.outerHTML);

  // Own limit and data still tear and name their edges while a sibling limit
  // beyond the opposite edge does not tear that edge, and the chip lists the
  // torn edge before the sibling.
  const mixed = mounted({
    panels: [
      {
        title: "output, V",
        x: { label: "time", unit: "ns", title: "time" },
        y: { label: "output", unit: "V", open: [0, 1.5] },
        series: [curve([0, 10, 20], [-2.0, 0.5, 1.0])],
        lines: [
          { axis: "y", at: 10.0, role: "sibling", label: "sibling ≤ 10 V" },
        ],
      },
    ],
  });
  nearAll(rangeOf(mixed).panels[0].y, [0, 1.5]);
  const mixedChip = mixed.querySelector(":scope > .ptitle > button.zchip");
  assert.equal(
    mixedChip.getAttribute("title"),
    "↓ continues to −2 V; ↑ sibling ≤ 10 V",
  );
  assert.equal(
    mixedChip.getAttribute("aria-label"),
    "Zoomed in on output, V (↓ continues to −2 V; ↑ sibling ≤ 10 V): show whole range",
  );
  assert.deepEqual(
    [...plotOf(mixed).querySelectorAll("path.torn")].map((p) =>
      p.getAttribute("data-edge"),
    ),
    ["bottom"],
  );
  assert.deepEqual(
    [...plotOf(mixed).querySelectorAll("text.torn-note")].map((t) => [
      t.getAttribute("data-edge"),
      t.textContent,
    ]),
    [["bottom", "↓ continues to −2 V"]],
  );
});

test("chip lists torn edges before off-panel siblings and references, including on manual zoom", () => {
  // Torn top edge and sibling beyond bottom: torn edge still comes first.
  const flipped = mounted({
    panels: [
      {
        title: "output, V",
        x: { label: "time", unit: "ns", title: "time" },
        y: { label: "output", unit: "V", open: [0, 2] },
        series: [curve([0, 10, 20], [0.5, 1.0, 10.0])],
        lines: [
          { axis: "y", at: -5.0, role: "sibling", label: "floor ≥ −5 V" },
        ],
      },
    ],
  });
  const flipChip = flipped.querySelector(":scope > .ptitle > button.zchip");
  assert.equal(
    flipChip.getAttribute("title"),
    "↑ continues to 10 V; ↓ floor ≥ −5 V",
  );
  assert.equal(
    flipChip.getAttribute("aria-label"),
    "Zoomed in on output, V (↑ continues to 10 V; ↓ floor ≥ −5 V): show whole range",
  );
  assert.deepEqual(
    [...plotOf(flipped).querySelectorAll("path.torn")].map((p) =>
      p.getAttribute("data-edge"),
    ),
    ["top"],
  );
  assert.deepEqual(
    [...plotOf(flipped).querySelectorAll("text.torn-note")].map(
      (t) => t.textContent,
    ),
    ["↑ continues to 10 V"],
  );

  // Torn right edge and sibling beyond the same right edge: torn note stays
  // unchanged in the frame while the chip appends the sibling after it.
  const sameEdge = mounted({
    panels: [
      {
        title: "error, LSB",
        x: { label: "time", unit: "s", title: "time", open: [-2e-9, 5e-9] },
        y: { label: "error", unit: "LSB" },
        series: [curve([-2e-9, 1e-9, 6e-7], [0.1, 0.05, 0])],
        lines: [
          { axis: "x", at: 5e-7, role: "sibling", label: "settling ≤ 500 ns" },
        ],
      },
    ],
  });
  const sameChip = sameEdge.querySelector(":scope > .ptitle > button.zchip");
  assert.equal(
    sameChip.getAttribute("title"),
    "continues to 600 ns →; settling ≤ 500 ns →",
  );
  assert.equal(
    sameChip.getAttribute("aria-label"),
    "Zoomed in on error, LSB (continues to 600 ns →; settling ≤ 500 ns →): show whole range",
  );
  assert.deepEqual(
    [...plotOf(sameEdge).querySelectorAll("text.torn-note")].map(
      (t) => t.textContent,
    ),
    ["continues to 600 ns →"],
  );

  // Reader manual zoom on a panel without `open` treats off-panel siblings
  // the same, and leaves `title` absent when nothing lies beyond the zoom.
  const manual = mounted({
    panels: [
      {
        title: "manual, V",
        x: { label: "time", unit: "ns" },
        y: { label: "v", unit: "V", domain: [0, 20] },
        series: [curve([0, 5, 10], [2, 5, 8])],
        lines: [{ axis: "y", at: 15, role: "sibling", label: "sib ≤ 15 V" }],
      },
    ],
  });
  assert.equal(manual.querySelector("button.zchip"), null);
  redraw(manual, { panels: [{ y: [1, 10] }] });
  const manChip = manual.querySelector(":scope > .ptitle > button.zchip");
  assert.ok(manChip);
  assert.equal(manChip.getAttribute("title"), "↑ sib ≤ 15 V");
  assert.equal(
    manChip.getAttribute("aria-label"),
    "Zoomed in on manual, V (↑ sib ≤ 15 V): show whole range",
  );
  assert.equal(plotOf(manual).querySelectorAll("path.torn").length, 0);
  // Zoomed to [1, 18] inside domain [0, 20]: data and sibling all inside,
  // nothing lies beyond, so title is cleared.
  redraw(manual, { panels: [{ y: [1, 18] }] });
  assert.equal(manChip.getAttribute("title"), null);
  assert.equal(
    manChip.getAttribute("aria-label"),
    "Zoomed in on manual, V: show whole range",
  );
});

test("chip names unlabeled reference lines formatted by their axis and orders siblings before references", () => {
  const engRef = mounted({
    panels: [
      {
        title: "output, V",
        x: { label: "time", unit: "s", open: [0, 1e-8] },
        y: { label: "output", unit: "V", open: [0, 1e-3] },
        series: [curve([0, 5e-9, 1e-8], [0, 5e-4, 8e-4])],
        lines: [
          { axis: "y", at: 5e-3, role: "ref" },
          { axis: "y", at: 4e-3, role: "sibling", label: "sib ≤ 4 mV" },
          { axis: "x", at: 5e-7, role: "ref", label: "" },
        ],
      },
    ],
  });
  const chip = engRef.querySelector(":scope > .ptitle > button.zchip");
  assert.equal(chip.getAttribute("title"), "↑ sib ≤ 4 mV, 5 mV; 500 ns →");
  assert.equal(
    chip.getAttribute("aria-label"),
    "Zoomed in on output, V (↑ sib ≤ 4 mV, 5 mV; 500 ns →): show whole range",
  );
  assert.equal(plotOf(engRef).querySelectorAll("path.torn").length, 0);

  // Number-style ticks format unlabeled reference lines as numbers with unit.
  const numRef = mounted({
    panels: [
      {
        title: "error, LSB",
        x: { label: "code", unit: "1" },
        y: {
          label: "error",
          unit: "LSB",
          ticks: { count: 5, style: "number" },
          open: [-1, 1],
        },
        series: [curve([0, 1, 2], [-0.5, 0, 0.5])],
        lines: [{ axis: "y", at: 12, role: "ref" }],
      },
    ],
  });
  const numChip = numRef.querySelector(":scope > .ptitle > button.zchip");
  assert.equal(numChip.getAttribute("title"), "↑ 12 LSB");
  assert.equal(
    numChip.getAttribute("aria-label"),
    "Zoomed in on error, LSB (↑ 12 LSB): show whole range",
  );
});

test("chip caps off-panel siblings and references at three per edge with a remainder count", () => {
  const host = mounted({
    panels: [
      {
        title: "limits, V",
        x: { label: "time", unit: "ns", open: [0, 10] },
        y: { label: "v", unit: "V", open: [0, 1] },
        series: [curve([0, 5, 10], [0.2, 0.5, 0.8])],
        lines: [
          { axis: "y", at: -1, role: "sibling", label: "b1 ≥ −1 V" },
          { axis: "y", at: -2, role: "sibling", label: "b2 ≥ −2 V" },
          { axis: "y", at: -3, role: "sibling", label: "b3 ≥ −3 V" },
          { axis: "y", at: 2, role: "sibling", label: "t1 ≤ 2 V" },
          { axis: "y", at: 2, role: "sibling", label: "t1 ≤ 2 V" },
          { axis: "y", at: 3, role: "sibling", label: "t2 ≤ 3 V" },
          { axis: "y", at: 4, role: "sibling", label: "t3 ≤ 4 V" },
          { axis: "y", at: 5, role: "sibling", label: "t4 ≤ 5 V" },
          { axis: "y", at: 6, role: "ref", label: "supply" },
          { axis: "x", at: 20, role: "sibling", label: "r1 ≤ 20 ns" },
          { axis: "x", at: 30, role: "sibling", label: "r2 ≤ 30 ns" },
          { axis: "x", at: 40, role: "sibling", label: "r3 ≤ 40 ns" },
          { axis: "x", at: 50, role: "sibling", label: "r4 ≤ 50 ns" },
        ],
      },
    ],
  });
  const chip = host.querySelector(":scope > .ptitle > button.zchip");
  const expected =
    "↓ b1 ≥ −1 V, b2 ≥ −2 V, b3 ≥ −3 V; ↑ t1 ≤ 2 V, t2 ≤ 3 V, t3 ≤ 4 V, and 2 more; r1 ≤ 20 ns, r2 ≤ 30 ns, r3 ≤ 40 ns, and 1 more →";
  assert.equal(chip.getAttribute("title"), expected);
  assert.equal(
    chip.getAttribute("aria-label"),
    "Zoomed in on limits, V (" + expected + "): show whole range",
  );
  assert.equal(plotOf(host).querySelectorAll("path.torn").length, 0);
});

test("shared x chip speaks for off-panel siblings and references across all panels", () => {
  // Only siblings and references on x lie beyond open_x, including on panel 1:
  // panel 0 alone gets the chip, no tears are drawn, duplicates collapse, and
  // toggling to whole range clears the title.
  const onlyLines = mounted({
    x: { label: "time", unit: "ns", title: "time", open: [0, 10] },
    panels: [
      {
        title: "error, LSB",
        y: { label: "error", unit: "LSB" },
        series: [curve([0, 5, 10], [0.2, 0.1, 0])],
        lines: [{ axis: "x", at: 500, role: "ref", label: "sample" }],
      },
      {
        title: "code, 1",
        y: { label: "code", unit: "1" },
        series: [curve([0, 5, 10], [0, 1, 1])],
        lines: [
          { axis: "x", at: 400, role: "sibling", label: "settling ≤ 400 ns" },
          { axis: "x", at: 500, role: "ref", label: "sample" },
        ],
      },
    ],
  });
  assert.equal(onlyLines.querySelectorAll("button.zchip").length, 1);
  const chip0 = onlyLines.querySelector("button.zchip");
  assert.equal(chip0.getAttribute("title"), "settling ≤ 400 ns, sample →");
  assert.equal(
    chip0.getAttribute("aria-label"),
    "Zoomed in on error, LSB (settling ≤ 400 ns, sample →): show whole range",
  );
  assert.equal(onlyLines.querySelectorAll("path.torn").length, 0);
  chip0.click();
  assert.equal(chip0.getAttribute("title"), null);
  assert.equal(
    chip0.getAttribute("aria-label"),
    "Whole range of error, LSB: zoom to reading",
  );

  // With torn shared x edges and an off-panel x sibling on panel 1: panel 0's
  // chip puts torn notes before the sibling, while panel 1's SVG note stays
  // free of the sibling.
  const withTears = mounted({
    x: { label: "time", unit: "ns", title: "time", open: [-1, 5] },
    panels: [
      {
        title: "error, LSB",
        y: { label: "error", unit: "LSB" },
        series: [curve([-2, 1, 5, 600], [0.3, 0.1, 0.02, 0])],
        lines: [{ axis: "x", at: 500, role: "limit", label: "limit ≤ 500 ns" }],
      },
      {
        title: "code, 1",
        y: { label: "code", unit: "1" },
        series: [curve([-2, 5, 600], [0, 1, 1])],
        lines: [
          { axis: "x", at: 400, role: "sibling", label: "other ≤ 400 ns" },
        ],
      },
    ],
  });
  const tornChip = withTears.querySelector("button.zchip");
  const expected =
    "← continues to −2 ns; continues to 600 ns, limit ≤ 500 ns →; other ≤ 400 ns →";
  assert.equal(tornChip.getAttribute("title"), expected);
  assert.equal(
    tornChip.getAttribute("aria-label"),
    "Zoomed in on error, LSB (" + expected + "): show whole range",
  );
  assert.deepEqual(
    [...plotOf(withTears, 1).querySelectorAll("text.torn-note")].map((t) => [
      t.getAttribute("data-edge"),
      t.textContent,
    ]),
    [
      ["right", "continues to 600 ns, limit ≤ 500 ns →"],
      ["left", "← continues to −2 ns"],
    ],
  );
});

test("distinct off-panel lines sharing one label stay separate while identical copies deduplicate", () => {
  const host = mounted({
    panels: [
      {
        title: "levels, V",
        x: { label: "time", unit: "ns" },
        y: { label: "level", unit: "V", domain: [0, 10], open: [0, 1] },
        series: [curve([0, 5, 10], [0.2, 0.5, 0.8])],
        lines: [
          { axis: "y", at: 2, role: "ref", label: "trip" },
          { axis: "y", at: 2, role: "ref", label: "trip" },
          { axis: "y", at: 3, role: "ref", label: "trip" },
          { axis: "y", at: 4, role: "ref", label: "trip" },
          { axis: "y", at: 5, role: "ref", label: "trip" },
        ],
      },
    ],
  });
  const chip = host.querySelector(":scope > .ptitle > button.zchip");
  assert.equal(chip.getAttribute("title"), "↑ trip, trip, trip, and 1 more");
  assert.equal(
    chip.getAttribute("aria-label"),
    "Zoomed in on levels, V (↑ trip, trip, trip, and 1 more): show whole range",
  );
  assert.equal(plotOf(host).querySelectorAll("path.torn").length, 0);
});

test("unlabelled off-panel line formats a nonzero coordinate without snapping tiny values to zero", () => {
  const host = mounted({
    panels: [
      {
        title: "pulse, V",
        x: { label: "time", unit: "s", domain: [0, 1000], open: [1, 3] },
        y: { label: "v", unit: "V" },
        series: [curve([1, 2, 3], [0, 1, 0])],
        lines: [{ axis: "x", at: 5e-10, role: "ref" }],
      },
    ],
  });
  const chip = host.querySelector(":scope > .ptitle > button.zchip");
  assert.equal(chip.getAttribute("title"), "← 500 ps");
  assert.equal(
    chip.getAttribute("aria-label"),
    "Zoomed in on pulse, V (← 500 ps): show whole range",
  );
  assert.equal(plotOf(host).querySelectorAll("path.torn").length, 0);
});

test("tick label lookup uses relative rounding so small-scale values do not borrow another tick", () => {
  const ticks = [
    [0, "0 s"],
    [0.5e-9, "Half a nanosecond"],
    [1e-9, "1 ns"],
    [1.5e-9, "Sample tick"],
    [2e-9, "2 ns"],
  ];

  // Unlabelled off-panel reference at 1.25 ns must format as 1.25 ns rather
  // than borrowing the 0.5 ns tick within a fixed 1e-9 tolerance.
  const refBetween = mounted({
    panels: [
      {
        title: "timing, V",
        x: { label: "time", unit: "s", ticks, open: [0, 1e-9] },
        y: { label: "v", unit: "V" },
        series: [curve([0, 0.5e-9, 1e-9], [0, 1, 0])],
        lines: [{ axis: "x", at: 1.25e-9, role: "ref" }],
      },
    ],
  });
  const refChip = refBetween.querySelector(":scope > .ptitle > button.zchip");
  assert.equal(refChip.getAttribute("title"), "1.25 ns →");
  assert.equal(
    refChip.getAttribute("aria-label"),
    "Zoomed in on timing, V (1.25 ns →): show whole range",
  );

  // An unlabelled reference matching a tick within float rounding still uses
  // that tick's label.
  const refAtTick = mounted({
    panels: [
      {
        title: "timing, V",
        x: { label: "time", unit: "s", ticks, open: [0, 1e-9] },
        y: { label: "v", unit: "V" },
        series: [curve([0, 0.5e-9, 1e-9], [0, 1, 0])],
        lines: [{ axis: "x", at: 1.5e-9 * (1 + 1e-15), role: "ref" }],
      },
    ],
  });
  assert.equal(
    refAtTick
      .querySelector(":scope > .ptitle > button.zchip")
      .getAttribute("title"),
    "Sample tick →",
  );

  // A data extreme at 1.25 ns on the same axis must also format as 1.25 ns
  // rather than borrowing the 0.5 ns tick's label.
  const extremeBetween = mounted({
    panels: [
      {
        title: "timing, V",
        x: { label: "time", unit: "s", ticks, open: [0, 1e-9] },
        y: { label: "v", unit: "V" },
        series: [curve([0, 0.5e-9, 1.25e-9], [0, 1, 0.5])],
      },
    ],
  });
  assert.deepEqual(
    [...plotOf(extremeBetween).querySelectorAll("text.torn-note")].map(
      (t) => t.textContent,
    ),
    ["continues to 1.25 ns →"],
  );
  assert.equal(
    extremeBetween
      .querySelector(":scope > .ptitle > button.zchip")
      .getAttribute("title"),
    "continues to 1.25 ns →",
  );
});

// One-axis drag zoom (horizontal -> x only, vertical -> y only, diagonal -> both).

function dragOn(svg, x0, y0, moves, end = moves[moves.length - 1], more = {}) {
  mouse(svg, "pointerdown", x0, y0, more);
  for (const [mx, my] of moves) mouse(win, "pointermove", mx, my, more);
  if (end) mouse(win, "pointerup", end[0], end[1], more);
}

test("a mostly horizontal drag zooms x alone and preserves y's range and mode (whole, open, user)", () => {
  const make = (openX, openY) => ({
    panels: [
      {
        title: "signal, V",
        x: { label: "time", unit: "ns", domain: [0, 10], open: openX },
        y: { label: "v", unit: "V", domain: [0, 10], open: openY },
        series: [curve([0, 5, 10], [0, 5, 10])],
      },
    ],
  });

  // 1. y on whole range: horizontal drag with 10 px vertical drift zooms x only.
  const whole = mounted(make(null, null));
  dragOn(plotOf(whole), X(2), Y(5), [[X(6), Y(5) + 10]]);
  nearAll(rangeOf(whole).panels[0].x, [2, 6]);
  assert.equal(rangeOf(whole).panels[0].y, undefined);
  assert.equal(
    whole.querySelector("button.zchip").textContent,
    "Zoomed in · show all",
  );
  assert.deepEqual(
    [...plotOf(whole).querySelectorAll("path.torn")]
      .map((p) => p.getAttribute("data-edge"))
      .sort(),
    ["left", "right"],
  );

  // 2. y on an opening range: horizontal drag zooms x to user mode while y
  // keeps its opening range and stays in open mode across condition updates.
  const openedY = mounted(make([1, 9], [2, 8]));
  nearAll(rangeOf(openedY).panels[0].x, [1, 9]);
  nearAll(rangeOf(openedY).panels[0].y, [2, 8]);
  // Drag across [3, 7] of the currently visible x=[1, 9] (25%..75% of plot width),
  // with 10 px vertical drift (inside the 12 px one-axis band).
  dragOn(plotOf(openedY), X(2.5), Y(5), [[X(7.5), Y(5) + 10]]);
  nearAll(rangeOf(openedY).panels[0].x, [3, 7]);
  nearAll(rangeOf(openedY).panels[0].y, [2, 8]);
  // Condition update with new opening ranges: x stays at user [3, 7], y follows [3, 6].
  update(openedY, make([0.5, 9.5], [3, 6]));
  nearAll(rangeOf(openedY).panels[0].x, [3, 7]);
  nearAll(rangeOf(openedY).panels[0].y, [3, 6]);

  // 3. y in whole mode (after show all): horizontal drag leaves y whole on update.
  const wholeY = mounted(make([1, 9], [2, 8]));
  const chipY = wholeY.querySelector("button.zchip");
  mouse(chipY, "pointerdown", 0, 0);
  chipY.click();
  assert.deepEqual(rangeOf(wholeY), {});
  dragOn(plotOf(wholeY), X(2), Y(5), [[X(5), Y(5) + 8]]);
  nearAll(rangeOf(wholeY).panels[0].x, [2, 5]);
  assert.equal(rangeOf(wholeY).panels[0].y, undefined);
  update(wholeY, make([1, 8], [2, 7]));
  nearAll(rangeOf(wholeY).panels[0].x, [2, 5]);
  assert.equal(rangeOf(wholeY).panels[0].y, undefined);

  // 4. y zoomed by the reader: horizontal drag preserves y's exact user zoom.
  const userY = mounted(make(null, [1, 9]));
  redraw(userY, { panels: [{ y: [3.25, 6.75] }] });
  dragOn(plotOf(userY), X(2), Y(5), [[X(6), Y(5) - 10]]);
  nearAll(rangeOf(userY).panels[0].x, [2, 6]);
  nearAll(rangeOf(userY).panels[0].y, [3.25, 6.75]);
  update(userY, make([0.5, 9.5], [2, 8]));
  nearAll(rangeOf(userY).panels[0].x, [2, 6]);
  nearAll(rangeOf(userY).panels[0].y, [3.25, 6.75]);
});

test("a mostly vertical drag zooms y alone and preserves x's range and mode (whole, open, user)", () => {
  const make = (openX, openY) => ({
    panels: [
      {
        title: "signal, V",
        x: { label: "time", unit: "ns", domain: [0, 10], open: openX },
        y: { label: "v", unit: "V", domain: [0, 10], open: openY },
        series: [curve([0, 5, 10], [0, 5, 10])],
      },
    ],
  });

  // 1. x on whole range: vertical drag with 10 px horizontal drift zooms y only.
  const whole = mounted(make(null, null));
  dragOn(plotOf(whole), X(5), Y(8), [[X(5) + 10, Y(2)]]);
  assert.equal(rangeOf(whole).panels[0].x, undefined);
  nearAll(rangeOf(whole).panels[0].y, [2, 8]);
  assert.equal(
    whole.querySelector("button.zchip").textContent,
    "Zoomed in · show all",
  );
  assert.deepEqual(
    [...plotOf(whole).querySelectorAll("path.torn")]
      .map((p) => p.getAttribute("data-edge"))
      .sort(),
    ["bottom", "top"],
  );

  // 2. x on an opening range: vertical drag zooms y to user mode while x keeps
  // its opening range and stays in open mode across condition updates.
  const openedX = mounted(make([2, 8], [1, 9]));
  dragOn(plotOf(openedX), X(5), Y(7.5), [[X(5) - 9, Y(2.5)]]);
  nearAll(rangeOf(openedX).panels[0].x, [2, 8]);
  nearAll(rangeOf(openedX).panels[0].y, [3, 7]);
  update(openedX, make([3, 6], [0.5, 9.5]));
  nearAll(rangeOf(openedX).panels[0].x, [3, 6]);
  nearAll(rangeOf(openedX).panels[0].y, [3, 7]);

  // 3. x in whole mode (after show all): vertical drag leaves x whole on update.
  const wholeX = mounted(make([2, 8], [1, 9]));
  const chipX = wholeX.querySelector("button.zchip");
  mouse(chipX, "pointerdown", 0, 0);
  chipX.click();
  assert.deepEqual(rangeOf(wholeX), {});
  dragOn(plotOf(wholeX), X(5), Y(8), [[X(5) + 8, Y(3)]]);
  assert.equal(rangeOf(wholeX).panels[0].x, undefined);
  nearAll(rangeOf(wholeX).panels[0].y, [3, 8]);
  update(wholeX, make([1, 7], [2, 8]));
  assert.equal(rangeOf(wholeX).panels[0].x, undefined);
  nearAll(rangeOf(wholeX).panels[0].y, [3, 8]);

  // 4. x zoomed by the reader: vertical drag leaves x at its exact user zoom.
  const userX = mounted(make([1, 9], null));
  redraw(userX, { panels: [{ x: [2.25, 7.75] }] });
  dragOn(plotOf(userX), X(5), Y(8), [[X(5) + 10, Y(3)]]);
  nearAll(rangeOf(userX).panels[0].x, [2.25, 7.75]);
  nearAll(rangeOf(userX).panels[0].y, [3, 8]);
  update(userX, make([0.5, 9.5], [1, 9]));
  nearAll(rangeOf(userX).panels[0].x, [2.25, 7.75]);
  nearAll(rangeOf(userX).panels[0].y, [3, 8]);
});

test("a diagonal drag zooms both axes and marks both as user mode", () => {
  const make = (openX, openY) => ({
    panels: [
      {
        title: "signal, V",
        x: { label: "time", unit: "ns", domain: [0, 10], open: openX },
        y: { label: "v", unit: "V", domain: [0, 10], open: openY },
        series: [curve([0, 5, 10], [0, 5, 10])],
      },
    ],
  });
  const host = mounted(make([1, 9], [1, 9]));
  // Visible [1, 9] on both axes: drag 25%..75% diagonally -> [3, 7] on both.
  mouse(plotOf(host), "pointerdown", X(2.5), Y(7.5));
  mouse(win, "pointermove", X(7.5), Y(2.5));
  assert.equal(
    plotOf(host).querySelector("g.zdrag").getAttribute("data-mode"),
    "both",
  );
  assert.equal(plotOf(host).querySelectorAll("rect.zbox").length, 1);
  assert.equal(plotOf(host).querySelectorAll("line.zline").length, 0);
  mouse(win, "pointerup", X(7.5), Y(2.5));
  nearAll(rangeOf(host).panels[0].x, [3, 7]);
  nearAll(rangeOf(host).panels[0].y, [3, 7]);
  // Neither axis follows new opening ranges on update.
  update(host, make([0.5, 9.5], [0.5, 9.5]));
  nearAll(rangeOf(host).panels[0].x, [3, 7]);
  nearAll(rangeOf(host).panels[0].y, [3, 7]);
});

test("one-axis drag threshold edges (just inside and just outside) hold in CSS pixels, including when the SVG is scaled", () => {
  const run = (dx, dy) => {
    const host = mounted(ZOOMABLE());
    const x0 = 120;
    const y0 = 90;
    dragOn(plotOf(host), x0, y0, [[x0 + dx, y0 + dy]]);
    return rangeOf(host).panels[0];
  };

  // Medium drag (dx = 80 px): enter band is 12 px.
  assert.ok(run(80, 12).x && run(80, 12).y === undefined);
  assert.ok(run(80, 13).x && run(80, 13).y);

  // Vertical medium drag (dy = 80 px): enter band is 12 px.
  assert.ok(run(12, 80).x === undefined && run(12, 80).y);
  assert.ok(run(13, 80).x && run(13, 80).y);

  // Long drag (dx = 200 px): slope 0.08 -> 16 px enter threshold.
  assert.ok(run(200, 16).x && run(200, 16).y === undefined);
  assert.ok(run(200, 17).x && run(200, 17).y);

  // Short drag (dx = 20 px): max slope 0.35 -> 7 px enter threshold.
  assert.ok(run(20, 7).x && run(20, 7).y === undefined);
  assert.ok(run(20, 8).x && run(20, 8).y);

  // Scaled-down SVG (470-unit viewBox rendered at 0.7x = 329 px wide):
  // threshold stays in screen CSS pixels (12 px CSS = 17.1 SVG units).
  const prevRect = win.SVGElement.prototype.getBoundingClientRect;
  win.SVGElement.prototype.getBoundingClientRect = function () {
    const b = prevRect.call(this);
    return {
      left: 0,
      top: 0,
      width: b.width * 0.7,
      height: b.height * 0.7,
      right: b.width * 0.7,
      bottom: b.height * 0.7,
    };
  };
  try {
    const scaled = (dx, dy) => {
      const host = mounted(ZOOMABLE());
      const x0 = 100;
      const y0 = 60;
      dragOn(plotOf(host), x0, y0, [[x0 + dx, y0 + dy]]);
      return rangeOf(host).panels[0];
    };
    assert.ok(scaled(80, 12).x && scaled(80, 12).y === undefined);
    assert.ok(scaled(80, 13).x && scaled(80, 13).y);
  } finally {
    win.SVGElement.prototype.getBoundingClientRect = prevRect;
  }
});

test("drag indicator shows two full-height lines for x-only, two full-width lines for y-only, or the rectangle for both, exclusively, and cleans up", () => {
  const host = mounted(ZOOMABLE());
  const svg = plotOf(host);
  // Start inside plot area at (X(3), Y(5)) = (173.8, 94).
  mouse(svg, "pointerdown", X(3), Y(5));

  // Horizontal move -> x-only: two full-height vertical lines + band, no rect.zbox.
  mouse(win, "pointermove", X(7), Y(5) + 6);
  const g = svg.querySelector("g.zdrag");
  assert.ok(g);
  assert.equal(g.getAttribute("data-mode"), "x");
  assert.equal(svg.querySelectorAll("rect.zbox").length, 0);
  assert.equal(svg.querySelectorAll("rect.zband").length, 1);
  const xLines = [...svg.querySelectorAll("line.zline")];
  assert.equal(xLines.length, 2);
  near(Number(xLines[0].getAttribute("x1")), X(3));
  near(Number(xLines[0].getAttribute("x2")), X(3));
  near(Number(xLines[1].getAttribute("x1")), X(7));
  near(Number(xLines[1].getAttribute("x2")), X(7));
  for (const l of xLines) {
    near(Number(l.getAttribute("y1")), FRAME[1]);
    near(Number(l.getAttribute("y2")), FRAME[3]);
  }
  const xBand = svg.querySelector("rect.zband");
  near(Number(xBand.getAttribute("x")), X(3));
  near(Number(xBand.getAttribute("y")), FRAME[1]);
  near(Number(xBand.getAttribute("width")), X(7) - X(3));
  near(Number(xBand.getAttribute("height")), FRAME[3] - FRAME[1]);

  // Pull diagonally past exit threshold -> both: rect.zbox only, no lines or band.
  mouse(win, "pointermove", X(7), Y(2));
  assert.equal(svg.querySelector("g.zdrag"), g);
  assert.equal(g.getAttribute("data-mode"), "both");
  assert.equal(svg.querySelectorAll("rect.zbox").length, 1);
  assert.equal(svg.querySelectorAll("line.zline").length, 0);
  assert.equal(svg.querySelectorAll("rect.zband").length, 0);
  const box = svg.querySelector("rect.zbox");
  near(Number(box.getAttribute("x")), X(3));
  near(Number(box.getAttribute("y")), Y(5));
  near(Number(box.getAttribute("width")), X(7) - X(3));
  near(Number(box.getAttribute("height")), Y(2) - Y(5));

  // Move to vertical alignment -> y-only: two full-width horizontal lines + band, no rect.zbox.
  mouse(win, "pointermove", X(3) + 4, Y(2));
  assert.equal(svg.querySelector("g.zdrag"), g);
  assert.equal(g.getAttribute("data-mode"), "y");
  assert.equal(svg.querySelectorAll("rect.zbox").length, 0);
  assert.equal(svg.querySelectorAll("rect.zband").length, 1);
  const yLines = [...svg.querySelectorAll("line.zline")];
  assert.equal(yLines.length, 2);
  near(Number(yLines[0].getAttribute("y1")), Y(5));
  near(Number(yLines[0].getAttribute("y2")), Y(5));
  near(Number(yLines[1].getAttribute("y1")), Y(2));
  near(Number(yLines[1].getAttribute("y2")), Y(2));
  for (const l of yLines) {
    near(Number(l.getAttribute("x1")), FRAME[0]);
    near(Number(l.getAttribute("x2")), FRAME[2]);
  }
  const yBand = svg.querySelector("rect.zband");
  near(Number(yBand.getAttribute("x")), FRAME[0]);
  near(Number(yBand.getAttribute("y")), Y(5));
  near(Number(yBand.getAttribute("width")), FRAME[2] - FRAME[0]);
  near(Number(yBand.getAttribute("height")), Y(2) - Y(5));

  // Escape cleans up the indicator in one-axis mode without zooming.
  document.body.dispatchEvent(
    new win.KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
  );
  assert.equal(host.querySelector("g.zdrag"), null);
  assert.equal(host.querySelector("line.zline"), null);
  assert.equal(host.querySelector("rect.zband"), null);
  assert.equal(host.querySelector("rect.zbox"), null);
  assert.ok(!host.hasAttribute("data-dragging"));
  assert.deepEqual(rangeOf(host), {});
});

test("drag mode does not flicker when the pointer wanders around the threshold", () => {
  const host = mounted(ZOOMABLE());
  const svg = plotOf(host);
  const x0 = 120;
  const y0 = 90;
  mouse(svg, "pointerdown", x0, y0);
  mouse(win, "pointermove", x0 + 80, y0);
  assert.equal(svg.querySelector("g.zdrag").getAttribute("data-mode"), "x");
  // Wander back and forth across enter (12) up to exit (18): stays x throughout.
  for (const dy of [11, 12, 13, 15, 18, 17, 14, 18, 13]) {
    mouse(win, "pointermove", x0 + 80, y0 + dy);
    assert.equal(
      svg.querySelector("g.zdrag").getAttribute("data-mode"),
      "x",
      "should stay x at dy=" + dy,
    );
    assert.equal(svg.querySelectorAll("line.zline").length, 2);
    assert.equal(svg.querySelectorAll("rect.zbox").length, 0);
  }
  // Cross exit (19) -> switches to both, then wandering down to 13 stays both.
  mouse(win, "pointermove", x0 + 80, y0 + 19);
  assert.equal(svg.querySelector("g.zdrag").getAttribute("data-mode"), "both");
  for (const dy of [18, 16, 13, 17, 13]) {
    mouse(win, "pointermove", x0 + 80, y0 + dy);
    assert.equal(
      svg.querySelector("g.zdrag").getAttribute("data-mode"),
      "both",
      "should stay both at dy=" + dy,
    );
    assert.equal(svg.querySelectorAll("rect.zbox").length, 1);
    assert.equal(svg.querySelectorAll("line.zline").length, 0);
  }
  // Return to enter (12) -> switches back to x, and wandering up to 15 stays x.
  mouse(win, "pointermove", x0 + 80, y0 + 12);
  assert.equal(svg.querySelector("g.zdrag").getAttribute("data-mode"), "x");
  for (const dy of [13, 15, 14]) {
    mouse(win, "pointermove", x0 + 80, y0 + dy);
    assert.equal(svg.querySelector("g.zdrag").getAttribute("data-mode"), "x");
  }
  // Release in x-only mode: zooms x alone despite dy = 14 px.
  mouse(win, "pointerup", x0 + 80, y0 + 14);
  assert.ok(rangeOf(host).panels[0].x);
  assert.equal(rangeOf(host).panels[0].y, undefined);
});

test("shared x: horizontal drag on any panel zooms shared x across all panels, vertical drag zooms that panel's y alone", () => {
  const make = (openX, openY0) => ({
    x: { label: "time", unit: "ns", domain: [0, 10], open: openX },
    panels: [
      {
        title: "top, V",
        y: { label: "v0", unit: "V", domain: [0, 10], open: openY0 },
        series: [curve([0, 5, 10], [0, 5, 10])],
      },
      {
        title: "bottom, V",
        y: { label: "v1", unit: "V", domain: [100, 200] },
        series: [curve([0, 5, 10], [100, 150, 200])],
      },
    ],
  });
  const host = mounted(make([1, 9], [2, 8]));
  // Horizontal drag on panel 1 (plot area top=8, bottom=142-30=112): zooms shared x,
  // leaves panel 0's y on its opening range [2, 8] and panel 1's y whole.
  dragOn(plotOf(host, 1), X(2.5), 60, [[X(7.5), 66]]);
  nearAll(rangeOf(host).x, [3, 7]);
  nearAll(rangeOf(host).panels[0].y, [2, 8]);
  assert.equal(rangeOf(host).panels[1], null);
  // Panel 0's y stayed in open mode; shared x moved to user mode.
  update(host, make([0.5, 9.5], [3, 6]));
  nearAll(rangeOf(host).x, [3, 7]);
  nearAll(rangeOf(host).panels[0].y, [3, 6]);

  // Vertical drag on panel 1 zooms panel 1's y alone and keeps shared x untouched.
  const host2 = mounted(make([2, 8], null));
  // Panel 1 plot area: height 142, top=8, bottom=112 -> span 104 px.
  // y=175 at 8 + 0.25*104 = 34; y=125 at 8 + 0.75*104 = 86.
  dragOn(plotOf(host2, 1), X(5), 34, [[X(5) + 8, 86]]);
  nearAll(rangeOf(host2).x, [2, 8]);
  assert.equal(rangeOf(host2).panels[0], null);
  nearAll(rangeOf(host2).panels[1].y, [125, 175]);
  // Shared x stayed in open mode across update; panel 1's y stayed user.
  update(host2, make([3, 7], null));
  nearAll(rangeOf(host2).x, [3, 7]);
  nearAll(rangeOf(host2).panels[1].y, [125, 175]);
});

test("a drag too small along its active axis(es) is ignored in each mode without changing range or axis mode", () => {
  const make = (openX, openY) => ({
    panels: [
      {
        title: "signal, V",
        x: { label: "time", unit: "ns", domain: [0, 10], open: openX },
        y: { label: "v", unit: "V", domain: [0, 10], open: openY },
        series: [curve([0, 5, 10], [0, 5, 10])],
      },
    ],
  });

  // Horizontal drag pulled back within DRAG_SLOP: ignored, both stay open.
  const hx = mounted(make([1, 9], [2, 8]));
  dragOn(
    plotOf(hx),
    X(5),
    Y(5),
    [
      [X(7), Y(5)],
      [X(5) + 2, Y(5)],
    ],
    [X(5) + 2, Y(5)],
  );
  nearAll(rangeOf(hx).panels[0].x, [1, 9]);
  nearAll(rangeOf(hx).panels[0].y, [2, 8]);
  update(hx, make([2, 8], [3, 7]));
  nearAll(rangeOf(hx).panels[0].x, [2, 8]);
  nearAll(rangeOf(hx).panels[0].y, [3, 7]);

  // Vertical drag pulled back within DRAG_SLOP: ignored, both stay open.
  const hy = mounted(make([1, 9], [2, 8]));
  dragOn(
    plotOf(hy),
    X(5),
    Y(5),
    [
      [X(5), Y(2)],
      [X(5), Y(5) + 2],
    ],
    [X(5), Y(5) + 2],
  );
  nearAll(rangeOf(hy).panels[0].x, [1, 9]);
  nearAll(rangeOf(hy).panels[0].y, [2, 8]);
  update(hy, make([2, 8], [3, 7]));
  nearAll(rangeOf(hy).panels[0].x, [2, 8]);
  nearAll(rangeOf(hy).panels[0].y, [3, 7]);

  // Diagonal drag pulled back so both extents are under DRAG_SLOP: ignored.
  const hb = mounted(make([1, 9], [2, 8]));
  dragOn(
    plotOf(hb),
    X(5),
    Y(5),
    [
      [X(7), Y(2)],
      [X(5) + 2, Y(5) + 2],
    ],
    [X(5) + 2, Y(5) + 2],
  );
  nearAll(rangeOf(hb).panels[0].x, [1, 9]);
  nearAll(rangeOf(hb).panels[0].y, [2, 8]);
  update(hb, make([2, 8], [3, 7]));
  nearAll(rangeOf(hb).panels[0].x, [2, 8]);
  nearAll(rangeOf(hb).panels[0].y, [3, 7]);
});

test("a one-axis drag on an axis that cannot zoom keeps that axis at its limit and leaves the other axis untouched", () => {
  // Three given ticks [0, 0.5, 1] -> leastWidth is 1 (cannot zoom x).
  const host = mounted({
    panels: [
      {
        title: "corners",
        x: {
          label: "corner",
          domain: [0, 1],
          ticks: [
            [0, "a"],
            [0.5, "b"],
            [1, "c"],
          ],
        },
        y: { label: "v", unit: "V", domain: [0, 10], open: [2, 8] },
        series: [curve([0, 0.5, 1], [1, 5, 9])],
      },
    ],
  });
  nearAll(rangeOf(host).panels[0].y, [2, 8]);
  assert.equal(rangeOf(host).panels[0].x, undefined);
  dragOn(plotOf(host), X(2), Y(5), [[X(8), Y(5) + 6]]);
  // x stays whole (cannot narrow below 2 ticks); y keeps its opening range.
  assert.equal(rangeOf(host).panels[0].x, undefined);
  nearAll(rangeOf(host).panels[0].y, [2, 8]);
});

test("pen drags zoom one axis like a mouse; touch drags do nothing", () => {
  const send = (target, type, x, y, pointerType) => {
    const e = new win.MouseEvent(type, {
      clientX: x,
      clientY: y,
      button: 0,
      buttons: type === "pointerup" ? 0 : 1,
      bubbles: true,
      cancelable: true,
    });
    Object.defineProperty(e, "pointerType", { value: pointerType });
    Object.defineProperty(e, "pointerId", { value: 7 });
    target.dispatchEvent(e);
  };
  const pen = mounted(ZOOMABLE());
  send(plotOf(pen), "pointerdown", X(2), Y(5), "pen");
  send(win, "pointermove", X(6), Y(5) + 8, "pen");
  assert.equal(
    plotOf(pen).querySelector("g.zdrag").getAttribute("data-mode"),
    "x",
  );
  send(win, "pointerup", X(6), Y(5) + 8, "pen");
  nearAll(rangeOf(pen).panels[0].x, [2, 6]);
  assert.equal(rangeOf(pen).panels[0].y, undefined);

  const touch = mounted(ZOOMABLE());
  send(plotOf(touch), "pointerdown", X(2), Y(5), "touch");
  send(win, "pointermove", X(6), Y(5) + 8, "touch");
  assert.equal(plotOf(touch).querySelector("g.zdrag"), null);
  send(win, "pointerup", X(6), Y(5) + 8, "touch");
  assert.deepEqual(rangeOf(touch), {});
});

test("shared-x drag draws x extent on every sibling panel in x-only and two-axis drags, nothing in y-only, and cleans up on release", () => {
  const desc = {
    x: { label: "time", unit: "ns", domain: [0, 10] },
    panels: [
      {
        title: "top",
        y: { label: "v0", unit: "V", title: "V", domain: [0, 10] },
        series: [curve([0, 5, 10], [0, 5, 10], "chosen", { readout: true })],
      },
      {
        title: "middle",
        y: { label: "v1", unit: "V", domain: [0, 10] },
        series: [curve([0, 5, 10], [0, 5, 10], "chosen", { readout: true })],
      },
      {
        title: "bottom",
        y: { label: "v2", unit: "V", domain: [0, 10] },
        series: [curve([0, 5, 10], [0, 5, 10])],
      },
    ],
  };
  const host = mounted(desc);
  const [svg0, svg1, svg2] = [
    plotOf(host, 0),
    plotOf(host, 1),
    plotOf(host, 2),
  ];
  // Panel frames: top has y.title -> top=22, height=118, hide=true -> bottom=112;
  // middle: top=8, height=118, hide=true -> bottom=112;
  // bottom: top=8, height=142, hide=false -> bottom=112.
  const expectXBand = (svg, x0, x1, top, bottom) => {
    const g = svg.querySelector("g.zdrag");
    assert.ok(g);
    assert.equal(g.getAttribute("data-mode"), "x");
    assert.equal(svg.querySelectorAll("rect.zbox").length, 0);
    const band = svg.querySelector("rect.zband");
    assert.ok(band);
    near(Number(band.getAttribute("x")), Math.min(x0, x1));
    near(Number(band.getAttribute("y")), top);
    near(Number(band.getAttribute("width")), Math.abs(x1 - x0));
    near(Number(band.getAttribute("height")), bottom - top);
    const lines = [...svg.querySelectorAll("line.zline")];
    assert.equal(lines.length, 2);
    near(Number(lines[0].getAttribute("x1")), x0);
    near(Number(lines[0].getAttribute("x2")), x0);
    near(Number(lines[1].getAttribute("x1")), x1);
    near(Number(lines[1].getAttribute("x2")), x1);
    for (const l of lines) {
      near(Number(l.getAttribute("y1")), top);
      near(Number(l.getAttribute("y2")), bottom);
    }
  };

  // Start dragging on panel 1 (middle).
  mouse(svg1, "pointerdown", X(2), 50);

  // 1. Horizontal drag -> all 3 panels show full-height x bands at X(2)..X(7).
  mouse(win, "pointermove", X(7), 55);
  expectXBand(svg0, X(2), X(7), 22, 112);
  expectXBand(svg1, X(2), X(7), 8, 112);
  expectXBand(svg2, X(2), X(7), 8, 112);
  const sib0Group = svg0.querySelector("g.zdrag");
  const sib2Group = svg2.querySelector("g.zdrag");

  // 2. Pull diagonally -> panel 1 switches to rectangle alone; siblings keep
  //    their existing x-band groups without recreating them.
  mouse(win, "pointermove", X(7), 90);
  assert.equal(svg1.querySelector("g.zdrag").getAttribute("data-mode"), "both");
  assert.equal(svg1.querySelectorAll("rect.zbox").length, 1);
  assert.equal(svg1.querySelectorAll("line.zline").length, 0);
  assert.equal(svg1.querySelectorAll("rect.zband").length, 0);
  assert.equal(svg0.querySelector("g.zdrag"), sib0Group);
  assert.equal(svg2.querySelector("g.zdrag"), sib2Group);
  expectXBand(svg0, X(2), X(7), 22, 112);
  expectXBand(svg2, X(2), X(7), 8, 112);

  // 3. Move to vertical alignment -> panel 1 shows y band; siblings show nothing.
  mouse(win, "pointermove", X(2) + 4, 90);
  assert.equal(svg1.querySelector("g.zdrag").getAttribute("data-mode"), "y");
  assert.equal(svg1.querySelectorAll("line.zline").length, 2);
  assert.equal(svg0.querySelector("g.zdrag"), null);
  assert.equal(svg2.querySelector("g.zdrag"), null);

  // 4. Move back to diagonal -> siblings reappear in the same frame.
  mouse(win, "pointermove", X(7), 90);
  expectXBand(svg0, X(2), X(7), 22, 112);
  expectXBand(svg2, X(2), X(7), 8, 112);

  // 5. Release -> all indicators removed from every panel; x zoomed to [2, 7].
  mouse(win, "pointerup", X(7), 90);
  for (const svg of host.querySelectorAll("svg.plot")) {
    assert.equal(svg.querySelector("g.zdrag"), null);
    assert.equal(svg.querySelector("line.zline"), null);
    assert.equal(svg.querySelector("rect.zband"), null);
    assert.equal(svg.querySelector("rect.zbox"), null);
  }
  nearAll(rangeOf(host).x, [2, 7]);
  assert.equal(rangeOf(host).panels[0], null);
  assert.ok(rangeOf(host).panels[1].y);
  assert.equal(rangeOf(host).panels[2], null);
});

test("shared-x sibling indicators place the same data x in each panel's own frame, including when frames differ or SVG is scaled", () => {
  const desc = {
    x: { label: "time", unit: "ns", domain: [0, 10] },
    panels: [
      {
        title: "top",
        y: { domain: [0, 10] },
        series: [curve([0, 10], [0, 10])],
      },
      {
        title: "bottom",
        y: { domain: [0, 10] },
        series: [curve([0, 10], [0, 10])],
      },
    ],
  };

  // Case 1: panel 0 has a different left margin and width from panel 1.
  const diffHost = mounted(desc);
  const drawn = resolve(desc);
  const altSvg0 = panelSvg(desc.panels[0], drawn[0].x, drawn[0].y, {
    width: 540,
    height: 118,
    left: 90,
  });
  diffHost.querySelectorAll(".lv-surface")[0].replaceChildren(altSvg0);
  const svg1 = plotOf(diffHost, 1);
  // Drag data x = 2.5 to x = 7.5 (25%..75% of panel 1's frame 52..458).
  mouse(svg1, "pointerdown", X(2.5), 50);
  mouse(win, "pointermove", X(7.5), 55);
  // Panel 0's own frame is left=90, right=528 (pw=438): 25% and 75% map to
  // 90 + 0.25*438 = 199.5 and 90 + 0.75*438 = 418.5 (same data x = 2.5, 7.5).
  const sibLines = [...altSvg0.querySelectorAll("line.zline")];
  assert.equal(sibLines.length, 2);
  near(Number(sibLines[0].getAttribute("x1")), 90 + 0.25 * 438);
  near(Number(sibLines[1].getAttribute("x1")), 90 + 0.75 * 438);
  mouse(win, "pointerup", X(7.5), 55);

  // Case 2: scaled-down 470-unit SVG (as at 728 px width, scale 431 / 470).
  const prevRect = win.SVGElement.prototype.getBoundingClientRect;
  const scale = 431 / 470;
  win.SVGElement.prototype.getBoundingClientRect = function () {
    const b = prevRect.call(this);
    return {
      left: 0,
      top: 0,
      width: b.width * scale,
      height: b.height * scale,
      right: b.width * scale,
      bottom: b.height * scale,
    };
  };
  try {
    const scaledHost = mounted(desc);
    const s0 = plotOf(scaledHost, 0);
    const s1 = plotOf(scaledHost, 1);
    mouse(s1, "pointerdown", X(2.5) * scale, 50 * scale);
    mouse(win, "pointermove", X(7.5) * scale, 54 * scale);
    const lines0 = [...s0.querySelectorAll("line.zline")];
    const lines1 = [...s1.querySelectorAll("line.zline")];
    assert.equal(lines0.length, 2);
    assert.equal(lines1.length, 2);
    near(Number(lines0[0].getAttribute("x1")), X(2.5));
    near(Number(lines0[1].getAttribute("x1")), X(7.5));
    near(Number(lines1[0].getAttribute("x1")), X(2.5));
    near(Number(lines1[1].getAttribute("x1")), X(7.5));
    mouse(win, "pointerup", X(7.5) * scale, 54 * scale);
    nearAll(rangeOf(scaledHost).x, [2.5, 7.5]);
  } finally {
    win.SVGElement.prototype.getBoundingClientRect = prevRect;
  }
});

test("shared-x sibling indicators are removed on Escape, pointercancel, blur, lost button and too-small drags", () => {
  const desc = {
    x: { domain: [0, 10] },
    panels: [
      { series: [curve([0, 10], [0, 10])] },
      { series: [curve([0, 10], [0, 10])] },
    ],
  };
  const aborts = [
    () =>
      document.body.dispatchEvent(
        new win.KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
      ),
    () => mouse(win, "pointercancel", X(7), 55),
    () => win.dispatchEvent(new win.Event("blur")),
    () => mouse(win, "pointermove", X(7), 55, { buttons: 0 }),
    () => {
      mouse(win, "pointermove", X(2) + 2, 50);
      mouse(win, "pointerup", X(2) + 2, 50);
    },
  ];
  for (const abort of aborts) {
    const host = mounted(desc);
    const [svg0, svg1] = [plotOf(host, 0), plotOf(host, 1)];
    mouse(svg1, "pointerdown", X(2), 50);
    mouse(win, "pointermove", X(7), 55);
    assert.ok(svg0.querySelector("g.zdrag"));
    assert.ok(svg1.querySelector("g.zdrag"));
    abort();
    assert.equal(svg0.querySelector("g.zdrag"), null);
    assert.equal(svg1.querySelector("g.zdrag"), null);
    assert.equal(host.querySelectorAll(".zline, .zband, .zbox").length, 0);
    assert.ok(!host.hasAttribute("data-dragging"));
    assert.deepEqual(rangeOf(host), {});
  }
});

test("non-shared-x panels draw no sibling indicators, and shared-x sibling indicators do not disturb crosshair state", () => {
  const sharedHost = mounted({
    x: { domain: [0, 10] },
    panels: [
      { series: [curve([0, 5, 10], [0, 5, 10], "chosen", { readout: true })] },
      { series: [curve([0, 5, 10], [0, 5, 10], "chosen", { readout: true })] },
    ],
  });
  const [sh0, sh1] = [plotOf(sharedHost, 0), plotOf(sharedHost, 1)];
  mouse(sh1, "pointerdown", X(2), 50);
  mouse(win, "pointermove", X(7), 55);
  assert.equal(sh0.querySelector("g.zdrag").getAttribute("data-mode"), "x");
  // While dragging, crosshair on sibling panel is suppressed by data-dragging.
  assert.equal(crosshair({ target: sh0, clientX: X(5), clientY: 60 }), null);
  mouse(win, "pointerup", X(7), 55);
  // After release, crosshair reads out normally on the sibling panel.
  assert.notEqual(
    crosshair({ target: plotOf(sharedHost, 0), clientX: X(5), clientY: 60 }),
    null,
  );

  // Without shared x: horizontal and diagonal drags touch only the dragged panel.
  const apartHost = mounted({
    panels: [
      { x: { domain: [0, 10] }, series: [curve([0, 10], [0, 10])] },
      { x: { domain: [0, 10] }, series: [curve([0, 10], [0, 10])] },
    ],
  });
  const [ap0, ap1] = [plotOf(apartHost, 0), plotOf(apartHost, 1)];
  mouse(ap1, "pointerdown", X(2), 50);
  mouse(win, "pointermove", X(7), 55);
  assert.equal(ap1.querySelector("g.zdrag").getAttribute("data-mode"), "x");
  assert.equal(ap0.querySelector("g.zdrag"), null);
  mouse(win, "pointermove", X(7), 90);
  assert.equal(ap1.querySelector("g.zdrag").getAttribute("data-mode"), "both");
  assert.equal(ap0.querySelector("g.zdrag"), null);
  mouse(win, "pointerup", X(7), 90);
});

test("release commits the mode and extent of the last preview drawn, never reclassifying or moving from the release position", () => {
  // 1. Hysteresis boundary: press, move +80 px right, drift +18 px down (still x-only),
  //    then release at +19 px down with no move in between -> commits x-only, y untouched.
  const host = mounted(ZOOMABLE());
  const svg = plotOf(host);
  const x0 = 120;
  const y0 = 60;
  mouse(svg, "pointerdown", x0, y0);
  mouse(win, "pointermove", x0 + 80, y0);
  mouse(win, "pointermove", x0 + 80, y0 + 18);
  assert.equal(svg.querySelector("g.zdrag").getAttribute("data-mode"), "x");
  mouse(win, "pointerup", x0 + 80, y0 + 19);
  assert.ok(rangeOf(host).panels[0].x);
  assert.equal(rangeOf(host).panels[0].y, undefined);

  // 2. Release at a different x than the last move commits the previewed extent, not release's.
  const extHost = mounted(ZOOMABLE());
  mouse(plotOf(extHost), "pointerdown", X(2), Y(5));
  mouse(win, "pointermove", X(6), Y(5));
  assert.equal(
    plotOf(extHost).querySelector("g.zdrag").getAttribute("data-mode"),
    "x",
  );
  mouse(win, "pointerup", X(9), Y(1));
  nearAll(rangeOf(extHost).panels[0].x, [2, 6]);
  assert.equal(rangeOf(extHost).panels[0].y, undefined);
});

test("a redraw during a drag (resize, update, or redraw) cancels it like Escape, clears indicators and data-dragging, swallows the release click, and does not zoom", async () => {
  const prevRO = win.ResizeObserver;
  const observers = [];
  win.ResizeObserver = class {
    constructor(cb) {
      this.cb = cb;
      this.targets = [];
      observers.push(this);
    }
    observe(target) {
      if (!this.targets.includes(target)) this.targets.push(target);
    }
    unobserve(target) {
      this.targets = this.targets.filter((t) => t !== target);
    }
    disconnect() {
      this.targets = [];
    }
  };
  const make = (peak = 10) => ({
    x: { label: "time", unit: "ns", domain: [0, 10] },
    panels: [
      {
        title: "top",
        y: { domain: [0, 10] },
        series: [curve([0, 10], [0, peak])],
      },
      {
        title: "bottom",
        y: { domain: [0, 10] },
        series: [curve([0, 10], [0, peak])],
      },
    ],
  });
  const flush = () => new Promise((r) => win.setTimeout(r, 0));
  const triggers = [
    async (host) => {
      let boxWidth = 700;
      Object.defineProperty(host, "clientWidth", {
        configurable: true,
        get: () => boxWidth,
      });
      observers[0].cb([
        { target: host, contentRect: { width: 700, height: 260 } },
      ]);
      await flush();
    },
    async (host) => {
      update(host, make(8));
    },
    async (host) => {
      redraw(host, rangeOf(host));
    },
  ];
  try {
    for (const trigger of triggers) {
      const host = mounted(make());
      const clicks = [];
      const hear = (e) => clicks.push(e.target.localName);
      win.addEventListener("click", hear);
      try {
        const old0 = plotOf(host, 0);
        const old1 = plotOf(host, 1);
        mouse(old1, "pointerdown", X(2), 50);
        mouse(win, "pointermove", X(7), 54);
        assert.ok(host.hasAttribute("data-dragging"));
        assert.ok(old0.querySelector("g.zdrag"));
        assert.ok(old1.querySelector("g.zdrag"));
        await trigger(host);
        assert.ok(!host.hasAttribute("data-dragging"));
        assert.equal(host.querySelector("g.zdrag"), null);
        assert.equal(old0.querySelector("g.zdrag"), null);
        assert.equal(old1.querySelector("g.zdrag"), null);
        // Release afterwards does not zoom and its click is swallowed.
        mouse(win, "pointermove", X(8), 54);
        assert.equal(host.querySelector("g.zdrag"), null);
        mouse(win, "pointerup", X(8), 54);
        mouse(plotOf(host, 1), "click", X(8), 54);
        assert.deepEqual(clicks, []);
        assert.deepEqual(rangeOf(host), {});
        // Next press's click reaches listeners normally.
        mouse(plotOf(host, 1), "pointerdown", X(5), 50);
        mouse(win, "pointerup", X(5), 50);
        mouse(plotOf(host, 1), "click", X(5), 50);
        assert.deepEqual(clicks, ["svg"]);
      } finally {
        win.removeEventListener("click", hear);
      }
    }
  } finally {
    win.ResizeObserver = prevRO;
  }
});

test("a one-axis drag carries the untouched axis's range verbatim (=== on both ends) on linear and log axes in open, whole and user modes", () => {
  const make = (xSpec, ySpec) => ({
    panels: [
      {
        title: "signal",
        x: xSpec,
        y: ySpec,
        series: [
          curve(
            [xSpec.domain[0], xSpec.domain[1]],
            [ySpec.domain[0], ySpec.domain[1]],
          ),
        ],
      },
    ],
  });

  // 1. Horizontal drags: y untouched on log [0.1, 100] and linear [0, 10] in user, open, whole.
  const logYUser = mounted(
    make({ domain: [0, 10] }, { domain: [0.1, 100], log: true }),
  );
  redraw(logYUser, { panels: [{ y: [0.7, 5.7] }] });
  dragOn(plotOf(logYUser), 125, 75, [[205, 80]]);
  assert.ok(rangeOf(logYUser).panels[0].x);
  assert.strictEqual(rangeOf(logYUser).panels[0].y[0], 0.7);
  assert.strictEqual(rangeOf(logYUser).panels[0].y[1], 5.7);

  const logYOpen = mounted(
    make(
      { domain: [0, 10] },
      { domain: [0.1, 100], log: true, open: [0.13, 99.99] },
    ),
  );
  const beforeLogYOpen = [...rangeOf(logYOpen).panels[0].y];
  dragOn(plotOf(logYOpen), 125, 75, [[205, 80]]);
  assert.ok(rangeOf(logYOpen).panels[0].x);
  assert.strictEqual(rangeOf(logYOpen).panels[0].y[0], beforeLogYOpen[0]);
  assert.strictEqual(rangeOf(logYOpen).panels[0].y[1], beforeLogYOpen[1]);

  const logYWhole = mounted(
    make({ domain: [0, 10] }, { domain: [0.1, 100], log: true }),
  );
  dragOn(plotOf(logYWhole), 125, 75, [[205, 80]]);
  assert.ok(rangeOf(logYWhole).panels[0].x);
  assert.strictEqual(rangeOf(logYWhole).panels[0].y, undefined);

  const linYUser = mounted(make({ domain: [0, 10] }, { domain: [0, 10] }));
  redraw(linYUser, { panels: [{ y: [0.7, 5.7] }] });
  dragOn(plotOf(linYUser), 125, 75, [[205, 80]]);
  assert.strictEqual(rangeOf(linYUser).panels[0].y[0], 0.7);
  assert.strictEqual(rangeOf(linYUser).panels[0].y[1], 5.7);

  const linYOpen = mounted(
    make({ domain: [0, 10] }, { domain: [0, 10], open: [0.13, 9.99] }),
  );
  const beforeLinYOpen = [...rangeOf(linYOpen).panels[0].y];
  dragOn(plotOf(linYOpen), 125, 75, [[205, 80]]);
  assert.strictEqual(rangeOf(linYOpen).panels[0].y[0], beforeLinYOpen[0]);
  assert.strictEqual(rangeOf(linYOpen).panels[0].y[1], beforeLinYOpen[1]);

  const linYWhole = mounted(make({ domain: [0, 10] }, { domain: [0, 10] }));
  dragOn(plotOf(linYWhole), 125, 75, [[205, 80]]);
  assert.strictEqual(rangeOf(linYWhole).panels[0].y, undefined);

  // 2. Transposed (vertical drags): x untouched on log [0.1, 100] and linear [0, 10] in user, open, whole.
  const logXUser = mounted(
    make({ domain: [0.1, 100], log: true }, { domain: [0, 10] }),
  );
  redraw(logXUser, { panels: [{ x: [0.7, 5.7] }] });
  dragOn(plotOf(logXUser), 200, 30, [[205, 130]]);
  assert.ok(rangeOf(logXUser).panels[0].y);
  assert.strictEqual(rangeOf(logXUser).panels[0].x[0], 0.7);
  assert.strictEqual(rangeOf(logXUser).panels[0].x[1], 5.7);

  const logXOpen = mounted(
    make(
      { domain: [0.1, 100], log: true, open: [0.13, 99.99] },
      { domain: [0, 10] },
    ),
  );
  const beforeLogXOpen = [...rangeOf(logXOpen).panels[0].x];
  dragOn(plotOf(logXOpen), 200, 30, [[205, 130]]);
  assert.ok(rangeOf(logXOpen).panels[0].y);
  assert.strictEqual(rangeOf(logXOpen).panels[0].x[0], beforeLogXOpen[0]);
  assert.strictEqual(rangeOf(logXOpen).panels[0].x[1], beforeLogXOpen[1]);

  const logXWhole = mounted(
    make({ domain: [0.1, 100], log: true }, { domain: [0, 10] }),
  );
  dragOn(plotOf(logXWhole), 200, 30, [[205, 130]]);
  assert.ok(rangeOf(logXWhole).panels[0].y);
  assert.strictEqual(rangeOf(logXWhole).panels[0].x, undefined);

  const linXUser = mounted(make({ domain: [0, 10] }, { domain: [0, 10] }));
  redraw(linXUser, { panels: [{ x: [0.7, 5.7] }] });
  dragOn(plotOf(linXUser), 200, 30, [[205, 130]]);
  assert.strictEqual(rangeOf(linXUser).panels[0].x[0], 0.7);
  assert.strictEqual(rangeOf(linXUser).panels[0].x[1], 5.7);

  const linXOpen = mounted(
    make({ domain: [0, 10], open: [0.13, 9.99] }, { domain: [0, 10] }),
  );
  const beforeLinXOpen = [...rangeOf(linXOpen).panels[0].x];
  dragOn(plotOf(linXOpen), 200, 30, [[205, 130]]);
  assert.strictEqual(rangeOf(linXOpen).panels[0].x[0], beforeLinXOpen[0]);
  assert.strictEqual(rangeOf(linXOpen).panels[0].x[1], beforeLinXOpen[1]);

  const linXWhole = mounted(make({ domain: [0, 10] }, { domain: [0, 10] }));
  dragOn(plotOf(linXWhole), 200, 30, [[205, 130]]);
  assert.strictEqual(rangeOf(linXWhole).panels[0].x, undefined);

  // 3. Shared-x sibling panel y and shared x stay verbatim across drags on another panel.
  const shared = mounted({
    x: { domain: [0.1, 100], log: true },
    panels: [
      {
        title: "top",
        y: { domain: [0.1, 100], log: true },
        series: [curve([0.1, 100], [0.1, 100])],
      },
      {
        title: "bottom",
        y: { domain: [0, 10] },
        series: [curve([0.1, 100], [0, 10])],
      },
    ],
  });
  redraw(shared, { x: [0.7, 5.7], panels: [{ y: [0.7, 5.7] }, null] });
  dragOn(plotOf(shared, 1), 200, 20, [[204, 90]]);
  assert.strictEqual(rangeOf(shared).x[0], 0.7);
  assert.strictEqual(rangeOf(shared).x[1], 5.7);
  assert.strictEqual(rangeOf(shared).panels[0].y[0], 0.7);
  assert.strictEqual(rangeOf(shared).panels[0].y[1], 5.7);
  assert.ok(rangeOf(shared).panels[1].y);
});

test("a drag of exactly DRAG_SLOP (3 px) zooms, and a two-axis drag with one span under 3 px zooms the axis that clears 3 px", () => {
  // 1. Exact 3 x 4 px drag on unscaled 470-unit plot zooms both axes.
  const exact = mounted(ZOOMABLE());
  mouse(plotOf(exact), "pointerdown", 103, 60);
  mouse(win, "pointermove", 106, 64);
  assert.equal(
    plotOf(exact).querySelector("g.zdrag").getAttribute("data-mode"),
    "both",
  );
  mouse(win, "pointerup", 106, 64);
  assert.ok(rangeOf(exact).panels[0].x, "3 px x span should zoom");
  assert.ok(rangeOf(exact).panels[0].y, "4 px y span should zoom");

  // 2. Exact 3 px horizontal drag zooms x alone.
  const exactX = mounted(ZOOMABLE());
  dragOn(plotOf(exactX), 103, 60, [[106, 60]]);
  assert.ok(rangeOf(exactX).panels[0].x, "3 px horizontal drag should zoom x");
  assert.strictEqual(rangeOf(exactX).panels[0].y, undefined);

  // 3. Two-axis rectangle whose clamped x span is 2 px (< 3) and y span is 40 px:
  //    started 2 px inside left frame edge (54, 40) and dragged to (20, 80)
  //    -> zooms y alone and leaves x untouched.
  const slipY = mounted({
    panels: [
      {
        x: { domain: [0.1, 100], log: true },
        y: { domain: [0, 10] },
        series: [curve([0.1, 100], [0, 10])],
      },
    ],
  });
  redraw(slipY, { panels: [{ x: [0.7, 5.7] }] });
  mouse(plotOf(slipY), "pointerdown", FRAME[0] + 2, 40);
  mouse(win, "pointermove", 20, 80);
  assert.equal(
    plotOf(slipY).querySelector("g.zdrag").getAttribute("data-mode"),
    "both",
  );
  mouse(win, "pointerup", 20, 80);
  assert.strictEqual(rangeOf(slipY).panels[0].x[0], 0.7);
  assert.strictEqual(rangeOf(slipY).panels[0].x[1], 5.7);
  assert.ok(rangeOf(slipY).panels[0].y, "40 px y span should zoom");

  // 4. Two-axis drag with x = 4 px (>= 3) and y = 2.5 px (< 3): zooms x alone.
  const slipX = mounted({
    panels: [
      {
        x: { domain: [0, 10] },
        y: { domain: [0.1, 100], log: true },
        series: [curve([0, 10], [0.1, 100])],
      },
    ],
  });
  redraw(slipX, { panels: [{ y: [0.7, 5.7] }] });
  mouse(plotOf(slipX), "pointerdown", X(5), Y(5));
  mouse(win, "pointermove", X(5) + 4, Y(5) + 2.5);
  assert.equal(
    plotOf(slipX).querySelector("g.zdrag").getAttribute("data-mode"),
    "both",
  );
  mouse(win, "pointerup", X(5) + 4, Y(5) + 2.5);
  assert.ok(rangeOf(slipX).panels[0].x, "4 px x span should zoom");
  assert.strictEqual(rangeOf(slipX).panels[0].y[0], 0.7);
  assert.strictEqual(rangeOf(slipX).panels[0].y[1], 5.7);
});

test("multi-panel curve colours stay stable per curve name, single-curve panels stay blue, and inline keys emphasise their curve on hover", () => {
  const host = mounted({
    x: { domain: [0, 10] },
    panels: [
      {
        title: "solo, V",
        series: [
          curve([0, 10], [0, 1], "chosen", { name: "lx", readout: true }),
        ],
      },
      {
        title: "outputs, V",
        series: [
          curve([0, 10], [0.1, 0.9], "other", { name: "outp" }),
          curve([0, 10], [0.9, 0.1], "other", { name: "outn" }),
          curve([0, 10], [0, 1], "chosen", { name: "outp", readout: true }),
          curve([0, 10], [1, 0], "chosen", { name: "outn", readout: true }),
        ],
      },
      {
        title: "outputs again, V",
        series: [
          curve([0, 10], [1, 0], "chosen", { name: "outn", readout: true }),
          curve([0, 10], [0, 1], "chosen", { name: "outp", readout: true }),
        ],
      },
    ],
  });
  const [p0, p1, p2] = [plotOf(host, 0), plotOf(host, 1), plotOf(host, 2)];
  // Panel 0 (single curve): slot 0 blue, no inline .pkeys.
  assert.equal(p0.querySelector("polyline.main").getAttribute("class"), "main");
  const titles = [...host.querySelectorAll(":scope > .ptitle")];
  assert.equal(titles[0].querySelector(".pkeys"), null);
  // Panel 1 and Panel 2: outp keeps slot 0 (blue) and outn keeps slot 1
  // (orange) even when Panel 2 lists outn first.
  assert.deepEqual(
    [...p1.querySelectorAll("polyline.main")].map((l) =>
      l.getAttribute("class"),
    ),
    ["main", "main s1"],
  );
  assert.deepEqual(
    [...p1.querySelectorAll("polyline.oth")].map((l) =>
      l.getAttribute("class"),
    ),
    ["oth", "oth s1"],
  );
  assert.deepEqual(
    [...p2.querySelectorAll("polyline.main")].map((l) =>
      l.getAttribute("class"),
    ),
    ["main s1", "main"],
  );
  assert.deepEqual(texts(titles[1], ".pkeys > span"), ["outp", "outn"]);
  assert.deepEqual(
    [...titles[1].querySelectorAll(".pkeys i")].map((i) =>
      i.getAttribute("class"),
    ),
    ["ln", "ln s1"],
  );
  assert.deepEqual(
    [...titles[2].querySelectorAll(".pkeys i")].map((i) =>
      i.getAttribute("class"),
    ),
    ["ln s1", "ln"],
  );

  // Hovering an inline key emphasises its matching polyline without dimming.
  const outnKey = titles[1].querySelector('.pkeys > span[data-series="outn"]');
  outnKey.dispatchEvent(
    new win.MouseEvent("pointerover", { bubbles: true, composed: true }),
  );
  assert.ok(p1.querySelector("polyline.main.s1").classList.contains("hot"));
  assert.ok(
    !p1.querySelector("polyline.main:not(.s1)").classList.contains("hot"),
  );
  outnKey.dispatchEvent(
    new win.MouseEvent("pointerout", { bubbles: true, composed: true }),
  );
  assert.ok(!p1.querySelector("polyline.main.s1").classList.contains("hot"));
});

test("unified figure hover survives plot-to-key bubbling events, survives redraw while key is hovered, and clears stale key highlight on redraw", () => {
  const host = mounted({
    x: { domain: [0, 10] },
    panels: [
      {
        title: "outputs, V",
        y: { domain: [0, 1] },
        series: [
          curve([0, 10], [0.2, 0.2], "chosen", { name: "outp", readout: true }),
          curve([0, 10], [0.8, 0.8], "chosen", { name: "outn", readout: true }),
        ],
      },
    ],
  });
  const container = document.body;
  let lastDetail = "unset";
  const onMove = (event) => {
    lastDetail = crosshairDetail(event);
  };
  container.addEventListener("mousemove", onMove);
  try {
    const svg0 = plotOf(host, 0);
    const read0 = readoutOf(svg0);
    const keyOutp = host.querySelector('.pkeys > span[data-series="outp"]');
    const keyOutn = host.querySelector('.pkeys > span[data-series="outn"]');

    // 1. Hover outp on the plot via bubbling mousemove.
    svg0.dispatchEvent(
      new win.MouseEvent("mousemove", {
        bubbles: true,
        composed: true,
        clientX: read0.X(5),
        clientY: read0.Y(0.2),
      }),
    );
    assert.equal(lastDetail && lastDetail.name, "outp");
    assert.ok(
      svg0.querySelector("polyline.main:not(.s1)").classList.contains("hot"),
    );
    assert.ok(keyOutp.classList.contains("hot"));
    assert.equal(svg0.querySelector(".ch").style.display, "block");

    // 2. Move from plot onto outn's inline key: pointerover highlights outn,
    //    then the following bubbling mousemove on the key calls crosshairDetail
    //    which hides the crosshair WITHOUT cancelling outn's key highlight.
    keyOutn.dispatchEvent(
      new win.MouseEvent("pointerover", { bubbles: true, composed: true }),
    );
    keyOutn.dispatchEvent(
      new win.MouseEvent("mousemove", { bubbles: true, composed: true }),
    );
    assert.equal(lastDetail, null);
    assert.equal(svg0.querySelector(".ch").style.display, "none");
    assert.equal(svg0.querySelector(".chd").style.display, "none");
    assert.ok(keyOutn.classList.contains("hot"));
    assert.ok(!keyOutp.classList.contains("hot"));
    assert.ok(svg0.querySelector("polyline.main.s1").classList.contains("hot"));
    assert.ok(
      !svg0.querySelector("polyline.main:not(.s1)").classList.contains("hot"),
    );

    // 3. Plot-only redraw while the key is hovered replaces the SVG and keeps
    //    outn highlighted on the replacement SVG until pointerout clears both.
    redraw(host, { x: [1, 9] });
    const svg1 = plotOf(host, 0);
    assert.notEqual(svg1, svg0, "plot-only redraw replaced the SVG");
    assert.ok(keyOutn.classList.contains("hot"));
    assert.ok(svg1.querySelector("polyline.main.s1").classList.contains("hot"));
    keyOutn.dispatchEvent(
      new win.MouseEvent("pointerout", { bubbles: true, composed: true }),
    );
    assert.ok(!keyOutn.classList.contains("hot"));
    assert.ok(
      !svg1.querySelector("polyline.main.s1").classList.contains("hot"),
    );

    // 4. Plot-only redraw after crosshair hover (with pointer gone) clears any
    //    stale .hot left on the preserved .ptitle key label.
    const read1 = readoutOf(svg1);
    svg1.dispatchEvent(
      new win.MouseEvent("mousemove", {
        bubbles: true,
        composed: true,
        clientX: read1.X(5),
        clientY: read1.Y(0.2),
      }),
    );
    assert.ok(keyOutp.classList.contains("hot"));
    redraw(host, { x: [2, 8] });
    assert.ok(
      !keyOutp.classList.contains("hot"),
      "plot-only redraw must not leave stale .hot on the key label",
    );
  } finally {
    container.removeEventListener("mousemove", onMove);
  }
});
