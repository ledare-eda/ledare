// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The Curve tab: the type's figure, the saved curves, their highlight and
// controls, what a figure leaves out.
// Of js/tab_curve.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import { Buffer } from "node:buffer";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import {
  descriptionOf,
  isFigure,
  panelHeight,
  rangeOf,
  redraw,
  resolve,
} from "../common/figure/js/figure.mjs";
import {
  CURVES,
  FIGURES,
  FREQUENCY,
  RESULTS,
  STYLE,
  cell,
  cells,
  check,
  chosen,
  click,
  crowded,
  curves,
  curveTab,
  f32,
  figureTab,
  labelBox,
  line,
  load,
  mains,
  pane,
  placedLimits,
  points,
  q16,
  ranked,
  row,
  specView,
  texts,
  through,
  tick,
  unitView,
  viewOf,
  withFigures,
} from "./testing.mjs";

test("Curve is the first tab and the default where a line has curves", async () => {
  const dom = await load(specView("a", "response/gain@1", false, CURVES));
  const root = viewOf(dom.window.document, "a");
  const detail = pane(root).querySelector(".rdetail");
  const tabs = Array.from(detail.querySelectorAll('[data-set="tab"]')).map(
    (b) => b.dataset.v,
  );
  assert.deepEqual(tabs, ["curve", "across", "how"]);
  assert.equal(
    detail.querySelector('[data-set="tab"][aria-pressed="true"]').dataset.v,
    "curve",
  );
  const tab = curveTab(root);
  assert.equal(tab.querySelector("h4").textContent, "v(out), AC analysis");
  // Magnitude above phase: in each, the chosen condition highlighted, the
  // other three faint, before layout's at the chosen one dashed.
  const plots = tab.querySelectorAll("svg.plot");
  assert.equal(plots.length, 2);
  for (const svg of plots) {
    assert.equal(svg.querySelectorAll("polyline.main").length, 1);
    assert.equal(svg.querySelectorAll("polyline.fam").length, 3);
    assert.equal(svg.querySelectorAll("polyline.oth").length, 1);
    // No limit, no marker: the type says how the value is read, later.
    assert.equal(svg.querySelectorAll(".lim, .pt, .mk").length, 0);
    assert.equal(
      svg.querySelector("polyline.main").getAttribute("points").split(" ")
        .length,
      6,
    );
  }
  // The magnitude's x axis is the phase's: its labels below the phase.
  assert.deepEqual(
    Array.from(plots[1].querySelectorAll("text"))
      .map((t) => t.textContent)
      .filter((t) => /Hz$/.test(t)),
    ["1 Hz", "10 Hz", "100 Hz", "1 kHz", "10 kHz", "100 kHz"],
  );
  assert.equal(
    tab.querySelector(".fcap").textContent,
    "The simulated curve as it was saved. How the line's value is read from it is not shown yet.",
  );
  // A kept curve does not repeat the budget rule under "how this is read".
  assert.ok(!tab.querySelector(".fcap").textContent.includes("1 MB"));
  // What is drawn how, a row of swatches: the other check's dashed.
  assert.deepEqual(texts(tab, ".clegend > span"), [
    "chosen",
    "before layout",
    "others",
  ]);
  // The chosen condition by name on the legend's hover.
  assert.ok(
    tab
      .querySelector(".clegend")
      .title.startsWith("tt, 125 °C, after layout: solid"),
  );
  assert.ok(tab.querySelector(".clegend i.d"));
  assert.ok(!tab.querySelector(".fcap").textContent.includes("Dashed"));
});

test("choosing a condition highlights its curve, and a vector its own", async () => {
  const dom = await load(specView("a", "response/gain@1", false, CURVES));
  const root = viewOf(dom.window.document, "a");
  const before = mains(root);
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
  assert.equal(
    pane(root).querySelector('[data-set="tab"][aria-pressed="true"]').dataset.v,
    "curve",
  );
  assert.notDeepEqual(mains(root), before);
  // The roles' vectors first, then the plot's others.
  const select = curveTab(root).querySelector("select[data-vec]");
  const groups = Array.from(select.querySelectorAll("optgroup")).map((g) => [
    g.label,
    Array.from(g.querySelectorAll("option")).map((o) => o.value),
  ]);
  assert.deepEqual(groups, [
    ["Named by the measurement", ["v(out)", "i(VIN)"]],
    ["Also saved", ["v(x)"]],
  ]);
  select.value = "i(VIN)";
  select.dispatchEvent(new dom.window.Event("change", { bubbles: true }));
  await tick(dom);
  assert.equal(
    curveTab(root).querySelector("h4").textContent,
    "i(VIN), AC analysis",
  );
  // The vector stays chosen across conditions, and is its line's: another
  // line opened shows its own, and this one opened again shows it as left.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="0"]'));
  assert.equal(
    curveTab(root).querySelector("h4").textContent,
    "i(VIN), AC analysis",
  );
  await click(dom, cells(row(root, "response/high"))[1]);
  assert.equal(chosen(root), "response/high");
  await click(dom, cells(row(root, "response/gain"))[1]);
  assert.equal(
    curveTab(root).querySelector("h4").textContent,
    "i(VIN), AC analysis",
  );
  assert.equal(pane(root).querySelector(".cgrid td.pick").dataset.cond, "0");
});

test("a measurement's source names its current by its label, which the tab opens on", async () => {
  // Its one role a voltage source, VIN, whose current the plot labels
  // `i(VIN)` after the plot's `v(out)`: the tab opens on the current, named
  // by the measurement, as it did of ngspice's `i(vvin)`.
  const sourced = JSON.parse(JSON.stringify(CURVES));
  sourced.measurements.gain.roles = [["source", "source", ["VIN"]]];
  const dom = await load(specView("a", "response/gain@1", false, sourced));
  const root = viewOf(dom.window.document, "a");
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
  const select = curveTab(root).querySelector("select[data-vec]");
  const groups = Array.from(select.querySelectorAll("optgroup")).map((g) => [
    g.label,
    Array.from(g.querySelectorAll("option")).map((o) => o.value),
  ]);
  assert.deepEqual(groups, [
    ["Named by the measurement", ["i(VIN)"]],
    ["Also saved", ["v(out)", "v(x)"]],
  ]);
  assert.equal(
    curveTab(root).querySelector("h4").textContent,
    "i(VIN), AC analysis",
  );
});

// The labels that Ledare's label writer gives a few probes' voltages
// (tab_curve_labels.rs), each line a probe as a role spells it, a tab and
// its vector's label: a dotted net's, `v(DUT/mid.tap)`, a bus's net's,
// `v(DUT/X1/d\[3\])`, among them.
const WRITTEN = fs
  .readFileSync(path.join(import.meta.dirname, "tab_curve_labels.txt"), "utf8")
  .split("\n")
  .filter((line) => line)
  .map((line) => line.split("\t"));

test("a probe is found by the label that Ledare's writer gives its voltage, which the tab opens on", async () => {
  // Its one role a probe, which the compile program labels after the
  // plot's `v(out)`: the tab opens on the probe's, named by the
  // measurement, not on the plot's first.
  assert.equal(WRITTEN.length, 5);
  for (const [probe, label] of WRITTEN) {
    const probed = JSON.parse(JSON.stringify(CURVES));
    probed.measurements.gain.roles = [["output", "probe", [probe]]];
    for (const result of Object.values(probed.results))
      for (const call of Object.values(result.cv.calls))
        for (const analysis of call.a)
          analysis.s = analysis.s.map((series) =>
            series[0] === "i(VIN)" ? [label, ...series.slice(1)] : series,
          );
    const dom = await load(specView("a", "response/gain@1", false, probed));
    const root = viewOf(dom.window.document, "a");
    await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
    const select = curveTab(root).querySelector("select[data-vec]");
    const groups = Array.from(select.querySelectorAll("optgroup")).map((g) => [
      g.label,
      Array.from(g.querySelectorAll("option")).map((o) => o.value),
    ]);
    assert.deepEqual(
      groups,
      [
        ["Named by the measurement", [label]],
        ["Also saved", ["v(out)", "v(x)"]],
      ],
      probe,
    );
    assert.equal(
      curveTab(root).querySelector("h4").textContent,
      label + ", AC analysis",
    );
  }
});

test("a reading's mean and the nodes that its binding names are the measurement's, its mean in words", async () => {
  // A probe of a device's terminal (proposals/done/names_and_terminals.md, step
  // 5): the curves hold the view's own series of its mean, under its path's
  // label, beside its nodes' vectors, and its binding (`r`); the tab opens on
  // the mean, names its nodes by the measurement too, and says what mean it
  // is.
  const read = JSON.parse(JSON.stringify(CURVES));
  read.measurements.gain.roles = [["output", "probe", ["DUT/M1.g"], ["a"]]];
  for (const result of Object.values(read.results))
    for (const call of Object.values(result.cv.calls))
      for (const analysis of call.a) {
        if (analysis.k !== "ac") continue;
        analysis.s = analysis.s
          .map((series) =>
            series[0] === "v(out)"
              ? ["v(DUT/g.t1)", ...series.slice(1)]
              : series[0] === "v(x)"
                ? ["v(DUT/g.t2)", ...series.slice(1)]
                : series,
          )
          .concat([
            ["mean:v(DUT/M1.g)", "dBV", "db", "c", -3],
            ["mean:v(DUT/M1.g)", "°", "phase", "c", 0],
          ]);
        analysis.r = [
          [
            "mean:v(DUT/M1.g)",
            "mean of 2 fingers",
            ["v(DUT/g.t1)", "v(DUT/g.t2)"],
            [0.5, 0.5],
            "v(DUT/M1.g)",
          ],
        ];
      }
  const dom = await load(specView("a", "response/gain@1", false, read));
  const root = viewOf(dom.window.document, "a");
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
  const select = curveTab(root).querySelector("select[data-vec]");
  const groups = Array.from(select.querySelectorAll("optgroup")).map((g) => [
    g.label,
    Array.from(g.querySelectorAll("option")).map((o) => [
      o.value,
      o.textContent,
    ]),
  ]);
  assert.deepEqual(groups, [
    [
      "Named by the measurement",
      [
        ["mean:v(DUT/M1.g)", "v(DUT/M1.g), mean of 2 fingers"],
        ["v(DUT/g.t1)", "v(DUT/g.t1)"],
        ["v(DUT/g.t2)", "v(DUT/g.t2)"],
      ],
    ],
    ["Also saved", [["i(VIN)", "i(VIN)"]]],
  ]);
  assert.equal(
    curveTab(root).querySelector("h4").textContent,
    "v(DUT/M1.g), mean of 2 fingers, AC analysis",
  );
  // Its caption says that the view summed the mean, which the solver saved
  // no curve of.
  assert.equal(
    curveTab(root).querySelector(".fcap").textContent,
    "The weighted mean of the saved curves of the nodes that the reading binds, each times its weight, as the view sums them; the solver saved no curve of it. How the line's value is read from it is not shown yet.",
  );
  // A node chosen is titled and captioned as any saved vector.
  select.value = "v(DUT/g.t1)";
  select.dispatchEvent(new dom.window.Event("change", { bubbles: true }));
  await tick(dom);
  assert.equal(
    curveTab(root).querySelector("h4").textContent,
    "v(DUT/g.t1), AC analysis",
  );
  assert.equal(
    curveTab(root).querySelector(".fcap").textContent,
    "The simulated curve as it was saved. How the line's value is read from it is not shown yet.",
  );
});

test("a saved node of a reading's label and the reading's mean are each chosen and drawn apart", async () => {
  // An extraction can keep a dotted name, `M1.g`, on one piece of a split
  // net, so that a plot saves `v(DUT/M1.g)` beside the reading's own series,
  // which the view keys `mean:v(DUT/M1.g)` (`ReadingCurve.series`): each is
  // a choice of its own, and each draws its own values under its own title,
  // where a choice by the label drew the saved node under the mean's.
  const shadowed = (mean) => {
    const read = JSON.parse(JSON.stringify(CURVES));
    read.measurements.gain.roles = [["output", "probe", ["DUT/M1.g"], ["a"]]];
    for (const result of Object.values(read.results))
      for (const call of Object.values(result.cv.calls))
        for (const analysis of call.a) {
          if (analysis.k !== "ac") continue;
          analysis.s = analysis.s
            .filter((series) => series[0] !== "v(out)" && series[0] !== "v(x)")
            .concat([
              ["v(DUT/M1.g)", "dBV", "db", "c", 0],
              ["v(DUT/M1.g)", "°", "phase", "c", 0],
              ["v(DUT/M1.g.t1)", "dBV", "db", "c", -6.02],
              ["v(DUT/M1.g.t1)", "°", "phase", "c", 90],
              ["mean:v(DUT/M1.g)", "dBV", "db", "c", -3.01],
              ["mean:v(DUT/M1.g)", "°", "phase", "c", 45],
            ]);
          analysis.r = [
            [
              "mean:v(DUT/M1.g)",
              mean,
              ["v(DUT/M1.g)", "v(DUT/M1.g.t1)"],
              [0.5, 0.5],
              "v(DUT/M1.g)",
            ],
          ];
        }
    return read;
  };
  const dom = await load(
    specView("a", "response/gain@1", false, shadowed("mean of 2 points")),
  );
  const root = viewOf(dom.window.document, "a");
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
  const select = curveTab(root).querySelector("select[data-vec]");
  assert.deepEqual(
    Array.from(select.querySelectorAll("option")).map((o) => [
      o.value,
      o.textContent,
    ]),
    [
      ["mean:v(DUT/M1.g)", "v(DUT/M1.g), mean of 2 points"],
      ["v(DUT/M1.g)", "v(DUT/M1.g)"],
      ["v(DUT/M1.g.t1)", "v(DUT/M1.g.t1)"],
      ["i(VIN)", "i(VIN)"],
    ],
  );
  const title = () => curveTab(root).querySelector("h4").textContent;
  // The chosen condition's values that each panel draws, magnitude and
  // phase, at the sweep's first point.
  const drawn = () =>
    Array.from(
      descriptionOf(curveTab(root).querySelector(".lv-figure")).panels,
      (panel) => panel.series.find((series) => series.role === "chosen").y[0],
    );
  assert.equal(title(), "v(DUT/M1.g), mean of 2 points, AC analysis");
  assert.deepEqual(drawn(), [-3.01, 45]);
  select.value = "v(DUT/M1.g)";
  select.dispatchEvent(new dom.window.Event("change", { bubbles: true }));
  await tick(dom);
  assert.equal(title(), "v(DUT/M1.g), AC analysis");
  assert.deepEqual(drawn(), [0, 0]);
  assert.equal(
    curveTab(root).querySelector(".fcap").textContent,
    "The simulated curve as it was saved. How the line's value is read from it is not shown yet.",
  );
  // Of no mean's words, the reading's name says that it is the reading.
  const plain = await load(
    specView("a", "response/gain@1", false, shadowed("")),
  );
  const other = viewOf(plain.window.document, "a");
  await click(plain, pane(other).querySelector('.cgrid td[data-cond="3"]'));
  assert.deepEqual(
    Array.from(
      curveTab(other).querySelectorAll("select[data-vec] option"),
      (o) => o.textContent,
    ).slice(0, 2),
    ["v(DUT/M1.g), its reading", "v(DUT/M1.g)"],
  );
});

test("a reading that no role names is offered among the readings, by its words, never its key", async () => {
  // A type's own reading (`readings=`), which the measurement's roles don't
  // name: the view's own series of its mean is a choice apart from the saved
  // vectors, named as a role's reading is, and no option's text is a
  // reading's key.
  const read = JSON.parse(JSON.stringify(CURVES));
  for (const result of Object.values(read.results))
    for (const call of Object.values(result.cv.calls))
      for (const analysis of call.a) {
        if (analysis.k !== "ac") continue;
        analysis.s = analysis.s.concat([
          ["mean:v(DUT/M1.g)", "dBV", "db", "c", -26],
          ["mean:v(DUT/M1.g)", "°", "phase", "c", 0],
        ]);
        analysis.r = [
          [
            "mean:v(DUT/M1.g)",
            "mean of 2 points",
            ["v(x)", ""],
            [0.5, 0.5],
            "v(DUT/M1.g)",
          ],
        ];
      }
  const dom = await load(specView("a", "response/gain@1", false, read));
  const root = viewOf(dom.window.document, "a");
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
  const select = curveTab(root).querySelector("select[data-vec]");
  assert.deepEqual(
    Array.from(select.querySelectorAll("optgroup"), (g) => [
      g.label,
      Array.from(g.querySelectorAll("option"), (o) => [o.value, o.textContent]),
    ]),
    [
      [
        "Named by the measurement",
        [
          ["v(out)", "v(out)"],
          ["i(VIN)", "i(VIN)"],
        ],
      ],
      [
        "Read at a terminal or a port",
        [["mean:v(DUT/M1.g)", "v(DUT/M1.g), mean of 2 points"]],
      ],
      ["Also saved", [["v(x)", "v(x)"]]],
    ],
  );
  const named = () =>
    Array.from(
      curveTab(root).querySelectorAll("select[data-vec] option"),
      (o) => o.textContent,
    );
  assert.ok(!named().some((text) => text.startsWith("mean:")), named());
  select.value = "mean:v(DUT/M1.g)";
  select.dispatchEvent(new dom.window.Event("change", { bubbles: true }));
  await tick(dom);
  assert.equal(
    curveTab(root).querySelector("h4").textContent,
    "v(DUT/M1.g), mean of 2 points, AC analysis",
  );
  assert.ok(!named().some((text) => text.startsWith("mean:")), named());
});

test("a line whose roles name no plotted vector opens on the plots' first, a type's own reading among the readings after it", async () => {
  // Of no role's vector in the plots, the tab opens on the first series in
  // the plots' order, `v(out)`, as it did before readings were offered,
  // not on a reading that the view appends after the plot's vectors; the
  // groups only show the choices.
  const read = JSON.parse(JSON.stringify(CURVES));
  read.measurements.gain.roles = [];
  for (const result of Object.values(read.results))
    for (const call of Object.values(result.cv.calls))
      for (const analysis of call.a) {
        if (analysis.k !== "ac") continue;
        analysis.s = analysis.s.concat([
          ["mean:v(DUT/M1.g)", "dBV", "db", "c", -26],
          ["mean:v(DUT/M1.g)", "°", "phase", "c", 0],
        ]);
        analysis.r = [
          [
            "mean:v(DUT/M1.g)",
            "mean of 2 points",
            ["v(x)", ""],
            [0.5, 0.5],
            "v(DUT/M1.g)",
          ],
        ];
      }
  const dom = await load(specView("a", "response/gain@1", false, read));
  const root = viewOf(dom.window.document, "a");
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
  const select = curveTab(root).querySelector("select[data-vec]");
  assert.deepEqual(
    Array.from(select.querySelectorAll("optgroup"), (g) => [
      g.label,
      Array.from(g.querySelectorAll("option"), (o) => o.value),
    ]),
    [
      ["Read at a terminal or a port", ["mean:v(DUT/M1.g)"]],
      ["Also saved", ["v(out)", "i(VIN)", "v(x)"]],
    ],
  );
  assert.equal(select.value, "v(out)");
  assert.equal(
    curveTab(root).querySelector("h4").textContent,
    "v(out), AC analysis",
  );
});

// `DUT/X1.r`, as reading_tests.rs binds it: before layout X1's pin r is on
// the ground alone, a constant 0 V; after it, its point is half a saved node
// and half the ground.
const GROUNDED = ["", [""], [1]];
const POINT = ["its point", ["", "v(DUT/vss.t1)"], [0.5, 0.5]];
const CONSTANT_WORDS =
  "A constant reading of 0 V: all of the weight that the reading binds is on the testbench's ground, which no saved curve holds, so the view draws 0 V; the solver saved no curve of it.";
const HALF_WORDS =
  "The weighted mean of the nodes that the reading binds, as the view sums it: each saved node's curve times its weight, and the testbench's ground, which no saved curve holds, as 0 V, so that its share, 1 of 2 nodes, 50% of the weight, adds nothing; the solver saved no curve of it.";
const NOT_SHOWN = "How the line's value is read from it is not shown yet.";

// The curves of a probe of `DUT/X1.r`, each stage's AC analyses binding it
// by `bindings[stage]`.
function readsX1r(bindings) {
  const read = JSON.parse(JSON.stringify(CURVES));
  read.measurements.gain.roles = [["output", "probe", ["DUT/X1.r"], ["a"]]];
  for (const [stage, result] of Object.entries(read.results))
    for (const call of Object.values(result.cv.calls))
      for (const analysis of call.a) {
        if (analysis.k !== "ac") continue;
        analysis.s = analysis.s
          .map((series) =>
            series[0] === "v(x)"
              ? ["v(DUT/vss.t1)", ...series.slice(1)]
              : series,
          )
          .concat([
            ["mean:v(DUT/X1.r)", "dBV", "db", "c", -26],
            ["mean:v(DUT/X1.r)", "°", "phase", "c", 0],
          ]);
        const [mean, nodes, weights] = bindings[stage];
        analysis.r = [
          ["mean:v(DUT/X1.r)", mean, nodes, weights, "v(DUT/X1.r)"],
        ];
      }
  return read;
}

test("a reading bound apart before and after layout describes each drawn curve by its own binding, naming the curves", async () => {
  // The figure draws the chosen stage's curve solid, the other stage's
  // dashed and the line's other conditions' faint, so the caption describes
  // each by its own binding, naming them as the legend does.
  const grounded = GROUNDED;
  const point = POINT;
  const built = readsX1r;
  const dom = await load(
    specView("a", "response/gain@1", false, built({ s: grounded, x: point })),
  );
  const root = viewOf(dom.window.document, "a");
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
  const captions = () =>
    Array.from(
      curveTab(root).querySelectorAll(".fcap"),
      (caption) => caption.textContent,
    );
  const constant = CONSTANT_WORDS;
  const half = HALF_WORDS;
  const end = NOT_SHOWN;
  // After layout chosen: its curve and the other conditions' are half the
  // ground, the dashed curve before layout the ground's alone.
  assert.equal(
    curveTab(root).querySelector(".clegend").title,
    "ss, 125 °C, after layout: solid; before layout: dashed; the line's other conditions: faint",
  );
  assert.deepEqual(captions(), [
    `ss, 125 °C, after layout, solid; the line's other conditions, after layout, faint: ${half} ss, 125 °C, before layout, dashed: ${constant} ${end}`,
  ]);
  // Before layout chosen, as the review saw it: the solid curve is the
  // constant, the dashed one after layout half the ground.
  await click(dom, pane(root).querySelector('[data-set="stage"][data-v="s"]'));
  assert.deepEqual(captions(), [
    `ss, 125 °C, before layout, solid; the line's other conditions, before layout, faint: ${constant} ss, 125 °C, after layout, dashed: ${half} ${end}`,
  ]);
  // Where every drawn curve's binding agrees, one description, as before.
  const alike = await load(
    specView("a", "response/gain@1", false, built({ s: point, x: point })),
  );
  const other = viewOf(alike.window.document, "a");
  await click(alike, pane(other).querySelector('.cgrid td[data-cond="3"]'));
  assert.deepEqual(
    Array.from(
      curveTab(other).querySelectorAll(".fcap"),
      (caption) => caption.textContent,
    ),
    [`${half} ${end}`],
  );
});

test("a reading's caption names only the curves that the figure draws, as its legend does", async () => {
  // The caption and the legend are of the curves that the panels draw: a
  // condition whose curves the page's budget trimmed is neither drawn nor
  // named, and an analysis of the other stage at the same place that saves
  // no part of this figure's draws no dashed curve, so none is described.
  // The legend's own row, not the empty one of a figure that has a caption.
  const legend = (root) =>
    curveTab(root).querySelector(".clegend[title]").title;
  const captions = (root) =>
    Array.from(
      curveTab(root).querySelectorAll(".fcap"),
      (caption) => caption.textContent,
    );
  // After layout's condition 0 trimmed, as a page past its budget keeps
  // only some conditions' curves.
  const trimmed = readsX1r({ s: GROUNDED, x: POINT });
  delete trimmed.results.x.cv.calls["response/0/gain"];
  trimmed.results.x.cv.dr = { "sweep/gain": [1, 2], "response/gain": [0] };
  const dom = await load(specView("a", "response/gain@1", false, trimmed));
  const root = viewOf(dom.window.document, "a");
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
  assert.equal(
    legend(root),
    "ss, 125 °C, after layout: solid; before layout: dashed; the conditions whose curves the page keeps: faint",
  );
  assert.deepEqual(captions(root), [
    `ss, 125 °C, after layout, solid; the conditions whose curves the page keeps, after layout, faint: ${HALF_WORDS} ss, 125 °C, before layout, dashed: ${CONSTANT_WORDS} ${NOT_SHOWN}`,
  ]);
  // A line of two measurements, `gain` and `held`, whose budget trimmed
  // `held`'s condition 0 alone: the legend names the faint curves as those
  // that the page keeps, and so does the caption of each figure, the one of
  // `gain`, which draws all of them, among them, so that the two figures'
  // curves read alike under one caption.
  const both = readsX1r({ s: GROUNDED, x: POINT });
  both.tests.response.m.held = ["gain", "", 0];
  both.tests.response.e.gain.m = ["gain", "held"];
  for (const result of Object.values(both.results))
    for (const key of Object.keys(result.cv.calls)) {
      const [test, condition] = key.split("/");
      if (test === "response")
        result.cv.calls["response/" + condition + "/held"] = JSON.parse(
          JSON.stringify(result.cv.calls[key]),
        );
    }
  delete both.results.x.cv.calls["response/0/held"];
  both.results.x.cv.dr = { "sweep/gain": [1, 2], "response/held": [0] };
  const twice = await load(specView("a", "response/gain@1", false, both));
  const two = viewOf(twice.window.document, "a");
  await click(twice, pane(two).querySelector('.cgrid td[data-cond="3"]'));
  assert.equal(
    legend(two),
    "ss, 125 °C, after layout: solid; before layout: dashed; the conditions whose curves the page keeps: faint",
  );
  assert.deepEqual(captions(two), [
    `ss, 125 °C, after layout, solid; the conditions whose curves the page keeps, after layout, faint: ${HALF_WORDS} ss, 125 °C, before layout, dashed: ${CONSTANT_WORDS} ${NOT_SHOWN}`,
  ]);
  // Before layout's analysis at the chosen condition a transient, which
  // holds the reading but no AC part: no dashed curve, and no description.
  const transient = readsX1r({ s: GROUNDED, x: POINT });
  transient.results.s.cv.calls["response/3/gain"].a[0] = {
    k: "tran",
    t: "Transient analysis",
    xn: "time",
    xu: "s",
    x: 0,
    s: [["mean:v(DUT/X1.r)", "V", "", "c", 0]],
    r: [["mean:v(DUT/X1.r)", ...GROUNDED, "v(DUT/X1.r)"]],
  };
  const absent = await load(specView("a", "response/gain@1", false, transient));
  const other = viewOf(absent.window.document, "a");
  await click(absent, pane(other).querySelector('.cgrid td[data-cond="3"]'));
  assert.equal(curveTab(other).querySelectorAll("polyline.oth").length, 0);
  assert.equal(
    legend(other),
    "ss, 125 °C, after layout: solid; the line's other conditions: faint",
  );
  assert.deepEqual(captions(other), [`${HALF_WORDS} ${NOT_SHOWN}`]);
});

test("two measurements of a line that bind a reading apart are each titled and captioned by their own binding", async () => {
  // A line of two measurements, `gain` and `held`, each of whose AC
  // analyses binds `DUT/M1.g`: the one caption under both said what the
  // first binding was, a constant 0 V, of a curve that the second's saved
  // node moves. Each analysis is now titled by its own binding's mean and,
  // where their words differ, captioned under its own figure; where they
  // agree, one caption is under both.
  const twice = (bindings) => {
    const read = JSON.parse(JSON.stringify(CURVES));
    read.measurements.gain.roles = [["output", "probe", ["DUT/M1.g"], ["a"]]];
    read.tests.response.m.held = ["gain", "", 0];
    read.tests.response.e.gain.m = ["gain", "held"];
    for (const result of Object.values(read.results)) {
      const calls = result.cv.calls;
      for (const key of Object.keys(calls)) {
        const [test, condition] = key.split("/");
        if (test === "response")
          calls["response/" + condition + "/held"] = JSON.parse(
            JSON.stringify(calls[key]),
          );
      }
      for (const [key, call] of Object.entries(calls))
        for (const analysis of call.a) {
          if (analysis.k !== "ac") continue;
          analysis.s = analysis.s
            .map((series) =>
              series[0] === "v(out)"
                ? ["v(DUT/g.t1)", ...series.slice(1)]
                : series,
            )
            .concat([
              ["mean:v(DUT/M1.g)", "dBV", "db", "c", -3],
              ["mean:v(DUT/M1.g)", "°", "phase", "c", 0],
            ]);
          const [mean, nodes, weights] = bindings[key.split("/")[2]];
          analysis.r = [
            ["mean:v(DUT/M1.g)", mean, nodes, weights, "v(DUT/M1.g)"],
          ];
        }
    }
    return read;
  };
  const shownOf = async (bindings) => {
    const dom = await load(
      specView("a", "response/gain@1", false, twice(bindings)),
    );
    const root = viewOf(dom.window.document, "a");
    await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
    const tab = curveTab(root);
    return {
      options: Array.from(
        tab.querySelectorAll("select[data-vec] option"),
        (o) => o.textContent,
      ),
      titles: Array.from(tab.querySelectorAll("h4"), (h) => h.textContent),
      captions: Array.from(tab.querySelectorAll(".fcap"), (c) => c.textContent),
    };
  };
  const grounded = ["", [""], [1]];
  const half = ["mean of 2 fingers", ["v(DUT/g.t1)", ""], [0.5, 0.5]];
  const constant =
    "A constant reading of 0 V: all of the weight that the reading binds is on the testbench's ground, which no saved curve holds, so the view draws 0 V; the solver saved no curve of it. How the line's value is read from it is not shown yet.";
  const shared =
    "The weighted mean of the nodes that the reading binds, as the view sums it: each saved node's curve times its weight, and the testbench's ground, which no saved curve holds, as 0 V, so that its share, 1 of 2 nodes, 50% of the weight, adds nothing; the solver saved no curve of it. How the line's value is read from it is not shown yet.";
  const apart = await shownOf({ gain: grounded, held: half });
  assert.deepEqual(apart.titles, [
    "v(DUT/M1.g), AC analysis · gain",
    "v(DUT/M1.g), mean of 2 fingers, AC analysis · held",
  ]);
  assert.deepEqual(apart.captions, [constant, shared]);
  // The choice names the reading without a mean's words that only one of
  // its bindings says.
  assert.equal(apart.options[0], "v(DUT/M1.g)");
  const alike = await shownOf({ gain: half, held: half });
  assert.deepEqual(alike.titles, [
    "v(DUT/M1.g), mean of 2 fingers, AC analysis · gain",
    "v(DUT/M1.g), mean of 2 fingers, AC analysis · held",
  ]);
  assert.deepEqual(alike.captions, [shared]);
  assert.equal(alike.options[0], "v(DUT/M1.g), mean of 2 fingers");
});

test("a reading's caption is its binding's, whatever its mean's words, the ground's share 0 V and the ground's alone a constant 0 V", async () => {
  // Before layout a reading of one node has no mean's words: its curve is
  // still the view's own, which its caption says by its binding; a binding
  // partly on the ground counts the ground 0 V and gives its share, so that
  // half a saved node's curve isn't read as the node's whole; a binding of
  // the ground alone is a constant 0 V.
  const captionOf = async (binding) => {
    const read = JSON.parse(JSON.stringify(CURVES));
    read.measurements.gain.roles = [["output", "probe", ["DUT/M1.g"], ["a"]]];
    for (const result of Object.values(read.results))
      for (const call of Object.values(result.cv.calls))
        for (const analysis of call.a) {
          if (analysis.k !== "ac") continue;
          analysis.s = analysis.s
            .map((series) =>
              series[0] === "v(out)"
                ? ["v(DUT/g.t1)", ...series.slice(1)]
                : series,
            )
            .concat([
              ["mean:v(DUT/M1.g)", "dBV", "db", "c", -3],
              ["mean:v(DUT/M1.g)", "°", "phase", "c", 0],
            ]);
          // The page's binding: its series' key first, its label last.
          const [label, ...rest] = binding;
          analysis.r = [["mean:" + label, ...rest, label]];
        }
    const dom = await load(specView("a", "response/gain@1", false, read));
    const root = viewOf(dom.window.document, "a");
    await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
    return [
      curveTab(root).querySelector("h4").textContent,
      curveTab(root).querySelector(".fcap").textContent,
    ];
  };
  assert.deepEqual(await captionOf(["v(DUT/M1.g)", "", ["v(DUT/g.t1)"], [1]]), [
    "v(DUT/M1.g), AC analysis",
    "The weighted mean of the saved curves of the nodes that the reading binds, each times its weight, as the view sums them; the solver saved no curve of it. How the line's value is read from it is not shown yet.",
  ]);
  // Half a finger's node, half the ground, as curves_tests.rs's
  // `a_readings_curve_is_the_weighted_mean_of_its_nodes_beside_its_binding`
  // binds its reading.
  assert.deepEqual(
    await captionOf([
      "v(DUT/M1.g)",
      "mean of 2 fingers",
      ["v(DUT/g.t1)", ""],
      [0.5, 0.5],
    ]),
    [
      "v(DUT/M1.g), mean of 2 fingers, AC analysis",
      "The weighted mean of the nodes that the reading binds, as the view sums it: each saved node's curve times its weight, and the testbench's ground, which no saved curve holds, as 0 V, so that its share, 1 of 2 nodes, 50% of the weight, adds nothing; the solver saved no curve of it. How the line's value is read from it is not shown yet.",
    ],
  );
  // A share of the ground that rounds to 100% beside a saved node is more
  // than 99.9%, as the saved node still adds to the curve; one under that
  // rounds as any other.
  const shareOf = async (ground) =>
    (
      await captionOf([
        "v(DUT/M1.g)",
        "mean of 2 fingers",
        ["v(DUT/g.t1)", ""],
        [1 - ground, ground],
      ])
    )[1].match(/its share, (.*), adds nothing/)[1];
  assert.equal(
    await shareOf(0.9996),
    "1 of 2 nodes, more than 99.9% of the weight",
  );
  assert.equal(await shareOf(0.9994), "1 of 2 nodes, 99.9% of the weight");
  const constant =
    "A constant reading of 0 V: all of the weight that the reading binds is on the testbench's ground, which no saved curve holds, so the view draws 0 V; the solver saved no curve of it. How the line's value is read from it is not shown yet.";
  assert.deepEqual(await captionOf(["v(DUT/M1.g)", "", [""], [1]]), [
    "v(DUT/M1.g), AC analysis",
    constant,
  ]);
  // A node of weight 0, as a pin's point at a segment's end has, adds
  // nothing, so the words leave it out: a saved node of none beside the
  // ground's whole weight is a constant 0 V, and a ground node of none
  // beside a saved node's whole weight is no share of the ground; a
  // ground node of none beside a share counts in neither its nodes nor its
  // weight.
  const saved = ["v(DUT/g.t1)", ""];
  assert.equal(
    (await captionOf(["v(DUT/M1.g)", "mean of 2 points", saved, [0, 1]]))[1],
    constant,
  );
  assert.equal(
    (await captionOf(["v(DUT/M1.g)", "mean of 2 points", saved, [1, 0]]))[1],
    "The weighted mean of the saved curves of the nodes that the reading binds, each times its weight, as the view sums them; the solver saved no curve of it. How the line's value is read from it is not shown yet.",
  );
  assert.match(
    (
      await captionOf([
        "v(DUT/M1.g)",
        "mean of 3 points",
        ["v(DUT/g.t1)", "", ""],
        [0.5, 0.5, 0],
      ])
    )[1],
    /its share, 1 of 2 nodes, 50% of the weight, adds nothing/,
  );
});

test("the roles' vectors are offered in the plot's order, whatever the roles' order, and the tab opens on the first", async () => {
  // A source's role before the output's, where the plot holds `v(out)`
  // before `i(VIN)`: the tab opens on `v(out)`, as it did before readings
  // were offered.
  const reordered = JSON.parse(JSON.stringify(CURVES));
  reordered.measurements.gain.roles = [
    ["source", "source", ["VIN"]],
    ["output", "net", ["out"]],
  ];
  const dom = await load(specView("a", "response/gain@1", false, reordered));
  const root = viewOf(dom.window.document, "a");
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
  const select = curveTab(root).querySelector("select[data-vec]");
  assert.deepEqual(
    Array.from(select.querySelectorAll("optgroup")).map((g) => [
      g.label,
      Array.from(g.querySelectorAll("option")).map((o) => o.value),
    ]),
    [
      ["Named by the measurement", ["v(out)", "i(VIN)"]],
      ["Also saved", ["v(x)"]],
    ],
  );
  assert.equal(
    curveTab(root).querySelector("h4").textContent,
    "v(out), AC analysis",
  );
});

test("a condition chosen redraws the figure's host of its description, which a redraw then keeps", async () => {
  const dom = await load(specView("a", "response/gain@1", false, CURVES));
  const root = viewOf(dom.window.document, "a");
  globalThis.document = dom.window.document;
  const host = curveTab(root).querySelector(".lv-figure");
  assert.ok(isFigure(host));
  const first = descriptionOf(host);
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
  // The same host, its state and what it draws the new condition's.
  assert.equal(curveTab(root).querySelector(".lv-figure"), host);
  assert.notEqual(descriptionOf(host), first);
  const chosen = mains(root);
  redraw(host);
  assert.deepEqual(mains(root), chosen);
  // At a narrower range and back, still the chosen condition's.
  const [lo, hi] = [10, 1000];
  redraw(host, { x: [lo, hi] });
  assert.notDeepEqual(mains(root), chosen);
  redraw(host, {});
  assert.deepEqual(mains(root), chosen);
});

test("noise: its density on log scales above its sum, and a condition without curves says why", async () => {
  const dom = await load(specView("a", "sweep/level@0", false, CURVES));
  const root = viewOf(dom.window.document, "a");
  const tab = curveTab(root);
  // The output's density, though the plot holds the input's first.
  assert.equal(
    tab.querySelector("h4").textContent,
    "output_noise_spectrum, Noise analysis",
  );
  const titles = Array.from(tab.querySelectorAll(".ptitle")).map(
    (t) => t.textContent,
  );
  assert.deepEqual(titles, [
    "density, V/√Hz",
    "summed up to each frequency, rms, V",
  ]);
  // Density ticks a decade each, in engineering units.
  const ticks = Array.from(
    tab.querySelectorAll("svg.plot")[0].querySelectorAll("text"),
  ).map((t) => t.textContent);
  assert.ok(ticks.includes("10 nV/√Hz"), ticks.join("|"));
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="1"]'));
  // A condition that keeps no curve says why (threshold) and which conditions
  // do, with the full rule behind "more".
  assert.equal(
    curveTab(root).querySelector(".cnote > p.dim").textContent,
    "No curve was kept for tt, 27 °C, iin 20 uA: left out because this check's data passes 1 MB. Saved vectors were kept for iin 5 uA.",
  );
  assert.equal(
    curveTab(root).querySelector(".cnote details.about > summary").textContent,
    "more",
  );
  assert.equal(
    curveTab(root).querySelector(".cnote details.about > p").textContent,
    CURVES.results.x.cv.note +
      " The page can be built with every condition's curves.",
  );
  // A statistic's samples are its own; it has no curve.
  await click(dom, cells(row(root, "mismatch/spread"))[1]);
  assert.equal(
    pane(root).querySelectorAll('[data-set="tab"][data-v="curve"]').length,
    0,
  );
});

test("the Curve tab shows the type's figure: its markers, references and the line's limit", async () => {
  const dom = await load(specView("a", "response/gain@1", false, FIGURES));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  // Figure first, the saved vectors one click away.
  assert.deepEqual(
    Array.from(tab.querySelectorAll('[data-set="cview"]')).map((b) => [
      b.dataset.v,
      b.getAttribute("aria-pressed"),
    ]),
    [
      ["figure", "true"],
      ["vectors", "false"],
    ],
  );
  const [gain, high] = tab.querySelectorAll("svg.plot");
  // The chosen condition's curve, the others faint, after layout dashed.
  assert.equal(gain.querySelectorAll("polyline.main").length, 1);
  assert.equal(gain.querySelectorAll("polyline.fam").length, 2);
  assert.equal(gain.querySelectorAll("polyline.oth").length, 1);
  // Its marker, the chosen condition's alone, its value the page's.
  assert.equal(gain.querySelectorAll("circle.mk").length, 1);
  assert.ok(
    texts(gain, "text.lab").includes("gain 32.01 dB"),
    texts(gain, "text").join("|"),
  );
  // Its reference, and the line's own limit, its forbidden side hatched.
  assert.ok(texts(gain, "text").includes("0 dB"));
  assert.ok(texts(gain, "text.badt").includes("limit ≥ 30 dB"));
  assert.equal(gain.querySelectorAll("line.lim:not(.sib)").length, 1);
  assert.equal(gain.querySelectorAll("rect.zonef").length, 1);
  assert.ok(gain.querySelectorAll("line.hatch").length > 0);
  // The sibling's, high's, at the chosen condition and stage, thinner and unhatched.
  assert.ok(texts(high, "text.badt").includes("high ≥ 1.62 V"));
  assert.equal(high.querySelectorAll("line.lim.sib").length, 1);
  assert.equal(high.querySelectorAll("rect.zonef").length, 0);
  // The type's caption, then what is drawn how.
  assert.equal(
    tab.querySelector(".fcap").textContent,
    "gain is the gain at the lowest frequency.",
  );
  assert.equal(tab.querySelector(".clegend > span").textContent, "chosen");
  // The type's sentence behind "how this is read", closed.
  assert.ok(!tab.querySelector("details.howread").open);
});

test("a sibling's figure emphasizes its own limit, and a condition's own limit is drawn", async () => {
  const dom = await load(specView("a", "response/high@2", false, FIGURES));
  const root = viewOf(dom.window.document, "a");
  const [gain, high] = figureTab(root).querySelectorAll("svg.plot");
  assert.ok(texts(high, "text.badt").includes("limit ≥ 1.5 V"));
  assert.equal(high.querySelectorAll("line.lim:not(.sib)").length, 1);
  assert.ok(texts(gain, "text.badt").includes("gain ≥ 30 dB"));
  assert.equal(gain.querySelectorAll("line.lim.sib").length, 1);
  // A condition whose type gave no figure says why.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
  assert.equal(
    figureTab(root).querySelector("p.bad").textContent,
    "ValueError: no gain",
  );
});

test("a two-sided limit hatches both sides, and the saved vectors are one click away", async () => {
  const dom = await load(specView("a", "sweep/level@0", false, FIGURES));
  const root = viewOf(dom.window.document, "a");
  const svg = figureTab(root).querySelector("svg.plot");
  assert.deepEqual(texts(svg, "text.badt").sort(), [
    "limit ≤ 1 V",
    "limit ≥ 800 mV",
  ]);
  assert.equal(svg.querySelectorAll("rect.zonef").length, 2);
  await click(
    dom,
    figureTab(root).querySelector('[data-set="cview"][data-v="vectors"]'),
  );
  assert.equal(
    figureTab(root).querySelector("h4").textContent,
    "output_noise_spectrum, Noise analysis",
  );
  // The choice is its line's: another line opens on its figure, and this
  // one, opened again, on its vectors.
  await click(dom, cells(row(root, "response/gain"))[1]);
  assert.ok(figureTab(root).querySelector("svg.plot text.badt"));
  assert.equal(
    figureTab(root).querySelector('[data-set="cview"][aria-pressed="true"]')
      .dataset.v,
    "figure",
  );
  await click(dom, cells(row(root, "sweep/level"))[1]);
  assert.equal(
    figureTab(root).querySelector("h4").textContent,
    "output_noise_spectrum, Noise analysis",
  );
});

test("a line whose type shows no figure keeps its saved vectors, with no control", async () => {
  const dom = await load(specView("a", "response/gain@1", false, CURVES));
  const root = viewOf(dom.window.document, "a");
  assert.equal(
    figureTab(root).querySelectorAll('[data-set="cview"]').length,
    0,
  );
  assert.equal(
    figureTab(root).querySelector("h4").textContent,
    "v(out), AC analysis",
  );
});

test("a figure says what it leaves out of the line that reads it", async () => {
  const data = {
    ...FIGURES,
    results: {
      s: withFigures(CURVES.results.s, 1),
      x: {
        ...withFigures(CURVES.results.x, 0.97),
        lines: withFigures(CURVES.results.x, 0.97).lines.map((l) =>
          l.l === "gain"
            ? { ...l, fl: undefined, bf: ["gain", "unplaced"] }
            : l,
        ),
      },
    },
  };
  const dom = await load(specView("a", "response/gain@1", false, data));
  const root = viewOf(dom.window.document, "a");
  const caption = figureTab(root).querySelector(".fcap").textContent;
  assert.ok(
    caption.includes("This figure does not show where unplaced is read."),
    caption,
  );
});

test("a condition whose curves the page didn't keep: its family faint, and which have one", async () => {
  const data = {
    ...FIGURES,
    results: { ...FIGURES.results },
  };
  const after = withFigures(CURVES.results.x, 0.97);
  delete after.fg.calls["response/2/gain"];
  after.cv = {
    ...after.cv,
    calls: { ...after.cv.calls },
    dr: { ...after.cv.dr, "response/gain": [2] },
  };
  delete after.cv.calls["response/2/gain"];
  data.results.x = after;
  const dom = await load(specView("a", "response/gain@2", false, data));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  const [gain] = tab.querySelectorAll("svg.plot");
  assert.equal(gain.querySelectorAll("polyline.main").length, 0);
  assert.equal(gain.querySelectorAll("polyline.fam").length, 2);
  assert.ok(gain.querySelectorAll("line.lim").length > 0, "its limit drawn");
  const notice = tab.querySelector(".cnote");
  assert.ok(notice, "dropped notice shown");
  assert.ok(
    notice.compareDocumentPosition(tab.querySelector(".lv-figure")) &
      dom.window.Node.DOCUMENT_POSITION_FOLLOWING,
    "notice stands above the fallback figure",
  );
  assert.equal(
    notice.querySelector("p.dim").textContent,
    "No figure was kept for ss, −40 °C: left out because this check's data passes 1 MB. Shown below: axes and reference lines of tt, −40 °C, with faint curves of tt, −40 °C; tt, 125 °C.",
  );
  assert.equal(
    notice.querySelector("details.about > summary").textContent,
    "more",
  );
  assert.equal(
    notice.querySelector("details.about > p").textContent,
    CURVES.results.x.cv.note +
      " The page can be built with every condition's curves.",
  );
  // The grid dims it, as the condition that keeps no curve.
  const dimmed = Array.from(pane(root).querySelectorAll(".cgrid td.nk")).map(
    (td) => td.dataset.cond,
  );
  assert.deepEqual(dimmed, ["2"]);
});

// The figures' labels, clear of the highlighted curve and of each other,
// and a family of many faint curves, as the tab draws them.
test("labels avoid the highlighted curve and each other", async () => {
  const data = {
    ...FIGURES,
    results: { s: crowded(CURVES.results.s), x: crowded(CURVES.results.x) },
  };
  // A step's output, its overshoot just left of where it settles, and the
  // limit's band just right of it, as a settling time's figure draws them:
  // the label must find the room below the flat curve.
  const overshoot = (stage) => {
    const found = withFigures(stage, 1);
    const times = [];
    for (let t = 0; t <= 100; t++) times.push(t * 1e-9);
    const out = times.map((t) => {
      const ns = t * 1e9;
      return ns < 18 ? (1.9 * ns) / 18 : 1.5 + 0.4 * Math.exp(-(ns - 18) / 6);
    });
    found.fg = {
      ax: found.fg.ax.concat([f32(times)]),
      calls: { ...found.fg.calls },
    };
    for (let i = 0; i < 3; i++)
      found.fg.calls["response/" + i + "/gain"] = {
        e: "",
        sx: 0,
        cap: "gain is where the output settles.",
        f: [["gain", 0, "x"]],
        p: [
          {
            x: ["time since the step", "s", 0],
            y: ["output", "V", 0],
            c: [["output", 1, ...q16(out)]],
            m: [[37e-9, 1.5 + 0.4 * Math.exp(-19 / 6), "settled", "gain"]],
            r: [["y", 1.5, "where it ends"]],
          },
        ],
      };
    found.lines = found.lines.map((l) =>
      l.l === "gain"
        ? {
            ...l,
            fl: placedLimits(
              "gain",
              "gain",
              [null, null, null, null],
              [45e-9, 45e-9, 45e-9, null],
              0,
              "x",
            ),
          }
        : l,
    );
    return found;
  };
  const stepped = {
    ...FIGURES,
    results: { s: overshoot(CURVES.results.s), x: overshoot(CURVES.results.x) },
  };
  for (const [selector, given] of [
    ["response/gain@1", data],
    ["response/high@2", data],
    ["sweep/level@0", data],
    ["response/gain@1", stepped],
  ]) {
    const dom = await load(specView("a", selector, false, given));
    const root = viewOf(dom.window.document, "a");
    for (const svg of figureTab(root).querySelectorAll("svg.plot")) {
      const labels = Array.from(svg.querySelectorAll("text.halo"));
      assert.ok(labels.length > 0, selector);
      // Drawn after every curve, over them.
      const all = Array.from(svg.children);
      const lastCurve = Math.max(
        ...Array.from(svg.querySelectorAll("polyline")).map((c) =>
          all.indexOf(c),
        ),
      );
      for (const label of labels) assert.ok(all.indexOf(label) > lastCurve);
      const boxes = labels.map(labelBox);
      for (let i = 0; i < boxes.length; i++)
        for (let j = i + 1; j < boxes.length; j++) {
          const [a, b] = [boxes[i], boxes[j]];
          assert.ok(
            !(a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]),
            `${selector}: "${labels[i].textContent}" overlaps "${labels[j].textContent}"`,
          );
        }
      // Nor on a limit's hatched band.
      for (const band of svg.querySelectorAll("rect.zonef")) {
        const [x, y] = ["x", "y"].map((k) => Number(band.getAttribute(k)));
        const b = [
          x,
          y,
          x + Number(band.getAttribute("width")),
          y + Number(band.getAttribute("height")),
        ];
        labels.forEach((label, i) => {
          const a = boxes[i];
          assert.ok(
            !(a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]),
            `${selector}: "${label.textContent}" lies on a band`,
          );
        });
      }
      for (const main of svg.querySelectorAll("polyline.main")) {
        const run = points(main);
        labels.forEach((label, i) => {
          for (let k = 1; k < run.length; k++)
            assert.ok(
              !through(boxes[i], run[k - 1], run[k]),
              `${selector}: "${label.textContent}" lies on the curve`,
            );
        });
      }
    }
  }
  // The marker's label went elsewhere than its first place, above it to
  // its right, where the curve rises.
  const dom = await load(specView("a", "response/gain@1", false, data));
  const svg = figureTab(viewOf(dom.window.document, "a")).querySelector(
    "svg.plot",
  );
  const mark = svg.querySelector("circle.mk");
  const label = Array.from(svg.querySelectorAll("text.halo")).find((t) =>
    t.textContent.startsWith("gain "),
  );
  const above =
    Number(label.getAttribute("y")) < Number(mark.getAttribute("cy"));
  const right = label.getAttribute("text-anchor") === "start";
  assert.ok(!(above && right), "not where the curve rises");
});

test("a family of many faint curves is shaded by how many: each fainter, all together no darker than a few", async () => {
  const eight = [];
  for (const corner of ["tt", "ss", "ff", "fs"])
    for (const t of [-40, 125])
      eight.push([
        corner + ", " + (t < 0 ? "−40" : "125") + " °C",
        corner,
        "",
        t,
        1,
        1.8,
        "",
      ]);
  const stage = (after) => {
    const k = after ? 0.97 : 1;
    const found = check(after);
    found.lines = found.lines.filter((l) => l.l !== "high");
    found.lines[0] = line(
      "response",
      "gain",
      eight.map((_, i) => cell(k * (34 - i / 4), 30, null)),
      { u: "dB", du: "dB", lim: "≥ 30 dB", bm: 1 },
    );
    ranked(found.lines);
    found.err = [];
    const cv = curves(k);
    for (let i = 4; i < 8; i++)
      cv.calls["response/" + i + "/gain"] =
        cv.calls["response/" + (i - 4) + "/gain"];
    return { ...found, cv };
  };
  const data = JSON.parse(JSON.stringify(RESULTS));
  data.tests.response.c = eight;
  delete data.tests.response.e.high;
  data.results = { s: stage(false), x: stage(true) };
  const dom = await load(specView("a", "response/gain@0", false, data));
  const [magnitude] = curveTab(
    viewOf(dom.window.document, "a"),
  ).querySelectorAll("svg.plot");
  const group = magnitude.querySelector("g.famg");
  assert.ok(group, "the family in a group");
  assert.equal(group.querySelectorAll("polyline.fam").length, 7);
  assert.equal(magnitude.querySelectorAll("polyline.fam").length, 7);
  const shade = Number(group.getAttribute("opacity"));
  const each = Number(group.querySelector("polyline.fam").style.opacity);
  // One curve alone fainter than a few's .32, yet seen; where all of them
  // overlap, no darker than the group's shade.
  assert.ok(shade * each < 0.32 && shade * each > 0.15, String(shade * each));
  assert.ok(shade <= 0.6, String(shade));
  // A family of three, as ever: each at its CSS's .32, no group.
  const few = await load(specView("b", "response/gain@1", false, CURVES));
  const plot = curveTab(viewOf(few.window.document, "b")).querySelector(
    "svg.plot",
  );
  assert.equal(plot.querySelector("g.famg"), null);
  assert.equal(plot.querySelectorAll("polyline.fam").length, 3);
  assert.equal(plot.querySelector("polyline.fam").style.opacity, "");
});

// Another call's figure on this one's axes, and what a domain spans.
unitView();
const { axisScale, collapsedLabel, spanOf } =
  await import("./js/tab_curve.mjs");

test("another call's figure is drawn on these axes only where they agree, converted where only the prefix differs", () => {
  assert.equal(axisScale(["time", "s", false], ["time", "s", false]), 1);
  assert.equal(axisScale(["time", "ns", false], ["time", "s", false]), 1e-9);
  assert.equal(axisScale(["time", "s", false], ["time", "ns", false]), 1e9);
  assert.equal(axisScale(["f", "kHz", true], ["f", "MHz", true]), 1e-3);
  assert.equal(axisScale(["t", "µs", false], ["t", "us", false]), 1);
  // A log scale against a linear one, another dimension, a level against
  // a ratio: none.
  assert.equal(axisScale(["f", "Hz", true], ["f", "Hz", false]), null);
  assert.equal(axisScale(["t", "s", false], ["t", "V", false]), null);
  assert.equal(axisScale(["g", "dB", false], ["g", "V/V", false]), null);
  assert.equal(axisScale(["g", "mdB", false], ["g", "dB", false]), null);
  // Another quantity of the same unit, as two panels' swapped axes are.
  assert.equal(axisScale(["gain", "V/V", false], ["high", "V/V", false]), null);
});

test("a domain spans every finite value given, of a log axis the positive ones", () => {
  // A sweep from 1 Hz to 1 MHz with a 2 MHz minimum: the limit is in view.
  assert.deepEqual(spanOf([1, 1e3, 1e6, 2e6], true), [1, 2e6]);
  assert.deepEqual(spanOf([1, -3, 0, NaN, null, 10], true), [1, 10]);
  assert.deepEqual(spanOf([1, -3, 0, NaN, 10], false), [-3, 10]);
  assert.equal(spanOf([NaN], false), null);
});

// The Curve tab's drawing as the page draws it: a figure of two panels on a
// shared x axis, a field placed twice, the other check's curve wider than
// the chosen one's.
test("everything that a figure draws is inside its plot's frame, of a shared axis on every panel", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  // Before layout, the calls' curves over a sweep a hundred times wider.
  const wider = FREQUENCY.concat([
    FREQUENCY.at(-1) * 10,
    FREQUENCY.at(-1) * 100,
  ]);
  const s = data.results.s;
  s.fg.ax.push(f32(wider));
  for (let i = 0; i < 3; i++)
    for (const panel of s.fg.calls["response/" + i + "/gain"].p)
      panel.c = panel.c.map(([name]) => [
        name,
        1,
        ...q16(wider.map((f, j) => 30 - j)),
      ]);
  // After layout, the gain's limit up on its own panel and across on the
  // second, at twice the sweep's end.
  const end = FREQUENCY.at(-1) * 20;
  const gain = data.results.x.lines.find((l) => l.l === "gain");
  gain.fl = placedLimits(
    "gain",
    "gain",
    [30, 30, 30, null],
    [null, null, null, null],
    0,
    "y",
  );
  gain.fl.at[0].push([1, "x", end, null]);
  const dom = await load(specView("a", "response/gain@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const plots = Array.from(figureTab(root).querySelectorAll("svg.plot"));
  assert.equal(plots.length, 2);
  // The plot's frame: 76 px at the left (tab_curve.mjs), 12 at the right
  // of its 470.
  const [left, right] = [76, 470 - 12];
  const inside = (x) => x >= left - 0.5 && x <= right + 0.5;
  for (const svg of plots) {
    for (const line of svg.querySelectorAll("polyline")) {
      const xs = line
        .getAttribute("points")
        .split(" ")
        .map((p) => Number(p.split(",")[0]));
      assert.ok(
        xs.every(inside),
        line.getAttribute("class") +
          ": " +
          Math.min(...xs) +
          " to " +
          Math.max(...xs),
      );
    }
    for (const line of svg.querySelectorAll("line.lim, line.ref")) {
      const x = Number(line.getAttribute("x1"));
      if (line.getAttribute("x1") === line.getAttribute("x2"))
        assert.ok(inside(x), "a line at " + x);
    }
  }
  // The other check's curve drawn, reaching past the chosen one's end.
  const oth = plots[0].querySelector("polyline.oth");
  const main = plots[0].querySelector("polyline.main");
  const last = (line) =>
    Math.max(
      ...line
        .getAttribute("points")
        .split(" ")
        .map((p) => Number(p.split(",")[0])),
    );
  assert.ok(oth && main && last(oth) > last(main));
  // The limit across stands on the second panel alone, the one up on the
  // first.
  const across = (svg) =>
    Array.from(svg.querySelectorAll("line.lim")).filter(
      (l) => l.getAttribute("x1") === l.getAttribute("x2"),
    );
  assert.equal(across(plots[0]).length, 0);
  assert.equal(across(plots[1]).length, 1);
});

test("a faint curve of another condition alone, wider than the rest, widens the shared x axis of every panel", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  // After layout, the calls' curves of condition 1 alone over a sweep a
  // hundred times wider; the chosen condition's and the other check's
  // over the first sweep.
  const wider = FREQUENCY.concat([
    FREQUENCY.at(-1) * 10,
    FREQUENCY.at(-1) * 100,
  ]);
  const x = data.results.x;
  x.fg.ax.push(f32(wider));
  const axis = x.fg.ax.length - 1;
  for (const panel of x.fg.calls["response/1/gain"].p)
    panel.c = panel.c.map(([name]) => [
      name,
      axis,
      ...q16(wider.map((f, j) => 30 - j)),
    ]);
  const dom = await load(specView("a", "response/gain@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const plots = Array.from(figureTab(root).querySelectorAll("svg.plot"));
  assert.equal(plots.length, 2);
  const [left, right] = [76, 470 - 12];
  const xs = (line) =>
    line
      .getAttribute("points")
      .split(" ")
      .map((p) => Number(p.split(",")[0]));
  for (const svg of plots) {
    for (const line of svg.querySelectorAll("polyline"))
      assert.ok(
        xs(line).every((v) => v >= left - 0.5 && v <= right + 0.5),
        line.getAttribute("class"),
      );
    // The faint curve reaches the frame's end; the chosen one, short of
    // it, ends where the axis's tenth of a hundredth would be.
    const faint = Math.max(
      ...Array.from(svg.querySelectorAll("polyline.fam")).flatMap(xs),
    );
    const main = Math.max(...xs(svg.querySelector("polyline.main")));
    assert.ok(faint > right - 2, "the faint curve at " + faint);
    assert.ok(main < right - 50, "the chosen curve at " + main);
  }
});

test("another figure whose axes are swapped, though of the same units, is left out and said so", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  // Before layout, the response's figures' panels in the other order: the
  // high's axes on the first, the gain's on the second.
  for (let i = 0; i < 3; i++) {
    const call = data.results.s.fg.calls["response/" + i + "/gain"];
    call.p.reverse();
  }
  const dom = await load(specView("a", "response/gain@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  assert.equal(tab.querySelectorAll("polyline.oth").length, 0);
  assert.match(
    tab.textContent,
    /curves of other calls' figures are left out: their axes aren't these/,
  );
});

test("discrete point series in a figure draw with roles, multi-series keys, padded code axis and readout", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  const codes = [0, 1, 2, 3];
  const steps = [0.5, 1.5, 2.5];
  // Encoded in the shared-frame shape that figures.rs writes (`fg.h` + `h: 0`).
  const make = (scale) => {
    const calls = {};
    for (let i = 0; i < 3; i++) {
      const shift = i * 0.01;
      calls["response/" + i + "/gain"] = {
        e: "",
        h: 0,
        p: [
          {
            c: [
              [
                "differential current",
                0,
                "p",
                ...q16(codes.map((c) => scale * (c - 1.5 + shift) * 1e-5)),
              ],
              ["endpoint fit", 1, ...q16([-1.5e-5, 1.5e-5])],
            ],
            m: [[1.5, 0, "LSB", "lsb", 1e-5, "A"]],
            r: [],
          },
          {
            c: [
              ["DNL", 2, "p", ...q16([0.01 + shift, -0.02, 0.01])],
              ["INL", 0, "p", ...q16([0, 0.01 + shift, -0.01, 0])],
            ],
            m: [],
            r: [["y", 0, "0 LSB"]],
          },
        ],
      };
    }
    return {
      ax: [f32(codes), f32([0, 3]), f32(steps)],
      h: [
        {
          sx: 1,
          cap: "DNL at half-steps, INL at codes.",
          f: [],
          a: [
            [
              ["code", "1", 0],
              ["differential current", "A", 0],
            ],
            [
              ["code", "1", 0],
              ["linearity", "LSB", 0],
            ],
          ],
        },
      ],
      calls,
    };
  };
  data.results.s.fg = make(1);
  data.results.x.fg = make(0.98);
  for (const stage of [data.results.s, data.results.x])
    for (const l of stage.lines) delete l.fl;
  const dom = await load(specView("a", "response/gain@1", false, data));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  const host = tab.querySelector(".lv-figure");
  const desc = descriptionOf(host);
  // Panel 0 hands discrete points and continuous fit line, both hover-eligible;
  // panel 1 hands DNL (mark 0) and INL (mark 1), both with readout.
  assert.equal(desc.x.pad, 0.03);
  const p0Chosen = desc.panels[0].series.filter((s) => s.role === "chosen");
  assert.deepEqual(
    Array.from(p0Chosen, (s) => [s.kind, s.name, s.readout]),
    [
      ["points", "differential current", true],
      ["curve", "endpoint fit", true],
    ],
  );
  const p1Chosen = desc.panels[1].series.filter((s) => s.role === "chosen");
  assert.deepEqual(
    Array.from(p1Chosen, (s) => [s.kind, s.name, s.mark, s.readout]),
    [
      ["points", "DNL", 0, true],
      ["points", "INL", 1, true],
    ],
  );
  const [p0, p1] = tab.querySelectorAll("svg.plot");
  assert.equal(p0.querySelectorAll("circle.sp.main").length, 4);
  assert.equal(p0.querySelectorAll("polyline.main").length, 1);
  assert.equal(p0.querySelectorAll("circle.sp.oth").length, 4);
  assert.equal(p0.querySelectorAll("circle.sp.fam").length, 8);
  // Panel 0 carries differential current / endpoint fit keys; panel 1 carries
  // the DNL / INL inline key.
  const titles = tab.querySelectorAll(".ptitle");
  assert.deepEqual(texts(titles[0], ".pkeys > span"), [
    "differential current",
    "endpoint fit",
  ]);
  assert.deepEqual(texts(titles[1], ".pkeys > span"), ["DNL", "INL"]);
  assert.equal(p1.querySelectorAll("circle.sp.main").length, 3);
  assert.equal(p1.querySelectorAll("polygon.sp.main.s1").length, 4);
  assert.equal(p1.querySelectorAll("circle.sp.oth").length, 3);
  assert.equal(p1.querySelectorAll("polygon.sp.oth").length, 4);
  // Both the discrete points and the continuous endpoint fit line on panel 0
  // are hoverable; point marks get a thicker stroke on hover (.sp.main.hot)
  // rather than being overridden by .sp.main.
  const fitPoly = p0.querySelector("polyline.main");
  const fitPts = fitPoly
    .getAttribute("points")
    .trim()
    .split(/\s+/)
    .map((pair) => pair.split(",").map(Number));
  const midFitX = (fitPts[0][0] + fitPts[fitPts.length - 1][0]) / 2;
  const midFitY = (fitPts[0][1] + fitPts[fitPts.length - 1][1]) / 2;
  const fitTip = await hoverPlot(dom, root, p0, midFitX, midFitY);
  assert.ok(fitTip && fitTip.includes("endpoint fit"), String(fitTip));
  assert.ok(fitPoly.classList.contains("hot"));

  const firstDot = p0.querySelector("circle.sp.main");
  const dotX = Number(firstDot.getAttribute("cx"));
  const dotY = Number(firstDot.getAttribute("cy"));
  const dotTip = await hoverPlot(dom, root, p0, dotX, dotY);
  assert.ok(dotTip && dotTip.includes("differential current"), String(dotTip));
  assert.ok(firstDot.classList.contains("hot"));
  // LSB ticks keep no SI prefix.
  const p1Ticks = texts(p1, "text");
  assert.ok(
    p1Ticks.every((t) => !/mLSB/.test(t)),
    p1Ticks.join("|"),
  );
  // Zoomed to codes 1..2 keeps only in-range discrete points.
  globalThis.document = dom.window.document;
  redraw(host, { x: [0.8, 2.2] });
  const [, zoomed] = tab.querySelectorAll("svg.plot");
  assert.equal(zoomed.querySelectorAll("circle.sp.main").length, 1);
  assert.equal(zoomed.querySelectorAll("polygon.sp.main.s1").length, 2);
});

test("collection limits draw for each, worst (ringing judged member), dropped conditions and empty keys, from encoder-shaped page data", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  const codes = [0, 1, 2];
  const steps = [0.5, 1.5];
  // Per-condition linearity (LSB) and budget (µA) values, shared by cells,
  // markers and curves so every row's cell agrees with its figure.
  const dnlByCond = [
    [0.02, -0.01],
    [0.015, -0.025],
    [0.01, -0.015],
  ];
  const inlByCond = [
    [0, 0.02, 0],
    [0, 0.015, 0],
    [0, 0.01, 0],
  ];
  const budgetUaByCond = [
    [45.0, 45.2, 45.1],
    [45.0, 45.1, 45.3],
    [44.9, 45.0, 45.2],
  ];
  // Condition 0 worst budget is code 1 (45.2 µA); condition 1 is code 2 (45.3 µA);
  // condition 2 is code 2 (45.2 µA). Condition 2's figure is dropped by the
  // budget, keeping its placed axes in `fg.dp` (with budget on mA to test prefix
  // conversion onto the kept figures' A axis).
  const makeFg = () => {
    const calls = {};
    for (const i of [0, 1]) {
      const bA = budgetUaByCond[i].map((u) => u * 1e-6);
      calls["response/" + i + "/gain"] = {
        e: "",
        h: 0,
        p: [
          {
            c: [
              ["DNL", 0, "p", ...q16(dnlByCond[i])],
              ["INL", 1, "p", ...q16(inlByCond[i])],
            ],
            m: [
              [
                0.5,
                dnlByCond[i][0],
                "dnl_0_1",
                "linearity",
                null,
                "",
                "dnl_0_1",
              ],
              [
                1.5,
                dnlByCond[i][1],
                "dnl_1_2",
                "linearity",
                null,
                "",
                "dnl_1_2",
              ],
              [1, inlByCond[i][1], "inl_1", "linearity", null, "", "inl_1"],
              [0, 0, "empty", "linearity", null, "", ""],
            ],
            r: [["y", 0, "0 LSB"]],
          },
          {
            c: [["static current", 1, "p", ...q16(bA)]],
            m: bA.map((v, k) => [
              k,
              v,
              "code " + k,
              "budget",
              null,
              "",
              String(k),
            ]),
            r: [],
          },
        ],
      };
    }
    return {
      ax: [f32(steps), f32(codes)],
      h: [
        {
          sx: 1,
          cap: "DNL at half-steps, INL at codes.",
          f: [
            ["linearity", 0, "y"],
            ["budget", 1, "y"],
          ],
          a: [
            [
              ["code", "1", 0],
              ["linearity", "LSB", 0],
            ],
            [
              ["code", "1", 0],
              ["static current", "A", 0],
            ],
          ],
        },
      ],
      calls,
      dp: {
        p: [
          [
            [0, "y", ["linearity", "LSB", 0]],
            [1, "y", ["static current", "mA", 0]],
          ],
        ],
        c: { "response/gain": [[0, [2]]] },
      },
    };
  };
  data.tests.response.e = {
    "{}": {
      m: ["gain"],
      v: "each(gain.linearity)",
      k: "within",
      claim: "within ±0.05 LSB",
      h: "",
      rl: 0,
      lim: "−0.05 to 0.05 LSB",
      mb: [],
    },
    budget_all: {
      m: ["gain"],
      v: "worst(gain.budget)",
      k: "at_most",
      claim: "at most 49.5 µA",
      h: "",
      rl: 0,
      lim: "≤ 49.5 µA",
      mb: [],
    },
    "budget_code{}": {
      m: ["gain"],
      v: "each(gain.budget)",
      k: "within",
      claim: "45 µA ± 10%",
      h: "",
      rl: 0,
      lim: "40.5 to 49.5 µA",
      mb: [],
    },
    gain_error: {
      m: ["gain"],
      v: "gain.gain_error",
      k: "within",
      claim: "within ±0.03",
      h: "",
      rl: 0,
      lim: "−0.03 to 0.03",
      mb: [],
    },
  };
  const stageLines = () => {
    const linFl = placedLimits(
      "gain",
      "linearity",
      [-0.05, -0.05, -0.05],
      [0.05, 0.05, 0.05],
      0,
      "y",
    );
    // Condition 2's dropped figure placed budget on an axis in mA (0.0405..0.0495 mA),
    // while conditions 0 and 1 placed it in A (40.5e-6..49.5e-6 A).
    const budgetCodeFl = {
      m: "gain",
      f: "budget",
      at: [
        [[1, "y", 40.5e-6, 49.5e-6]],
        [[1, "y", 40.5e-6, 49.5e-6]],
        [[1, "y", 0.0405, 0.0495]],
      ],
    };
    const budgetAllFl = {
      m: "gain",
      f: "budget",
      at: [
        [[1, "y", null, 49.5e-6]],
        [[1, "y", null, 49.5e-6]],
        [[1, "y", null, 0.0495]],
      ],
    };
    const lines = [
      line(
        "response",
        "dnl_0_1",
        [0, 1, 2].map((i) => cell(dnlByCond[i][0], -0.05, 0.05)),
        {
          e: "{}",
          u: "LSB",
          du: "LSB",
          bf: ["gain", "linearity"],
          mk: "dnl_0_1",
          fl: linFl,
        },
      ),
      line(
        "response",
        "dnl_1_2",
        [0, 1, 2].map((i) => cell(dnlByCond[i][1], -0.05, 0.05)),
        {
          e: "{}",
          u: "LSB",
          du: "LSB",
          bf: ["gain", "linearity"],
          mk: "dnl_1_2",
          fl: linFl,
        },
      ),
      line(
        "response",
        "inl_1",
        [0, 1, 2].map((i) => cell(inlByCond[i][1], -0.05, 0.05)),
        {
          e: "{}",
          u: "LSB",
          du: "LSB",
          bf: ["gain", "linearity"],
          mk: "inl_1",
          fl: linFl,
        },
      ),
      line(
        "response",
        "budget_all",
        [
          cell(45.2, null, 49.5, {
            ev: "the one nearest failing of 3, at [1]",
            ek: "1",
          }),
          cell(45.3, null, 49.5, {
            ev: "the one nearest failing of 3, at [2]",
            ek: "2",
          }),
          cell(45.2, null, 49.5, {
            ev: "the one nearest failing of 3, at [2]",
            ek: "2",
          }),
        ],
        {
          e: "budget_all",
          u: "µA",
          du: "µA",
          bf: ["gain", "budget"],
          fl: budgetAllFl,
        },
      ),
      ...[0, 1, 2].map((code) =>
        line(
          "response",
          "budget_code" + code,
          [0, 1, 2].map((i) => cell(budgetUaByCond[i][code], 40.5, 49.5)),
          {
            e: "budget_code{}",
            u: "µA",
            du: "µA",
            bf: ["gain", "budget"],
            mk: String(code),
            fl: budgetCodeFl,
          },
        ),
      ),
      line(
        "response",
        "gain_error",
        [0, 1, 2].map(() => cell(0.01, -0.03, 0.03)),
        {
          e: "gain_error",
          u: "1",
          du: "1",
          bf: ["gain", "gain_error"],
        },
      ),
    ];
    ranked(lines);
    return lines;
  };
  data.tests.response.c = data.tests.response.c.slice(0, 3);
  data.results.s = { ...data.results.s, fg: makeFg(), lines: stageLines() };
  data.results.x = { ...data.results.x, fg: makeFg(), lines: stageLines() };

  // 1. Open member line `dnl_0_1`: own ±0.05 LSB limit (no sibling duplicates
  // from dnl_1_2 / inl_1), ONLY the dnl_0_1 ring marker, collapsed budget siblings.
  const dom = await load(specView("a", "response/dnl_0_1@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const [lin, bud] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(lin.querySelectorAll("line.lim:not(.sib)").length, 2);
  assert.equal(lin.querySelectorAll("line.lim.sib").length, 0);
  assert.deepEqual(texts(lin, "text.badt").sort(), [
    "limit ≤ 0.05 LSB",
    "limit ≥ −0.05 LSB",
  ]);
  assert.equal(lin.querySelectorAll("circle.mk.ring").length, 1);
  assert.ok(
    texts(lin, "text.lab").includes("dnl_0_1 0.02 LSB"),
    texts(lin, "text.lab").join("|"),
  );
  assert.equal(bud.querySelectorAll("circle.mk").length, 0);
  assert.deepEqual(texts(bud, "text.badt").sort(), [
    "budget_all ≤ 49.5 µA",
    "budget_code ≤ 49.5 µA",
    "budget_code ≥ 40.5 µA",
  ]);

  // 2. Open `worst(gain.budget)` line: opens at its worst condition (cond 1,
  // 45.3 µA at code 2), ringing code 2; clicking cond 0 moves the ring to
  // code 1 (45.2 µA).
  await click(dom, cells(row(root, "response/budget_all"))[0]);
  const [lin2, bud2] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(lin2.querySelectorAll("circle.mk").length, 0);
  assert.equal(bud2.querySelectorAll("circle.mk.ring").length, 1);
  assert.ok(
    texts(bud2, "text.lab").includes("code 2 45.3 µA"),
    texts(bud2, "text.lab").join("|"),
  );
  assert.equal(bud2.querySelectorAll("line.lim:not(.sib)").length, 1);
  assert.deepEqual(texts(lin2, "text.badt").sort(), [
    "linearity ≤ 0.05 LSB",
    "linearity ≥ −0.05 LSB",
  ]);
  // Switching to condition 0 moves the ring to code 1 (45.2 µA).
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="0"]'));
  const [, bud2c0] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(bud2c0.querySelectorAll("circle.mk.ring").length, 1);
  assert.ok(
    texts(bud2c0, "text.lab").includes("code 1 45.2 µA"),
    texts(bud2c0, "text.lab").join("|"),
  );

  // 3. Dropped condition 2 (not in fg.calls, kept in fg.dp with budget in mA):
  // draws its limit and forbidden band on the fallback figure, converted to A.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="2"]'));
  const [, bud2drop] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(bud2drop.querySelectorAll("circle.sp.main").length, 0);
  assert.equal(bud2drop.querySelectorAll("line.lim:not(.sib)").length, 1);
  assert.equal(bud2drop.querySelectorAll("rect.zonef").length, 1);
  assert.ok(
    texts(bud2drop, "text.badt").includes("limit ≤ 49.5 µA"),
    texts(bud2drop, "text.badt").join("|"),
  );

  // 4. Open unplaced `gain_error`: keeps the explanatory sentence under the
  // figure and draws no member markers.
  await click(dom, cells(row(root, "response/gain_error"))[0]);
  const cap = figureTab(root).querySelector(".fcap").textContent;
  assert.ok(
    cap.includes("This figure does not show where gain_error is read."),
    cap,
  );
  for (const svg of figureTab(root).querySelectorAll("svg.plot"))
    assert.equal(svg.querySelectorAll("circle.mk").length, 0);
});

test("an empty map key identifies its member marker for both each and worst lines", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  const fg = {
    ax: [f32([0, 1])],
    h: [
      {
        sx: 0,
        cap: "Two members, one keyed by the empty string.",
        f: [["linearity", 0, "y"]],
        a: [
          [
            ["code", "1", 0],
            ["linearity", "LSB", 0],
          ],
        ],
      },
    ],
    calls: {
      "response/0/gain": {
        e: "",
        h: 0,
        p: [
          {
            c: [["INL", 0, "p", ...q16([-0.02, 0.01])]],
            m: [
              [0, -0.02, "empty", "linearity", null, "", ""],
              [1, 0.01, "other", "linearity", null, "", "other"],
            ],
            r: [],
          },
        ],
      },
    },
  };
  data.tests.response.c = data.tests.response.c.slice(0, 1);
  data.tests.response.e = {
    "code_{}": {
      m: ["gain"],
      v: "each(gain.linearity)",
      k: "within",
      claim: "within ±0.05 LSB",
      h: "",
      rl: 0,
      lim: "−0.05 to 0.05 LSB",
      mb: [],
    },
    all_codes: {
      m: ["gain"],
      v: "worst(gain.linearity)",
      k: "within",
      claim: "within ±0.05 LSB",
      h: "",
      rl: 0,
      lim: "−0.05 to 0.05 LSB",
      mb: [],
    },
  };
  const lines = ranked([
    line("response", "code_", [cell(-0.02, -0.05, 0.05)], {
      e: "code_{}",
      u: "LSB",
      du: "LSB",
      bf: ["gain", "linearity"],
      mk: "",
      fl: placedLimits("gain", "linearity", [-0.05], [0.05], 0, "y"),
    }),
    line(
      "response",
      "all_codes",
      [
        cell(-0.02, -0.05, 0.05, {
          ev: "the one nearest failing of 2, at []",
          ek: "",
        }),
      ],
      {
        e: "all_codes",
        u: "LSB",
        du: "LSB",
        bf: ["gain", "linearity"],
        fl: placedLimits("gain", "linearity", [-0.05], [0.05], 0, "y"),
      },
    ),
  ]);
  data.results.s = { ...data.results.s, fg, lines };
  data.results.x = { ...data.results.x, fg, lines };

  const dom = await load(specView("a", "response/code_@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const [eachPlot] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(eachPlot.querySelectorAll("circle.mk.ring").length, 1);
  assert.ok(
    texts(eachPlot, "text.lab").includes("empty −0.02 LSB"),
    texts(eachPlot, "text.lab").join("|"),
  );

  await click(dom, cells(row(root, "response/all_codes"))[0]);
  const [everyPlot] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(everyPlot.querySelectorAll("circle.mk.ring").length, 1);
  assert.ok(
    texts(everyPlot, "text.lab").includes("empty −0.02 LSB"),
    texts(everyPlot, "text.lab").join("|"),
  );
});

test("a dropped figure whose axis does not match the fallback figure draws no limit on that panel", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  const after = withFigures(CURVES.results.x, 0.97);
  delete after.fg.calls["response/2/gain"];
  // Condition 2's dropped figure placed gain on panel 0 y, an axis in dB
  // as the fallback's, so that its limit is written, but of another
  // quantity by its label: no axis of the fallback figure.
  after.fg.dp = {
    p: [[[0, "y", ["closed-loop gain", "dB", 0]]]],
    c: { "response/gain": [[0, [2]]] },
  };
  data.results.x = after;
  const dom = await load(specView("a", "response/gain@2", false, data));
  const root = viewOf(dom.window.document, "a");
  const [gain] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(gain.querySelectorAll("line.lim").length, 0);
  assert.equal(gain.querySelectorAll("rect.zonef").length, 0);
  const caption = figureTab(root).querySelector(
    "details.howread .fcap",
  ).textContent;
  assert.ok(
    caption.includes(
      "No limit of this line is drawn: this condition's figure does not place gain on these axes.",
    ),
    caption,
  );
});

test("a dropped figure whose own field place is absent explains why no limit is drawn", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  const after = withFigures(CURVES.results.x, 0.97);
  delete after.fg.calls["response/2/gain"];
  // Condition 2's dropped figure did not place `gain` at all (so `fl.at[2]`
  // is empty), while condition 0's kept fallback figure does place `gain`.
  after.lines = after.lines.map((l) =>
    l.l === "gain"
      ? {
          ...l,
          fl: {
            ...l.fl,
            at: l.fl.at.map((entry, idx) => (idx === 2 ? [] : entry)),
          },
        }
      : l,
  );
  data.results.x = after;
  const dom = await load(specView("a", "response/gain@2", false, data));
  const root = viewOf(dom.window.document, "a");
  const [gain] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(gain.querySelectorAll("line.lim").length, 0);
  assert.equal(gain.querySelectorAll("rect.zonef").length, 0);
  const caption = figureTab(root).querySelector(
    "details.howread .fcap",
  ).textContent;
  assert.ok(
    caption.includes(
      "No limit of this line is drawn: this condition's figure does not place gain on these axes.",
    ),
    caption,
  );
});

test("a line that converts its field to dB gives no axis as the reason that its limit isn't drawn, on its own figure or a fallback", async () => {
  // gain held as amplitude_db(gain.gain), as results.rs writes it: the
  // field judged (`bf`) and converted (`bc`), and no limit on its figure
  // (no `fl`). Condition 0 shows its own figure; condition 2's was
  // dropped, so it shows a fallback.
  const caption = async (focus, converts) => {
    const data = JSON.parse(JSON.stringify(FIGURES));
    for (const [stage, k] of [
      ["s", 1],
      ["x", 0.97],
    ]) {
      const found = withFigures(CURVES.results[stage], k);
      delete found.fg.calls["response/2/gain"];
      found.lines = found.lines.map((l) => {
        if (l.l !== "gain") return l;
        const judged = { ...l, bf: ["gain", "gain"] };
        delete judged.fl;
        if (converts) judged.bc = 1;
        return judged;
      });
      data.results[stage] = found;
    }
    const dom = await load(specView("a", focus, false, data));
    const root = viewOf(dom.window.document, "a");
    const [gain] = figureTab(root).querySelectorAll("svg.plot");
    assert.equal(gain.querySelectorAll("line.lim").length, 0, focus);
    assert.equal(gain.querySelectorAll("rect.zonef").length, 0, focus);
    return figureTab(root).querySelector("details.howread .fcap").textContent;
  };
  for (const focus of ["response/gain@0", "response/gain@2"]) {
    const converted = await caption(focus, true);
    assert.ok(
      converted.includes("gain is the gain at the lowest frequency."),
      focus + ": " + converted,
    );
    assert.ok(
      !converted.includes("No limit of this line is drawn"),
      focus + ": " + converted,
    );
    // The same line judged as it is, its limit undrawn, still says why.
    const bare = await caption(focus, false);
    assert.ok(
      bare.includes("No limit of this line is drawn: this"),
      focus + ": " + bare,
    );
  }
});

test("a marker with an infinite explicit value keeps it in its label instead of falling back to coordinates", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  const after = withFigures(CURVES.results.x, 0.97);
  // Unplaced explicit-value markers carrying non-finite values serialized as
  // strings by `figures.rs` (including a keyed collection marker).
  after.fg.calls["response/1/gain"].f = [];
  after.fg.calls["response/1/gain"].p[0].m = [
    [1e3, 30, "outa 0.2%", "outputs.settling[1]", "inf", "s", "outa"],
    [1e4, 25, "floor", "floor", "\u2212inf", "V"],
  ];
  after.lines = after.lines.map((l) =>
    l.l === "gain"
      ? { ...l, fl: undefined, bf: ["gain", "outputs.settling[1]"], mk: "outa" }
      : l,
  );
  data.results.x = after;
  const dom = await load(specView("a", "response/gain@1", false, data));
  const root = viewOf(dom.window.document, "a");
  const desc = descriptionOf(figureTab(root).querySelector(".lv-figure"));
  assert.deepEqual(
    Array.from(desc.panels[0].markers, (m) => m.label),
    ["outa 0.2% inf s", "floor \u2212inf V"],
  );
});

// Extracts the embedded page JSON written by Rust (`html::render`) from a
// generated fixture HTML fragment (`tab_curve_fixtures.rs`).
function rustFixtureData(filename) {
  const html = fs.readFileSync(
    path.join(import.meta.dirname, filename),
    "utf8",
  );
  const matches = Array.from(
    html.matchAll(/<script type="application\/json">([\s\S]*?)<\/script>/g),
  );
  assert.ok(matches.length > 0, `no embedded JSON in ${filename}`);
  return JSON.parse(matches[matches.length - 1][1]);
}

// Returns the exact viewBox y coordinate on the first readout curve of `svg`
// at `vx`, or null if none spans `vx`.
function chosenCurveYAt(svg, vx) {
  const host = svg.closest && svg.closest(".lv-figure");
  const desc = host && descriptionOf(host);
  if (desc) {
    const plots = Array.from(host.querySelectorAll("svg.plot"));
    const idx = plots.indexOf(svg);
    const panel = desc.panels[idx];
    if (panel) {
      const first = (panel.series || []).find(
        (s) => s.role === "chosen" && s.readout && s.kind === "curve",
      );
      if (first && first.x && first.x.length) {
        const [, , w, h] = svg.getAttribute("viewBox").split(/\s+/).map(Number);
        const drawn = resolve(desc, rangeOf(host) || {}, w)[idx];
        const left = drawn.layout.left;
        const right = w - 12;
        const top = drawn.y.title ? 22 : 8;
        const bottom = h - (drawn.x.hide ? 6 : 30);
        const scale = (dom, log, a, b) => (v) => {
          const [lo, hi] = dom;
          const f = log
            ? (Math.log10(v) - Math.log10(lo)) /
              (Math.log10(hi) - Math.log10(lo))
            : (v - lo) / (hi - lo);
          return a + f * (b - a);
        };
        const X = scale(drawn.x.dom, drawn.x.log, left, right);
        const Y = scale(drawn.y.dom, drawn.y.log, bottom, top);
        const n = Math.min(first.x.length, first.y.length);
        for (let i = 1; i < n; i++) {
          const x0 = first.x[i - 1];
          const y0 = first.y[i - 1];
          const x1 = first.x[i];
          const y1 = first.y[i];
          if (
            typeof x0 !== "number" ||
            typeof y0 !== "number" ||
            typeof x1 !== "number" ||
            typeof y1 !== "number"
          )
            continue;
          const ax = X(x0);
          const ay = Y(y0);
          const bx = X(x1);
          const by = Y(y1);
          if (vx >= Math.min(ax, bx) - 1e-6 && vx <= Math.max(ax, bx) + 1e-6) {
            if (Math.abs(bx - ax) <= 1e-9) return ay;
            const u = Math.max(0, Math.min(1, (vx - ax) / (bx - ax)));
            return ay + (by - ay) * u;
          }
        }
      }
    }
  }
  for (const poly of svg.querySelectorAll("polyline.main")) {
    const pts = (poly.getAttribute("points") || "")
      .trim()
      .split(/\s+/)
      .filter(Boolean)
      .map((pair) => pair.split(",").map(Number));
    for (let i = 1; i < pts.length; i++) {
      const [ax, ay] = pts[i - 1];
      const [bx, by] = pts[i];
      if (
        vx >= Math.min(ax, bx) - 1 &&
        vx <= Math.max(ax, bx) + 1 &&
        bx !== ax
      ) {
        const u = Math.max(0, Math.min(1, (vx - ax) / (bx - ax)));
        return ay + (by - ay) * u;
      }
    }
    if (pts.length === 1) return pts[0][1];
  }
  return null;
}

// Dispatches a hover at SVG viewBox x `vx` (and optional `vy`; defaults to
// resting on the panel's chosen curve at `vx`, or `h / 2` if none) on `svg`
// and returns the active `.tip` text (or null when hidden).
async function hoverPlot(dom, root, svg, vx, vy = null) {
  const [, , w, h] = svg.getAttribute("viewBox").split(/\s+/).map(Number);
  svg.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: w,
    height: h,
    right: w,
    bottom: h,
  });
  const y = vy === null ? (chosenCurveYAt(svg, vx) ?? h / 2) : vy;
  svg.dispatchEvent(
    new dom.window.MouseEvent("mousemove", {
      bubbles: true,
      composed: true,
      clientX: vx,
      clientY: y,
    }),
  );
  await tick(dom);
  const tip = pane(root).querySelector(".tip");
  return tip && tip.style.display !== "none" ? tip.textContent : null;
}

test("Rust-encoded dotted map-of-messages, keyed curves, and sliced worst lines agree with their reports", async () => {
  const data = rustFixtureData("tab_curve_keyed_and_sliced.html");
  const midX = 76 + (470 - 76 - 12) / 2;

  // 1. Open compliance_outb@0 (after layout): outb curve is chosen (.main),
  // outa is quiet sibling (.cor), other stage (.oth) and other condition (.fam)
  // filter to outb alone (1 each), only outb low marker shows and matches the
  // after-layout report cell (300 mV), own limit <= 600 mV and collapsed
  // sibling highest >= 2.4 V show. Panel 2 (keyed on `linearity`, not
  // `outputs`) stays unkeyed (all 4 curves .main).
  const dom = await load(specView("a", "range/compliance_outb@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const [comp, dnlPlot, linCurvePlot] =
    figureTab(root).querySelectorAll("svg.plot");
  assert.equal(comp.querySelectorAll("polyline.main").length, 1);
  assert.equal(comp.querySelectorAll("polyline.cor").length, 1);
  assert.equal(comp.querySelectorAll("polyline.oth").length, 1);
  assert.equal(comp.querySelectorAll("polyline.fam").length, 1);
  assert.equal(comp.querySelectorAll("circle.mk").length, 1);
  const outbLineX = data.results.x.lines.find((l) => l.l === "compliance_outb");
  assert.equal(outbLineX.c[0].t, "300");
  assert.ok(
    texts(comp, "text.lab").includes("outb low 300 mV"),
    texts(comp, "text.lab").join("|"),
  );
  assert.deepEqual(texts(comp, "text.badt").sort(), [
    "highest ≥ 2.4 V",
    "limit ≤ 600 mV",
  ]);
  assert.equal(dnlPlot.querySelectorAll("circle.mk").length, 0);
  assert.equal(linCurvePlot.querySelectorAll("polyline.main").length, 4);
  assert.equal(linCurvePlot.querySelectorAll("polyline.cor").length, 0);

  // 2. Dropped condition 2 on compliance_outb keeps its limit from fg.dp and
  // filters faint curves to outb alone.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="2"]'));
  const [compDrop] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(compDrop.querySelectorAll("polyline.main").length, 0);
  assert.equal(compDrop.querySelectorAll("polyline.fam").length, 2);
  assert.equal(compDrop.querySelectorAll("line.lim:not(.sib)").length, 1);
  assert.ok(
    texts(compDrop, "text.badt").includes("limit ≤ 600 mV"),
    texts(compDrop, "text.badt").join("|"),
  );

  // 3. Open sliced worst(gain.linearity[1:]) line after layout: line data
  // carries collection `mc === "linearity"` in both stages; opens at worst
  // cond 0 where report cell has ek="2" and value 0.007; ring marks code 2 at
  // 0.007, panel 0 (keyed on `outputs`) stays unkeyed (both curves .main), and
  // panel 2 (keyed on `linearity`) highlights and reads out code 2 alone.
  await click(dom, cells(row(root, "range/dnl"))[0]);
  const [comp3, dnl3, lin3] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(comp3.querySelectorAll("polyline.main").length, 2);
  assert.equal(comp3.querySelectorAll("polyline.cor").length, 0);
  const dnlLineX = data.results.x.lines.find((l) => l.l === "dnl");
  const dnlLineS = data.results.s.lines.find((l) => l.l === "dnl");
  assert.equal(dnlLineX.mc, "linearity");
  assert.equal(dnlLineS.mc, "linearity");
  assert.equal(dnlLineX.c[0].ek, "2");
  assert.equal(dnlLineX.c[0].v, 0.007);
  const ring3 = dnl3.querySelectorAll("circle.mk.ring");
  assert.equal(ring3.length, 1);
  assert.ok(
    texts(dnl3, "text.lab").includes("code 2 0.007"),
    texts(dnl3, "text.lab").join("|"),
  );
  // Ring coordinate matches the plotted point for code 2 in the figure data.
  const host3 = figureTab(root).querySelector(".lv-figure");
  const desc3 = descriptionOf(host3);
  const dnlSeries3 = desc3.panels[1].series.find((s) => s.role === "chosen");
  const dnlMarker3 = desc3.panels[1].markers[0];
  assert.equal(dnlMarker3.x, 2);
  assert.equal(dnlMarker3.y, dnlLineX.c[0].v);
  assert.equal(dnlSeries3.y[1], dnlLineX.c[0].v);
  assert.ok(
    texts(dnl3, "text.badt").includes("limit ≤ 0.05"),
    texts(dnl3, "text.badt").join("|"),
  );
  // Panel 2 keyed curves: code 2 is chosen and read out; siblings are plain;
  // other condition and other stage filter to code 2 alone.
  const chosenNames = (desc, panelIndex) =>
    Array.from(
      desc.panels[panelIndex].series.filter((s) => s.role === "chosen"),
      (s) => s.name,
    );
  const readoutNames = (desc, panelIndex) =>
    Array.from(
      desc.panels[panelIndex].series.filter((s) => s.readout),
      (s) => s.name,
    );
  assert.equal(lin3.querySelectorAll("polyline.main").length, 1);
  assert.equal(lin3.querySelectorAll("polyline.cor").length, 3);
  assert.equal(lin3.querySelectorAll("polyline.fam").length, 1);
  assert.equal(lin3.querySelectorAll("polyline.oth").length, 1);
  assert.deepEqual(chosenNames(desc3, 2), ["code 2"]);
  assert.deepEqual(readoutNames(desc3, 2), ["code 2"]);
  assert.equal(await hoverPlot(dom, root, lin3, midX), "1: 0.007");

  // Condition 1 after layout: report cell has ek="3" and value 0.006; ring,
  // chosen series and hover readout follow code 3.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="1"]'));
  assert.equal(dnlLineX.c[1].ek, "3");
  assert.equal(dnlLineX.c[1].v, 0.006);
  const descCond1 = descriptionOf(figureTab(root).querySelector(".lv-figure"));
  assert.equal(descCond1.panels[1].markers[0].x, 3);
  assert.equal(descCond1.panels[1].markers[0].y, 0.006);
  const [, dnlCond1, linCond1] = figureTab(root).querySelectorAll("svg.plot");
  assert.ok(
    texts(dnlCond1, "text.lab").includes("code 3 0.006"),
    texts(dnlCond1, "text.lab").join("|"),
  );
  assert.equal(linCond1.querySelectorAll("polyline.main").length, 1);
  assert.equal(linCond1.querySelectorAll("polyline.cor").length, 3);
  assert.deepEqual(chosenNames(descCond1, 2), ["code 3"]);
  assert.deepEqual(readoutNames(descCond1, 2), ["code 3"]);
  assert.equal(await hoverPlot(dom, root, linCond1, midX), "1: 0.006");

  // Switch to before layout (stage s) while on cond 1: ek changes from "3" to
  // "2" (value 0.004); chosen series, ring and hover readout follow code 2.
  await click(dom, pane(root).querySelector('[data-set="stage"][data-v="s"]'));
  assert.equal(dnlLineS.c[1].ek, "2");
  assert.equal(dnlLineS.c[1].v, 0.004);
  const descSCond1 = descriptionOf(figureTab(root).querySelector(".lv-figure"));
  assert.equal(descSCond1.panels[1].markers[0].x, 2);
  assert.equal(descSCond1.panels[1].markers[0].y, 0.004);
  const [, dnlSCond1, linSCond1] = figureTab(root).querySelectorAll("svg.plot");
  assert.ok(
    texts(dnlSCond1, "text.lab").includes("code 2 0.004"),
    texts(dnlSCond1, "text.lab").join("|"),
  );
  assert.equal(linSCond1.querySelectorAll("polyline.main").length, 1);
  assert.equal(linSCond1.querySelectorAll("polyline.cor").length, 3);
  assert.deepEqual(chosenNames(descSCond1, 2), ["code 2"]);
  assert.deepEqual(readoutNames(descSCond1, 2), ["code 2"]);
  assert.equal(await hoverPlot(dom, root, linSCond1, midX), "1: 0.004");

  // Condition 0 before layout: ek="1" and value 0.005 (differs from after
  // layout's ek="2" at cond 0); chosen series, ring and hover follow code 1.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="0"]'));
  assert.equal(dnlLineS.c[0].ek, "1");
  assert.equal(dnlLineS.c[0].v, 0.005);
  const descSCond0 = descriptionOf(figureTab(root).querySelector(".lv-figure"));
  assert.equal(descSCond0.panels[1].markers[0].x, 1);
  assert.equal(descSCond0.panels[1].markers[0].y, 0.005);
  const [, dnlS, linS] = figureTab(root).querySelectorAll("svg.plot");
  assert.ok(
    texts(dnlS, "text.lab").includes("code 1 0.005"),
    texts(dnlS, "text.lab").join("|"),
  );
  assert.equal(linS.querySelectorAll("polyline.main").length, 1);
  assert.equal(linS.querySelectorAll("polyline.cor").length, 3);
  assert.deepEqual(chosenNames(descSCond0, 2), ["code 1"]);
  assert.deepEqual(readoutNames(descSCond0, 2), ["code 1"]);
  assert.equal(await hoverPlot(dom, root, linS, midX), "1: 0.005");

  // Switching stage back to after layout at cond 0 moves ek from "1" to "2"
  // and moves chosen series and hover readout back to code 2 (0.007).
  await click(dom, pane(root).querySelector('[data-set="stage"][data-v="x"]'));
  const descXCond0 = descriptionOf(figureTab(root).querySelector(".lv-figure"));
  const [, , linXCond0] = figureTab(root).querySelectorAll("svg.plot");
  assert.deepEqual(chosenNames(descXCond0, 2), ["code 2"]);
  assert.deepEqual(readoutNames(descXCond0, 2), ["code 2"]);
  assert.equal(await hoverPlot(dom, root, linXCond0, midX), "1: 0.007");

  // Dropped condition 2 on dnl (ek="2") filters faint curves on panel 2 to
  // code 2 alone (1 per kept condition) with no missing-member note.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="2"]'));
  const descXDrop = descriptionOf(figureTab(root).querySelector(".lv-figure"));
  const [, , linXDrop] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(linXDrop.querySelectorAll("polyline.main").length, 0);
  assert.equal(linXDrop.querySelectorAll("polyline.fam").length, 2);
  assert.deepEqual(Array.from(descXDrop.notes), []);
  assert.equal(
    figureTab(root).querySelector(".cnote > p.dim").textContent,
    "No figure was kept for ff, 27 °C. Shown below: axes and reference lines of tt, 27 °C, with faint curves of tt; ss.",
  );
  assert.equal(figureTab(root).querySelector(".cnote details.about"), null);
});

test("unkeyed background curve first in a keyed panel does not steal hover readout from the judged member", async () => {
  const data = rustFixtureData("tab_curve_background_first.html");
  const dom = await load(specView("a", "range/compliance_outa@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const [svg] = figureTab(root).querySelectorAll("svg.plot");
  // Only outa is chosen (.main); background and outb stay quiet (.cor).
  assert.equal(svg.querySelectorAll("polyline.main").length, 1);
  assert.equal(svg.querySelectorAll("polyline.cor").length, 2);
  const host = figureTab(root).querySelector(".lv-figure");
  const readable = Array.from(
    descriptionOf(host).panels[0].series.filter((s) => s.readout),
    (s) => s.name,
  );
  assert.deepEqual(readable, ["outa"]);
  // Hovering at mid-plot (x = 1 V) reads outa (1 A/A), never background (0.5 A/A).
  const tip = await hoverPlot(dom, root, svg, 76 + (470 - 76 - 12) / 2);
  assert.equal(tip, "1 V: 1 A/A");
});

test("a keyed panel missing the judged member's curve leaves siblings quiet with no readout and a note", async () => {
  const data = rustFixtureData("tab_curve_missing_member.html");
  const dom = await load(specView("a", "range/compliance_outa@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  const [svg] = tab.querySelectorAll("svg.plot");
  // outb stays quiet (.cor); no curve is highlighted (.main) or read out;
  // outa's marker remains and the note under the figure says so explicitly.
  assert.equal(svg.querySelectorAll("polyline.main").length, 0);
  assert.equal(svg.querySelectorAll("polyline.cor").length, 1);
  assert.equal(svg.querySelectorAll("circle.mk").length, 1);
  assert.ok(
    texts(svg, "text.lab").includes("outa low 250 mV"),
    texts(svg, "text.lab").join("|"),
  );
  const host = tab.querySelector(".lv-figure");
  assert.deepEqual(
    Array.from(
      descriptionOf(host).panels[0].series.filter((s) => s.readout),
      (s) => s.name,
    ),
    [],
  );
  assert.equal(svg.querySelector(".ch"), null);
  const tipMissing = await hoverPlot(dom, root, svg, 76 + (470 - 76 - 12) / 2);
  assert.equal(tipMissing, null);
  assert.deepEqual(Array.from(descriptionOf(host).notes), [
    "The figure shows no curve for outa at the chosen condition and stage.",
  ]);
  assert.ok(
    texts(host, ":scope > .fcap").includes(
      "The figure shows no curve for outa at the chosen condition and stage.",
    ),
  );

  // Opening outb highlights and reads out outb with no missing-member note.
  await click(dom, cells(row(root, "range/compliance_outb"))[0]);
  const tabB = figureTab(root);
  const [svgB] = tabB.querySelectorAll("svg.plot");
  assert.equal(svgB.querySelectorAll("polyline.main").length, 1);
  assert.equal(svgB.querySelectorAll("polyline.cor").length, 0);
  const hostB = tabB.querySelector(".lv-figure");
  assert.deepEqual(Array.from(descriptionOf(hostB).notes), []);
  const tipB = await hoverPlot(dom, root, svgB, 76 + (470 - 76 - 12) / 2);
  assert.equal(tipB, "1 V: 0.9 A/A");
});

test("two collections sharing a key highlight and read out only the open line's collection", async () => {
  const data = rustFixtureData("tab_curve_two_collections.html");
  const dom = await load(specView("a", "range/compliance_outa@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  const midX = 76 + (470 - 76 - 12) / 2;

  // Open outputs.low for outa:
  // - Panel 0 (outputs): highlights outputs outa, dims outputs outb.
  // - Panel 1 (alt_outputs): left unkeyed for this line (both curves .main).
  // - Panel 2 (both collections): highlights only outputs outa (1 .main, 3 .cor).
  const [p0, p1, p2] = tab.querySelectorAll("svg.plot");
  assert.equal(p0.querySelectorAll("polyline.main").length, 1);
  assert.equal(p0.querySelectorAll("polyline.cor").length, 1);
  assert.equal(p1.querySelectorAll("polyline.main").length, 2);
  assert.equal(p1.querySelectorAll("polyline.cor").length, 0);
  assert.equal(p2.querySelectorAll("polyline.main").length, 1);
  assert.equal(p2.querySelectorAll("polyline.cor").length, 3);
  const descA = descriptionOf(tab.querySelector(".lv-figure"));
  assert.deepEqual(
    Array.from(
      descA.panels[0].series.filter((s) => s.readout),
      (s) => s.name,
    ),
    ["outputs outa"],
  );
  assert.deepEqual(
    Array.from(
      descA.panels[2].series.filter((s) => s.readout),
      (s) => s.name,
    ),
    ["shared outputs outa"],
  );
  assert.equal(await hoverPlot(dom, root, p0, midX), "1 V: 1 A/A");
  assert.equal(await hoverPlot(dom, root, p2, midX), "1 V: 1 A/A");

  // Open alt_outputs.low for outa:
  // - Panel 0 (outputs): left unkeyed for this line (both curves .main).
  // - Panel 1 (alt_outputs): highlights alt outa, dims alt outb.
  // - Panel 2 (both collections): highlights only alt outa (1 .main, 3 .cor).
  await click(dom, cells(row(root, "range/alt_outa"))[0]);
  const tabAlt = figureTab(root);
  const [q0, q1, q2] = tabAlt.querySelectorAll("svg.plot");
  assert.equal(q0.querySelectorAll("polyline.main").length, 2);
  assert.equal(q0.querySelectorAll("polyline.cor").length, 0);
  assert.equal(q1.querySelectorAll("polyline.main").length, 1);
  assert.equal(q1.querySelectorAll("polyline.cor").length, 1);
  assert.equal(q2.querySelectorAll("polyline.main").length, 1);
  assert.equal(q2.querySelectorAll("polyline.cor").length, 3);
  const descAlt = descriptionOf(tabAlt.querySelector(".lv-figure"));
  assert.deepEqual(
    Array.from(
      descAlt.panels[1].series.filter((s) => s.readout),
      (s) => s.name,
    ),
    ["alt outa"],
  );
  assert.deepEqual(
    Array.from(
      descAlt.panels[2].series.filter((s) => s.readout),
      (s) => s.name,
    ),
    ["shared alt outa"],
  );
  assert.equal(await hoverPlot(dom, root, q1, midX), "1 V: 0.6 A/A");
  assert.equal(await hoverPlot(dom, root, q2, midX), "1 V: 0.6 A/A");
});

test("when one of two keyed panels lacks the judged member, the note names that panel", async () => {
  const data = rustFixtureData("tab_curve_partial_missing_member.html");
  const midX = 76 + (470 - 76 - 12) / 2;

  // Open outa: panel 0 has outa (highlighted and read out); panel 1 ("output
  // current") lacks outa (no chosen curve, no readout); note names panel 1.
  const dom = await load(specView("a", "range/compliance_outa@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  const [p0, p1] = tab.querySelectorAll("svg.plot");
  assert.equal(p0.querySelectorAll("polyline.main").length, 1);
  assert.equal(p0.querySelectorAll("polyline.cor").length, 1);
  assert.equal(p1.querySelectorAll("polyline.main").length, 0);
  assert.equal(p1.querySelectorAll("polyline.cor").length, 1);
  const host = tab.querySelector(".lv-figure");
  const desc = descriptionOf(host);
  assert.deepEqual(
    Array.from(
      desc.panels[0].series.filter((s) => s.readout),
      (s) => s.name,
    ),
    ["outa"],
  );
  assert.deepEqual(
    Array.from(
      desc.panels[1].series.filter((s) => s.readout),
      (s) => s.name,
    ),
    [],
  );
  assert.equal(p1.querySelector(".ch"), null);
  assert.equal(await hoverPlot(dom, root, p0, midX), "1 V: 1 A/A");
  assert.equal(await hoverPlot(dom, root, p1, midX), null);
  const expectedNote =
    "The output current panel shows no curve for outa at the chosen condition and stage.";
  assert.deepEqual(Array.from(desc.notes), [expectedNote]);
  assert.ok(texts(host, ":scope > .fcap").includes(expectedNote));

  // Open outb: both keyed panels have outb, so both highlight and read out with
  // no missing-member note.
  await click(dom, cells(row(root, "range/compliance_outb"))[0]);
  const tabB = figureTab(root);
  const [b0, b1] = tabB.querySelectorAll("svg.plot");
  assert.equal(b0.querySelectorAll("polyline.main").length, 1);
  assert.equal(b0.querySelectorAll("polyline.cor").length, 1);
  assert.equal(b1.querySelectorAll("polyline.main").length, 1);
  assert.equal(b1.querySelectorAll("polyline.cor").length, 0);
  const hostB = tabB.querySelector(".lv-figure");
  assert.deepEqual(Array.from(descriptionOf(hostB).notes), []);
  assert.equal(await hoverPlot(dom, root, b0, midX), "1 V: 0.9 A/A");
  assert.equal(await hoverPlot(dom, root, b1, midX), "1 V: 100 µA");

  // Open outc: neither keyed panel has outc, so the note applies to the whole
  // figure.
  await click(dom, cells(row(root, "range/compliance_outc"))[0]);
  const tabC = figureTab(root);
  const [c0, c1] = tabC.querySelectorAll("svg.plot");
  assert.equal(c0.querySelectorAll("polyline.main").length, 0);
  assert.equal(c1.querySelectorAll("polyline.main").length, 0);
  assert.equal(await hoverPlot(dom, root, c0, midX), null);
  assert.equal(await hoverPlot(dom, root, c1, midX), null);
  const hostC = tabC.querySelector(".lv-figure");
  assert.deepEqual(Array.from(descriptionOf(hostC).notes), [
    "The figure shows no curve for outc at the chosen condition and stage.",
  ]);
});

test("when several keyed panels lack the judged member, the note lists them", async () => {
  const data = rustFixtureData("tab_curve_multi_missing_member.html");
  const midX = 76 + (470 - 76 - 12) / 2;

  const dom = await load(specView("a", "range/compliance_outa@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  const [p0, p1, p2] = tab.querySelectorAll("svg.plot");
  assert.equal(p0.querySelectorAll("polyline.main").length, 1);
  assert.equal(p0.querySelectorAll("polyline.cor").length, 1);
  assert.equal(p1.querySelectorAll("polyline.main").length, 0);
  assert.equal(p1.querySelectorAll("polyline.cor").length, 1);
  assert.equal(p2.querySelectorAll("polyline.main").length, 0);
  assert.equal(p2.querySelectorAll("polyline.cor").length, 1);
  assert.equal(await hoverPlot(dom, root, p0, midX), "1 V: 1 A/A");
  assert.equal(await hoverPlot(dom, root, p1, midX), null);
  assert.equal(await hoverPlot(dom, root, p2, midX), null);
  const host = tab.querySelector(".lv-figure");
  const expectedNote =
    "These panels show no curve for outa at the chosen condition and stage: output current; output power.";
  assert.deepEqual(Array.from(descriptionOf(host).notes), [expectedNote]);
  assert.ok(texts(host, ":scope > .fcap").includes(expectedNote));
});

test("Rust-encoded shared-stride curves merge marker pins in order and read out accurately at the marker", async () => {
  const data = rustFixtureData("tab_curve_stride_pins.html");
  // One shared 120-point linear axis, one shared 120-point log axis, and one
  // 3-point discrete axis across both conditions in each stage.
  assert.equal(data.results.s.fg.ax.length, 3);
  assert.equal(data.results.x.fg.ax.length, 3);

  const dom = await load(specView("a", "range/compliance_outa@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  const [p0, p1, p2] = tab.querySelectorAll("svg.plot");
  assert.equal(p0.querySelectorAll("polyline.main").length, 1);
  assert.equal(p0.querySelectorAll("polyline.cor").length, 1);
  assert.equal(p0.querySelectorAll("polyline.fam").length, 1);
  assert.equal(p0.querySelectorAll("polyline.oth").length, 1);
  assert.equal(p2.querySelectorAll("circle.sp.main").length, 3);

  const desc = descriptionOf(tab.querySelector(".lv-figure"));
  const interpAt = (series, mx, logX) => {
    const tx = (v) => (logX ? Math.log10(v) : v);
    for (let i = 0; i + 1 < series.x.length; i++) {
      const xa = series.x[i];
      const xb = series.x[i + 1];
      if (mx >= Math.min(xa, xb) && mx <= Math.max(xa, xb)) {
        const t = xa === xb ? 0 : (tx(mx) - tx(xa)) / (tx(xb) - tx(xa));
        return series.y[i] + t * (series.y[i + 1] - series.y[i]);
      }
    }
    return null;
  };
  const strictlyAscending = (xs) =>
    xs.every((v, i) => i === 0 || xs[i - 1] < v);

  // Panel 0 (linear keyed curves): chosen, sibling, faint, and dashed all
  // merge extras past the 120-point shared grid, stay strictly ordered, carry
  // only their own member's marker pins (not sibling members'), and pass
  // through the compliance marker at full double precision (<= 1e-12 of span).
  for (const s of desc.panels[0].series) {
    assert.equal(s.x.length, s.y.length);
    assert.ok(s.x.length > 120, `${s.role} ${s.name}: ${s.x.length}`);
    assert.ok(
      strictlyAscending(s.x),
      `${s.role} ${s.name} not strictly ascending`,
    );
  }
  // Keyed marker filtering: condition 0 has one marker per member (`outa low`
  // and `outb low`), so each keyed curve carries at most 2 extra points (its
  // own two bracketing samples), never its sibling's.
  const rawPanel0 = data.results.x.fg.calls["range/0/gain"].p[0];
  for (const rawCurve of rawPanel0.c) {
    const extrasTag = rawCurve[rawCurve.length - 1];
    assert.ok(Array.isArray(extrasTag), `expected extras on ${rawCurve[0]}`);
    const extraBytes = Buffer.from(extrasTag[0], "base64").length;
    assert.ok(
      extraBytes === 18 || extraBytes === 36,
      `${rawCurve[0]} should pin only its own marker (1-2 pts = 18-36 B), got ${extraBytes} B`,
    );
  }
  const chosen0 = desc.panels[0].series.find((s) => s.role === "chosen");
  const mk0 = desc.panels[0].markers[0];
  const yAtMk0 = interpAt(chosen0, mk0.x, false);
  const span0 = Math.max(...chosen0.y) - Math.min(...chosen0.y);
  assert.ok(
    Math.abs(yAtMk0 - mk0.y) / span0 <= 1e-12,
    `panel 0 marker err=${Math.abs(yAtMk0 - mk0.y) / span0}`,
  );

  // Hover readout at the marker's screen x snaps to a merged pin right beside
  // the marker, reading within 0.015 A/A of 0.78 A/A (never jumping to a
  // distant stride sample).
  const mkCircle0 = p0.querySelector("circle.mk");
  assert.ok(mkCircle0);
  const tip0 = await hoverPlot(
    dom,
    root,
    p0,
    Number(mkCircle0.getAttribute("cx")),
  );
  assert.ok(tip0, "expected hover readout at marker");
  const readY = Number(tip0.split(":")[1].trim().split(/\s+/)[0]);
  assert.ok(
    Math.abs(readY - mk0.y) <= 0.015,
    `hover readout at marker: ${tip0} (marker y=${mk0.y})`,
  );

  // Panel 1 (logarithmic Bode curve): extras merged in ascending log order,
  // passing through the unity-gain marker at full double precision (<= 1e-12).
  for (const s of desc.panels[1].series) {
    assert.equal(s.x.length, s.y.length);
    assert.ok(s.x.length > 120, `panel 1 ${s.role}: ${s.x.length}`);
    assert.ok(
      strictlyAscending(s.x),
      `panel 1 ${s.role} not strictly ascending`,
    );
  }
  const chosen1 = desc.panels[1].series.find((s) => s.role === "chosen");
  const mk1 = desc.panels[1].markers[0];
  const yAtMk1 = interpAt(chosen1, mk1.x, true);
  const span1 = Math.max(...chosen1.y) - Math.min(...chosen1.y);
  assert.ok(
    Math.abs(yAtMk1 - mk1.y) / span1 <= 1e-12,
    `panel 1 marker err=${Math.abs(yAtMk1 - mk1.y) / span1}`,
  );
  const mkCircle1 = p1.querySelector("circle.mk");
  assert.ok(mkCircle1);
  const tip1 = await hoverPlot(
    dom,
    root,
    p1,
    Number(mkCircle1.getAttribute("cx")),
  );
  assert.ok(tip1 && tip1.includes("dB"), `panel 1 hover: ${tip1}`);

  // Panel 2 (discrete points): decoded unchanged with 3 points.
  const pts2 = desc.panels[2].series.find((s) => s.role === "chosen");
  assert.equal(pts2.kind, "points");
  assert.deepEqual(Array.from(pts2.x), [1, 2, 3]);
});

test("bare indexed, map-keyed, and each({...}) map-then-index lines draw limits, markers, and keyed curves", async () => {
  const data = rustFixtureData("tab_curve_indexed_members.html");
  const midX = 76 + (470 - 76 - 12) / 2;

  // 1. Bare indexed member `gain.linearity[0]` on discrete points panel 1 and
  // keyed curves panel 2: draws own limit on panel 1 y, rings only code 0's
  // marker, highlights code 0 on panel 2, and leaves panel 0 unkeyed.
  const dom = await load(specView("a", "range/code0_error@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const tab0 = figureTab(root);
  const [a0, a1, a2] = tab0.querySelectorAll("svg.plot");
  const desc0 = descriptionOf(tab0.querySelector(".lv-figure"));
  assert.equal(a0.querySelectorAll("polyline.main").length, 2);
  assert.equal(a0.querySelectorAll("polyline.cor").length, 0);
  assert.deepEqual(
    Array.from(
      desc0.panels[1].lines.filter((l) => l.role === "limit"),
      (l) => [l.axis, l.at, l.label, l.forbidden, l.below],
    ),
    [["y", 0.05, "limit ≤ 0.05", "upper", false]],
  );
  assert.deepEqual(
    Array.from(desc0.panels[1].markers, (m) => [m.label, !!m.ring]),
    [["code 0 0.015", true]],
  );
  assert.equal(a1.querySelectorAll("circle.mk.ring").length, 1);
  assert.equal(a2.querySelectorAll("polyline.main").length, 1);
  assert.equal(a2.querySelectorAll("polyline.cor").length, 2);
  assert.equal(a2.querySelectorAll("polyline.fam").length, 1);
  assert.equal(a2.querySelectorAll("polyline.oth").length, 1);
  assert.deepEqual(
    Array.from(
      desc0.panels[2].series.filter((s) => s.readout),
      (s) => s.name,
    ),
    ["code 0"],
  );
  assert.equal(desc0.caption.text, "Step settling and code errors.");

  // 2. Bare map-keyed member `gain.outputs["outa"].low`: draws own limit on
  // panel 0 y, shows only outa's low marker, highlights outa curve and reads
  // out outa on hover.
  await click(dom, cells(row(root, "range/outa_low"))[0]);
  const tabLow = figureTab(root);
  const [l0] = tabLow.querySelectorAll("svg.plot");
  const descLow = descriptionOf(tabLow.querySelector(".lv-figure"));
  assert.deepEqual(
    Array.from(
      descLow.panels[0].lines.filter((l) => l.role === "limit"),
      (l) => [l.axis, l.at, l.forbidden],
    ),
    [["y", 0.6, "upper"]],
  );
  assert.deepEqual(
    Array.from(descLow.panels[0].markers, (m) => m.label),
    ["outa low 300 mV"],
  );
  assert.equal(l0.querySelectorAll("polyline.main").length, 1);
  assert.equal(l0.querySelectorAll("polyline.cor").length, 1);
  assert.equal(l0.querySelectorAll("polyline.fam").length, 1);
  assert.equal(l0.querySelectorAll("polyline.oth").length, 1);
  assert.equal(await hoverPlot(dom, root, l0, midX), "50 ns: 1 V");
  assert.equal(descLow.caption.text, "Step settling and code errors.");

  // 3. `each({...})` over map-key-then-index `outputs["outa"].settling[1]`:
  // draws own limit at 80 ns on panel 0 x, collapses sibling `settling_fine_outb`
  // into own (no duplicate sibling at 80 ns), shows only outa's 0.2% marker,
  // and highlights outa's curve.
  await click(dom, cells(row(root, "range/settling_fine_outa"))[0]);
  const tabFine = figureTab(root);
  const [f0] = tabFine.querySelectorAll("svg.plot");
  const descFine = descriptionOf(tabFine.querySelector(".lv-figure"));
  assert.deepEqual(
    Array.from(
      descFine.panels[0].lines.filter((l) => l.role === "limit"),
      (l) => [l.axis, l.at, l.forbidden],
    ),
    [["x", 80, "upper"]],
  );
  assert.equal(
    descFine.panels[0].lines.filter((l) => l.role === "sibling" && l.at === 80)
      .length,
    0,
  );
  assert.deepEqual(
    Array.from(descFine.panels[0].markers, (m) => m.label),
    ["outa 0.2% 39 ns"],
  );
  assert.equal(f0.querySelectorAll("polyline.main").length, 1);
  assert.equal(f0.querySelectorAll("polyline.cor").length, 1);
  assert.equal(await hoverPlot(dom, root, f0, midX), "50 ns: 1 V");
  assert.equal(descFine.caption.text, "Step settling and code errors.");

  // 4. `each({...})` dict whose entries target different placed fields
  // (`outputs.settling[0]` vs `outputs.settling[1]`): each entry gets its own
  // limit and judged member, and they do not collapse into one sibling.
  await click(dom, cells(row(root, "range/mixed_places_a"))[0]);
  const tabMixA = figureTab(root);
  const descMixA = descriptionOf(tabMixA.querySelector(".lv-figure"));
  assert.deepEqual(
    Array.from(
      descMixA.panels[0].lines.filter((l) => l.role === "limit"),
      (l) => [l.axis, l.at],
    ),
    [["x", 50]],
  );
  assert.ok(
    descMixA.panels[0].lines.some(
      (l) => l.role === "sibling" && l.label === "mixed_places_b ≤ 50 ns",
    ),
    JSON.stringify(descMixA.panels[0].lines),
  );
  assert.deepEqual(
    Array.from(descMixA.panels[0].markers, (m) => m.label),
    ["outa 1% 18 ns"],
  );
  await click(dom, cells(row(root, "range/mixed_places_b"))[0]);
  const tabMixB = figureTab(root);
  const [mb0] = tabMixB.querySelectorAll("svg.plot");
  const descMixB = descriptionOf(tabMixB.querySelector(".lv-figure"));
  assert.deepEqual(
    Array.from(descMixB.panels[0].markers, (m) => m.label),
    ["outb 0.2% 52 ns"],
  );
  assert.equal(await hoverPlot(dom, root, mb0, midX), "50 ns: 800 mV");

  // 5. `each({...})` dict mixing a resolving entry and an `abs(...)` entry:
  // the resolving entry draws its limit; the expression entry draws none and
  // says why in the caption.
  await click(dom, cells(row(root, "range/partial_expr_ok"))[0]);
  const descPartOk = descriptionOf(figureTab(root).querySelector(".lv-figure"));
  assert.deepEqual(
    Array.from(
      descPartOk.panels[0].lines.filter((l) => l.role === "limit"),
      (l) => [l.axis, l.at],
    ),
    [["x", 40]],
  );
  await click(dom, cells(row(root, "range/partial_expr_expr"))[0]);
  const descPartExpr = descriptionOf(
    figureTab(root).querySelector(".lv-figure"),
  );
  assert.equal(
    descPartExpr.panels
      .flatMap((p) => p.lines)
      .filter((l) => l.role === "limit").length,
    0,
  );
  assert.match(
    descPartExpr.caption.text,
    /No limit of this line is drawn: it judges abs\(gain\.outputs\["outb"\]\.settling\[0\]\), not one field that the figure places\./,
  );

  // 6. Bare `abs(...)` and negative index stay without a limit and say so
  // truthfully; an unwrapped unmeasured `each({...})` placeholder encodes no
  // `bf`, `mk`, or `fl`.
  for (const [key, pattern] of [
    [
      "range/abs_code0",
      /No limit of this line is drawn: it judges abs\(gain\.linearity\[0\]\), not one field that the figure places\./,
    ],
    [
      "range/last_code",
      /No limit of this line is drawn: it judges gain\.linearity\[-1\], not one field that the figure places\./,
    ],
  ]) {
    await click(dom, cells(row(root, key))[0]);
    const descNone = descriptionOf(figureTab(root).querySelector(".lv-figure"));
    assert.equal(
      descNone.panels.flatMap((p) => p.lines).filter((l) => l.role === "limit")
        .length,
      0,
      key,
    );
    assert.match(descNone.caption.text, pattern, key);
  }
  const unmeasured = data.results.x.lines.find((l) => l.l === "unmeasured_{}");
  assert.ok(unmeasured);
  assert.equal(unmeasured.bf, undefined);
  assert.equal(unmeasured.mk, undefined);
  assert.equal(unmeasured.fl, undefined);
});

test("figures in Curve, Across conditions and Samples tabs fill their container width with no 480 px cap and readable caption measure", async () => {
  // No 480 px cap remains on figure titles, plot wrappers, SVGs, or Samples'
  // member bar, while caption/note prose is capped to a readable measure and
  // print lets SVGs scale proportionally to their column.
  assert.ok(
    !STYLE.includes("max-width:480px") && !STYLE.includes("max-width: 480px"),
  );
  assert.match(STYLE, /\.lv-figure\s+\.fcap\s*\{[^}]*max-width:/);
  assert.match(
    STYLE,
    /@media\s+print\s*\{[^}]*svg\.plot\s*\{[^}]*height:\s*auto/,
  );

  const dom = await load(specView("a", "response/gain@1", false, FIGURES), "", {
    observers: true,
  });
  const root = viewOf(dom.window.document, "a");
  const resizeTo = async (host, width) => {
    Object.defineProperty(host, "clientWidth", {
      configurable: true,
      get: () => width,
    });
    for (const observer of dom.window.resizeObservers)
      if (observer.targets.includes(host))
        observer.cb([{ target: host, contentRect: { width, height: 210 } }]);
    await tick(dom);
  };

  // 1. Curve tab (type figure): below WIDTH (420 px) panels keep the 470-unit
  // drawing with no `height` attribute so CSS scales them proportionally; above
  // WIDTH (1180 px) they lay out at container width with grown heights while
  // keeping marker radii unchanged and hover readout working.
  const figHost = figureTab(root).querySelector(".lv-figure");
  await resizeTo(figHost, 420);
  const narrowPlots = Array.from(figHost.querySelectorAll("svg.plot"));
  assert.deepEqual(
    narrowPlots.map((s) => [
      s.getAttribute("viewBox"),
      s.getAttribute("height"),
    ]),
    [
      ["0 0 470 118", null],
      ["0 0 470 142", null],
    ],
  );
  const narrowRadius = narrowPlots[0]
    .querySelector("circle.mk")
    .getAttribute("r");
  await resizeTo(figHost, 1180);
  const widePlots = Array.from(figHost.querySelectorAll("svg.plot"));
  assert.deepEqual(
    widePlots.map((s) => s.getAttribute("viewBox")),
    [
      `0 0 1180 ${panelHeight(118, 1180)}`,
      `0 0 1180 ${panelHeight(142, 1180)}`,
    ],
  );
  assert.equal(
    widePlots[0].querySelector("circle.mk").getAttribute("r"),
    narrowRadius,
  );
  const tip = await hoverPlot(dom, root, widePlots[0], 1168);
  assert.ok(tip && tip.startsWith("100 kHz:"), String(tip));

  // 2. Curve tab (saved vectors): panels resize to the container width and grow
  // their heights through the same panelHeight rule.
  await click(
    dom,
    figureTab(root).querySelector('[data-set="cview"][data-v="vectors"]'),
  );
  const vecHost = figureTab(root).querySelector(".lv-figure");
  await resizeTo(vecHost, 1120);
  assert.deepEqual(
    Array.from(vecHost.querySelectorAll("svg.plot")).map((s) =>
      s.getAttribute("viewBox"),
    ),
    [
      `0 0 1120 ${panelHeight(118, 1120)}`,
      `0 0 1120 ${panelHeight(142, 1120)}`,
    ],
  );

  // 3. Across conditions tab: grid plot grows as a single panel and clicking a
  // point still selects its condition; list-of-rows plot keeps its fixed height.
  await click(
    dom,
    pane(root).querySelector('[data-set="tab"][data-v="across"]'),
  );
  const acrossHost = pane(root).querySelector(".pane .lv-figure");
  await resizeTo(acrossHost, 1150);
  const acrossSvg = acrossHost.querySelector("svg.plot");
  assert.equal(
    acrossSvg.getAttribute("viewBox"),
    `0 0 1150 ${panelHeight(210, 1150)}`,
  );
  await click(dom, acrossSvg.querySelector('circle.pt[data-cond="2"]'));
  assert.equal(pane(root).querySelector(".cgrid td.pick").dataset.cond, "2");

  // Across-conditions list of rows keeps its content-sized height when widened.
  await click(dom, cells(row(root, "sweep/level"))[1]);
  await click(
    dom,
    pane(root).querySelector('[data-set="tab"][data-v="across"]'),
  );
  const listHost = pane(root).querySelector(".pane .lv-figure");
  const listBaseH = Number(
    listHost.querySelector("svg.plot").getAttribute("viewBox").split(/\s+/)[3],
  );
  assert.equal(listBaseH, 24 + 3 * 16 + 30);
  await resizeTo(listHost, 1400);
  assert.equal(
    listHost.querySelector("svg.plot").getAttribute("viewBox"),
    `0 0 1400 ${listBaseH}`,
  );

  // 4. Samples tab: histogram grows with container width.
  await click(dom, cells(row(root, "mismatch/spread"))[1]);
  const sampleHost = pane(root).querySelector(".pane .lv-figure");
  await resizeTo(sampleHost, 1090);
  assert.equal(
    sampleHost.querySelector("svg.plot").getAttribute("viewBox"),
    `0 0 1090 ${panelHeight(210, 1090)}`,
  );
});

test("collapsedLabel strips {} placeholders and cleans adjacent separators cleanly", () => {
  const cases = [
    ["{}", "linearity", "linearity"],
    ["{}_{}", "linearity", "linearity"],
    ["_{}_", "linearity", "linearity"],
    ["--{}--", "linearity", "linearity"],
    ["step_settling_0p2pct_{}", "settling", "step_settling_0p2pct"],
    ["highest_{}", "highest", "highest"],
    ["budget_code{}", "budget", "budget_code"],
    ["{}_recovery_max", "recovery", "recovery_max"],
    ["{}-recovery", "recovery", "recovery"],
    ["{}.recovery", "recovery", "recovery"],
    ["{}/recovery", "recovery", "recovery"],
    ["{}: recovery", "recovery", "recovery"],
    ["step_{}_settling", "settling", "step_settling"],
    ["step-{}-settling", "settling", "step-settling"],
    ["step.{}.settling", "settling", "step.settling"],
    ["step / {} / settling", "settling", "step / settling"],
    ["step {} settling", "settling", "step settling"],
    ["step_{}-settling", "settling", "step_settling"],
    ["gain[{}]", "gain", "gain"],
    ["gain ({})", "gain", "gain"],
    ["gain[{}]_max", "gain", "gain_max"],
    ["out_{}_{}_max", "out", "out_max"],
    ["{}_mid_{}", "mid", "mid"],
    ["a_{}_b_{}_c", "x", "a_b_c"],
    ["{} — gain", "gain", "gain"],
    ["{} – gain", "gain", "gain"],
    ["gain — {}", "gain", "gain"],
    ["gain, {}", "gain", "gain"],
    ["gain; {}", "gain", "gain"],
    ["gain <{}>", "gain", "gain"],
    ["gain {{}}", "gain", "gain"],
    ["gain ( — {} — )", "gain", "gain"],
    ["gain (v: {})", "gain", "gain (v)"],
    ["gain ({}, max)", "gain", "gain (max)"],
    ["gain (foo), {}", "gain", "gain (foo)"],
    ["a — b, c_{}", "gain", "a — b, c"],
    ["<tag>_{}", "gain", "<tag>"],
    [", {}; ", "field", "field"],
    ["plain_label", "field", "plain_label"],
    ["", "field", "field"],
    [null, "field", "field"],
  ];
  for (const [template, field, expected] of cases) {
    assert.equal(
      collapsedLabel(template, field),
      expected,
      `template=${JSON.stringify(template)}`,
    );
  }
});

test("collapsed each(...) sibling limits render without {} braces for start, middle and end templates", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  const fg = {
    ax: [f32([0, 100])],
    h: [
      {
        sx: 0,
        cap: "Transient step response.",
        f: [
          ["settling", 0, "x"],
          ["recovery", 0, "y"],
          ["step_mid", 0, "y"],
        ],
        a: [
          [
            ["time", "ns", 0],
            ["output", "V", 0],
          ],
        ],
      },
    ],
    calls: {
      "response/0/gain": {
        e: "",
        h: 0,
        p: [
          {
            c: [["outa", 0, "c", ...q16([0.5, 1.5])]],
            m: [],
            r: [],
          },
        ],
      },
    },
  };
  data.tests.response.c = data.tests.response.c.slice(0, 1);
  data.tests.response.e = {
    "step_settling_0p2pct_{}": {
      m: ["gain"],
      v: "each(gain.settling)",
      k: "at_most",
      claim: "at most 80 ns",
      h: "",
      rl: 0,
      lim: "≤ 80 ns",
      mb: [],
    },
    "{}_recovery_max": {
      m: ["gain"],
      v: "each(gain.recovery)",
      k: "at_most",
      claim: "at most 1.62 V",
      h: "",
      rl: 0,
      lim: "≤ 1.62 V",
      mb: [],
    },
    "step_{}_floor": {
      m: ["gain"],
      v: "each(gain.step_mid)",
      k: "at_least",
      claim: "at least 0.3 V",
      h: "",
      rl: 0,
      lim: "≥ 0.3 V",
      mb: [],
    },
  };
  const lines = ranked([
    ...["outa", "outb"].map((k) =>
      line("response", `step_settling_0p2pct_${k}`, [cell(50, null, 80)], {
        e: "step_settling_0p2pct_{}",
        u: "ns",
        du: "ns",
        bf: ["gain", "settling"],
        mk: k,
        fl: placedLimits("gain", "settling", [null], [80], 0, "x"),
      }),
    ),
    ...["outa", "outb"].map((k) =>
      line("response", `${k}_recovery_max`, [cell(1.2, null, 1.62)], {
        e: "{}_recovery_max",
        u: "V",
        du: "V",
        bf: ["gain", "recovery"],
        mk: k,
        fl: placedLimits("gain", "recovery", [null], [1.62], 0, "y"),
      }),
    ),
    ...["outa", "outb"].map((k) =>
      line("response", `step_${k}_floor`, [cell(0.6, 0.3, null)], {
        e: "step_{}_floor",
        u: "V",
        du: "V",
        bf: ["gain", "step_mid"],
        mk: k,
        fl: placedLimits("gain", "step_mid", [0.3], [null], 0, "y"),
      }),
    ),
  ]);
  data.results.s = { ...data.results.s, fg, lines };
  data.results.x = { ...data.results.x, fg, lines };

  const dom = await load(
    specView("a", "response/step_settling_0p2pct_outa@0", false, data),
  );
  const root = viewOf(dom.window.document, "a");
  const [plot] = figureTab(root).querySelectorAll("svg.plot");
  const labels = texts(plot, "text.badt").sort();
  assert.deepEqual(labels, [
    "limit ≤ 80 ns",
    "recovery_max ≤ 1.62 V",
    "step_floor ≥ 300 mV",
  ]);
  for (const label of labels) assert.ok(!label.includes("{}"), label);
});

test("colliding collapsed sibling labels for different fields on one panel disambiguate with the field name", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  const fg = {
    ax: [f32([0, 1])],
    h: [
      {
        sx: 0,
        cap: "Two panels with colliding collapsed sibling templates.",
        f: [
          ["own_field", 0, "x"],
          ["low_gain", 0, "y"],
          ["high_gain", 0, "y"],
          ["other_panel_gain", 1, "y"],
        ],
        a: [
          [
            ["in", "V", 0],
            ["out", "V", 0],
          ],
          [
            ["in", "V", 0],
            ["aux", "V", 0],
          ],
        ],
      },
    ],
    calls: {
      "response/0/gain": {
        e: "",
        h: 0,
        p: [
          { c: [["a", 0, "c", ...q16([0.2, 0.8])]], m: [], r: [] },
          { c: [["a", 0, "c", ...q16([0.2, 0.8])]], m: [], r: [] },
        ],
      },
    },
  };
  data.tests.response.c = data.tests.response.c.slice(0, 1);
  data.tests.response.e = {
    own_line: {
      m: ["gain"],
      v: "gain.own_field",
      k: "at_most",
      claim: "at most 0.5 V",
      h: "",
      rl: 0,
      lim: "≤ 0.5 V",
      mb: [],
    },
    "gain_{}": {
      m: ["gain"],
      v: "each(gain.low_gain)",
      k: "at_most",
      claim: "at most 1 V",
      h: "",
      rl: 0,
      lim: "≤ 1 V",
      mb: [],
    },
    "{}_gain": {
      m: ["gain"],
      v: "each(gain.high_gain)",
      k: "at_most",
      claim: "at most 1 V",
      h: "",
      rl: 0,
      lim: "≤ 1 V",
      mb: [],
    },
    "gain-{}": {
      m: ["gain"],
      v: "each(gain.other_panel_gain)",
      k: "at_most",
      claim: "at most 1 V",
      h: "",
      rl: 0,
      lim: "≤ 1 V",
      mb: [],
    },
  };
  const lines = ranked([
    line("response", "own_line", [cell(0.3, null, 0.5)], {
      e: "own_line",
      u: "V",
      du: "V",
      bf: ["gain", "own_field"],
      fl: placedLimits("gain", "own_field", [null], [0.5], 0, "x"),
    }),
    ...["a", "b"].map((k) =>
      line("response", `gain_${k}`, [cell(0.6, null, 1)], {
        e: "gain_{}",
        u: "V",
        du: "V",
        bf: ["gain", "low_gain"],
        mk: k,
        fl: placedLimits("gain", "low_gain", [null], [1], 0, "y"),
      }),
    ),
    ...["a", "b"].map((k) =>
      line("response", `${k}_gain`, [cell(0.6, null, 1)], {
        e: "{}_gain",
        u: "V",
        du: "V",
        bf: ["gain", "high_gain"],
        mk: k,
        fl: placedLimits("gain", "high_gain", [null], [1], 0, "y"),
      }),
    ),
    ...["a", "b"].map((k) =>
      line("response", `gain-${k}`, [cell(0.6, null, 1)], {
        e: "gain-{}",
        u: "V",
        du: "V",
        bf: ["gain", "other_panel_gain"],
        mk: k,
        fl: placedLimits("gain", "other_panel_gain", [null], [1], 1, "y"),
      }),
    ),
  ]);
  data.results.s = { ...data.results.s, fg, lines };
  data.results.x = { ...data.results.x, fg, lines };

  const dom = await load(specView("a", "response/own_line@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const [p0, p1] = figureTab(root).querySelectorAll("svg.plot");
  // Panel 0: colliding `gain_{}` and `{}_gain` for different fields disambiguate.
  assert.deepEqual(texts(p0, "text.badt").sort(), [
    "gain (high_gain) ≤ 1 V",
    "gain (low_gain) ≤ 1 V",
    "limit ≤ 500 mV",
  ]);
  // Panel 1: single collapsed sibling with no collision on its panel stays plain.
  assert.deepEqual(texts(p1, "text.badt"), ["gain ≤ 1 V"]);
});

test("Rust-encoded opening ranges, off-panel own limits, condition changes, and multi-collection curves work end to end", async () => {
  const data = rustFixtureData("tab_curve_open_range.html");

  // 1. Open `range/output@0`: opens on shared open_x [0, 5] and panel 0 open_y
  // [-20 mV, 30 mV]; own limit >= 5 mV is visible on panel 0; bottom edge of
  // panel 0 is torn; right edge is torn on both panels with x note once on panel 1.
  const dom = await load(specView("a", "range/output@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  const host = tab.querySelector(".lv-figure");
  const [p0, p1] = tab.querySelectorAll("svg.plot");
  const chip = host.querySelector("button.zchip");
  assert.ok(chip);
  assert.equal(chip.textContent, "Zoomed in · show all");
  assert.ok(texts(p0, "text.badt").includes("limit ≥ 5 mV"));
  assert.deepEqual(
    [...p0.querySelectorAll("path.torn")]
      .map((p) => p.getAttribute("data-edge"))
      .sort(),
    ["bottom", "right"],
  );
  assert.deepEqual(
    [...p1.querySelectorAll("path.torn")].map((p) =>
      p.getAttribute("data-edge"),
    ),
    ["right"],
  );
  assert.deepEqual(
    [...p0.querySelectorAll("text.torn-note")].map((t) => t.textContent),
    ["↓ continues to −930 mV"],
  );
  assert.deepEqual(
    [...p1.querySelectorAll("text.torn-note")].map((t) => t.textContent),
    ["continues to 600 ns →"],
  );

  // Condition change while opened follows cond 1's wider opening ranges.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="1"]'));
  assert.deepEqual(Array.from(host.ledareFigure.range.x), [0, 8]);
  const [y0, y1] = Array.from(host.ledareFigure.range.panels[0].y);
  assert.ok(Math.abs(y0 - -0.025) < 1e-9 && Math.abs(y1 - 0.04) < 1e-9);

  // Click show all: whole range, zero tears; switching condition stays whole.
  await click(dom, host.querySelector("button.zchip"));
  assert.equal(Object.keys(host.ledareFigure.range).length, 0);
  assert.equal(
    host.querySelector("button.zchip").textContent,
    "Whole range · zoom to reading",
  );
  assert.equal(tab.querySelectorAll("path.torn").length, 0);
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="0"]'));
  assert.equal(Object.keys(host.ledareFigure.range).length, 0);
  assert.equal(
    host.querySelector("button.zchip").textContent,
    "Whole range · zoom to reading",
  );

  // 2. Open `range/settle_outa@0`: own limit <= 500 ns lies beyond open_x [0, 5],
  // so the shared-x right edge note on panel 1 names it.
  await click(dom, cells(row(root, "range/settle_outa"))[0]);
  const [, sp1] = figureTab(root).querySelectorAll("svg.plot");
  assert.deepEqual(
    [...sp1.querySelectorAll("text.torn-note")].map((t) => t.textContent),
    ["continues to 600 ns, limit ≤ 500 ns →"],
  );

  // 3. Multi-collection curves on panel 1: one curve per node serves both
  // `outputs` (`out_low_outa`) and `alt_outputs` (`alt_high_outa`), highlighting
  // outa (.main) and keeping outb quiet (.cor) in both lines.
  await click(dom, cells(row(root, "range/out_low_outa"))[0]);
  const [, lowP1] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(lowP1.querySelectorAll("polyline.main").length, 1);
  assert.equal(lowP1.querySelectorAll("polyline.cor").length, 1);

  await click(dom, cells(row(root, "range/alt_high_outa"))[0]);
  const [, altP1] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(altP1.querySelectorAll("polyline.main").length, 1);
  assert.equal(altP1.querySelectorAll("polyline.cor").length, 1);
});

test("fallback figure for a budget-dropped condition opens on whole range with no chip or tears", async () => {
  const data = JSON.parse(
    JSON.stringify(rustFixtureData("tab_curve_open_range.html")),
  );
  // Drop cond 1's figure from the page while keeping cond 0's (which has ox/oy).
  delete data.results.s.fg.calls["range/1/gain"];
  if (data.results.x) delete data.results.x.fg.calls["range/1/gain"];
  // Opening directly on dropped cond 1 shows whole range, no chip, no tears.
  const dom = await load(specView("a", "range/output@1", false, data));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  const host = tab.querySelector(".lv-figure");
  assert.equal(Object.keys(host.ledareFigure.range).length, 0);
  assert.equal(host.querySelector("button.zchip"), null);
  assert.equal(tab.querySelectorAll("path.torn").length, 0);

  // Switching to kept cond 0 opens zoomed with chip, and switching back to
  // dropped cond 1 returns to whole range with no chip or tears.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="0"]'));
  assert.ok(host.querySelector("button.zchip"));
  assert.ok(tab.querySelectorAll("path.torn").length > 0);
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="1"]'));
  assert.equal(Object.keys(host.ledareFigure.range).length, 0);
  assert.equal(host.querySelector("button.zchip"), null);
  assert.equal(tab.querySelectorAll("path.torn").length, 0);
});

test("shared_x open_x ignores mismatched x units across panels without converting", async () => {
  const data = JSON.parse(
    JSON.stringify(rustFixtureData("tab_curve_open_range.html")),
  );
  // Change panel 1's x unit from ns to us (prefix-convertible but different unit)
  // and drop panel 0's open_y so only shared open_x could zoom.
  data.results.s.fg.h[0].a[1][0] = ["time", "us", 0];
  delete data.results.s.fg.calls["range/0/gain"].p[0].oy;
  const dom = await load(specView("a", "range/output@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const host = figureTab(root).querySelector(".lv-figure");
  assert.equal(Object.keys(host.ledareFigure.range).length, 0);
  assert.equal(host.querySelector("button.zchip"), null);
});

test("panel opening range stays active on lines where only a sibling limit lies beyond it", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  // Add a panel 1 opening range [0, 1.5 V] enclosing all curves (<= 1.0 V) and
  // push the `high` limit to 16.5 V so on `response/gain` it is a sibling
  // limit beyond open_y and on `response/high` it is the line's own limit.
  for (const stage of [data.results.s, data.results.x]) {
    for (const call of Object.values(stage.fg.calls)) {
      if (call.p && call.p[1]) {
        call.p[1].c = [["high", 0, ...q16([0, 0.2, 0.4, 0.6, 0.8, 1.0])]];
        call.p[1].m = [[1000, 1.0, "high", "high"]];
        call.p[1].oy = [0, 1.5];
      }
    }
    for (const l of stage.lines) {
      if (l.l === "high" && l.fl) {
        l.fl = placedLimits(
          "gain",
          "high",
          [null, null, null, null],
          [16.5, 16.5, 16.5, null],
          1,
          "y",
        );
      }
    }
  }

  // On `response/gain@1`, `high <= 16.5 V` is a sibling limit beyond open_y:
  // panel 1 opens zoomed on [0, 1.5] with the chip and no torn edge, and
  // clicking "show all" reveals the sibling limit.
  const dom = await load(specView("a", "response/gain@1", false, data));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  const host = tab.querySelector(".lv-figure");
  const [, highPlot] = tab.querySelectorAll("svg.plot");
  assert.deepEqual(Array.from(host.ledareFigure.range.panels[1].y), [0, 1.5]);
  const chip = host.querySelector("button.zchip");
  assert.ok(chip);
  assert.equal(chip.textContent, "Zoomed in · show all");
  assert.equal(highPlot.querySelectorAll("path.torn").length, 0);
  assert.equal(highPlot.querySelectorAll("text.torn-note").length, 0);
  assert.equal(highPlot.querySelectorAll("line.lim.sib").length, 0);

  await click(dom, chip);
  const [, wholeHigh] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(Object.keys(host.ledareFigure.range).length, 0);
  assert.equal(wholeHigh.querySelectorAll("line.lim.sib").length, 1);

  // On `response/high@1`, the same limit is the line's own: panel 1 opens on
  // [0, 1.5] with the top edge torn and naming the limit.
  const domOwn = await load(specView("b", "response/high@1", false, data));
  const rootOwn = viewOf(domOwn.window.document, "b");
  const [, ownHigh] = figureTab(rootOwn).querySelectorAll("svg.plot");
  assert.deepEqual(
    [...ownHigh.querySelectorAll("path.torn")].map((p) =>
      p.getAttribute("data-edge"),
    ),
    ["top"],
  );
  assert.deepEqual(
    [...ownHigh.querySelectorAll("text.torn-note")].map((t) => t.textContent),
    ["↑ limit ≤ 16.5 V"],
  );
});

test("omitted saved vectors keep the switch and show a short note, distinct from empty and budget-dropped calls", async () => {
  const omittedText =
    "Saved vectors were omitted to keep this page small; the page can be built with them.";

  // 1. Default page with omitted saved vectors for response/gain (conds 0, 1;
  // cond 2 dropped by curves::BUDGET) and NO saved vectors at all for sweep/level.
  const data = JSON.parse(JSON.stringify(FIGURES));
  const budgetNote =
    "Curves and figures are kept for some conditions of each line only: all of them would pass the page's budget of 2 MB a check.";
  for (const stage of [data.results.s, data.results.x]) {
    stage.cv = {
      axes: [],
      calls: {},
      om: { "response/gain": [0, 1] },
      dr: { "response/gain": [2] },
      bg: "2 MB",
      note: budgetNote,
    };
    delete stage.fg.calls["response/2/gain"];
  }
  const dom = await load(specView("a", "response/gain@1", false, data));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  // Switch stays on Figure by default.
  assert.deepEqual(
    Array.from(tab.querySelectorAll('[data-set="cview"]')).map((b) => [
      b.dataset.v,
      b.getAttribute("aria-pressed"),
    ]),
    [
      ["figure", "true"],
      ["vectors", "false"],
    ],
  );
  assert.equal(tab.querySelectorAll("svg.plot").length, 2);

  // Choosing "Saved vectors" shows the short omitted-vectors note alone.
  await click(dom, tab.querySelector('[data-set="cview"][data-v="vectors"]'));
  assert.equal(tab.querySelectorAll("svg.plot").length, 0);
  const noteEl = tab.querySelector("p.dim");
  assert.ok(noteEl, "omitted-vectors note shown");
  assert.equal(noteEl.textContent, omittedText);
  assert.ok(!noteEl.textContent.includes("bazel"));
  assert.ok(!noteEl.textContent.includes("saved_curves"));

  // A condition dropped by curves::BUDGET keeps the budget notice, never the omitted note.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="2"]'));
  const budgetEl = figureTab(root).querySelector(".cnote > p.dim");
  assert.ok(budgetEl, "budget notice shown");
  assert.equal(
    budgetEl.textContent,
    "No curve was kept for ss, −40 °C: left out because this check's data passes 2 MB.",
  );
  assert.equal(
    figureTab(root).querySelector(".cnote details.about > p").textContent,
    budgetNote + " The page can be built with every condition's curves.",
  );
  assert.notEqual(budgetEl.textContent, omittedText);

  // Switching back to condition 1 and back to "Figure" restores the figure.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="1"]'));
  assert.equal(figureTab(root).querySelector("p.dim").textContent, omittedText);
  await click(
    dom,
    figureTab(root).querySelector('[data-set="cview"][data-v="figure"]'),
  );
  assert.equal(figureTab(root).querySelectorAll("svg.plot").length, 2);

  // 2. A call that saved no vectors (neither cv.calls nor cv.om) gets no switch and no note.
  await click(dom, cells(row(root, "sweep/level"))[1]);
  assert.equal(
    figureTab(root).querySelectorAll('[data-set="cview"]').length,
    0,
  );
  assert.equal(figureTab(root).querySelectorAll("svg.plot").length, 1);
  assert.ok(!figureTab(root).textContent.includes(omittedText));

  // 3. When saved vectors are present (built with --saved-curves), no omitted note appears.
  const withVectors = await load(
    specView("b", "response/gain@1", false, FIGURES),
  );
  const withRoot = viewOf(withVectors.window.document, "b");
  await click(
    withVectors,
    figureTab(withRoot).querySelector('[data-set="cview"][data-v="vectors"]'),
  );
  assert.equal(figureTab(withRoot).querySelectorAll("svg.plot").length, 2);
  assert.ok(!figureTab(withRoot).textContent.includes(omittedText));
});

test("saved-vectors choice follows what the chosen condition has across all curve combinations", async () => {
  const omittedText =
    "Saved vectors were omitted to keep this page small; the page can be built with them.";
  const budgetNote =
    "Curves and figures are kept for some conditions of each line only: all of them would pass the page's budget of 2 MB a check.";

  // Part A: Budgeted default page where cond 0 & 1 have figure + omitted
  // vectors, cond 2 has its own figure and NEVER saved vectors (not in cv.calls,
  // not in cv.om), and cond 3 was dropped by the budget (no own figure, no cv).
  const budgeted = JSON.parse(JSON.stringify(FIGURES));
  for (const stage of [budgeted.results.s, budgeted.results.x]) {
    stage.cv = {
      axes: [],
      calls: {},
      om: { "response/gain": [0, 1] },
      dr: { "response/gain": [3] },
      bg: "2 MB",
      note: budgetNote,
    };
    delete stage.fg.calls["response/3/gain"];
  }
  const domA = await load(specView("a", "response/gain@1", false, budgeted));
  const rootA = viewOf(domA.window.document, "a");
  await click(
    domA,
    figureTab(rootA).querySelector('[data-set="cview"][data-v="vectors"]'),
  );
  assert.equal(
    figureTab(rootA).querySelector("p.dim").textContent,
    omittedText,
  );

  // Cond 2 (figure only, never saved vectors): must show its figure with NO
  // switch and NO budget note, despite R.cview === "vectors" from cond 1.
  await click(domA, pane(rootA).querySelector('.cgrid td[data-cond="2"]'));
  assert.equal(
    figureTab(rootA).querySelectorAll('[data-set="cview"]').length,
    0,
  );
  assert.equal(figureTab(rootA).querySelectorAll("svg.plot").length, 2);
  assert.ok(!figureTab(rootA).textContent.includes(budgetNote));
  assert.ok(!figureTab(rootA).textContent.includes(omittedText));

  // Cond 3 (dropped by budget): switch stays on "Saved vectors" (remembered),
  // showing the budget notice; switching to "Figure" shows the fallback figure.
  await click(domA, pane(rootA).querySelector('.cgrid td[data-cond="3"]'));
  assert.equal(
    figureTab(rootA).querySelector('[data-set="cview"][aria-pressed="true"]')
      .dataset.v,
    "vectors",
  );
  assert.equal(
    figureTab(rootA).querySelector(".cnote > p.dim").textContent,
    "No curve was kept for ss, 125 °C: left out because this check's data passes 2 MB.",
  );
  assert.equal(
    figureTab(rootA).querySelector(".cnote details.about > p").textContent,
    budgetNote + " The page can be built with every condition's curves.",
  );
  await click(
    domA,
    figureTab(rootA).querySelector('[data-set="cview"][data-v="figure"]'),
  );
  assert.equal(figureTab(rootA).querySelectorAll("svg.plot").length, 2);
  assert.equal(figureTab(rootA).querySelectorAll("polyline.main").length, 0);
  await click(
    domA,
    figureTab(rootA).querySelector('[data-set="cview"][data-v="vectors"]'),
  );

  // Back to cond 0 (figure with vectors omitted): "Saved vectors" remembered.
  await click(domA, pane(rootA).querySelector('.cgrid td[data-cond="0"]'));
  assert.equal(
    figureTab(rootA).querySelector('[data-set="cview"][aria-pressed="true"]')
      .dataset.v,
    "vectors",
  );
  assert.equal(
    figureTab(rootA).querySelector("p.dim").textContent,
    omittedText,
  );

  // Part B: Unbudgeted page testing fallback figure (cond 1), vectors only when
  // other conds have figures (cond 2), and both figure + vectors (cond 3).
  const mixed = JSON.parse(JSON.stringify(FIGURES));
  for (const stage of [mixed.results.s, mixed.results.x]) {
    const saved2 = stage.cv.calls["response/2/gain"];
    const saved3 = stage.cv.calls["response/3/gain"];
    stage.cv = {
      ...stage.cv,
      calls: { "response/2/gain": saved2, "response/3/gain": saved3 },
      om: { "response/gain": [0] },
      note: "",
    };
    delete stage.fg.calls["response/1/gain"];
    delete stage.fg.calls["response/2/gain"];
    stage.fg.calls["response/3/gain"] = JSON.parse(
      JSON.stringify(stage.fg.calls["response/0/gain"]),
    );
  }
  const domB = await load(specView("b", "response/gain@0", false, mixed));
  const rootB = viewOf(domB.window.document, "b");
  await click(
    domB,
    figureTab(rootB).querySelector('[data-set="cview"][data-v="vectors"]'),
  );
  assert.equal(
    figureTab(rootB).querySelector("p.dim").textContent,
    omittedText,
  );

  // Cond 1 (fallback figure of another condition, not budgeted): no switch,
  // shows the fallback figure even though R.cview === "vectors".
  await click(domB, pane(rootB).querySelector('.cgrid td[data-cond="1"]'));
  assert.equal(
    figureTab(rootB).querySelectorAll('[data-set="cview"]').length,
    0,
  );
  assert.equal(figureTab(rootB).querySelectorAll("svg.plot").length, 2);
  assert.equal(figureTab(rootB).querySelectorAll("polyline.main").length, 0);
  assert.ok(figureTab(rootB).querySelectorAll("polyline.fam").length > 0);

  // Cond 2 (saved vectors + fallback figure from other conds): switch stays
  // pressed on "Saved vectors" showing its saved vectors; clicking "Figure"
  // shows the fallback figure.
  await click(domB, pane(rootB).querySelector('.cgrid td[data-cond="2"]'));
  assert.equal(
    figureTab(rootB).querySelector('[data-set="cview"][aria-pressed="true"]')
      .dataset.v,
    "vectors",
  );
  assert.equal(
    figureTab(rootB).querySelector("h4").textContent,
    "v(out), AC analysis",
  );
  await click(
    domB,
    figureTab(rootB).querySelector('[data-set="cview"][data-v="figure"]'),
  );
  assert.equal(figureTab(rootB).querySelectorAll("svg.plot").length, 2);
  assert.equal(figureTab(rootB).querySelectorAll("polyline.main").length, 0);
  await click(
    domB,
    figureTab(rootB).querySelector('[data-set="cview"][data-v="vectors"]'),
  );

  // Cond 3 (both figure and saved vectors): switch shown, "Saved vectors"
  // remembered, switching to "Figure" shows the figure.
  await click(domB, pane(rootB).querySelector('.cgrid td[data-cond="3"]'));
  assert.equal(
    figureTab(rootB).querySelector('[data-set="cview"][aria-pressed="true"]')
      .dataset.v,
    "vectors",
  );
  assert.equal(
    figureTab(rootB).querySelector("h4").textContent,
    "v(out), AC analysis",
  );
  await click(
    domB,
    figureTab(rootB).querySelector('[data-set="cview"][data-v="figure"]'),
  );
  assert.equal(figureTab(rootB).querySelectorAll("svg.plot").length, 2);
  assert.ok(figureTab(rootB).querySelectorAll("circle.mk").length > 0);

  // Part C: No figures on row at all (vectors only at cond 0, nothing at cond 1).
  const domC = await load(specView("c", "sweep/level@0", false, CURVES));
  const rootC = viewOf(domC.window.document, "c");
  assert.equal(
    figureTab(rootC).querySelectorAll('[data-set="cview"]').length,
    0,
  );
  assert.equal(
    figureTab(rootC).querySelector("h4").textContent,
    "output_noise_spectrum, Noise analysis",
  );
  await click(domC, pane(rootC).querySelector('.cgrid td[data-cond="1"]'));
  assert.equal(
    figureTab(rootC).querySelectorAll('[data-set="cview"]').length,
    0,
  );
  assert.ok(
    figureTab(rootC).textContent.startsWith("No curve was kept for "),
    figureTab(rootC).textContent,
  );
});

test("panel-less figure keeps its saved vectors and shows its caption on Figure", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  for (const stage of [data.results.s, data.results.x]) {
    stage.fg.calls["response/1/gain"] = {
      e: "",
      sx: 0,
      cap: "No type plot at this condition.",
      f: [],
      p: [],
    };
    // Cond 0 has a panel (omitted), cond 1 is panel-less (saved vectors kept).
    const kept1 = stage.cv.calls["response/1/gain"];
    stage.cv = {
      ...stage.cv,
      calls: { "response/1/gain": kept1 },
      om: { "response/gain": [0] },
    };
  }
  const dom = await load(specView("a", "response/gain@1", false, data));
  const root = viewOf(dom.window.document, "a");
  assert.deepEqual(
    Array.from(figureTab(root).querySelectorAll('[data-set="cview"]')).map(
      (b) => [b.dataset.v, b.getAttribute("aria-pressed")],
    ),
    [
      ["figure", "true"],
      ["vectors", "false"],
    ],
  );
  assert.equal(
    figureTab(root).querySelector(".fcap").textContent,
    "No type plot at this condition. This figure does not show where gain is read.",
  );
  await click(
    dom,
    figureTab(root).querySelector('[data-set="cview"][data-v="vectors"]'),
  );
  assert.equal(figureTab(root).querySelectorAll("svg.plot").length, 2);
  assert.equal(
    figureTab(root).querySelector("h4").textContent,
    "v(out), AC analysis",
  );
});

test("saved-vectors legend lists only traces actually drawn", async () => {
  // 1. Before layout has saved vectors for cond 1 only; after layout and all
  // other before-layout conditions were omitted (no dashed, no faint).
  const lone = JSON.parse(JSON.stringify(CURVES));
  lone.results.s.cv.calls = {
    "response/1/gain": lone.results.s.cv.calls["response/1/gain"],
  };
  lone.results.s.cv.om = { "response/gain": [0, 2, 3] };
  lone.results.x.cv.calls = {};
  lone.results.x.cv.om = { "response/gain": [0, 1, 2, 3] };
  const dom1 = await load(specView("a", "response/gain@1", false, lone));
  const root1 = viewOf(dom1.window.document, "a");
  await click(
    dom1,
    pane(root1).querySelector('[data-set="stage"][data-v="s"]'),
  );
  const tab1 = curveTab(root1);
  for (const svg of tab1.querySelectorAll("svg.plot")) {
    assert.equal(svg.querySelectorAll("polyline.main").length, 1);
    assert.equal(svg.querySelectorAll("polyline.oth").length, 0);
    assert.equal(svg.querySelectorAll("polyline.fam").length, 0);
  }
  assert.deepEqual(texts(tab1, ".clegend > span"), ["chosen"]);
  assert.equal(tab1.querySelector(".clegend i.d"), null);
  assert.ok(!tab1.querySelector(".clegend").title.includes("dashed"));
  assert.ok(!tab1.querySelector(".clegend").title.includes("faint"));

  // 2. Budget dropped the other stage's cond 1 and some other conditions in
  // this stage (keeping cond 0 faint, no dashed trace).
  const partial = JSON.parse(JSON.stringify(CURVES));
  partial.results.s.cv.calls = {
    "response/0/gain": partial.results.s.cv.calls["response/0/gain"],
    "response/1/gain": partial.results.s.cv.calls["response/1/gain"],
  };
  delete partial.results.x.cv.calls["response/1/gain"];
  const dom2 = await load(specView("b", "response/gain@1", false, partial));
  const root2 = viewOf(dom2.window.document, "b");
  await click(
    dom2,
    pane(root2).querySelector('[data-set="stage"][data-v="s"]'),
  );
  const tab2 = curveTab(root2);
  for (const svg of tab2.querySelectorAll("svg.plot")) {
    assert.equal(svg.querySelectorAll("polyline.main").length, 1);
    assert.equal(svg.querySelectorAll("polyline.oth").length, 0);
    assert.equal(svg.querySelectorAll("polyline.fam").length, 1);
  }
  assert.deepEqual(texts(tab2, ".clegend > span"), ["chosen", "others"]);
  assert.equal(tab2.querySelector(".clegend i.d"), null);
  assert.ok(!tab2.querySelector(".clegend").title.includes("dashed"));
  assert.ok(
    tab2
      .querySelector(".clegend")
      .title.includes("the conditions whose curves the page keeps: faint"),
    tab2.querySelector(".clegend").title,
  );
});

test("a kept call with no saved analyses is not treated as budget-dropped", async () => {
  const omittedText =
    "Saved vectors were omitted to keep this page small; the page can be built with them.";
  const budgetNote =
    "Curves and figures are kept for some conditions of each line only: all of them would pass the page's budget of 2 MB a check.";

  // 1. Before layout: cond 0 (A) is present in cv.calls with a: [], no figure,
  // and no omitted flag; neighbour cond 1 (B) has a figure and an omitted flag;
  // cond 2 (C) is absent (dropped by budget); stage carries a budget note.
  const data = JSON.parse(JSON.stringify(FIGURES));
  const before = data.results.s;
  delete before.fg.calls["response/0/gain"];
  delete before.fg.calls["response/2/gain"];
  delete before.fg.calls["response/3/gain"];
  before.cv = {
    axes: [],
    calls: { "response/0/gain": { e: "", a: [] } },
    om: { "response/gain": [1] },
    dr: { "response/gain": [2] },
    bg: "2 MB",
    note: budgetNote,
  };

  const dom = await load(specView("a", "response/gain@1", false, data));
  const root = viewOf(dom.window.document, "a");
  await click(dom, pane(root).querySelector('[data-set="stage"][data-v="s"]'));
  await click(
    dom,
    figureTab(root).querySelector('[data-set="cview"][data-v="vectors"]'),
  );
  assert.equal(figureTab(root).querySelector("p.dim").textContent, omittedText);

  // Choosing A (kept with a: [], not absent): fallback figure alone, no switch,
  // and no budget note.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="0"]'));
  assert.equal(
    figureTab(root).querySelectorAll('[data-set="cview"]').length,
    0,
  );
  assert.equal(figureTab(root).querySelectorAll("svg.plot").length, 2);
  assert.equal(figureTab(root).querySelectorAll("polyline.main").length, 0);
  assert.ok(figureTab(root).querySelectorAll("polyline.fam").length > 0);
  assert.ok(!figureTab(root).textContent.includes(budgetNote));

  // Choosing C (absent from fg.calls, cv.calls, and cv.om): genuinely dropped
  // by budget, so switch stays on "Saved vectors" and shows the budget notice.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="2"]'));
  assert.equal(
    figureTab(root).querySelector('[data-set="cview"][aria-pressed="true"]')
      .dataset.v,
    "vectors",
  );
  assert.equal(
    figureTab(root).querySelector(".cnote > p.dim").textContent,
    "No curve was kept for ss, −40 °C: left out because this check's data passes 2 MB.",
  );
  assert.equal(
    figureTab(root).querySelector(".cnote details.about > p").textContent,
    budgetNote + " The page can be built with every condition's curves.",
  );

  // 2. Consistent in curvesTab (no figures on the line, stage has budget note):
  // cond 1 kept with a: [] says this call saved no curves (neither "No curve
  // was kept" nor budgetNote), while cond 2 in cv.dr says no curve was kept.
  const noFig = JSON.parse(JSON.stringify(CURVES));
  noFig.results.s.cv.calls = {
    "response/0/gain": noFig.results.s.cv.calls["response/0/gain"],
    "response/1/gain": { e: "", a: [] },
  };
  noFig.results.s.cv.dr = { "response/gain": [2] };
  noFig.results.s.cv.bg = "2 MB";
  noFig.results.s.cv.note = budgetNote;
  const dom2 = await load(specView("b", "response/gain@1", false, noFig));
  const root2 = viewOf(dom2.window.document, "b");
  await click(
    dom2,
    pane(root2).querySelector('[data-set="stage"][data-v="s"]'),
  );
  assert.equal(
    curveTab(root2).querySelector("p.dim").textContent,
    "This call saved no curves.",
  );
  assert.ok(!curveTab(root2).textContent.includes(budgetNote));
  await click(dom2, pane(root2).querySelector('.cgrid td[data-cond="2"]'));
  assert.equal(
    curveTab(root2).querySelector(".cnote > p.dim").textContent,
    "No curve was kept for ss, −40 °C: left out because this check's data passes 2 MB. Saved vectors were kept for tt, −40 °C.",
  );
  assert.equal(
    curveTab(root2).querySelector(".cnote details.about > p").textContent,
    budgetNote + " The page can be built with every condition's curves.",
  );
});

test("dropped-curve notices explain the threshold from cv.bg, rest on cv.dr, name the fallback condition, match grid vs list, and tuck the rule behind more", async () => {
  const rule =
    "A check whose data passes 2 MB keeps curves and figures only for each line's worst condition before and after layout, the nominal one, the worst of every grid slice, and the worst at each corner, passive corner, temperature, supply, and swept parameter value.";
  const budgetNote =
    "Some conditions' curves and figures were left out to keep the page small. " +
    rule;

  // 1. Many conditions (>6 kept, 2 dropped in cv.dr) in grid mode with fallback
  // figure + omitted vectors: short notice sits above the figure, names the
  // fallback condition, uses cv.bg threshold wording, never claims the page can
  // be built with omitted vectors, and opens the full rule + all-curves + grid
  // dimming hint behind "more".
  const many = JSON.parse(JSON.stringify(FIGURES));
  const corners = ["tt", "ff", "ss", "sf", "fs"];
  const temps = [-40, 125];
  many.tests.response.c = corners.flatMap((c) =>
    temps.map((t) => [c + ", " + t + " °C", c, "", t, 1, 1.8, ""]),
  );
  const templateFig = many.results.x.fg.calls["response/0/gain"];
  const cells10 = many.tests.response.c.map((_, i) =>
    cell(34 - i * 0.2, 30, null),
  );
  for (const stage of [many.results.s, many.results.x]) {
    stage.lines = ranked([
      line("response", "gain", cells10, {
        u: "dB",
        du: "dB",
        lim: "≥ 30 dB",
        fl: placedLimits(
          "gain",
          "gain",
          cells10.map(() => 30),
          cells10.map(() => null),
          0,
          "y",
        ),
      }),
    ]);
    stage.fg.calls = {};
    for (let i = 0; i < 8; i++)
      stage.fg.calls["response/" + i + "/gain"] = templateFig;
    stage.cv = {
      axes: [],
      calls: {},
      om: { "response/gain": [0, 1, 2, 3, 4, 5, 6, 7] },
      dr: { "response/gain": [8, 9] },
      bg: "2 MB",
      note: budgetNote,
    };
  }
  const dom = await load(specView("a", "response/gain@8", false, many));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  const notice = tab.querySelector(".cnote");
  assert.ok(notice, "notice above fallback figure");
  assert.ok(
    notice.compareDocumentPosition(tab.querySelector(".lv-figure")) &
      dom.window.Node.DOCUMENT_POSITION_FOLLOWING,
  );
  assert.equal(
    notice.querySelector("p.dim").textContent,
    "No figure was kept for fs, -40 °C: left out because this check's data passes 2 MB. Shown below: axes and reference lines of tt, -40 °C, with 8 kept conditions faint.",
  );
  assert.ok(!notice.textContent.includes("the page can be built with them"));
  const more = notice.querySelector("details.about");
  assert.ok(more && !more.open);
  assert.equal(more.querySelector("summary").textContent, "more");
  assert.equal(
    more.querySelector("p").textContent,
    rule +
      " The page can be built with every condition's curves. In the grid, conditions without curves are dimmed.",
  );
  assert.ok(!more.textContent.includes("--all-curves"));
  assert.ok(!more.textContent.includes("all_curves"));
  assert.ok(!more.textContent.includes("bazel"));
  await click(dom, more.querySelector("summary"));
  assert.ok(more.open, "more disclosure opens on click");

  // Saved vectors tab on the same dropped condition: short reason + more, never omitted note.
  await click(dom, tab.querySelector('[data-set="cview"][data-v="vectors"]'));
  const vecTab = figureTab(root);
  assert.equal(
    vecTab.querySelector(".cnote > p.dim").textContent,
    "No curve was kept for fs, -40 °C: left out because this check's data passes 2 MB.",
  );
  assert.equal(
    vecTab.querySelector(".cnote details.about > p").textContent,
    rule + " The page can be built with every condition's curves.",
  );
  assert.ok(!vecTab.textContent.includes("the page can be built with them"));
  assert.ok(!vecTab.textContent.includes("--all-curves"));
  assert.ok(!vecTab.textContent.includes("all_curves"));
  assert.ok(!vecTab.textContent.includes("bazel"));

  // Kept condition 0 on the same budgeted line: notice slot is hidden and empty.
  await click(dom, vecTab.querySelector('[data-set="cview"][data-v="figure"]'));
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="0"]'));
  const keptNotice = figureTab(root).querySelector(".cnote");
  assert.ok(keptNotice && keptNotice.hidden && keptNotice.textContent === "");

  // 2. List mode (no grid axes, >6 kept conditions): "more" says "In the list"
  // instead of "In the grid" in both Figure and Saved vectors views, and
  // dropped list rows are dimmed with .nk.
  const manyList = JSON.parse(JSON.stringify(many));
  delete manyList.tests.response.g;
  const savedTemplate = CURVES.results.x.cv.calls["response/0/gain"];
  for (const stage of [manyList.results.s, manyList.results.x]) {
    stage.cv.axes = CURVES.results.x.cv.axes;
    stage.cv.calls = {};
    for (let i = 0; i < 8; i++)
      stage.cv.calls["response/" + i + "/gain"] = savedTemplate;
    delete stage.cv.om;
  }
  const domList = await load(specView("l", "response/gain@8", false, manyList));
  const rootList = viewOf(domList.window.document, "l");
  const listFigMore = figureTab(rootList).querySelector(
    ".cnote details.about > p",
  ).textContent;
  assert.ok(
    listFigMore.includes("In the list, conditions without curves are dimmed."),
    listFigMore,
  );
  assert.ok(!listFigMore.includes("In the grid"), listFigMore);
  await click(
    domList,
    figureTab(rootList).querySelector('[data-set="cview"][data-v="vectors"]'),
  );
  const listVecMore = figureTab(rootList).querySelector(
    ".cnote details.about > p",
  ).textContent;
  assert.ok(
    listVecMore.includes("In the list, conditions without curves are dimmed."),
    listVecMore,
  );
  assert.ok(!listVecMore.includes("In the grid"), listVecMore);
  const dimmedRows = Array.from(
    pane(rootList).querySelectorAll(".cgrid.list td.nm.nk"),
  ).map((td) => td.dataset.cond);
  assert.deepEqual(dimmedRows, ["9", "8"]);

  // 3. Dropped measure with NO fallback figure at all (a line reading two
  // measures where `second` has only an error figure at cond 0 and was trimmed
  // for size at cond 1, recorded in cv.dr): shows the threshold reason + more.
  const noFallback = JSON.parse(JSON.stringify(FIGURES));
  noFallback.tests.response.m.second = ["gain", ""];
  noFallback.tests.response.e.gain.m = ["gain", "second"];
  noFallback.results.x.fg.calls["response/0/second"] = {
    e: "ValueError: no second figure",
  };
  noFallback.results.x.cv = {
    axes: [],
    calls: {},
    om: { "response/gain": [0, 1, 2, 3] },
    dr: { "response/second": [1] },
    bg: "2 MB",
    note: budgetNote,
  };
  const domNoFb = await load(
    specView("b", "response/gain@1", false, noFallback),
  );
  const rootNoFb = viewOf(domNoFb.window.document, "b");
  const visibleNoFb = Array.from(
    figureTab(rootNoFb).querySelectorAll(".cnote"),
  ).find((el) => !el.hidden);
  assert.ok(visibleNoFb, "visible dropped notice for measure without fallback");
  assert.equal(
    visibleNoFb.querySelector("p.dim").textContent,
    "No figure was kept for tt, 125 °C: left out because this check's data passes 2 MB.",
  );
  assert.equal(
    visibleNoFb.querySelector("details.about > p").textContent,
    rule + " The page can be built with every condition's curves.",
  );

  // 4. Failed simulation in a budgeted check (not in cv.dr) says what the cell
  // says in both Figure and Saved vectors views, never blaming the threshold;
  // a measured call missing without cv.dr keeps the unbudgeted wording.
  const failed = JSON.parse(JSON.stringify(FIGURES));
  delete failed.results.x.fg.calls["response/2/gain"];
  delete failed.results.x.fg.calls["response/3/gain"];
  failed.results.x.cv = {
    axes: [],
    calls: {},
    om: { "response/gain": [0, 1] },
    dr: {},
    bg: "2 MB",
    note: budgetNote,
  };
  // Cond 3 of response/high failed ("the solver didn't converge").
  const domFailFig = await load(
    specView("f", "response/high@3", false, failed),
  );
  const rootFailFig = viewOf(domFailFig.window.document, "f");
  assert.equal(
    figureTab(rootFailFig).querySelector("p.bad").textContent,
    "the solver didn't converge",
  );
  assert.ok(!figureTab(rootFailFig).textContent.includes("2 MB"));
  assert.equal(figureTab(rootFailFig).querySelector(".cnote"), null);

  // Cond 2 of response/gain is measured, absent from fg/cv, and NOT in cv.dr:
  // keeps unbudgeted wording without blaming the threshold.
  const domUnbud = await load(specView("u", "response/gain@2", false, failed));
  const rootUnbud = viewOf(domUnbud.window.document, "u");
  const unbudNotice = figureTab(rootUnbud).querySelector(".cnote");
  assert.ok(
    unbudNotice
      .querySelector("p.dim")
      .textContent.startsWith(
        "No figure was kept for ss, −40 °C. Shown below:",
      ),
    unbudNotice.textContent,
  );
  assert.ok(!unbudNotice.textContent.includes("2 MB"), unbudNotice.textContent);
  assert.equal(unbudNotice.querySelector("details.about"), null);

  // Saved-vectors-only line with a failed cell in a budgeted check also shows
  // the cell's own error rather than blaming the threshold.
  const failedVec = JSON.parse(JSON.stringify(CURVES));
  delete failedVec.results.x.cv.calls["response/3/gain"];
  failedVec.results.x.cv.bg = "2 MB";
  failedVec.results.x.cv.note = budgetNote;
  const domFailVec = await load(
    specView("v", "response/high@3", false, failedVec),
  );
  const rootFailVec = viewOf(domFailVec.window.document, "v");
  assert.equal(
    curveTab(rootFailVec).querySelector("p.bad").textContent,
    "the solver didn't converge",
  );
  assert.ok(!curveTab(rootFailVec).textContent.includes("2 MB"));

  // 5. Pool plan decode error in cv.note is not mislabelled as a curve
  // threshold drop, and still appears in the caption of a kept saved-vectors
  // curve (unlike a budget note, which is omitted there).
  const broken = JSON.parse(JSON.stringify(FIGURES));
  delete broken.results.x.fg.calls["response/2/gain"];
  broken.results.x.cv = {
    axes: [],
    calls: {},
    note: "The pool's plan doesn't decode: unexpected EOF",
  };
  const domErr = await load(specView("c", "response/gain@2", false, broken));
  const rootErr = viewOf(domErr.window.document, "c");
  const errNotice = figureTab(rootErr).querySelector(".cnote");
  assert.ok(!errNotice.textContent.includes("pass"), errNotice.textContent);
  assert.equal(errNotice.querySelector("details.about"), null);

  const nonBudgetNote = JSON.parse(JSON.stringify(CURVES));
  delete nonBudgetNote.results.x.cv.bg;
  delete nonBudgetNote.results.x.cv.dr;
  nonBudgetNote.results.x.cv.note =
    "The pool's plan doesn't decode: unexpected EOF";
  const domCap = await load(
    specView("n", "response/gain@1", false, nonBudgetNote),
  );
  const capText = curveTab(viewOf(domCap.window.document, "n")).querySelector(
    ".fcap",
  ).textContent;
  assert.ok(
    capText.includes("The pool's plan doesn't decode: unexpected EOF"),
    capText,
  );
});

test("two-measure line with a trimmed curve measure and an OP-only or failed companion keeps switch, notices, and failures truthful", async () => {
  const rule =
    "A check whose data passes 2 MB keeps curves and figures only for each line's worst condition before and after layout, the nominal one, the worst of every grid slice, and the worst at each corner, passive corner, temperature, supply, and swept parameter value.";
  const budgetNote =
    "Some conditions' curves and figures were left out to keep the page small. " +
    rule;
  const omittedText =
    "Saved vectors were omitted to keep this page small; the page can be built with them.";

  // Line response/gain reads two measures: `gain` (transient/AC with figure
  // and saved vectors) and `bias` (operating-point-only, never saves swept
  // curves, never in cv.dr, no figure).
  // - cond 0: favoured — `gain` has figure + cv.om; `bias` has `{ e: "", a: [] }`
  // - cond 1: trimmed — `gain` in cv.dr; `bias` absent (truncated with rest)
  // - cond 2: trimmed — `gain` in cv.dr; `bias` kept with `{ e: "", a: [] }`
  // - cond 3: `gain` trimmed in cv.dr, `bias` failed simulation (cell.e set)
  const mixed = JSON.parse(JSON.stringify(FIGURES));
  mixed.tests.response.m.bias = ["op", ""];
  mixed.tests.response.e.gain.m = ["gain", "bias"];
  const x = mixed.results.x;
  delete x.fg.calls["response/1/gain"];
  delete x.fg.calls["response/2/gain"];
  delete x.fg.calls["response/3/gain"];
  x.cv = {
    axes: [],
    calls: {
      "response/0/bias": { e: "", a: [] },
      "response/2/bias": { e: "", a: [] },
    },
    om: { "response/gain": [0] },
    dr: { "response/gain": [1, 2, 3] },
    bg: "2 MB",
    note: budgetNote,
  };
  x.lines.find((l) => l.t === "response" && l.l === "gain").c[3] = {
    e: "bias: operating point did not converge",
  };

  const dom = await load(specView("m", "response/gain@0", false, mixed));
  const root = viewOf(dom.window.document, "m");
  const gridTip = (i) =>
    pane(root)
      .querySelector(`.dleft .cgrid td[data-cond="${i}"]`)
      .getAttribute("data-tip") || "";

  // 1. Grid tooltips and dimming: cond 1 (bias absent) and cond 2 (bias with
  // a: []) are dimmed and carry the threshold tooltip; cond 3 (bias failed)
  // carries the failure error rather than only "left out".
  const dimmed = Array.from(pane(root).querySelectorAll(".cgrid td.nk"))
    .map((td) => td.dataset.cond)
    .sort();
  assert.deepEqual(dimmed, ["1", "2", "3"]);
  assert.equal(
    gridTip(1),
    "◂ The worst. Click a condition, here or as a dot in the row above. No curve was kept: left out because this check's data passes 2 MB.",
  );
  assert.equal(
    gridTip(2),
    "No curve was kept: left out because this check's data passes 2 MB.",
  );
  assert.equal(gridTip(3), "bias: operating point did not converge");

  // 2. Staying on "Saved vectors" across cond 0 -> cond 1 -> cond 2 keeps the
  // switch present and reaches the saved-vectors threshold notice (instead of
  // losing the switch and falling back to Figure).
  await click(
    dom,
    figureTab(root).querySelector('[data-set="cview"][data-v="vectors"]'),
  );
  assert.equal(figureTab(root).querySelector("p.dim").textContent, omittedText);

  for (const [cond, label] of [
    [1, "tt, 125 °C"],
    [2, "ss, −40 °C"],
  ]) {
    await click(
      dom,
      pane(root).querySelector(`.cgrid td[data-cond="${cond}"]`),
    );
    assert.equal(
      figureTab(root).querySelector('[data-set="cview"][aria-pressed="true"]')
        .dataset.v,
      "vectors",
    );
    assert.equal(
      figureTab(root).querySelector(".cnote > p.dim").textContent,
      `No curve was kept for ${label}: left out because this check's data passes 2 MB.`,
    );
    assert.equal(
      figureTab(root).querySelector(".cnote details.about > p").textContent,
      rule + " The page can be built with every condition's curves.",
    );
    assert.equal(figureTab(root).querySelector(".cnote > p.bad"), null);
  }

  // Switching to Figure at cond 1 shows the threshold figure notice + fallback.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="1"]'));
  await click(
    dom,
    figureTab(root).querySelector('[data-set="cview"][data-v="figure"]'),
  );
  assert.equal(
    figureTab(root).querySelector(".cnote > p.dim").textContent,
    "No figure was kept for tt, 125 °C: left out because this check's data passes 2 MB. Shown below: axes and reference lines of tt, −40 °C, with its curve faint.",
  );
  assert.equal(figureTab(root).querySelector(".cnote > p.bad"), null);

  // 3. Cond 3 (`gain` trimmed, `bias` failed): both Figure and Saved vectors
  // show the failure in p.bad alongside the threshold notice, never only
  // "left out".
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
  assert.equal(
    figureTab(root).querySelector(".cnote > p.bad").textContent,
    "bias: operating point did not converge",
  );
  assert.equal(
    figureTab(root).querySelector(".cnote > p.dim").textContent,
    "No figure was kept for ss, 125 °C: left out because this check's data passes 2 MB. Shown below: axes and reference lines of tt, −40 °C, with its curve faint.",
  );
  await click(
    dom,
    figureTab(root).querySelector('[data-set="cview"][data-v="vectors"]'),
  );
  assert.equal(
    figureTab(root).querySelector('[data-set="cview"][aria-pressed="true"]')
      .dataset.v,
    "vectors",
  );
  assert.equal(
    figureTab(root).querySelector(".cnote > p.bad").textContent,
    "bias: operating point did not converge",
  );
  assert.equal(
    figureTab(root).querySelector(".cnote > p.dim").textContent,
    "No curve was kept for ss, 125 °C: left out because this check's data passes 2 MB.",
  );

  // 4. Trimmed measure + companion curve-read error (measured cell, second
  // measure in cv.calls with e != "" and a: []): Saved vectors shows the
  // curve-read failure above the threshold notice instead of hiding it.
  const readErr = JSON.parse(JSON.stringify(CURVES));
  readErr.tests.response.m.bias = ["op", ""];
  readErr.tests.response.e.gain.m = ["gain", "bias"];
  delete readErr.results.x.cv.calls["response/2/gain"];
  readErr.results.x.cv.calls["response/2/bias"] = {
    e: "raw plot truncated",
    a: [],
  };
  readErr.results.x.cv.dr = { "response/gain": [2] };
  readErr.results.x.cv.bg = "2 MB";
  readErr.results.x.cv.note = budgetNote;
  const domReadErr = await load(
    specView("r", "response/gain@2", false, readErr),
  );
  const rootReadErr = viewOf(domReadErr.window.document, "r");
  assert.equal(
    curveTab(rootReadErr).querySelector(".cnote > p.bad").textContent,
    "raw plot truncated",
  );
  assert.ok(
    curveTab(rootReadErr)
      .querySelector(".cnote > p.dim")
      .textContent.startsWith(
        "No curve was kept for ss, −40 °C: left out because this check's data passes 2 MB.",
      ),
  );

  // 5. Trimmed measure + companion measure that DOES have saved curves at
  // cond 2: the condition is not treated as dropped (draws the kept measure's
  // curves, cell is not dimmed, no "No curve was kept" tooltip).
  const oneKept = JSON.parse(JSON.stringify(CURVES));
  oneKept.tests.response.m.other = ["gain", ""];
  oneKept.tests.response.e.gain.m = ["gain", "other"];
  oneKept.results.x.cv.calls["response/2/other"] =
    oneKept.results.x.cv.calls["response/2/gain"];
  delete oneKept.results.x.cv.calls["response/2/gain"];
  oneKept.results.x.cv.dr = { "response/gain": [2] };
  oneKept.results.x.cv.bg = "2 MB";
  oneKept.results.x.cv.note = budgetNote;
  const domKept = await load(specView("k", "response/gain@2", false, oneKept));
  const rootKept = viewOf(domKept.window.document, "k");
  assert.ok(curveTab(rootKept).querySelector("svg.plot"));
  assert.equal(curveTab(rootKept).querySelector(".cnote"), null);
  const cond2Cell = pane(rootKept).querySelector('.cgrid td[data-cond="2"]');
  assert.ok(!cond2Cell.classList.contains("nk"));
  assert.ok(!(cond2Cell.getAttribute("data-tip") || "").includes("left out"));
});

test("multi-curve panels colour every chosen curve, pair before-layout curves, and hover each curve with its name and swatch", async () => {
  const data = rustFixtureData("tab_curve_two_collections.html");
  const dom = await load(specView("a", "range/compliance_outa@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  const [, p1] = tab.querySelectorAll("svg.plot");
  const titles = tab.querySelectorAll(".ptitle");
  // Panel 1 is unkeyed on this line, so both chosen curves are coloured,
  // listed in .pkeys, and hoverable individually.
  assert.deepEqual(
    Array.from(p1.querySelectorAll("polyline.main"), (l) =>
      l.getAttribute("class"),
    ),
    ["main", "main s1"],
  );
  assert.deepEqual(texts(titles[1], ".pkeys > span"), ["alt outa", "alt outb"]);
  const midX = 76 + (470 - 76 - 12) / 2;
  const ptsOf = (poly) =>
    poly
      .getAttribute("points")
      .trim()
      .split(/\s+/)
      .map((pair) => pair.split(",").map(Number));
  const [c0, c1] = p1.querySelectorAll("polyline.main");
  const y0 = ptsOf(c0)[Math.floor(ptsOf(c0).length / 2)][1];
  const y1 = ptsOf(c1)[Math.floor(ptsOf(c1).length / 2)][1];
  assert.ok(
    Math.abs(y0 - y1) > 10,
    `expected separated curves: ${y0} vs ${y1}`,
  );

  const tip0 = await hoverPlot(dom, root, p1, midX, y0);
  assert.ok(tip0 && tip0.includes("alt outa"), String(tip0));
  const swatch = pane(root).querySelector(".tip .tip-swatch");
  assert.ok(swatch && swatch.style.background.includes("--chart-1"));

  const tip1 = await hoverPlot(dom, root, p1, midX, y1);
  assert.ok(tip1 && tip1.includes("alt outb"), String(tip1));
  assert.ok(swatch.style.background.includes("--chart-3"));
});
