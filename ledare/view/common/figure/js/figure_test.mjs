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
  descriptionOf,
  figure,
  isFigure,
  rangeOf,
  redraw,
  resolve,
  setCaptionOpen,
  update,
} from "./figure.mjs";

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
      "svg.plot",
      "div.ptitle",
      "svg.plot",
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
  assert.deepEqual(drawn.layout, { height: 210, left: 52 });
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
  assert.deepEqual(drawn.layout, { height: 300, left: 128 });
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
  assert.equal(node.querySelectorAll("svg").length, 1);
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
    found.getBoundingClientRect = () => ({ left: 0, top: 0, width: WIDTH });
    return found;
  };
  assert.equal(crosshair({ target: svg(), clientX: 458 }), "10: 10");
  redraw(node, { panels: [{ x: [2, 4] }] });
  assert.equal(crosshair({ target: svg(), clientX: 458 }), "4: 4");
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
  svg.getBoundingClientRect = () => ({ left: 0, top: 0, width: WIDTH });
  assert.equal(crosshair({ target: svg, clientX: 255 }), "1: 2");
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
  // Updated, it is drawn at the new description's domains.
  update(host, OF([0, 1, 2]));
  assert.deepEqual(rangeOf(host), {});
  assert.equal(point().getAttribute("data-cond"), "1");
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

test("a redraw or update finishes a caption's closing transition before replacing it", () => {
  for (const replace of [redraw, (host) => update(host, OF([1, 2, 3]))]) {
    const host = figure(OF([0, 1, 2], { text: "Read me.", open: true }));
    const details = host.querySelector("details.howread");
    let finished = false;
    setCaptionOpen(details, false, () => {
      finished = true;
      details.open = false;
      setCaptionOpen(details, false);
    });
    details.dispatchEvent(new document.defaultView.Event("toggle"));
    assert.ok(details.open);
    assert.equal(host.ledareFigure.open, false);
    replace(host);
    assert.ok(finished);
    assert.ok(!host.querySelector("details.howread").open);
  }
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
