// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// One panel of a figure: its domains and ticks, what it draws and how it
// keeps that within its plot area, and its crosshair's readout.
// Of plot.mjs, in jsdom.
import assert from "node:assert/strict";
import test from "node:test";
import { JSDOM } from "jsdom";

import { textBox } from "./labels.mjs";
import {
  HOVER_RADIUS_PX,
  WIDTH,
  axisTicks,
  clipRun,
  crosshair,
  crosshairDetail,
  extent,
  familyShade,
  fitted,
  frameOf,
  isValue,
  nice,
  padded,
  panelHeight,
  panelSvg,
  panelWidth,
  readoutAt,
  readoutOf,
  seriesColors,
  spanOf,
  ticksOf,
  yAxisTicks,
} from "./plot.mjs";

globalThis.document = new JSDOM(
  "<!DOCTYPE html><html><body></body></html>",
).window.document;

const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, a + " ≠ " + b);
const nearAll = (a, b) => {
  assert.equal(a.length, b.length, a + " ≠ " + b);
  a.forEach((v, i) => near(v, b[i]));
};

// The domains and ticks of an axis.

test("ticks at round steps of 1, 2 or 5 of a power of ten, about as many as asked, -0 written 0", () => {
  nearAll(nice(0, 10, 5), [0, 2, 4, 6, 8, 10]);
  nearAll(nice(0, 0.002, 4), [0, 0.0005, 0.001, 0.0015, 0.002]);
  nearAll(nice(-2, 2, 4), [-2, -1, 0, 1, 2]);
  nearAll(nice(0.3, 7.7, 3), [2, 4, 6]);
  assert.ok(Object.is(nice(-1, 1, 2)[1], 0));
  // An empty span: its one value.
  assert.deepEqual(nice(3, 3, 5), [3]);
});

test("a domain padded by a share of its span, and of one value by a tenth of it, or 0.1", () => {
  assert.deepEqual(padded([1, 3], 0.5), [0, 4]);
  assert.deepEqual(padded([3, 1, 2], 0), [1, 3]);
  nearAll(padded([5], 0), [4.5, 5.5]);
  nearAll(padded([0], 0), [-0.1, 0.1]);
  nearAll(padded([-5], 0.5), [-6, -4]);
});

test("a value is a finite number; null, a gap, is none, nor is anything else", () => {
  assert.ok(isValue(0) && isValue(-1.5));
  for (const v of [null, undefined, NaN, Infinity, "1", [1], true])
    assert.ok(!isValue(v), String(v));
});

test("the extent of the finite values, of a log axis the positive ones; none of none", () => {
  const values = [3, NaN, null, -1, undefined, Infinity, "7"];
  assert.deepEqual(spanOf(values, false), [-1, 3]);
  assert.deepEqual(spanOf(values, true), [3, 3]);
  assert.equal(spanOf([], false), null);
  assert.equal(spanOf([0, -2], true), null);
});

test("values fitted up an axis: 5% of their extent either side, of a log one ×1.3, of none 0 to 1 or 1 to 10", () => {
  nearAll(fitted([0, 10], false), [-0.5, 10.5]);
  nearAll(fitted([10, 1000, -4, 0], true), [10 / 1.3, 1300]);
  // One value: of a log axis halved and doubled, of a linear one a tenth.
  assert.deepEqual(fitted([5], true), [2.5, 10]);
  nearAll(fitted([5, 5], false), [4.45, 5.55]);
  assert.deepEqual(fitted([], false), [0, 1]);
  // A gap, null, is no 0.
  nearAll(fitted([null, 5, null], false), [4.45, 5.55]);
  assert.deepEqual(fitted([NaN, Infinity], true), [1, 10]);
});

test("extent matches Math.min and Math.max on empty, single, signed-zero, NaN, non-finite and large inputs", () => {
  const cases = [
    [],
    [5],
    [0],
    [-0],
    [NaN],
    [Infinity],
    [-Infinity],
    [3, -1, 7, 2],
    [0, -0],
    [-0, 0],
    [1, NaN, 2],
    [NaN, Infinity, -Infinity],
    [1, Infinity, -2],
    [1, -Infinity, 2],
    [-Infinity, Infinity],
    [null, 5],
    [undefined, 5],
  ];
  for (const xs of cases) {
    const [lo, hi] = extent(xs);
    const expLo = Math.min(...xs);
    const expHi = Math.max(...xs);
    assert.ok(
      Object.is(lo, expLo) && Object.is(hi, expHi),
      `${JSON.stringify(xs)}: got [${lo}, ${hi}], expected [${expLo}, ${expHi}]`,
    );
  }
  // Iterables such as Map.prototype.values() or Set work without copying.
  assert.deepEqual(extent(new Set([4, -2, 9])), [-2, 9]);
  // Large arrays avoid spreading into arguments.
  const big = new Array(500_000);
  for (let i = 0; i < big.length; i++) big[i] = i - 250_000;
  assert.deepEqual(extent(big), [-250_000, 249_999]);
});

test("axis ranges handle 500 000 values without exceeding the call stack", () => {
  const n = 500_000;
  const values = new Array(n);
  for (let i = 0; i < n; i++) values[i] = i - 100_000;
  assert.deepEqual(spanOf(values, false), [-100_000, 399_999]);
  nearAll(fitted(values, false), [
    -100_000 - 499_999 * 0.05,
    399_999 + 499_999 * 0.05,
  ]);
  nearAll(fitted(values, true), [1 / 1.3, 399_999 * 1.3]);
  nearAll(padded(values, 0.1), [
    -100_000 - 499_999 * 0.1,
    399_999 + 499_999 * 0.1,
  ]);
});

test("a log axis's ticks are its decades, every so many where they are many, each written in its unit", () => {
  assert.deepEqual(ticksOf([1, 1000], true, "Hz", 5), [
    [1, "1 Hz"],
    [10, "10 Hz"],
    [100, "100 Hz"],
    [1000, "1 kHz"],
  ]);
  // Twelve decades: every second one.
  const many = ticksOf([1, 1e12], true, "Hz", 5).map(([v]) => Math.log10(v));
  nearAll(many, [0, 2, 4, 6, 8, 10, 12]);
  // Of a domain within a decade, none.
  // Of a domain within a decade, its 1, 2 and 5; failing two, round
  // numbers.
  assert.deepEqual(ticksOf([2, 8], true, "Hz", 5), [
    [2, "2 Hz"],
    [5, "5 Hz"],
  ]);
  assert.deepEqual(
    ticksOf([300, 450], true, "Hz", 4).map(([v]) => v),
    [300, 350, 400, 450],
  );
});

test("a linear axis's ticks are written with one prefix, its largest value's", () => {
  assert.deepEqual(
    ticksOf([0, 0.002], false, "V", 4).map(([, label]) => label),
    ["0 mV", "0.5 mV", "1 mV", "1.5 mV", "2 mV"],
  );
  assert.deepEqual(
    ticksOf([-60, 60], false, "dB", 3).map(([, label]) => label),
    ["−50 dB", "0 dB", "50 dB"],
  );
});

test("an axis's ticks as its description asks: given ones within the domain, engineering ones, or plain numbers", () => {
  const given = [
    [0, "a"],
    [5, "b"],
    [10, "c"],
  ];
  // Of a reversed domain too, as of the rows of a list.
  assert.deepEqual(axisTicks({ ticks: given }, [10, 2]), given.slice(1));
  assert.deepEqual(axisTicks({ ticks: [] }, [0, 1]), []);
  assert.deepEqual(
    axisTicks({ ticks: { count: 4, style: "number" } }, [-2, 2]).map(
      ([, label]) => label,
    ),
    ["−2", "−1", "0", "1", "2"],
  );
  // Engineering, of about 5, by default.
  assert.deepEqual(
    axisTicks({ unit: "A" }, [0, 1e-6]).map(([, label]) => label),
    ["0 µA", "0.2 µA", "0.4 µA", "0.6 µA", "0.8 µA", "1 µA"],
  );
  assert.deepEqual(
    axisTicks({ unit: "Hz", log: true }, [10, 1000]).map(([v]) => v),
    [10, 100, 1000],
  );
});

test("a family of a few faint curves is shaded by its CSS alone; of many each fainter, within a group's opacity", () => {
  assert.equal(familyShade(4), null);
  assert.deepEqual(familyShade(16), { group: 0.6, each: 0.377 });
  // All together no darker than the group, one alone no fainter than about
  // half the CSS's .32.
  const many = familyShade(45);
  assert.ok(many.each * many.group > 0.32 / 2 - 0.05);
});

// A curve kept within the plot area.

const BOX = [0, 0, 10, 10];

test("a run within the box is kept whole; of one point, none", () => {
  assert.deepEqual(
    clipRun(
      [
        [1, 1],
        [2, 2],
      ],
      BOX,
    ),
    [
      [
        [1, 1],
        [2, 2],
      ],
    ],
  );
  assert.deepEqual(clipRun([[1, 1]], BOX), []);
  assert.deepEqual(clipRun([], BOX), []);
});

test("a run is cut where it leaves the box and begun again where it comes back", () => {
  assert.deepEqual(
    clipRun(
      [
        [5, 5],
        [15, 5],
        [15, 8],
        [5, 8],
      ],
      BOX,
    ),
    [
      [
        [5, 5],
        [10, 5],
      ],
      [
        [10, 8],
        [5, 8],
      ],
    ],
  );
  // Through it from outside to outside: the part within.
  assert.deepEqual(
    clipRun(
      [
        [-5, 5],
        [15, 5],
      ],
      BOX,
    ),
    [
      [
        [0, 5],
        [10, 5],
      ],
    ],
  );
  // Never in it, or touching its corner alone: none.
  assert.deepEqual(
    clipRun(
      [
        [20, 20],
        [30, 30],
      ],
      BOX,
    ),
    [],
  );
  assert.deepEqual(
    clipRun(
      [
        [5, 5],
        [10, 10],
        [20, 0],
      ],
      BOX,
    ),
    [
      [
        [5, 5],
        [10, 10],
      ],
    ],
  );
});

// One panel drawn. Of a height of 210 and a left of 52, without titles,
// its plot area is 52 to 458 across and 8 to 180 down.

const FRAME = [52, 8, 458, 180];
const axis = (dom, more = {}) => ({
  dom,
  ticks: [],
  title: "",
  hide: false,
  log: false,
  unit: "",
  ...more,
});
const draw = (panel, xdom = [0, 1], ydom = [0, 1], x = {}, y = {}) =>
  panelSvg(panel, axis(xdom, x), axis(ydom, y), { height: 210, left: 52 });
const pointsOf = (node) =>
  node
    .getAttribute("points")
    .split(" ")
    .map((p) => p.split(",").map(Number));
const within = (p, frame = FRAME) =>
  p[0] >= frame[0] - 0.05 &&
  p[0] <= frame[2] + 0.05 &&
  p[1] >= frame[1] - 0.05 &&
  p[1] <= frame[3] + 0.05;
const curve = (x, y, role = "chosen", more = {}) => ({
  kind: "curve",
  role,
  x,
  y,
  ...more,
});
const num = (node, name) => Number(node.getAttribute(name));

test("a panel is an SVG of the width's 470 units by its height, its ticks a grid line and a label each", () => {
  const svg = draw(
    {},
    [0, 10],
    [0, 1],
    {
      ticks: [
        [0, "0"],
        [5, "5"],
        [10, "10"],
      ],
    },
    {
      ticks: [
        [0, "low"],
        [1, "high"],
      ],
    },
  );
  assert.equal(WIDTH, 470);
  assert.equal(svg.getAttribute("viewBox"), "0 0 470 210");
  assert.equal(svg.getAttribute("class"), "plot");
  const grid = [...svg.querySelectorAll("line.gridl")];
  assert.equal(grid.length, 5);
  // Across at y's ticks, the plot area's bottom and top; up at x's.
  assert.deepEqual(
    grid.slice(0, 2).map((l) => num(l, "y1")),
    [180, 8],
  );
  assert.deepEqual(
    grid.slice(2).map((l) => num(l, "x1")),
    [52, 255, 458],
  );
  const texts = [...svg.querySelectorAll("text")].map((t) => t.textContent);
  assert.deepEqual(texts, ["low", "high", "0", "5", "10"]);
  // The label at the frame's right end ends there.
  const last = svg.querySelectorAll("text")[4];
  assert.equal(last.getAttribute("text-anchor"), "end");
});

test("an axis's titles: x's under the plot at its right, y's above it at its left, which takes room from the plot", () => {
  const svg = draw(
    {},
    [0, 1],
    [0, 1],
    { title: "frequency, Hz", ticks: [[0, "0"]] },
    { title: "gain, dB", ticks: [[1, "1"]] },
  );
  const title = svg.querySelector("text.ytitle");
  assert.equal(title.textContent, "gain, dB");
  // The plot's top moves down by the title's room, 14.
  assert.equal(num(svg.querySelector("line.gridl"), "y1"), 22);
  const xTitle = [...svg.querySelectorAll("text")].find(
    (t) => t.textContent === "frequency, Hz",
  );
  assert.equal(num(xTitle, "x"), 458);
  assert.equal(num(xTitle, "y"), 207);
  assert.equal(xTitle.getAttribute("text-anchor"), "end");
});

test("an x axis whose labels the next panel shows has neither labels nor title, and its plot reaches to 6 from the bottom", () => {
  const svg = draw({}, [0, 1], [0, 1], {
    hide: true,
    title: "time",
    ticks: [[0.5, "0.5"]],
  });
  assert.equal(svg.querySelectorAll("text").length, 0);
  assert.equal(num(svg.querySelector("line.gridl"), "y2"), 204);
});

test("each curve is a polyline of its role's class, its values placed on the axes' scales", () => {
  const svg = draw({
    series: [
      curve([0, 1], [0, 1], "faint"),
      curve([0, 1], [1, 0], "other"),
      curve([0, 0.5], [0.5, 0.5], "plain"),
      curve([0, 1], [0.5, 1], "chosen"),
    ],
  });
  const lines = [...svg.querySelectorAll("polyline")];
  assert.deepEqual(
    lines.map((l) => l.getAttribute("class")),
    ["fam", "oth", "cor", "main"],
  );
  assert.equal(lines[0].getAttribute("points"), "52.0,180.0 458.0,8.0");
  assert.equal(lines[2].getAttribute("points"), "52.0,94.0 255.0,94.0");
});

test("a curve wider and taller than the domain is cut to the plot area, touching its edges", () => {
  const x = [];
  const y = [];
  for (let k = 0; k <= 200; k++) {
    x.push(k / 20);
    y.push(Math.sin(k / 10) * 3);
  }
  const svg = draw({ series: [curve(x, y)] }, [2, 6], [-1, 1]);
  const runs = [...svg.querySelectorAll("polyline")].map(pointsOf);
  assert.ok(runs.length > 1, "it leaves the area and comes back");
  for (const run of runs) for (const p of run) assert.ok(within(p), p);
  const all = runs.flat();
  assert.ok(all.some((p) => Math.abs(p[1] - 8) < 0.06));
  assert.ok(all.some((p) => Math.abs(p[1] - 180) < 0.06));
});

test("a curve wider than the domain is cut at the plot area's sides", () => {
  const svg = draw({ series: [curve([-1, 2], [0.5, 0.5])] });
  assert.equal(
    svg.querySelector("polyline").getAttribute("points"),
    "52.0,94.0 458.0,94.0",
  );
});

test("a value a scale can't place is a gap in its curve: not finite, or not positive on a log axis", () => {
  const svg = draw(
    {
      series: [
        curve([1, 10, 0, 100, 1000], [0, 0.5, 0.5, 0.5, 1]),
        curve([1, 10, 100, 1000], [0.1, NaN, 0.2, 0.3], "plain"),
      ],
    },
    [1, 1000],
    [0, 1],
    { log: true },
  );
  const runs = [...svg.querySelectorAll("polyline")].map(pointsOf);
  assert.equal(runs.length, 3);
  // A decade a third of the width: 1 and 10 at 52 and 187.3.
  assert.deepEqual(
    runs[0].map((p) => p[0]),
    [52, 187.3],
  );
  assert.deepEqual(
    runs[1].map((p) => p[0]),
    [322.7, 458],
  );
  // Of the curve with a NaN, the two points after it alone.
  assert.equal(runs[2].length, 2);
});

test("an empty curve, one of one point and one of no placeable value draw nothing", () => {
  const svg = draw({
    series: [
      curve([], []),
      curve([0.5], [0.5], "plain"),
      curve([NaN, Infinity], [0, 1], "faint"),
      { kind: "points", points: [] },
      { kind: "bars", bars: [] },
    ],
  });
  assert.equal(svg.querySelectorAll("polyline, circle, rect").length, 0);
});

test("of more than four faint curves, a group whose opacity caps them, each at its share", () => {
  const faint = [0, 1, 2, 3, 4].map((k) =>
    curve([0, 1], [k / 5, k / 5], "faint"),
  );
  const svg = draw({ series: [...faint, curve([0, 1], [0, 1])] });
  const group = svg.querySelector("g.famg");
  assert.equal(group.getAttribute("opacity"), "0.6");
  assert.equal(group.querySelectorAll("polyline.fam").length, 5);
  assert.equal(
    group.querySelector("polyline").style.opacity,
    String(familyShade(5).each),
  );
  // The chosen curve is not in the group.
  assert.equal(group.querySelectorAll("polyline.main").length, 0);
  assert.equal(draw({ series: faint.slice(0, 4) }).querySelector("g"), null);
});

test("bars stand from 0 to their count, a pixel in from their edges, cut to the plot area; one outside is left out", () => {
  const svg = draw(
    {
      series: [
        {
          kind: "bars",
          bars: [
            { x0: 0.25, x1: 0.5, n: 0.5, tip: "in" },
            { x0: -1, x1: 0.25, n: 2, tip: "cut" },
            { x0: 2, x1: 3, n: 1, tip: "out" },
          ],
        },
      ],
    },
    [0, 1],
    [0, 1],
  );
  const bars = [...svg.querySelectorAll("rect.barx")];
  assert.deepEqual(
    bars.map((b) => b.getAttribute("data-tip")),
    ["in", "cut"],
  );
  const [x, y, w, h] = ["x", "y", "width", "height"].map((a) =>
    num(bars[0], a),
  );
  assert.deepEqual([x, y, w, h], [154.5, 94, 99.5, 86]);
  assert.deepEqual(
    ["x", "y", "width", "height"].map((a) => num(bars[1], a)),
    [52, 8, 100.5, 172],
  );
});

test("lines across and up the plot, of their role's class, labelled; one outside the domain is left out with its label", () => {
  const svg = draw({
    lines: [
      { axis: "y", at: 0.5, role: "limit", label: "limit ≥ 0.5" },
      { axis: "y", at: 5, role: "limit", label: "far away" },
      { axis: "x", at: 0.25, role: "sibling", label: "theirs" },
      { axis: "x", at: 0.75, role: "ref", label: "mean" },
      { axis: "x", at: 0.9, role: "bound" },
      { axis: "x", at: -1, role: "ref", label: "before" },
    ],
  });
  const lines = [...svg.querySelectorAll("line:not(.gridl)")];
  assert.deepEqual(
    lines.map((l) => l.getAttribute("class")),
    ["lim", "lim sib", "ref", "refh"],
  );
  assert.deepEqual(
    [num(lines[0], "x1"), num(lines[0], "y1"), num(lines[0], "x2")],
    [52, 94, 458],
  );
  assert.deepEqual([num(lines[1], "x1"), num(lines[1], "y1")], [153.5, 8]);
  const labels = [...svg.querySelectorAll("text")];
  // A limit's label in the bad ink; the others' in the label's; each
  // haloed; the line's own limit placed first, a sibling's last.
  assert.deepEqual(
    labels.map((t) => [t.textContent, t.getAttribute("class")]),
    [
      ["limit ≥ 0.5", "badt halo"],
      ["mean", "lab halo"],
      ["theirs", "badt halo"],
    ],
  );
  for (const t of labels) assert.ok(within([num(t, "x"), num(t, "y")]));
});

test("a line's forbidden side is a tinted band of 10 beside it, hatched within it; of a line outside, none", () => {
  const svg = draw({
    lines: [
      { axis: "y", at: 0.5, role: "limit", forbidden: "lower" },
      { axis: "x", at: 0.5, role: "limit", forbidden: "upper" },
      { axis: "y", at: 2, role: "limit", forbidden: "lower" },
    ],
  });
  const bands = [...svg.querySelectorAll("rect.zonef")];
  assert.equal(bands.length, 2);
  const box = (b) => ["x", "y", "width", "height"].map((a) => num(b, a));
  assert.deepEqual(box(bands[0]), [52, 94, 406, 10]);
  assert.deepEqual(box(bands[1]), [255, 8, 10, 172]);
  const hatch = [...svg.querySelectorAll("line.hatch")];
  assert.ok(hatch.length > 10);
  for (const h of hatch)
    for (const end of [
      [num(h, "x1"), num(h, "y1")],
      [num(h, "x2"), num(h, "y2")],
    ])
      assert.ok(
        within(end, [52, 94, 458, 104]) || within(end, [255, 8, 265, 180]),
        end,
      );
  // An upper bound's band above its line, cut to the plot area at its top.
  const top = draw({
    lines: [{ axis: "y", at: 0.99, role: "limit", forbidden: "upper" }],
  }).querySelector("rect.zonef");
  nearAll(box(top), [52, 8, 406, 9.72 - 8]);
});

test("markers and their labels, points with their states, data and tips; those outside the plot area left out", () => {
  const svg = draw({
    markers: [
      { x: 0.5, y: 0.5, label: "unity gain" },
      { x: 0.25, y: 0.5, ring: true },
      { x: 2, y: 0.5, label: "beyond" },
      { x: 0.5, y: NaN, label: "nowhere" },
    ],
    series: [
      {
        kind: "points",
        points: [
          {
            x: 0.25,
            y: 0.25,
            tip: "a",
            on: true,
            chosen: true,
            data: { cond: 3 },
          },
          { x: 0.75, y: 0.75, size: 5, tip: "b", failing: true },
          { x: 0.75, y: -3, tip: "below" },
        ],
      },
    ],
  });
  const markers = [...svg.querySelectorAll("circle.mk")];
  assert.equal(markers.length, 2);
  assert.deepEqual([num(markers[0], "cx"), num(markers[0], "cy")], [255, 94]);
  assert.equal(markers[0].getAttribute("class"), "mk");
  assert.equal(markers[0].getAttribute("r"), "4.5");
  assert.equal(markers[1].getAttribute("class"), "mk ring");
  assert.equal(markers[1].getAttribute("r"), "6");
  assert.deepEqual(
    [...svg.querySelectorAll("text")].map((t) => t.textContent),
    ["unity gain"],
  );
  const points = [...svg.querySelectorAll("circle.pt")];
  assert.deepEqual(
    points.map((p) => [
      p.getAttribute("class"),
      p.getAttribute("r"),
      p.getAttribute("data-tip"),
      p.getAttribute("data-cond"),
    ]),
    [
      ["pt on pick", "4", "a", "3"],
      ["pt out", "5", "b", null],
    ],
  );
});

test("a row's label at the plot's left, a row outside left out", () => {
  const svg = draw(
    {
      rowLabels: [
        { y: 0, text: "tt, 27 °C" },
        { y: 1, text: "ss, 125 °C" },
        { y: 4, text: "past the end" },
      ],
    },
    [0, 1],
    [2, -1],
  );
  const rows = [...svg.querySelectorAll("text.lab")];
  assert.deepEqual(
    rows.map((t) => [
      t.textContent,
      num(t, "x"),
      t.getAttribute("text-anchor"),
    ]),
    [
      ["tt, 27 °C", 46, "end"],
      ["ss, 125 °C", 46, "end"],
    ],
  );
  // The domain runs down: row 0 above row 1.
  assert.ok(num(rows[0], "y") < num(rows[1], "y"));
});

// The crosshair.

// A panel in the document, as wide on screen as in its units, whose
// curve's values are read out.
function readable(xdom = [0, 1]) {
  const svg = draw(
    {
      series: [
        curve([0, 0.5, 1], [0, 0.25, 1], "chosen", { readout: true }),
        curve([0, 1], [1, 0], "faint"),
      ],
    },
    xdom,
    [0, 1],
    { unit: "Hz" },
    { unit: "V" },
  );
  svg.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: WIDTH,
    height: 210,
  });
  document.body.appendChild(svg);
  return svg;
}

test("the crosshair reads out the curve near the pointer, in its axes' units", () => {
  document.body.replaceChildren();
  const svg = readable();
  const line = svg.querySelector(".ch");
  const dot = svg.querySelector(".chd");
  assert.equal(svg.querySelectorAll(".ch, .chd").length, 2);
  assert.equal(
    crosshair({ target: svg, clientX: 255, clientY: 137 }),
    "500 mHz: 250 mV",
  );
  assert.equal(line.getAttribute("x1"), "255");
  assert.equal(line.style.display, "block");
  assert.deepEqual([num(dot, "cx"), num(dot, "cy")], [255, 137]);
  assert.equal(
    crosshair({ target: svg, clientX: 458, clientY: 8 }),
    "1 Hz: 1 V",
  );
  // Inside the plot area but far from the curve: no dot and no readout,
  // while the vertical cursor line follows the pointer's x.
  assert.equal(crosshair({ target: svg, clientX: 255, clientY: 20 }), null);
  assert.equal(line.style.display, "block");
  assert.equal(line.getAttribute("x1"), "255");
  assert.equal(dot.style.display, "none");
});

test("the crosshair hides off its plot area, on a plot without a readout, and on every other plot of the root", () => {
  document.body.replaceChildren();
  const first = readable();
  const second = readable();
  crosshair({ target: first, clientX: 255, clientY: 137 });
  assert.equal(first.querySelector(".ch").style.display, "block");
  assert.equal(
    crosshair({ target: second, clientX: 52, clientY: 180 }),
    "0 Hz: 0 V",
  );
  assert.equal(first.querySelector(".ch").style.display, "none");
  assert.equal(first.querySelector(".chd").style.display, "none");
  // At the margin, left of the plot area.
  assert.equal(crosshair({ target: second, clientX: 20, clientY: 100 }), null);
  assert.equal(second.querySelector(".ch").style.display, "none");
  // A plot whose curves read nothing out has no crosshair.
  const plain = draw({ series: [curve([0, 1], [0, 1])] });
  document.body.appendChild(plain);
  assert.equal(plain.querySelector(".ch"), null);
  assert.equal(crosshair({ target: plain, clientX: 250, clientY: 100 }), null);
  assert.equal(
    crosshair({ target: document.body, clientX: 250, clientY: 100 }),
    null,
  );
});

test("the crosshair reads out only the points within the domain", () => {
  document.body.replaceChildren();
  const svg = readable([0, 0.5]);
  // At the plot's right edge, the curve's point at 0.5, not the one at 1.
  assert.equal(
    crosshair({ target: svg, clientX: 458, clientY: 137 }),
    "500 mHz: 250 mV",
  );
});

// What the move from the spec view's own plots must keep, and ranges that
// a zoom may ask for.

test("a bin narrower than two units still shows as a bar a unit wide, as before the shared renderer", () => {
  // Samples at 1 V and 1.001 V, a limit at 2 V: bins of 0.5 mV on an axis
  // of 1.2 V.
  const svg = draw(
    {
      series: [
        {
          kind: "bars",
          bars: [
            { x0: 1, x1: 1.0005, n: 1, tip: "at 1 V" },
            { x0: 1.0005, x1: 1.001, n: 1, tip: "at 1.001 V" },
          ],
        },
      ],
    },
    [0.9, 2.1],
    [0, 1.5],
  );
  const bars = [...svg.querySelectorAll("rect.barx")];
  assert.deepEqual(
    bars.map((b) => b.getAttribute("data-tip")),
    ["at 1 V", "at 1.001 V"],
  );
  const X = (v) => 52 + ((v - 0.9) / 1.2) * 406;
  for (const [k, at] of [
    [0, 1],
    [1, 1.0005],
  ]) {
    near(num(bars[k], "x"), X(at) + 1);
    near(num(bars[k], "width"), 1);
  }
});

test("a narrow bin at the plot area's edge keeps its unit inside it", () => {
  const svg = draw({
    series: [
      {
        kind: "bars",
        bars: [
          { x0: 0.9999, x1: 1, n: 0.5, tip: "right" },
          { x0: -0.5, x1: 0.0001, n: 0.5, tip: "left" },
        ],
      },
    ],
  });
  const [right, left] = svg.querySelectorAll("rect.barx");
  near(num(right, "x"), 457);
  near(num(right, "width"), 1);
  near(num(left, "x"), 52);
  near(num(left, "width"), 1);
});

test("ticks of a range whose ends are adjacent floats: few, at once, linear and log", () => {
  const lo = 1;
  const hi = 1 + Number.EPSILON;
  const linear = nice(lo, hi, 5);
  assert.ok(linear.length >= 1 && linear.length <= 24, String(linear.length));
  assert.ok(ticksOf([lo, hi], false, "V", 5).length <= 24);
  assert.ok(ticksOf([lo, hi], true, "Hz", 5).length <= 7);
  assert.ok(
    ticksOf([1e300, 1e300 * (1 + Number.EPSILON)], true, "Hz", 5).length <= 7,
  );
  // Of a span too wide for its count, at most four times as many.
  assert.ok(nice(0, 1, 1000).length <= 4004);
  // Of ends that aren't values, or a log domain that isn't positive, none.
  assert.deepEqual(nice(NaN, 1, 5), []);
  assert.deepEqual(nice(0, Infinity, 5), []);
  assert.deepEqual(ticksOf([0, 100], true, "Hz", 5), []);
  assert.deepEqual(ticksOf([-1, 100], true, "Hz", 5), []);
  // A panel over it is drawn, its curve within the plot area.
  for (const log of [false, true]) {
    const svg = draw(
      { series: [curve([0.5, 1, hi, 2], [0, 0.5, 0.5, 1], "chosen")] },
      [lo, hi],
      [0, 1],
      { log, ticks: ticksOf([lo, hi], log, "Hz", 5) },
    );
    for (const line of svg.querySelectorAll("polyline"))
      for (const p of pointsOf(line)) assert.ok(within(p), p);
  }
});

test("a gap, null, breaks a curve; it is never read out", () => {
  document.body.replaceChildren();
  const svg = draw({
    series: [
      curve([0, 0.25, 0.5, 0.75, 1], [0, 0.2, null, 0.7, 1], "chosen", {
        readout: true,
      }),
    ],
  });
  const runs = [...svg.querySelectorAll("polyline")].map(pointsOf);
  assert.equal(runs.length, 2);
  assert.deepEqual(
    runs.map((r) => r.length),
    [2, 2],
  );
  svg.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: WIDTH,
    height: 210,
  });
  document.body.appendChild(svg);
  // In the middle of a wide gap, far from both visible runs: nothing read out.
  assert.equal(crosshair({ target: svg, clientX: 255, clientY: 145 }), null);
  // Near the left run's end at x = 0.25 (px 153.5, y = 0.2 -> py 145.6).
  assert.equal(
    crosshair({ target: svg, clientX: 153.5, clientY: 145.6 }),
    "0.25: 0.2",
  );
});

// What a zoom left for the renderer to settle.

test("a panel keeps its plot area for its zoom: its frame in its viewBox's units", () => {
  const svg = draw({}, [0, 1], [0, 1], {}, { title: "a title" });
  assert.deepEqual(frameOf(svg), {
    W: 470,
    H: 210,
    left: 52,
    top: 22,
    right: 458,
    bottom: 180,
  });
  assert.equal(frameOf(document.createElement("div")), null);
});

test("a limit's band partly in view, its line just outside, is drawn where it is in the plot area", () => {
  // An upper limit 4 units left of the plot area: its forbidden side, its
  // greater values, is a band of 10 to its right, which reaches 6 in.
  const x = (v) => 52 + v * 406;
  const svg = draw(
    {
      lines: [
        { axis: "x", at: -4 / 406, role: "limit", forbidden: "upper" },
        { axis: "y", at: 1 + 3 / 172, role: "limit", forbidden: "lower" },
      ],
    },
    [0, 1],
    [0, 1],
  );
  assert.equal(svg.querySelectorAll("line.lim").length, 0);
  const bands = [...svg.querySelectorAll("rect.zonef")].map((b) =>
    ["x", "y", "width", "height"].map((a) => num(b, a)),
  );
  assert.equal(bands.length, 2);
  nearAll(bands[0], [x(0), 8, 6, 172]);
  // A lower limit 3 units above the area: its band below it reaches 7 in.
  nearAll(bands[1], [52, 8, 406, 7]);
  for (const h of svg.querySelectorAll("line.hatch"))
    assert.ok(
      within([num(h, "x1"), num(h, "y1")]) &&
        within([num(h, "x2"), num(h, "y2")]),
    );
  // Far outside, none.
  const far = draw({
    lines: [{ axis: "x", at: -1, role: "limit", forbidden: "upper" }],
  });
  assert.equal(far.querySelectorAll("rect.zonef").length, 0);
});

test("points of which one reaches past the plot area stand in a viewport of it, which clips them: none drawn or clicked outside it", () => {
  const svg = draw({
    series: [
      {
        kind: "points",
        points: [
          { x: 1 + 0.4 / 406, y: 0.5, tip: "at the edge" },
          { x: 0.5, y: 0.5, tip: "inside" },
        ],
      },
    ],
  });
  const area = svg.querySelector("svg.pts");
  assert.deepEqual(
    ["x", "y", "width", "height", "viewBox", "overflow"].map((a) =>
      area.getAttribute(a),
    ),
    ["52", "8", "406", "172", "52 8 406 172", "hidden"],
  );
  assert.deepEqual(
    [...area.querySelectorAll("circle.pt")].map((p) =>
      p.getAttribute("data-tip"),
    ),
    ["at the edge", "inside"],
  );
  // No points, or all of them within the plot area, as at the domains:
  // no viewport, the points drawn as they are.
  assert.equal(draw({}).querySelector("svg.pts"), null);
  const inside = draw({
    series: [{ kind: "points", points: [{ x: 0.5, y: 0.5, tip: "inside" }] }],
  });
  assert.equal(inside.querySelector("svg.pts"), null);
  assert.equal(
    inside.querySelector(":scope > circle.pt").getAttribute("data-tip"),
    "inside",
  );
});

test("the crosshair over a segment whose two samples are both out of view reads out the curve's own value there", () => {
  const svg = draw(
    {
      series: [
        curve([0, 1], [0, 1], "chosen", { readout: true }),
        curve([0, 1], [1, 0], "faint"),
      ],
    },
    [0.4, 0.6],
    [0.4, 0.6],
    { unit: "s" },
    { unit: "V" },
  );
  const read = readoutOf(svg);
  const middle = readoutAt(read, 255, 94);
  near(middle.p[0], 0.5);
  near(middle.p[1], 0.5);
  near(middle.cx, 255);
  near(middle.cy, 94);
  svg.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: WIDTH,
    height: 210,
  });
  document.body.replaceChildren(svg);
  assert.equal(
    crosshair({ target: svg, clientX: 255, clientY: 94 }),
    "500 ms: 500 mV",
  );
  // Where the curve's value there is out of view up the axis, nothing.
  const steep = draw(
    { series: [curve([0, 1], [0, 1], "chosen", { readout: true })] },
    [0.4, 0.6],
    [0.9, 1],
  );
  assert.equal(readoutAt(readoutOf(steep), 255, 94), null);
  // A segment with a sample in view reads out on the curve at the pointer.
  const seen = draw(
    { series: [curve([0, 0.5, 1], [0, 0.5, 1], "chosen", { readout: true })] },
    [0.4, 0.6],
    [0, 1],
  );
  nearAll(readoutAt(readoutOf(seen), 255, 94).p, [0.5, 0.5]);
});

test("a log axis's ticks over less than a decade: 1, 2 and 5, else round numbers", () => {
  assert.deepEqual(
    axisTicks({ log: true, unit: "Hz" }, [200, 800]).map(([, l]) => l),
    ["200 Hz", "500 Hz"],
  );
  assert.deepEqual(
    axisTicks({ log: true, unit: "Hz", ticks: { count: 3 } }, [310, 390]).map(
      ([v]) => v,
    ),
    [320, 340, 360, 380],
  );
  // An axis turned round, the same.
  assert.deepEqual(
    axisTicks({ log: true, unit: "Hz" }, [800, 200]).map(([v]) => v),
    [200, 500],
  );
});

test("a narrow bin on an axis turned round stands at its mirror place, a unit from its start towards its end", () => {
  const bars = [{ x0: 0.5, x1: 0.5005, n: 0.5, tip: "narrow" }];
  const forward = draw({ series: [{ kind: "bars", bars }] }, [0, 1], [0, 1]);
  const turned = draw({ series: [{ kind: "bars", bars }] }, [1, 0], [0, 1]);
  const at = (svg) => {
    const b = svg.querySelector("rect.barx");
    return [num(b, "x"), num(b, "width")];
  };
  nearAll(at(forward), [256, 1]);
  nearAll(at(turned), [253, 1]);
});

test("a run of a curve out of view at the pointer hides no other run's readout there", () => {
  // Two runs over the same x, a gap between them: the upper one, out of
  // view up the axis, the lower one in view.
  const svg = draw(
    {
      series: [
        curve([0, 1, null, 0, 1], [9, 9, null, 0.5, 0.5], "chosen", {
          readout: true,
        }),
      ],
    },
    [0.4, 0.6],
    [0, 1],
  );
  const found = readoutAt(readoutOf(svg), 255, 94);
  assert.ok(found, "a readout");
  near(found.p[1], 0.5);
  near(found.cy, 94);
});

test("a point whose stroke alone reaches past the plot area stands in the clipping viewport", () => {
  // A point of radius 4 whose centre is 4.5 units inside the right edge:
  // its fill stays inside, its stroke of 1.5 doesn't.
  const svg = draw({
    series: [
      {
        kind: "points",
        points: [{ x: 1 - 4.5 / 406, y: 0.5, tip: "near" }],
      },
    ],
  });
  assert.ok(svg.querySelector("svg.pts > circle.pt"));
});

test("discrete points series draw by role and mark without segments, shade many faint series, and never interpolate readout", () => {
  document.body.replaceChildren();
  const pts = (x, y, role = "chosen", more = {}) => ({
    kind: "points",
    role,
    x,
    y,
    ...more,
  });
  const faint = [0, 1, 2, 3, 4].map((k) =>
    pts([0, 1], [0.1 + k * 0.05, 0.2 + k * 0.05], "faint"),
  );
  const svg = draw(
    {
      series: [
        ...faint,
        pts([0, 1], [0.4, 0.6], "other", { mark: 0 }),
        pts([0, 1], [0.5, 0.7], "other", { mark: 1 }),
        pts([0.5, 1.5], [0.2, -0.1], "chosen", {
          name: "DNL",
          mark: 0,
          readout: true,
        }),
        pts([0, 1, 2], [0, 0.3, 0], "chosen", {
          name: "INL",
          mark: 1,
          readout: true,
        }),
      ],
    },
    [-0.1, 2.1],
    [-0.2, 0.8],
    { unit: "1" },
    { unit: "LSB" },
  );
  // No polylines are drawn for discrete series.
  assert.equal(svg.querySelectorAll("polyline").length, 0);
  // Five faint discrete series share a capping group.
  const group = svg.querySelector("g.famg");
  assert.ok(group);
  assert.equal(group.querySelectorAll(".sp.fam").length, 10);
  // Other check draws hollow circle (mark 0) and diamond (mark 1).
  assert.equal(svg.querySelectorAll("circle.sp.oth").length, 2);
  assert.equal(svg.querySelectorAll("polygon.sp.oth").length, 2);
  // Chosen draws circles for DNL (mark 0) and diamonds for INL (mark 1).
  assert.equal(svg.querySelectorAll("circle.sp.main").length, 2);
  assert.equal(svg.querySelectorAll("polygon.sp.main.s1").length, 3);
  // Multi-series readout names each series and keeps LSB unprefixed.
  svg.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: WIDTH,
    height: 210,
  });
  document.body.appendChild(svg);
  const X = (v) => 52 + ((v - -0.1) / 2.2) * 406;
  const Y = (v) => 180 - ((v - -0.2) / 1.0) * 172;
  assert.equal(
    crosshair({ target: svg, clientX: X(0.5), clientY: Y(0.2) }),
    "0.5: DNL 0.2 LSB",
  );
  assert.equal(
    crosshair({ target: svg, clientX: X(1), clientY: Y(0.3) }),
    "1: INL 0.3 LSB",
  );
  // Zoomed between two discrete samples: no interpolated readout.
  const between = draw(
    {
      series: [pts([0, 1], [0, 1], "chosen", { name: "codes", readout: true })],
    },
    [0.2, 0.8],
    [0, 1],
  );
  assert.equal(readoutAt(readoutOf(between), 255, 94), null);
});

test("pointer y picks the closer series among discrete points and continuous curves alike", () => {
  // Two discrete point series sharing x = 0.5 at y = 0.2 (py = 145.6) and
  // y = 0.8 (py = 42.4): pointer near either reads that series; far from both
  // reads nothing.
  const disc = draw({
    series: [
      {
        kind: "points",
        role: "chosen",
        name: "low",
        x: [0.5],
        y: [0.2],
        readout: true,
      },
      {
        kind: "points",
        role: "chosen",
        name: "high",
        x: [0.5],
        y: [0.8],
        readout: true,
      },
    ],
  });
  const discRead = readoutOf(disc);
  assert.equal(readoutAt(discRead, 255, 44).name, "high");
  assert.equal(readoutAt(discRead, 255, 144).name, "low");
  assert.equal(readoutAt(discRead, 255, 94), null);
});

test("thinTicks and readoutTicks are opt-in: given ticks keep every label and numeric readout unless opted in", () => {
  document.body.replaceChildren();
  const names = Array.from({ length: 12 }, (_, i) => "output_channel_" + i);
  const ticks = names.map((name, i) => [i, name]);
  const svg = draw(
    {
      series: [
        {
          kind: "points",
          role: "chosen",
          name: "95% bound",
          x: names.map((_, i) => i),
          y: names.map((_, i) => 0.1 + i * 0.05),
          readout: true,
        },
        {
          kind: "points",
          role: "chosen",
          name: "estimate",
          x: names.map((_, i) => i),
          y: names.map((_, i) => 0.08 + i * 0.04),
          mark: 1,
          readout: true,
        },
      ],
    },
    [-0.5, names.length - 0.5],
    [0, 1],
    { ticks, thinTicks: true, readoutTicks: true },
    { unit: "V" },
  );
  // Every named tick keeps its grid line, while overlapping labels are skipped.
  assert.equal(svg.querySelectorAll("line.gridl").length, names.length);
  const drawnLabels = [...svg.querySelectorAll("text")].map(
    (t) => t.textContent,
  );
  assert.ok(drawnLabels.includes("output_channel_0"));
  assert.ok(drawnLabels.length < names.length, drawnLabels.join("|"));
  // Crosshair readout prints the tick's label rather than its numeric index.
  svg.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: WIDTH,
    height: 210,
  });
  document.body.appendChild(svg);
  const X = (v) => 52 + ((v - -0.5) / names.length) * 406;
  // Column 3: 95% bound is at y = 0.25 (py = 137), estimate at y = 0.2 (py = 145.6).
  const text = crosshair({ target: svg, clientX: X(3), clientY: 135 });
  assert.match(text, /^output_channel_3: 95% bound /);

  // Without thinTicks / readoutTicks, crowded supply ticks keep all five labels
  // and crosshair reads out the numeric x value rather than the tick's label.
  const supplyTicks = [
    [0.75, "0.75x supply"],
    [0.997, "0.997x supply"],
    [0.998, "0.998x supply"],
    [0.999, "0.999x supply"],
    [1, "nominal"],
  ];
  const unopted = draw(
    {
      series: [
        {
          kind: "curve",
          role: "chosen",
          x: [0.75, 0.997, 0.998, 0.999, 1],
          y: [0.2, 0.4, 0.5, 0.6, 0.8],
          readout: true,
        },
      ],
    },
    [0.72, 1.03],
    [0, 1],
    { ticks: supplyTicks },
    { unit: "V" },
  );
  const unoptedLabels = [...unopted.querySelectorAll("text")].map(
    (t) => t.textContent,
  );
  for (const [, label] of supplyTicks)
    assert.ok(unoptedLabels.includes(label), unoptedLabels.join("|"));
  unopted.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: WIDTH,
    height: 210,
  });
  document.body.appendChild(unopted);
  const Xs = (v) => 52 + ((v - 0.72) / (1.03 - 0.72)) * 406;
  const Ys = (v) => 180 - v * 172;
  assert.equal(
    crosshair({ target: unopted, clientX: Xs(1), clientY: Ys(0.8) }),
    "1: 800 mV",
  );

  // Display label "[]" for an empty map key appears on both the axis tick and
  // the crosshair readout (never falling back to numeric index "0").
  const emptyKeySvg = draw(
    {
      series: [
        {
          kind: "points",
          role: "chosen",
          name: "95% bound",
          x: [0, 1, 2],
          y: [0.2, 0.4, 0.6],
          readout: true,
        },
      ],
    },
    [-0.5, 2.5],
    [0, 1],
    {
      ticks: [
        [0, "[]"],
        [1, "outa"],
        [2, "outb"],
      ],
      thinTicks: true,
      readoutTicks: true,
    },
    { unit: "V" },
  );
  const emptyLabels = [...emptyKeySvg.querySelectorAll("text")].map(
    (t) => t.textContent,
  );
  assert.ok(emptyLabels.includes("[]"), emptyLabels.join("|"));
  emptyKeySvg.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: WIDTH,
    height: 210,
  });
  document.body.appendChild(emptyKeySvg);
  const Xe = (v) => 52 + ((v - -0.5) / 3) * 406;
  assert.match(
    crosshair({ target: emptyKeySvg, clientX: Xe(0), clientY: 150 }),
    /^\[\]: 200 mV$/,
  );
});

test("clickable discrete point series carry data attributes, column hit targets (including non-finite columns) and chosen ring markers", () => {
  const svg = draw(
    {
      series: [
        {
          kind: "points",
          role: "chosen",
          name: "bound",
          x: [1, 2, 3, 4],
          y: [0.4, 0.8, Infinity, 0.5],
          mark: 0,
          data: {
            member: ["1", "2", "3", "4"],
            tip: [null, null, "3: bound ∞, estimate NaN", null],
          },
        },
        {
          kind: "points",
          role: "chosen",
          name: "estimate",
          x: [1, 2, 3, 4],
          y: [0.3, 0.6, NaN, 0.4],
          mark: 1,
          data: {
            member: ["1", "2", "3", "4"],
            tip: [null, null, "3: bound ∞, estimate NaN", null],
          },
        },
      ],
      markers: [
        { x: 2, y: 0.8, ring: true, label: "judged [2]" },
        { x: 1, y: 0.4, ring: true, role: "chosen" },
      ],
    },
    [0.5, 4.5],
    [0, 1],
  );
  // Finite points carry data-member and .click; agreeing columns (including
  // wholly non-finite column 3) add rect.sphit with its data-tip.
  const pts = [...svg.querySelectorAll(".sp.click")];
  assert.equal(pts.length, 6);
  assert.deepEqual(
    pts.slice(0, 3).map((n) => n.getAttribute("data-member")),
    ["1", "2", "4"],
  );
  const hits = [...svg.querySelectorAll("rect.sphit")];
  assert.deepEqual(
    hits.map((r) => r.getAttribute("data-member")),
    ["1", "2", "3", "4"],
  );
  assert.equal(hits[2].getAttribute("data-tip"), "3: bound ∞, estimate NaN");
  assert.equal(hits[0].getAttribute("data-tip"), null);
  // Default judged ring and accent chosen ring are distinct classes and radii.
  const judged = svg.querySelector("circle.mk.ring:not(.pick)");
  const chosen = svg.querySelector("circle.mk.ring.pick");
  assert.ok(judged && chosen);
  assert.equal(judged.getAttribute("r"), "6");
  assert.equal(chosen.getAttribute("r"), "6.5");

  // Zoomed vertically past a finite point drops its .sphit, while non-finite
  // columns on the x axis remain clickable.
  const zoomedOutY = draw(
    {
      series: [
        {
          kind: "points",
          role: "chosen",
          name: "bound",
          x: [1, 2],
          y: [0.2, Infinity],
          data: { member: ["1", "2"] },
        },
      ],
    },
    [0.5, 2.5],
    [0.5, 1.0],
  );
  assert.deepEqual(
    [...zoomedOutY.querySelectorAll("rect.sphit")].map((r) =>
      r.getAttribute("data-member"),
    ),
    ["2"],
  );

  // Series without `data` emit no .sphit and no .click (existing figures unchanged).
  const plain = draw(
    {
      series: [
        {
          kind: "points",
          role: "chosen",
          name: "DNL",
          x: [1, 2],
          y: [0.2, 0.4],
        },
      ],
      markers: [{ x: 2, y: 0.4, ring: true }],
    },
    [0.5, 2.5],
    [0, 1],
  );
  assert.equal(plain.querySelectorAll("rect.sphit").length, 0);
  assert.equal(plain.querySelectorAll(".sp.click").length, 0);
  assert.equal(plain.querySelectorAll("circle.mk.ring.pick").length, 0);
});

test("a panel lays out for the width it is given, keeping text, markers and bands the same size and resolving collisions for that width", () => {
  const names = Array.from({ length: 12 }, (_, i) => "branch_" + i);
  const panel = {
    series: [
      curve([0, 0.5, 1], [0, 0.5, 1], "chosen", { readout: true }),
      { kind: "points", points: [{ x: 0.5, y: 0.5, tip: "mid" }] },
    ],
    markers: [{ x: 0.5, y: 0.5, label: "mid" }],
    lines: [
      {
        axis: "x",
        at: 0.49,
        role: "limit",
        label: "threshold >= 1.27 V",
        forbidden: "lower",
      },
      {
        axis: "x",
        at: 0.51,
        role: "limit",
        label: "threshold <= 2.36 V",
        forbidden: "upper",
      },
    ],
  };
  const xNarrow = axis([0, 1], {
    title: "input",
    unit: "V",
    ticks: names.map((n, i) => [i / 11, n]),
    thinTicks: true,
  });
  const yAxis = axis([0, 1], { unit: "V" });
  const narrow = panelSvg(panel, xNarrow, yAxis, {
    width: 470,
    height: 210,
    left: 52,
  });
  const wide = panelSvg(panel, xNarrow, yAxis, {
    width: 1100,
    height: 210,
    left: 52,
  });
  assert.equal(narrow.getAttribute("viewBox"), "0 0 470 210");
  assert.equal(narrow.getAttribute("height"), null);
  assert.equal(wide.getAttribute("viewBox"), "0 0 1100 210");
  assert.equal(wide.getAttribute("height"), "210");
  assert.deepEqual(frameOf(wide), {
    W: 1100,
    H: 210,
    left: 52,
    top: 8,
    right: 1088,
    bottom: 180,
  });
  // Curve endpoints, x title and marker span the wider plot frame, while
  // marker radius, point radius and forbidden-band thickness stay constant.
  assert.equal(
    wide.querySelector("polyline.main").getAttribute("points"),
    "52.0,180.0 570.0,94.0 1088.0,8.0",
  );
  const wideTitle = [...wide.querySelectorAll("text")].find(
    (t) => t.textContent === "input",
  );
  assert.equal(num(wideTitle, "x"), 1088);
  assert.equal(
    narrow.querySelector("circle.mk").getAttribute("r"),
    wide.querySelector("circle.mk").getAttribute("r"),
  );
  assert.equal(
    narrow.querySelector("circle.pt").getAttribute("r"),
    wide.querySelector("circle.pt").getAttribute("r"),
  );
  assert.deepEqual(
    [...wide.querySelectorAll("rect.zonef")].map((r) => num(r, "width")),
    [10, 10],
  );
  // thinTicks reveals more labels when wider, and crosshair reads out across
  // the wider frame.
  const tickCount = (svg) =>
    [...svg.querySelectorAll("text")].filter((t) =>
      t.textContent.startsWith("branch_"),
    ).length;
  assert.ok(tickCount(wide) > tickCount(narrow));
  document.body.replaceChildren(wide);
  const wideH = Number(wide.getAttribute("viewBox").split(/\s+/)[3]);
  wide.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: 1100,
    height: wideH,
  });
  const wideFrame = frameOf(wide);
  const wideY = (v) =>
    wideFrame.bottom - v * (wideFrame.bottom - wideFrame.top);
  assert.equal(
    crosshair({ target: wide, clientX: 570, clientY: wideY(0.5) }),
    "500 mV: 500 mV",
  );
  assert.equal(
    crosshair({ target: wide, clientX: 1088, clientY: wideY(1) }),
    "1 V: 1 V",
  );
  // Two close limit lines whose preferred boxes overlap at 1100 px resolve to
  // non-overlapping final label boxes.
  const boxesHit = (a, b) =>
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
  const pw = 1100 - 52 - 12;
  const pref0 = textBox("threshold >= 1.27 V", 52 + 0.49 * pw + 4, 22, "start");
  const pref1 = textBox("threshold <= 2.36 V", 52 + 0.51 * pw + 4, 22, "start");
  assert.ok(boxesHit(pref0, pref1), "fixture preferred boxes must overlap");
  const limBoxes = [...wide.querySelectorAll("text.badt")].map((t) =>
    textBox(
      t.textContent,
      num(t, "x"),
      num(t, "y"),
      t.getAttribute("text-anchor") || "start",
    ),
  );
  assert.equal(limBoxes.length, 2);
  assert.ok(!boxesHit(limBoxes[0], limBoxes[1]), JSON.stringify(limBoxes));
  // Up to WIDTH (e.g. 320 or 100 px), the drawing stays 470 units wide with no
  // `height` attribute so CSS scales it proportionally, keeping the same ticks.
  assert.equal(panelWidth(320), WIDTH);
  assert.equal(panelWidth(100), WIDTH);
  assert.equal(panelWidth(470), WIDTH);
  assert.equal(panelWidth(471), 471);
  const sub = panelSvg(panel, xNarrow, yAxis, {
    width: 320,
    height: 210,
    left: 52,
  });
  assert.equal(sub.getAttribute("viewBox"), "0 0 470 210");
  assert.equal(sub.getAttribute("height"), null);
  assert.equal(tickCount(sub), tickCount(narrow));
});

test("panelHeight holds base heights up to WIDTH, grows monotonically for fractional bases too, and caps at 1600 px", () => {
  // Single (210), stacked upper/lower (118/142), and Samples spread/hist (175/185).
  const cases = [
    [210, [210, 210, 250, 305, 360, 360]],
    [118, [118, 118, 141, 172, 202, 202]],
    [142, [142, 142, 169, 206, 243, 243]],
    [175, [175, 175, 209, 254, 300, 300]],
    [185, [185, 185, 220, 269, 317, 317]],
  ];
  const widths = [320, 470, 700, 1100, 1600, 1900];
  for (const [base, expected] of cases) {
    assert.deepEqual(
      widths.map((w) => panelHeight(base, w)),
      expected,
      `base=${base}`,
    );
    assert.equal(panelHeight(base, 0), base);
    assert.equal(panelHeight(base, NaN), base);
  }
  // Fractional bases never shrink across WIDTH and stay monotone in width.
  assert.equal(panelHeight(210.25, 470), 210.25);
  assert.ok(panelHeight(210.25, 471) >= 210.25);
  for (const base of [0.4, 118.4, 210.25]) {
    let prev = panelHeight(base, 300);
    for (const w of [469, 470, 471, 472, 475, 500, 900, 1600, 1900]) {
      const next = panelHeight(base, w);
      assert.ok(
        next >= prev && next >= base,
        `base=${base} w=${w}: ${prev} -> ${next}`,
      );
      prev = next;
    }
  }
  // Growing height keeps marker/point radii and forbidden-band width constant.
  const narrow = panelSvg(
    {
      markers: [{ x: 0.5, y: 0.5, label: "mid" }],
      lines: [{ axis: "y", at: 0.5, role: "limit", forbidden: "lower" }],
    },
    axis([0, 1]),
    axis([0, 1]),
    { width: 470, height: panelHeight(210, 470), left: 52 },
  );
  const tall = panelSvg(
    {
      markers: [{ x: 0.5, y: 0.5, label: "mid" }],
      lines: [{ axis: "y", at: 0.5, role: "limit", forbidden: "lower" }],
    },
    axis([0, 1]),
    axis([0, 1]),
    { width: 1600, height: panelHeight(210, 1600), left: 52 },
  );
  assert.equal(tall.getAttribute("viewBox"), "0 0 1600 360");
  assert.equal(tall.getAttribute("height"), "360");
  assert.equal(
    tall.querySelector("circle.mk").getAttribute("r"),
    narrow.querySelector("circle.mk").getAttribute("r"),
  );
  assert.equal(num(tall.querySelector("rect.zonef"), "height"), 10);
});

test("yAxisTicks scales linear requested counts with height while keeping labels uncrowded and leaving given or log ticks untouched", () => {
  const linear = { unit: "V", ticks: { count: 4 } };
  // At base height, identical to axisTicks.
  assert.deepEqual(
    yAxisTicks(linear, [0, 10], 210, 210, false),
    axisTicks(linear, [0, 10]),
  );
  // Taller panel (210 -> 360) gets more ticks, spaced >= 24 px apart.
  const baseTicks = yAxisTicks(linear, [0, 10], 210, 210, false);
  const tallTicks = yAxisTicks(linear, [0, 10], 210, 360, false);
  assert.ok(tallTicks.length > baseTicks.length, JSON.stringify(tallTicks));
  const ph = 360 - 8 - 30;
  for (let i = 1; i < tallTicks.length; i++) {
    const gap = ((tallTicks[i][0] - tallTicks[i - 1][0]) / 10) * ph;
    assert.ok(gap >= 24 - 1e-9, `gap=${gap}`);
  }
  // Even on a tight domain where nice() steps down, spacing never drops below 24 px.
  const dense = {
    title: "gain",
    ticks: { count: 6, style: "number" },
  };
  const denseTicks = yAxisTicks(dense, [0, 17], 210, 360, false);
  const densePh = 360 - 22 - 30;
  for (let i = 1; i < denseTicks.length; i++) {
    const gap = ((denseTicks[i][0] - denseTicks[i - 1][0]) / 17) * densePh;
    assert.ok(gap >= 24 - 1e-9, `dense gap=${gap}`);
  }
  // Given tick arrays and log axes are never expanded.
  const given = {
    ticks: [
      [0, "low"],
      [1, "high"],
    ],
  };
  assert.deepEqual(yAxisTicks(given, [0, 1], 210, 360, false), given.ticks);
  const logAxis = { unit: "Hz", log: true, ticks: { count: 4 } };
  assert.deepEqual(
    yAxisTicks(logAxis, [1, 1000], 210, 360, false),
    axisTicks(logAxis, [1, 1000]),
  );
});

test("panelSvg draws torn edges, omits grid lines behind them, and places edge notes without collision", () => {
  const panel = {
    series: [curve([0, 1], [0.5, 0.5])],
    lines: [{ axis: "y", at: 0.05, role: "limit", label: "limit ≥ 5 mV" }],
  };
  const x = {
    ...axis([0, 1]),
    ticks: [
      [0, "0"],
      [0.5, "0.5"],
      [1, "1"],
    ],
  };
  const y = {
    ...axis([0, 1]),
    ticks: [
      [0, "0"],
      [0.5, "0.5"],
      [1, "1"],
    ],
  };
  const plain = panelSvg(panel, x, y, { width: 470, height: 210, left: 52 });
  assert.equal(plain.querySelectorAll("path.torn").length, 0);
  assert.equal(plain.querySelectorAll("text.torn-note").length, 0);
  assert.equal(plain.querySelectorAll("line.gridl").length, 6);

  const torn = panelSvg(
    panel,
    x,
    y,
    { width: 470, height: 210, left: 52 },
    {
      bottom: { torn: true, note: "↓ continues to −930 mV" },
      right: { torn: true, note: "continues to 600 ns →" },
    },
  );
  const paths = [...torn.querySelectorAll("path.torn")];
  assert.deepEqual(
    paths.map((p) => p.getAttribute("data-edge")),
    ["bottom", "right"],
  );
  // Grid lines on the bottom (y=0) and right (x=1) edges are omitted while
  // their tick labels stay.
  assert.equal(torn.querySelectorAll("line.gridl").length, 4);
  const notes = [...torn.querySelectorAll("text.torn-note")];
  assert.deepEqual(
    notes.map((n) => [n.getAttribute("data-edge"), n.textContent]),
    [
      ["bottom", "↓ continues to −930 mV"],
      ["right", "continues to 600 ns →"],
    ],
  );
  for (const n of notes) assert.ok(within([num(n, "x"), num(n, "y")]));

  // Finding 10: an edge note that overflows the frame shortens to shortNote;
  // when neither fits without overflowing or covering a prior label, the note
  // is dropped while the tear path stays.
  const longLimit =
    "continues to 600 ns, " + "long_limit_".repeat(8) + " ≤ 500 ns →";
  const shortened = panelSvg(
    panel,
    x,
    y,
    { width: 470, height: 210, left: 52 },
    {
      right: {
        torn: true,
        note: longLimit,
        shortNote: "continues to 600 ns →",
      },
    },
  );
  assert.equal(shortened.querySelectorAll("path.torn").length, 1);
  assert.deepEqual(
    [...shortened.querySelectorAll("text.torn-note")].map((n) => n.textContent),
    ["continues to 600 ns →"],
  );
  const dropped = panelSvg(
    panel,
    x,
    y,
    { width: 470, height: 210, left: 52 },
    {
      right: {
        torn: true,
        note: longLimit,
        shortNote: "continues to " + "9".repeat(80) + " ns →",
      },
    },
  );
  assert.equal(dropped.querySelectorAll("path.torn").length, 1);
  assert.equal(dropped.querySelectorAll("text.torn-note").length, 0);
});

test("hover readout picks the closer of two close curves, respects the screen-pixel threshold, and reaches steep edges horizontally", () => {
  document.body.replaceChildren();
  // Two horizontal curves 10 px apart on a 172 px plot area (y = 0.5 -> py 94,
  // y = 0.5 + 10/172 -> py 84).
  const dy10 = 10 / 172;
  const svg = draw(
    {
      series: [
        curve([0, 1], [0.5, 0.5], "chosen", { name: "low", readout: true }),
        curve([0, 1], [0.5 + dy10, 0.5 + dy10], "chosen", {
          name: "high",
          readout: true,
        }),
      ],
    },
    [0, 1],
    [0, 1],
    { unit: "s" },
    { unit: "V" },
  );
  svg.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: WIDTH,
    height: 210,
  });
  document.body.appendChild(svg);
  // Between the two curves: closer to low (py 90) vs closer to high (py 88)
  // switches cleanly across the 89 px midpoint.
  const lowHit = crosshairDetail({ target: svg, clientX: 255, clientY: 90 });
  assert.equal(lowHit.name, "low");
  assert.equal(lowHit.slot, 0);
  assert.ok(lowHit.swatch.includes("--chart-1"));
  assert.match(lowHit.text, /^500 ms: low 500 mV$/);
  assert.equal(svg.querySelector(".chd").getAttribute("class"), "chd");

  const highHit = crosshairDetail({ target: svg, clientX: 255, clientY: 88 });
  assert.equal(highHit.name, "high");
  assert.equal(highHit.slot, 1);
  assert.ok(highHit.swatch.includes("--chart-3"));
  assert.match(highHit.text, /^500 ms: high /);
  assert.equal(svg.querySelector(".chd").getAttribute("class"), "chd s1");

  // Inside vs outside HOVER_RADIUS_PX above the high curve (py 84).
  assert.ok(
    crosshair({ target: svg, clientX: 255, clientY: 84 - HOVER_RADIUS_PX + 1 }),
  );
  assert.equal(
    crosshair({ target: svg, clientX: 255, clientY: 84 - HOVER_RADIUS_PX - 1 }),
    null,
  );
  // Dot hidden and vertical cursor kept when away from every curve.
  assert.equal(svg.querySelector(".chd").style.display, "none");
  assert.equal(svg.querySelector(".ch").style.display, "block");

  // Scaled-down SVG (half width/height in CSS px): threshold is measured in
  // CSS pixels, not viewBox units.
  svg.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: WIDTH / 2,
    height: 105,
  });
  // High curve is at 42 CSS px from top; 42 - 19 = 23 is inside, 42 - 21 = 21
  // is outside (even though 19 CSS px = 38 viewBox units).
  assert.ok(crosshair({ target: svg, clientX: 127.5, clientY: 23 }));
  assert.equal(crosshair({ target: svg, clientX: 127.5, clientY: 21 }), null);

  // Steep edge at x = 0.5 (px 255) from y = 0 to y = 1: pointer 12 px to the
  // left at mid-height (px 243, py 94) reaches the edge horizontally, placing
  // the dot on the edge at px 255.
  const steep = draw(
    {
      series: [
        curve([0, 0.499, 0.501, 1], [0, 0, 1, 1], "chosen", {
          name: "edge",
          readout: true,
        }),
      ],
    },
    [0, 1],
    [0, 1],
    { unit: "ns" },
    { unit: "V" },
  );
  steep.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: WIDTH,
    height: 210,
  });
  document.body.replaceChildren(steep);
  const edgeRead = crosshair({ target: steep, clientX: 243, clientY: 94 });
  assert.ok(edgeRead, "steep edge should be reachable by horizontal distance");
  assert.ok(
    Math.abs(num(steep.querySelector(".chd"), "cy") - 94) < 0.2,
    "dot sits at mid-height on the steep edge",
  );
  assert.ok(
    Math.abs(num(steep.querySelector(".chd"), "cx") - 255) < 1,
    "dot sits on the steep edge",
  );
});

test("multi-curve colours pair before-layout counterparts, tint markers by curve, and keep single-curve panels unchanged", () => {
  // Single-curve panel: no s1..s5 class on main, oth or mk.
  const single = draw({
    series: [
      curve([0, 1], [0, 1], "faint"),
      curve([0, 1], [0.1, 0.9], "other", { name: "out" }),
      curve([0, 1], [0, 1], "chosen", { name: "out" }),
    ],
    markers: [{ x: 0.5, y: 0.5, label: "mid" }],
  });
  assert.equal(
    single.querySelector("polyline.main").getAttribute("class"),
    "main",
  );
  assert.equal(
    single.querySelector("polyline.oth").getAttribute("class"),
    "oth",
  );
  assert.equal(
    single.querySelector("polyline.fam").getAttribute("class"),
    "fam",
  );
  assert.equal(single.querySelector("circle.mk").getAttribute("class"), "mk");

  // Multi-curve panel: distinct chosen slots, before-layout .oth matches by
  // name, faint stays neutral, and markers on each curve take its colour.
  const multi = draw({
    series: [
      curve([0, 1], [0.15, 0.15], "faint", { name: "outp" }),
      curve([0, 1], [0.85, 0.85], "faint", { name: "outn" }),
      curve([0, 1], [0.22, 0.22], "other", { name: "outp" }),
      curve([0, 1], [0.78, 0.78], "other", { name: "outn" }),
      curve([0, 1], [0.2, 0.2], "chosen", { name: "outp", readout: true }),
      curve([0, 1], [0.8, 0.8], "chosen", { name: "outn", readout: true }),
    ],
    markers: [
      { x: 0.5, y: 0.2, label: "low" },
      { x: 0.5, y: 0.8, label: "high" },
    ],
  });
  assert.deepEqual(
    [...multi.querySelectorAll("polyline.main")].map((p) =>
      p.getAttribute("class"),
    ),
    ["main", "main s1"],
  );
  assert.deepEqual(
    [...multi.querySelectorAll("polyline.oth")].map((p) =>
      p.getAttribute("class"),
    ),
    ["oth", "oth s1"],
  );
  assert.deepEqual(
    [...multi.querySelectorAll("polyline.fam")].map((p) =>
      p.getAttribute("class"),
    ),
    ["fam", "fam"],
  );
  assert.deepEqual(
    [...multi.querySelectorAll("circle.mk")].map((m) =>
      m.getAttribute("class"),
    ),
    ["mk", "mk s1"],
  );

  // Greedy figure-wide palette wraps past 6 curves cleanly without collisions.
  const eight = seriesColors([
    {
      series: Array.from({ length: 8 }, (_, i) =>
        curve([0, 1], [i, i], "chosen", { name: "c" + i }),
      ),
    },
  ]);
  assert.deepEqual(
    Array.from({ length: 8 }, (_, i) => eight.byName.get("c" + i)),
    [0, 1, 2, 3, 4, 5, 0, 1],
  );
});

test("colour assignment: solo-panel names take blue first, unmatched before-layout curves avoid collisions, and small panels avoid wrap collisions", () => {
  // Panels [B, A] and [A]: solo A is coloured first and takes blue (0), so B
  // takes orange (1).
  const soloSecond = seriesColors([
    {
      series: [
        curve([0, 1], [0, 1], "chosen", { name: "B" }),
        curve([0, 1], [1, 0], "chosen", { name: "A" }),
      ],
    },
    { series: [curve([0, 1], [0, 1], "chosen", { name: "A" })] },
  ]);
  assert.equal(soloSecond.byName.get("A"), 0);
  assert.equal(soloSecond.byName.get("B"), 1);

  // When two solo-panel names also share a panel, the first in figure order
  // keeps blue (0) and the second takes orange (1).
  const twoSolos = seriesColors([
    { series: [curve([0, 1], [0, 1], "chosen", { name: "A" })] },
    { series: [curve([0, 1], [0, 1], "chosen", { name: "B" })] },
    {
      series: [
        curve([0, 1], [0, 1], "chosen", { name: "B" }),
        curve([0, 1], [1, 0], "chosen", { name: "A" }),
      ],
    },
  ]);
  assert.equal(twoSolos.byName.get("A"), 0);
  assert.equal(twoSolos.byName.get("B"), 1);

  // Seven curves on one panel must repeat a colour; the repeat stays there
  // and off the two-curve panel that shares a and g.
  const names = ["a", "b", "c", "d", "e", "f", "g"];
  const overfull = seriesColors([
    {
      series: names.map((name) => curve([0, 1], [0, 1], "chosen", { name })),
    },
    {
      series: [
        curve([0, 1], [0, 1], "chosen", { name: "a" }),
        curve([0, 1], [1, 0], "chosen", { name: "g" }),
      ],
    },
  ]);
  assert.notEqual(overfull.byName.get("g"), overfull.byName.get("a"));

  // Before-layout B with after-layout C and A: B has no after-layout
  // counterpart so it takes its own non-colliding slot (2), not C's slot (0).
  const unmatchedOther = draw({
    series: [
      curve([0, 1], [0.5, 0.5], "other", { name: "B" }),
      curve([0, 1], [0.2, 0.2], "chosen", { name: "C" }),
      curve([0, 1], [0.8, 0.8], "chosen", { name: "A" }),
    ],
  });
  assert.deepEqual(
    [...unmatchedOther.querySelectorAll("polyline.main")].map((p) =>
      p.getAttribute("class"),
    ),
    ["main", "main s1"],
  );
  assert.equal(
    unmatchedOther.querySelector("polyline.oth").getAttribute("class"),
    "oth s2",
  );

  // Small panel [g, h] following a 7-curve panel [c0..c5, g]: g wraps to slot
  // 0, and h sees g's final slot 0 and picks a distinct colour (slot 1)
  // instead of colliding with g on the 2-curve panel.
  const noSmallCollision = seriesColors([
    {
      series: ["c0", "c1", "c2", "c3", "c4", "c5", "g"].map((name, i) =>
        curve([0, 1], [i, i], "chosen", { name }),
      ),
    },
    {
      series: [
        curve([0, 1], [0, 1], "chosen", { name: "g" }),
        curve([0, 1], [1, 0], "chosen", { name: "h" }),
      ],
    },
  ]);
  assert.notEqual(
    noSmallCollision.byName.get("g"),
    noSmallCollision.byName.get("h"),
  );
});

test("hover readout: point mark wins exact ties over a line, and tooltip naming/swatch follows the panel key", () => {
  document.body.replaceChildren();
  const makeMixed = (lineFirst) => {
    const pts = {
      kind: "points",
      role: "chosen",
      name: "samples",
      x: [0, 0.5, 1],
      y: [0, 0.5, 1],
      readout: true,
    };
    const fit = curve([0, 1], [0, 1], "chosen", { name: "fit", readout: true });
    const svg = draw({ series: lineFirst ? [fit, pts] : [pts, fit] });
    svg.getBoundingClientRect = () => ({
      left: 0,
      top: 0,
      width: WIDTH,
      height: 210,
    });
    return svg;
  };
  for (const lineFirst of [true, false]) {
    const svg = makeMixed(lineFirst);
    document.body.replaceChildren(svg);
    // Exact tie at (0.5, 0.5) -> (px 255, py 94): point mark wins either way.
    const tie = crosshairDetail({ target: svg, clientX: 255, clientY: 94 });
    assert.equal(tie.name, "samples", `lineFirst=${lineFirst}`);
    // Between discrete points at x = 0.25 -> (153.5, 137): line reads out.
    const onLine = crosshairDetail({
      target: svg,
      clientX: 153.5,
      clientY: 137,
    });
    assert.equal(onLine.name, "fit", `lineFirst=${lineFirst}`);
  }

  // Two displayed named chosen series with only one hover-eligible: tooltip
  // still names the curve and shows its swatch (same rule as the panel key).
  const oneEligible = draw({
    series: [
      curve([0, 1], [0.2, 0.2], "chosen", { name: "first", readout: true }),
      curve([0, 1], [0.8, 0.8], "chosen", { name: "second", readout: false }),
    ],
  });
  oneEligible.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: WIDTH,
    height: 210,
  });
  document.body.replaceChildren(oneEligible);
  const detail = crosshairDetail({
    target: oneEligible,
    clientX: 255,
    clientY: 145.6,
  });
  assert.equal(detail.name, "first");
  assert.ok(detail.text.includes("first "), detail.text);
  assert.ok(detail.swatch.includes("--chart-1"), detail.swatch);
});

test("hover never reads undrawn isolated curve samples or off-frame point marks", () => {
  document.body.replaceChildren();
  // Continuous curve with a lone sample between gaps: draws no polyline, so
  // hovering directly on (0.5, 0.5) reads nothing.
  const isolated = draw({
    series: [
      curve([0, 0.5, 1], [null, 0.5, NaN], "chosen", {
        name: "lone",
        readout: true,
      }),
    ],
  });
  isolated.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: WIDTH,
    height: 210,
  });
  document.body.appendChild(isolated);
  assert.equal(isolated.querySelectorAll("polyline.main").length, 0);
  assert.equal(
    crosshair({ target: isolated, clientX: 255, clientY: 94 }),
    null,
  );
  assert.equal(isolated.querySelector(".chd").style.display, "none");

  // Point mark at x = 1.001 on visible domain [0, 1]: within the 0.5 px
  // drawing tolerance (`onX`), but its centre lies outside the visible frame,
  // so hover does not read it.
  const offEdge = draw(
    {
      series: [
        {
          kind: "points",
          role: "chosen",
          name: "pts",
          x: [0.5, 1.001],
          y: [0.5, 0.5],
          readout: true,
        },
      ],
    },
    [0, 1],
    [0, 1],
  );
  offEdge.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: WIDTH,
    height: 210,
  });
  document.body.replaceChildren(offEdge);
  // Right edge of frame (x = 458, y = 94): x = 1.001 is NOT read out.
  assert.equal(crosshair({ target: offEdge, clientX: 458, clientY: 94 }), null);
  // In-frame point at (0.5, 0.5) IS still read out.
  assert.equal(
    crosshair({ target: offEdge, clientX: 255, clientY: 94 }),
    "0.5: 0.5",
  );
});

test("hover emphasises single-curve panels and point marks, and skips DOM churn when moving within one series", () => {
  document.body.replaceChildren();
  // Single-curve panel: hovered curve gets .hot while read, cleared away.
  const single = draw({
    series: [curve([0, 1], [0.5, 0.5], "chosen", { name: "v", readout: true })],
  });
  single.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: WIDTH,
    height: 210,
  });
  document.body.appendChild(single);
  const poly = single.querySelector("polyline.main");
  assert.ok(crosshair({ target: single, clientX: 200, clientY: 94 }));
  assert.ok(poly.classList.contains("hot"));

  // Moving along the same curve does not remove and re-add `hot`.
  let ops = 0;
  const origAdd = poly.classList.add.bind(poly.classList);
  const origRemove = poly.classList.remove.bind(poly.classList);
  poly.classList.add = (...args) => {
    ops += 1;
    return origAdd(...args);
  };
  poly.classList.remove = (...args) => {
    ops += 1;
    return origRemove(...args);
  };
  assert.ok(crosshair({ target: single, clientX: 260, clientY: 94 }));
  assert.equal(ops, 0, "no redundant classList updates on same-series move");

  // Moving away clears .hot.
  assert.equal(crosshair({ target: single, clientX: 260, clientY: 20 }), null);
  assert.ok(!poly.classList.contains("hot"));

  // Discrete point series: marks get .hot and repeated moves do zero classList churn.
  const ptsSvg = draw({
    series: [
      {
        kind: "points",
        role: "chosen",
        name: "dnl",
        x: [0.2, 0.5, 0.8],
        y: [0.5, 0.5, 0.5],
        readout: true,
      },
    ],
  });
  ptsSvg.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: WIDTH,
    height: 210,
  });
  document.body.replaceChildren(ptsSvg);
  const marks = [...ptsSvg.querySelectorAll(".sp.main")];
  assert.ok(crosshair({ target: ptsSvg, clientX: 255, clientY: 94 }));
  assert.ok(marks.every((m) => m.classList.contains("hot")));
  let markOps = 0;
  for (const m of marks) {
    const a = m.classList.add.bind(m.classList);
    const r = m.classList.remove.bind(m.classList);
    m.classList.add = (...args) => {
      markOps += 1;
      return a(...args);
    };
    m.classList.remove = (...args) => {
      markOps += 1;
      return r(...args);
    };
  }
  assert.ok(crosshair({ target: ptsSvg, clientX: 256, clientY: 94 }));
  assert.equal(markOps, 0, "no redundant classList updates on point marks");
});
