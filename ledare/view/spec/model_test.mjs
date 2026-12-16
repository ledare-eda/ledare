// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The lines as the page shows them: the tightness rule's order, a limit's
// words, an `each({...})` member's own line.
// Of js/model.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  BENCH,
  FIGURES,
  button,
  cells,
  chosen,
  click,
  expectation,
  figureTab,
  levelGain,
  load,
  pane,
  row,
  rows,
  specView,
  texts,
  unitView,
  view,
  viewOf,
} from "./testing.mjs";

test("tightest first: a failed measurement, then by tightness, a dB line by the ratio it stands for", async () => {
  const dom = await load(specView("a", "", false));
  const root = viewOf(dom.window.document, "a");
  await click(dom, button(root, "sort", "tight"));
  // gain's +0.07 dB, in plain dB, ranks as an amplitude's, about +0.8%,
  // beside the relative margins, and writes no percentage, as plain dB
  // says no ratio.
  assert.deepEqual(rows(root), [
    "response/high",
    "sweep/settled",
    "sweep/level",
    "response/gain",
    "mismatch/spread",
    "area/area",
  ]);
  const gainMargin = cells(row(root, "response/gain"))[5].firstChild;
  assert.equal(gainMargin.dataset.tip, undefined);
  await click(dom, cells(row(root, "response/gain"))[1]);
  assert.ok(
    !pane(root).querySelector(".rdetail").textContent.includes("≈"),
    pane(root).querySelector(".rdetail").textContent,
  );
  // Sorted, every row names its test.
  assert.equal(
    row(root, "sweep/level").querySelector("td.test").textContent,
    "sweep",
  );
  await click(dom, button(root, "sort", "spec"));
  assert.equal(rows(root)[0], "response/gain");
});

test("a margin against a level writes beside it the ratio that the level's unit says", async () => {
  // gain held as a level in dBV, an amplitude's: its +0.07 dB is about
  // +0.8%, written in its tip and its detail.
  const dom = await load(specView("a", "", false, levelGain()));
  const root = viewOf(dom.window.document, "a");
  await click(dom, button(root, "sort", "tight"));
  const gainMargin = cells(row(root, "response/gain"))[5].firstChild;
  assert.match(gainMargin.dataset.tip, /^≈ \+0\.8%, the ratio that/);
  await click(dom, cells(row(root, "response/gain"))[1]);
  assert.ok(
    pane(root).querySelector(".rdetail").textContent.includes("(≈ +0.8%)"),
    pane(root).querySelector(".rdetail").textContent,
  );
});

test("a limit that differs between conditions shows its range, its statement on hover", async () => {
  const dom = await load(specView("a", "", false));
  const root = viewOf(dom.window.document, "a");
  const limit = cells(row(root, "response/high"))[1];
  assert.equal(limit.textContent, "≥ 1.5 to 1.62");
  assert.equal(
    row(root, "response/high").querySelector(".unit").textContent,
    "V",
  );
  assert.equal(limit.dataset.tip, "gain.high at least r().high");
});

test("a line of `each({...})` judges its own member: its claim, its measurement, one figure and its limit", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  // response's gain written `each({"lo": gain.gain, "hi": noise.gain})`, its
  // line `gain_at_lo` the member `lo`.
  data.tests.response.e["gain_at_{}"] = expectation(
    ["gain", "noise"],
    "at_least",
    'each({"lo": gain.gain, "hi": noise.gain}) at least 30 dB',
  );
  data.tests.response.m.noise = ["noise", "", 0];
  for (const k of ["s", "x"]) {
    const lines = data.results[k].lines;
    const gain = lines.find((l) => l.l === "gain");
    lines.push({
      ...gain,
      l: "gain_at_lo",
      e: "gain_at_{}",
      rk: lines.length,
      sp: { m: ["gain"], v: "gain.gain", claim: "gain.gain at least 30 dB" },
    });
  }
  const dom = await load(specView("a", "response/gain_at_lo@1", false, data));
  const root = viewOf(dom.window.document, "a");
  const detail = pane(root).querySelector(".rdetail");
  assert.equal(
    detail.querySelector("code.claim").textContent,
    "gain.gain at least 30 dB",
  );
  assert.ok(
    detail.textContent.includes("Measured by gain, a probe"),
    detail.textContent,
  );
  assert.ok(!detail.textContent.includes("noise"), detail.textContent);
  // Its member's figure, its marker and its limit; nothing said of each.
  const tab = figureTab(root);
  assert.ok(!tab.textContent.includes("each({"), tab.textContent);
  const [plot] = tab.querySelectorAll("svg.plot");
  assert.ok(texts(plot, "text.lab").includes("gain 32.01 dB"));
  assert.ok(texts(plot, "text.badt").includes("limit ≥ 30 dB"));
  // How it is measured: its member's measurement alone.
  await click(dom, button(root, "tab", "how"));
  assert.deepEqual(
    texts(pane(root).querySelector(".rdetail .hows"), "h4").map(
      (t) => t.split(",")[0],
    ),
    ["gain"],
  );
});

test("a line held at groups of its test's conditions shows its worst group and each group, a place of its own", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  // response's gain spread over the supply at each corner, a reduction
  // over conditions, which the report holds a measurement a group of
  // (results_html.rs, `gr`).
  data.tests.response.e.spread = expectation(
    ["gain"],
    "at_most",
    'peak_to_peak(gain.gain, over = "supply", per = "corner") at most 2 dB',
  );
  for (const k of ["s", "x"]) {
    const lines = data.results[k].lines;
    const gain = lines.find((l) => l.l === "gain");
    const measuredCell = gain.c.find((c) => "v" in c);
    lines.push({
      ...gain,
      l: "spread",
      e: "spread",
      rk: lines.length,
      w: -1,
      p: 0,
      c: [],
      gr: [
        { n: "tt, over supply", cs: [0, 1], c: { ...measuredCell, ok: 1 } },
        {
          n: "ss, over supply",
          cs: [2, 3],
          c: { ...measuredCell, t: "3", mt: "-1 dB", ok: 0, or: 1 },
        },
      ],
      wg: 1,
      rd: [
        "at each corner (2 groups)",
        "the peak-to-peak over 2 points of supply",
      ],
    });
  }
  const dom = await load(specView("a", "response/spread@0", false, data));
  const root = viewOf(dom.window.document, "a");
  // Its row reads its worst group's measurement, its value and margin.
  const shown = cells(row(root, "response/spread")).map((c) => c.textContent);
  assert.ok(shown.includes("3"), shown.join(" | "));
  assert.ok(shown.includes("✕ -1"), shown.join(" | "));
  const said = pane(root).querySelector(".repeats").textContent;
  assert.ok(
    said.startsWith(
      "At each corner (2 groups): the peak-to-peak over 2 points of supply.",
    ),
    said,
  );
  assert.ok(said.includes("Worst, ss, over supply: "), said);
  assert.ok(said.includes(", of the calls at "), said);
});

test("a line of groups whose planned group failed errs, and its pane names the group and why", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  data.tests.response.e.spread = expectation(
    ["gain"],
    "at_most",
    'peak_to_peak(gain.gain, over = "supply") at most 2 dB',
  );
  for (const k of ["s", "x"]) {
    const lines = data.results[k].lines;
    const gain = lines.find((l) => l.l === "gain");
    // The whole test's one group, which no measurement is of.
    lines.push({
      ...gain,
      l: "spread",
      e: "spread",
      rk: lines.length,
      w: -1,
      k: 0,
      p: 0,
      c: [],
      gr: [{ n: "over supply", cs: [0, 1, 2, 3], c: { e: "the type raised" } }],
      wg: -1,
      rd: ["of the whole test (1 group)"],
    });
  }
  const dom = await load(specView("a", "response/spread@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const shown = cells(row(root, "response/spread")).map((c) => c.textContent);
  assert.ok(shown.includes("✕ error"), shown.join(" | "));
  const said = pane(root).querySelector(".repeats").textContent;
  assert.ok(said.startsWith("Of the whole test (1 group)."), said);
  assert.ok(said.includes("over supply: ✕ the type raised"), said);
});

test("a line of groups that a check left out is not checked, never an error", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  data.tests.response.e.spread = expectation(
    ["gain"],
    "at_most",
    'peak_to_peak(gain.gain, over = "supply") at most 2 dB',
  );
  for (const k of ["s", "x"]) {
    const lines = data.results[k].lines;
    const gain = lines.find((l) => l.l === "gain");
    // The whole test's one group, which no measurement and no error is
    // of, as of a test that the check left out (results.rs).
    lines.push({
      ...gain,
      l: "spread",
      e: "spread",
      rk: lines.length,
      w: -1,
      k: 0,
      p: 0,
      c: [],
      gr: [
        {
          n: "over supply",
          cs: [0, 1, 2, 3],
          c: { e: "no measurement at this condition" },
        },
      ],
      wg: -1,
      rd: ["of the whole test (1 group)"],
    });
  }
  const dom = await load(specView("a", "response/spread@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const shown = cells(row(root, "response/spread")).map((c) => c.textContent);
  assert.ok(!shown.some((t) => t.includes("error")), shown.join(" | "));
  assert.ok(shown.includes("not checked"), shown.join(" | "));
});

test("a reduction that reads no measure says the conditions that it reads, not calls", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  // The greatest temperature of the test, which reads the condition alone.
  data.tests.response.e.hottest = expectation(
    [],
    "at_most",
    'greatest(condition().temperature, over = "temperature") at most 150 °C',
  );
  for (const k of ["s", "x"]) {
    const lines = data.results[k].lines;
    const gain = lines.find((l) => l.l === "gain");
    const measuredCell = gain.c.find((c) => "v" in c);
    lines.push({
      ...gain,
      l: "hottest",
      e: "hottest",
      rk: lines.length,
      w: -1,
      p: 1,
      c: [],
      gr: [
        {
          n: "over temperature",
          cs: [0, 1],
          c: { ...measuredCell, t: "125", mt: "+25 K", ok: 1, or: 1 },
        },
      ],
      wg: 0,
      rd: [
        "of the whole test (1 group)",
        "the greatest over 2 points of temperature",
      ],
    });
  }
  const dom = await load(specView("a", "response/hottest@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const said = pane(root).querySelector(".repeats").textContent;
  assert.ok(said.includes(", of the conditions "), said);
  assert.ok(!said.includes("calls"), said);
});

test("two rows of one label are two rows, each by its own id, never merged", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  // Two failed expectations' rows of coupling_clk, each its row id
  // (results.rs, `assign_rows`): the page keeps both.
  for (const k of ["s", "x"]) {
    const lines = data.results[k].lines;
    const gain = lines.find((l) => l.l === "gain");
    for (const r of ["#0.3.clk", "#1.3.clk"])
      lines.push({
        ...gain,
        l: "coupling_clk",
        r,
        rk: lines.length,
        w: -1,
        k: 1,
        p: 0,
        c: [],
        gr: [
          {
            n: "over supply",
            cs: [0, 1, 2, 3],
            c: { e: "its bound gives no value" },
          },
        ],
        wg: -1,
        rd: ["of the whole test (1 group)"],
      });
  }
  const dom = await load(specView("a", "response/#1.3.clk@0", false, data));
  const root = viewOf(dom.window.document, "a");
  for (const id of ["#0.3.clk", "#1.3.clk"]) {
    const found = row(root, "response/" + id);
    assert.ok(found, id);
    const shown = cells(found).map((c) => c.textContent);
    assert.ok(shown.includes("coupling_clk"), shown.join(" | "));
    assert.ok(shown.includes("✕ error"), shown.join(" | "));
  }
});

test("a view without results lists the server's rows, by their names, in its order", async () => {
  const data = JSON.parse(JSON.stringify(BENCH));
  const e = data.tests.response.e;
  // Two spans, keyed by their positions, and a label "1", which an object
  // orders first: the server lists the rows (results_html.rs, `br`).
  const span = expectation(["gain"], "at_least", "gain.gain at least 1 dB");
  e["#2"] = { ...span, lb: "span" };
  e["#3"] = { ...span, lb: "span", claim: "gain.gain at least 2 dB" };
  e["1"] = expectation(["gain"], "at_least", "gain.gain at least 3 dB");
  data.tests.response.br = [
    ...Object.keys(BENCH.tests.response.e).map((k) => [k, k, -1]),
    ["#2", "#2", -1],
    ["#3", "#3", -1],
    ["1", "1", -1],
  ];
  const dom = await load(view("a", "", false, data));
  const root = viewOf(dom.window.document, "a");
  const lines = [...pane(root).querySelectorAll("tr.row")]
    .map((r) => r.dataset.line)
    .filter((key) => key.startsWith("response/"));
  assert.deepEqual(lines.slice(-3), [
    "response/#2",
    "response/#3",
    "response/1",
  ]);
  for (const key of ["response/#2", "response/#3"])
    assert.ok(
      cells(row(root, key)).some((c) => c.textContent === "span"),
      key,
    );
});

test("a row's limit account is its own, by its row or its expectation's key", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  for (const k of ["s", "x"]) {
    const lines = data.results[k].lines;
    const gain = lines.find((l) => l.l === "gain");
    // A shared label's row, by its id, of gain's expectation; and a
    // member of a collection that only the run knows, of gain_{}.
    lines.push({ ...gain, l: "coupling_clk", r: "#1", rk: lines.length });
    lines.push({ ...gain, l: "gain_out", e: "gain_{}", rk: lines.length });
  }
  const limits =
    '<template class="limits">' +
    '<dl class="kv" data-limit="response/gain"><dt>limit</dt><dd><code>own</code></dd></dl>' +
    '<dl class="kv" data-limit="response/gain_{}"><dt>limit</dt><dd><code>runtime</code></dd></dl>' +
    "</template>";
  const dom = await load(view("a", "response/#1", false, data, limits));
  const root = viewOf(dom.window.document, "a");
  const whence = () => pane(root).querySelector(".rdetail .dmore .whence");
  assert.equal(chosen(root), "response/#1");
  assert.notEqual(whence().style.display, "none");
  assert.deepEqual(texts(whence(), "code"), ["own"]);
  await click(dom, cells(row(root, "response/gain_out"))[0]);
  assert.notEqual(whence().style.display, "none");
  assert.deepEqual(texts(whence(), "code"), ["runtime"]);
});

test("a row named as another expectation's key opens its own limit account", async () => {
  // Two expectations labelled gain, keyed #0 and #1, their rows ##0 and
  // ##1, beside a member of a collection that only the run knows, whose
  // key names its row #0: each row's account is its own expectation's.
  const data = JSON.parse(JSON.stringify(FIGURES));
  for (const k of ["s", "x"]) {
    const lines = data.results[k].lines;
    const gain = lines.find((l) => l.l === "gain");
    gain.r = "##0";
    gain.e = "#0";
    lines.push({ ...gain, r: "##1", e: "#1", rk: lines.length });
    lines.push({ ...gain, l: "#0", r: "", e: "{}", rk: lines.length + 1 });
  }
  const limits =
    '<template class="limits">' +
    '<dl class="kv" data-limit-of="response/#0"><dt>limit</dt><dd><code>first</code></dd></dl>' +
    '<dl class="kv" data-limit-of="response/#1"><dt>limit</dt><dd><code>second</code></dd></dl>' +
    '<dl class="kv" data-limit="response/{}"><dt>limit</dt><dd><code>runtime</code></dd></dl>' +
    "</template>";
  const dom = await load(view("a", "response/#0", false, data, limits));
  const root = viewOf(dom.window.document, "a");
  const whence = () => pane(root).querySelector(".rdetail .dmore .whence");
  assert.equal(chosen(root), "response/#0");
  assert.deepEqual(texts(whence(), "code"), ["runtime"]);
  await click(dom, cells(row(root, "response/##1"))[0]);
  assert.deepEqual(texts(whence(), "code"), ["second"]);
  await click(dom, cells(row(root, "response/##0"))[0]);
  assert.deepEqual(texts(whence(), "code"), ["first"]);
});

test("a shared label's row and its worst open by its id, as the command line resolves them", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  for (const k of ["s", "x"]) {
    const lines = data.results[k].lines;
    const gain = lines.find((l) => l.l === "gain");
    gain.r = "#0";
    lines.push({ ...gain, r: "#1", rk: lines.length, w: 1 });
  }
  const dom = await load(
    specView("a", "result:response/#1@worst", false, data),
  );
  const root = viewOf(dom.window.document, "a");
  assert.equal(chosen(root), "response/#1");
  // The disclosure says its test and label, never its id.
  const named = row(root, "response/#1").querySelector("button.disc");
  assert.equal(named.getAttribute("aria-label"), "response/gain");
});

// The report's order of nearest failing, as the page's data carries it
// (each cell's `or`, results.rs's `worst_first`).
unitView();
const { describeUnsimulated, unsimulatedOf, worstAmong, reportOrder } =
  await import("./js/model.mjs");

test("describeUnsimulated sorts in reverse key order and groups identical reasons", () => {
  assert.deepEqual(
    describeUnsimulated([
      ["gradients", ["under the gradients across the die", "slow"]],
      ["monte_carlo", ["of Monte Carlo samples", "slow"]],
    ]),
    [
      "Its tests of Monte Carlo samples and under the gradients across the die aren't simulated, as its BUILD.bazel lists: slow",
    ],
  );
  assert.deepEqual(
    describeUnsimulated([
      ["gradients", ["under the gradients across the die", "a"]],
      ["monte_carlo", ["of Monte Carlo samples", "b"]],
    ]),
    [
      "Its tests of Monte Carlo samples aren't simulated, as its BUILD.bazel lists: b",
      "Its tests under the gradients across the die aren't simulated, as its BUILD.bazel lists: a",
    ],
  );
  assert.deepEqual(
    describeUnsimulated([
      ["a", ["alpha", "same"]],
      ["b", ["beta", "same"]],
      ["c", ["gamma", "same"]],
    ]),
    [
      "Its tests gamma, beta and alpha aren't simulated, as its BUILD.bazel lists: same",
    ],
  );
  assert.deepEqual(describeUnsimulated([]), []);
});

test("unsimulatedOf joins distinct reasons without doubling trailing punctuation", async () => {
  const { data } = await import("./js/context.mjs");
  const prev = data.us;
  data.us = {
    monte_carlo: ["of Monte Carlo samples", "too slow."],
    gradients: ["under the gradients across the die", "no gradient model"],
  };
  try {
    assert.equal(
      unsimulatedOf({
        measures: {
          mc: ["samples", "monte_carlo"],
          g: ["grad", "gradients"],
        },
      }),
      "Its tests of Monte Carlo samples aren't simulated, as its BUILD.bazel lists: too slow. Its tests under the gradients across the die aren't simulated, as its BUILD.bazel lists: no gradient model",
    );
  } finally {
    data.us = prev;
  }
});

test("a cell of a reduction across a collection says the members that set its value", async () => {
  const { remarks } = await import("./js/model.mjs");
  const reduced = "the greatest-to-least ratio of 4, [outa] to [outc]";
  const row = {
    mode: "value",
    c: { unit: "A/A", cells: [{ v: 4, cr: reduced }, { v: 2 }] },
  };
  assert.equal(remarks(row, 0).textContent, "The value is " + reduced + ".");
  // A cell of another value says nothing of it.
  assert.equal(remarks(row, 1), null);
});

test("the worst of some conditions is the report's, by its order, not the least margin", () => {
  // Lower limits of 1 V and 100 V, readings of 1.1 V and 101 V: the report
  // ranks the second worse (+1 % against +10 %), its margin the larger.
  const cells = [
    { v: 1.1, mg: 0.1, or: 2 },
    { v: 101, mg: 1, or: 1 },
    { e: "no measurement at this condition" },
  ];
  assert.equal(worstAmong(cells, [0, 1, 2]), 1);
  assert.equal(worstAmong(cells, [0, 2]), 0);
  assert.equal(worstAmong(cells, [2]), -1);
  assert.equal(worstAmong(cells, []), -1);
  // Every condition, the unmeasured first, then worst first.
  assert.deepEqual(reportOrder(cells), [2, 1, 0]);
});

test("omitted post-layout cells are calm, ordered last, and not errors", async () => {
  const { NOT_RUN_AFTER_LAYOUT } = await import("./js/context.mjs");
  const { skipped } = await import("./js/model.mjs");
  const ordered = [
    { v: 1.1, mg: 0.1, or: 2 },
    { e: NOT_RUN_AFTER_LAYOUT },
    { v: 101, mg: 1, or: 1 },
    { e: "the solver didn't converge" },
  ];
  assert.equal(skipped(ordered[1]), true);
  assert.equal(skipped(ordered[0]), false);
  assert.equal(skipped(ordered[3]), false);
  // Real unmeasured errors first, then measured worst-first, then skipped last.
  assert.deepEqual(reportOrder(ordered), [3, 2, 0, 1]);

  // In a rendered spec view, an extracted line with a skipped cell passes,
  // shows a dimmed "not run after layout" readout, and renders "—" (not "error")
  // in the condition list/grid.
  const data = JSON.parse(JSON.stringify(FIGURES));
  const xGain = data.results.x.lines.find(
    (l) => l.t === "response" && l.l === "gain",
  );
  xGain.c[0] = { e: NOT_RUN_AFTER_LAYOUT };
  xGain.w = 1;
  xGain.p = 1;
  const dom = await load(specView("a", "response/gain@0", false, data));
  const root = viewOf(dom.window.document, "a");
  // Switch to after-layout ("x") stage if needed.
  const stageBtn = button(root, "stage", "x");
  if (stageBtn) await click(dom, stageBtn);
  const tr = row(root, "response/gain");
  assert.ok(
    !tr.textContent.includes("error"),
    "skipped cell must not turn line into error: " + tr.textContent,
  );
  const detail = pane(root).querySelector(".rdetail");
  assert.ok(
    detail.textContent.includes(NOT_RUN_AFTER_LAYOUT),
    detail.textContent,
  );
  assert.ok(
    !detail.textContent.includes("✕ " + NOT_RUN_AFTER_LAYOUT),
    "skipped cell must not render a red cross: " + detail.textContent,
  );
});

test("a line of groups draws a dot a group in its strip, the worst the group's", async () => {
  const { stripDescription } = await import("./js/strip.mjs");
  const cell = (v, ok) => ({
    v,
    t: String(v),
    lo: null,
    hi: 3,
    mg: 3 - v,
    mt: String(3 - v),
    ok,
  });
  const row = {
    mode: "value",
    test: "response",
    lo: null,
    hi: 3,
    nominal: -1,
    o: null,
    c: {
      cells: [],
      worst: -1,
      groups: [
        { name: "tt, over supply", conditions: [0, 1], cell: cell(1, 1) },
        { name: "ss, over supply", conditions: [2, 3], cell: cell(4, 0) },
      ],
      worstGroup: 1,
      unit: "dB",
      mixed: "",
    },
  };
  const strip = stripDescription(row);
  // Each says itself on hover; none is a condition to choose, so none has
  // an id that the shared strip would let a click pick.
  assert.deepEqual(
    strip.dots.map((d) => [d.tip.split(":")[0], d.worst, d.failing, d.id]),
    [
      ["tt, over supply", false, false, null],
      ["ss, over supply", true, true, null],
    ],
  );
});

test("a line of groups whose two-sided limit differs by group says by group, each dot its group's limit", async () => {
  const { stripDescription } = await import("./js/strip.mjs");
  const { limitText } = await import("./js/model.mjs");
  // The proposal's current against a fixed lower bound and an upper one in
  // proportion to the supply, at each corner and supply.
  const cell = (v, hi) => ({
    v: v - 30,
    t: String(v),
    lo: 30,
    hi,
    mg: v - 30,
    mt: "+" + (v - 30),
    ok: 1,
  });
  const row = {
    mode: "margin",
    test: "response",
    lo: null,
    hi: null,
    nominal: -1,
    o: null,
    c: {
      cells: [],
      worst: -1,
      groups: [
        {
          name: "tt, vdd 1.62 V, over temperature",
          conditions: [0, 1],
          cell: cell(31, 32.4),
        },
        {
          name: "tt, vdd 1.98 V, over temperature",
          conditions: [2, 3],
          cell: cell(32, 39.6),
        },
      ],
      worstGroup: 0,
      unit: "dB",
      mixed: "",
    },
  };
  assert.equal(limitText(row), "by group");
  const tips = stripDescription(row).dots.map((d) => d.tip);
  assert.ok(tips[0].includes(", limit ") && tips[0].includes("32.4"), tips[0]);
  assert.ok(tips[1].includes(", limit ") && tips[1].includes("39.6"), tips[1]);
});

test("a group's error is of its own expectation's line alone", async () => {
  const { data } = await import("./js/context.mjs");
  const { stageHasError } = await import("./js/model.mjs");
  const prev = data.results;
  data.results = {
    s: {
      err: [
        ["response", "ss, over supply", "its member gives no value", "spread"],
      ],
    },
  };
  try {
    // A group's error, which carries its label, is its own group's cell's,
    // and no line's test error, its own line's neither.
    const of = (e) => ({ test: "response", c: { line: { e } }, o: null });
    assert.equal(stageHasError(of("spread"), "s"), false);
    assert.equal(stageHasError(of("gain"), "s"), false);
    // An error of no group is every line's of its test.
    data.results.s.err.push(["response", "tt, -40 °C", "the solver gave up"]);
    assert.equal(stageHasError(of("gain"), "s"), true);
  } finally {
    data.results = prev;
  }
});

test("a line's row key is its id where it has one, else its label", async () => {
  const { rowKey } = await import("./js/model.mjs");
  assert.equal(
    rowKey({ t: "c", l: "coupling_clk", r: "#0.3.clk" }),
    "c/#0.3.clk",
  );
  assert.equal(rowKey({ t: "c", l: "gain" }), "c/gain");
});
