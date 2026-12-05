// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// What the detail says of its line: its claim, its readout, "more", its
// two columns.
// Of js/panes.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  BENCH,
  FACTS,
  RESULTS,
  button,
  cells,
  click,
  gridData,
  load,
  lowered,
  opView,
  pane,
  productOf,
  row,
  specView,
  texts,
  view,
  viewOf,
} from "./testing.mjs";

test('a line\'s detail says its claim on one line and the rest behind "more", which its line keeps as left', async () => {
  const dom = await load(specView("a", "response/gain", false, FACTS));
  const root = viewOf(dom.window.document, "a");
  const more = () => pane(root).querySelector(".rdetail button.moreb");
  const body = () => pane(root).querySelector(".rdetail .dmore");
  // Shut in the wrap that animates it open and closed.
  const shut = () => body().parentElement.classList.contains("shut");
  assert.equal(more().textContent, "more");
  assert.equal(more().getAttribute("aria-expanded"), "false");
  assert.ok(shut());
  // Behind it: what measures the line and its test's facts, in the spec's
  // order as tightest first.
  assert.ok(
    body().textContent.includes(
      "Measured by gain, a probe on fixture follower.",
    ),
  );
  assert.equal(
    body().querySelector(".tabout h5").textContent,
    "About the test response",
  );
  assert.ok(body().textContent.includes("gain := bench().gain"));
  await click(dom, more());
  assert.equal(more().getAttribute("aria-expanded"), "true");
  assert.ok(!shut());
  // Another line: its own, closed; back: open, as it was left.
  await click(dom, cells(row(root, "sweep/level"))[0]);
  assert.ok(shut());
  assert.equal(
    body().querySelector(".tabout h5").textContent,
    "About the test sweep",
  );
  await click(dom, cells(row(root, "response/gain"))[0]);
  assert.ok(!shut());
  await click(dom, button(root, "sort", "tight"));
  assert.ok(!shut());
});

test('behind "more", where a line\'s limit comes from, down to the requirement that its formula reads', async () => {
  const limits =
    '<template class="limits"><dl class="kv" data-limit="response/gain"><dt>limit</dt><dd>' +
    '<code>min_gain</code> <span class="val">= 30 dB</span><ul class="names"><li><code>min_gain</code>' +
    '<span class="note"> = </span><code>r().floor + 3</code><span class="val"> = 30 dB</span>' +
    '<ul class="names"><li><code>r().floor</code><span class="val"> = 27 dB</span></li></ul>' +
    "</li></ul></dd></dl></template>";
  const dom = await load(view("a", "response/gain", false, RESULTS, limits));
  const root = viewOf(dom.window.document, "a");
  const whence = () => pane(root).querySelector(".rdetail .dmore .whence");
  const more = () => pane(root).querySelector(".rdetail button.moreb");
  assert.notEqual(whence().style.display, "none");
  assert.equal(
    whence().querySelector("h5").textContent,
    "Where the limit comes from",
  );
  // The server's account, down to the requirement that the formula reads.
  assert.deepEqual(texts(whence(), "code"), [
    "min_gain",
    "min_gain",
    "r().floor + 3",
    "r().floor",
  ]);
  await click(dom, more());
  // A line without an account hides it; back on one, it is as left.
  await click(dom, cells(row(root, "response/high"))[0]);
  assert.equal(whence().style.display, "none");
  await click(dom, cells(row(root, "response/gain"))[0]);
  assert.notEqual(whence().style.display, "none");
  assert.equal(more().getAttribute("aria-expanded"), "true", "kept open");
  assert.ok(whence().textContent.includes("r().floor = 27 dB"));
});

test("a compact detail: no title, the claim on one line, the condition's readout at the tabs' end, switches and unit in the grid's caption row, the ◂ marks' meaning on hover", async () => {
  const conditions = productOf({
    corner: ["tt", "ss", "ff"],
    temperature: [-40, 125],
    supply: [0.9, 1, 1.1],
  });
  const dom = await load(
    specView("a", "grid/x", false, gridData(conditions, lowered)),
  );
  const root = viewOf(dom.window.document, "a");
  const detail = pane(root).querySelector(".rdetail");
  assert.equal(detail.querySelector("h3"), null);
  assert.equal(detail.querySelectorAll(".dclaim > code.claim").length, 1);
  // The readout: the chosen condition, its value, its margin; the whole
  // sentence on hover; in the tab row, after the tabs.
  const readout = detail.querySelector(".dtabs > .readout");
  assert.ok(readout, "at the tab row's end");
  assert.ok(
    readout.previousElementSibling.classList.contains("tabs"),
    "after the tabs",
  );
  assert.ok(readout.querySelector(".rc").textContent.startsWith("ss, 125 °C"));
  assert.ok(readout.title.length > readout.textContent.length);
  // The caption row: the supply's switch, then the unit at its other end,
  // the stage on its hover; no caption in the grid and no note under it.
  const cap = detail.querySelector(".dleft > .ccap");
  const parts = Array.from(cap.children).filter(
    (c) => c.tagName !== "TEMPLATE",
  );
  assert.ok(parts[0].classList.contains("switch"));
  assert.equal(parts[0].title, "supply");
  assert.ok(parts[parts.length - 1].classList.contains("unit"));
  assert.match(
    parts[parts.length - 1].title,
    /^Values in V, (before|after) layout\.$/,
  );
  assert.equal(detail.querySelector(".dleft table.cgrid caption"), null);
  assert.equal(detail.querySelector(".dleft > .cap"), null);
  // The ◂ marks say what they mean on hover.
  assert.match(detail.querySelector(".cgrid td.w").dataset.tip, /^◂ The worst/);
  assert.match(
    cap.querySelector("button.w").title,
    /◂ The line's worst condition is here/,
  );
});

test("the left column is the tab's: conditions beside the curves, the device table beside the drawing, the account beside the fixture", async () => {
  const dom = await load(opView(), "#result:response/gain@0");
  const root = viewOf(dom.window.document, "a");
  const left = () => pane(root).querySelector(".rdetail .dleft");
  assert.notEqual(left().style.display, "none", "the conditions under Curve");
  await click(dom, button(root, "tab", "schem"));
  assert.equal(left().style.display, "none");
  const op = pane(root).querySelector(".rdetail .optab .opwrap");
  assert.ok(op.querySelector(":scope > .opdevs > table.devs"));
  assert.ok(op.querySelector(":scope > .opright > .opslot"));
  assert.ok(op.querySelector(":scope > .opright > .opnow > details.about"));
  await click(dom, button(root, "tab", "how"));
  assert.equal(left().style.display, "none");
  const pair = pane(root).querySelector(".rdetail .hows > .howpair");
  assert.ok(pair.querySelector(":scope > .howleft .slot[data-card] .mcard"));
  assert.ok(pair.querySelector(":scope > .howright > .slot[data-pic]"));
});

// What the detail says where there is nothing to show: a sentence, never a
// blank or an exception.
const copied = (x) => JSON.parse(JSON.stringify(x));

test("a line that the report holds no condition of says so", async () => {
  const data = copied(RESULTS);
  const line = data.results.x.lines.find(
    (l) => l.t === "response" && l.l === "gain",
  );
  Object.assign(line, { c: [], w: -1, n: 0 });
  // What Alpine reports of an expression that threw, which jsdom passes on
  // to the console.
  const errors = [];
  const { console } = globalThis;
  const { warn, error } = console;
  console.warn = console.error = (...args) => errors.push(args.join(" "));
  try {
    const dom = await load(specView("a", "result:response/gain", false, data));
    const root = viewOf(dom.window.document, "a");
    const readout = pane(root).querySelector(".rdetail .readout");
    assert.equal(
      readout.textContent,
      "No condition of this line was measured after layout.",
    );
  } finally {
    Object.assign(console, { warn, error });
  }
  assert.deepEqual(
    errors.filter((e) => /Error/.test(e)),
    [],
  );
});

test("a measurement's error at a condition is its readout's sentence", async () => {
  const data = copied(RESULTS);
  const line = data.results.x.lines.find(
    (l) => l.t === "response" && l.l === "gain",
  );
  line.c[1] = { e: "the solver didn't converge" };
  const dom = await load(specView("a", "result:response/gain@1", false, data));
  const root = viewOf(dom.window.document, "a");
  assert.match(
    pane(root).querySelector(".rdetail .readout").textContent,
    /✕ the solver didn't converge$/,
  );
});

test("an unchecked line explains its BUILD.bazel unsimulated reason in spec_view and bench_view, while other unchecked lines keep the generic message", async () => {
  const data = copied(RESULTS);
  data.us = {
    monte_carlo: ["of Monte Carlo samples", "kept as an example"],
  };
  for (const k of ["s", "x"]) {
    const spread = data.results[k].lines.find(
      (l) => l.t === "mismatch" && l.l === "spread",
    );
    Object.assign(spread, { k: 0, p: 0, w: -1, n: 0, f: 0, c: [{}] });
    const area = data.results[k].lines.find(
      (l) => l.t === "area" && l.l === "area",
    );
    Object.assign(area, { k: 0, p: 0, w: -1, n: 0, f: 0, c: [{}] });
  }
  const dom = await load(specView("a", "result:mismatch/spread", false, data));
  const root = viewOf(dom.window.document, "a");
  const note = () => pane(root).querySelector(".rdetail > p.dim");
  assert.notEqual(note().style.display, "none");
  assert.equal(
    note().textContent,
    "Its tests of Monte Carlo samples aren't simulated, as its BUILD.bazel lists: kept as an example",
  );
  // An unchecked line whose test doesn't match `data.us` keeps the generic message.
  await click(dom, cells(row(root, "area/area"))[0]);
  assert.equal(
    note().textContent,
    "The report holds no measurement of this line after layout.",
  );

  // When a stage's report omits the line completely (`!row.c`), an unsimulated
  // line still explains its BUILD.bazel reason while other lines keep the
  // stage-specific "Not checked" note.
  const omitted = copied(RESULTS);
  omitted.us = {
    monte_carlo: ["of Monte Carlo samples", "kept as an example"],
  };
  omitted.results.x.lines = omitted.results.x.lines.filter(
    (l) =>
      !(l.t === "mismatch" && l.l === "spread") &&
      !(l.t === "area" && l.l === "area"),
  );
  const odom = await load(
    specView("o", "result:mismatch/spread", false, omitted),
  );
  const oroot = viewOf(odom.window.document, "o");
  const onote = () => pane(oroot).querySelector(".rdetail > p.dim");
  assert.equal(
    onote().textContent,
    "Its tests of Monte Carlo samples aren't simulated, as its BUILD.bazel lists: kept as an example",
  );
  await click(odom, cells(row(oroot, "area/area"))[0]);
  assert.equal(onote().textContent, "Not checked after layout.");

  // In bench_view (no results), opening the unsimulated line also explains why.
  const bench = copied(BENCH);
  bench.us = {
    monte_carlo: ["of Monte Carlo samples", "kept as an example"],
  };
  const bdom = await load(view("b", "mismatch/spread", false, bench));
  const broot = viewOf(bdom.window.document, "b");
  const bnote = () => pane(broot).querySelector(".rdetail > p.dim");
  assert.notEqual(bnote().style.display, "none");
  assert.equal(
    bnote().textContent,
    "Its tests of Monte Carlo samples aren't simulated, as its BUILD.bazel lists: kept as an example",
  );
  await click(bdom, cells(row(broot, "response/gain"))[0]);
  assert.equal(bnote().style.display, "none");
});

test("a line whose test the check before layout left out, as it needs the drawn layout, says why in its detail, promising a check after layout only beside one", async () => {
  const data = copied(RESULTS);
  const area = data.results.s.lines.find(
    (l) => l.t === "area" && l.l === "area",
  );
  Object.assign(area, { k: 0, p: 0, w: -1, n: 0, f: 0, c: [{}] });
  data.results.s.lt = ["area"];
  const dom = await load(specView("a", "result:area/area", false, data));
  const root = viewOf(dom.window.document, "a");
  const note = () => pane(root).querySelector(".rdetail > p.dim");
  await click(dom, button(root, "stage", "s"));
  assert.equal(
    note().textContent,
    "Left to the check after layout, which judges it: it needs the drawn layout, which the check before layout doesn't read.",
  );
  // Of a report that omits the line, beside the check after layout's,
  // alike.
  const omitted = copied(data);
  omitted.results.s.lines = omitted.results.s.lines.filter(
    (l) => !(l.t === "area" && l.l === "area"),
  );
  const odom = await load(specView("o", "result:area/area", false, omitted));
  const oroot = viewOf(odom.window.document, "o");
  await click(odom, button(oroot, "stage", "s"));
  assert.equal(
    pane(oroot).querySelector(".rdetail > p.dim").textContent,
    "Left to the check after layout, which judges it: it needs the drawn layout, which the check before layout doesn't read.",
  );
  // A page of the check before layout alone promises no check after layout.
  const alone = copied(data);
  delete alone.results.x;
  const adom = await load(specView("p", "result:area/area", false, alone));
  const aroot = viewOf(adom.window.document, "p");
  assert.equal(
    pane(aroot).querySelector(".rdetail > p.dim").textContent,
    "Not checked before layout: it needs the drawn layout, which a check before layout doesn't read.",
  );
});
