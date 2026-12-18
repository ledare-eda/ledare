// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The table: its top row, its rows and names, its tests' heading rows.
// Of js/table.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  FACTS,
  RESULTS,
  button,
  cell,
  cells,
  chosen,
  click,
  focusOf,
  gridData,
  line,
  load,
  nextOf,
  pane,
  productOf,
  ranked,
  row,
  rows,
  shownOf,
  specView,
  tick,
  viewOf,
} from "./testing.mjs";

test("a spec view opens on its top row and its table, no line's detail open: the switches, a failure's notice and the pill", async () => {
  const dom = await load(specView("a", "", false));
  const root = viewOf(dom.window.document, "a");
  assert.ok(!!pane(root) && !root.querySelector(".shell > .static"));
  // The top row: the switches at the left, the chosen one as the other
  // views mark it; at the right, as an error and the failures fail, their
  // notice, without the tightest line, and the pill as the other views
  // write it. No heading of the block, no files line above the table.
  const top = pane(root).querySelector(":scope > .rtop");
  assert.deepEqual(
    Array.from(top.querySelectorAll(":scope > .seg > button.active")).map(
      (b) => b.dataset.v,
    ),
    ["x", "spec"],
  );
  assert.equal(
    top.querySelector(":scope > .meta > .rfail").textContent,
    "✕ 3 of 6 lines fail after layout",
  );
  assert.equal(
    top.querySelector(":scope > .meta > span.badge").textContent,
    "amp · test",
  );
  assert.equal(pane(root).querySelector(".rhead, .verdict, .rbar"), null);
  assert.equal(
    pane(root).getAttribute("aria-label"),
    "amp on test: spec results",
  );
  assert.deepEqual(rows(root), [
    "response/gain",
    "response/high",
    "sweep/level",
    "sweep/settled",
    "mismatch/spread",
    "area/area",
  ]);
  // No detail open, and none under any row; the files under the header.
  assert.equal(chosen(root), null);
  assert.ok(root.querySelector(".dhold > .rdetail"), "the detail waits apart");
  assert.equal(pane(root).querySelectorAll("tr.drow .rdetail").length, 0);
  // In the spec's order, each test's name heads its lines, in no column.
  const heads = Array.from(pane(root).querySelectorAll("tr.group .tname")).map(
    (t) => t.textContent,
  );
  assert.deepEqual(heads, ["response", "sweep", "mismatch", "area"]);
  assert.equal(shownOf(pane(root).querySelectorAll("td.test")).length, 0);
  // Its chevron's column, then Line, Limit, the strip, Worst, Margin and unit.
  assert.equal(pane(root).querySelector("tr.group td").colSpan, 7);
  const unitHeading = pane(root).querySelector('th[aria-label="Unit"]');
  assert.equal(unitHeading.textContent, "");
  assert.equal(
    pane(root)
      .querySelector(".rerr li")
      .textContent.includes("didn't converge"),
    true,
  );
});

test("the result table shares only a matching unit, and leaves degrees, percent and functional checks as written", async () => {
  const data = JSON.parse(JSON.stringify(RESULTS));
  for (const stage of Object.values(data.results)) {
    const gain = stage.lines.find((l) => l.l === "gain");
    gain.u = "dBm";
    gain.lim = "≥ 30 dBm";
    for (const c of gain.c) c.mt += " dB";
    const level = stage.lines.find((l) => l.l === "level");
    level.lim = "800 to 1000 mV";
    for (const c of level.c) c.mt += " V";
    const spread = stage.lines.find((l) => l.l === "spread");
    spread.u = spread.du = "%";
    spread.lim = "≤ 0.1 %";
    for (const c of spread.c) c.mt += " %";
    const area = stage.lines.find((l) => l.l === "area");
    area.u = area.du = "°";
    area.lim = "≤ 415°";
    for (const c of area.c) c.mt += "°";
  }
  const dom = await load(specView("a", "", false, data));
  const root = viewOf(dom.window.document, "a");
  const texts = (key) =>
    cells(row(root, key))
      .filter((_, i) => [1, 3, 4, 5].includes(i))
      .map((td) => td.textContent);
  assert.deepEqual(texts("response/gain"), [
    "≥ 30",
    "30.07",
    "+0.07 dB",
    "dBm",
  ]);
  assert.deepEqual(texts("sweep/level"), [
    "800 to 1000 mV",
    "1.01",
    "✕ -0.01",
    "V",
  ]);
  assert.deepEqual(texts("sweep/settled"), [
    "holds true",
    "false",
    "✕ at 1 of 3",
    "",
  ]);
  assert.deepEqual(texts("mismatch/spread"), [
    "≤ 0.1 %",
    "0.0776 %",
    "+0.0224 %",
    "",
  ]);
  assert.deepEqual(texts("area/area"), ["≤ 415°", "277°", "+138°", ""]);
});

test("the estimate leaves the names the room of a unit written once", async () => {
  const label = "offset_per_current_factor_gradient";
  const unit = "µV/(%/mm)";
  const conditions = productOf({ corner: ["tt"] });
  const data = gridData(conditions, () => 3.004);
  data.tests.grid.e = { [label]: data.tests.grid.e.x };
  data.results.s.lines = ranked([
    line("grid", label, [cell(3.004, null, 3000, { mt: "+2997 " + unit })], {
      u: unit,
      du: unit,
      lim: "≤ 3000 " + unit,
    }),
  ]);
  const dom = await load(specView("a", "", false, data));
  const root = viewOf(dom.window.document, "a");
  const body = pane(root);
  Object.defineProperty(body, "clientWidth", { get: () => 660 });
  dom.window.dispatchEvent(new dom.window.Event("resize"));
  await tick(dom);
  assert.deepEqual(
    cells(row(root, "grid/" + label)).map((td) => td.textContent),
    [label, "≤ 3000", "", "3.004", "+2997", unit],
  );
});

test("a font changing the table's width at a fixed pane width can start and stop horizontal scrolling", async () => {
  const dom = await load(specView("a", "", false), "", { observers: true });
  const root = viewOf(dom.window.document, "a");
  const body = pane(root);
  const frame = body.querySelector(".tframe");
  const table = frame.querySelector("table.lines");
  let width = 500;
  Object.defineProperty(body, "clientWidth", { get: () => 520 });
  Object.defineProperty(frame, "clientWidth", { get: () => 500 });
  Object.defineProperty(table, "offsetWidth", { get: () => width });
  const deliver = async (target) => {
    for (const observer of dom.window.resizeObservers)
      if (observer.targets.includes(target)) observer.cb([]);
    for (let i = 0; i < 6; i++) await tick(dom);
  };
  await deliver(body);
  assert.ok(!frame.classList.contains("wide"));
  width = 720;
  await deliver(table);
  assert.ok(frame.classList.contains("wide"));
  width = 500;
  await deliver(table);
  assert.ok(!frame.classList.contains("wide"));
});

test("the hover reveal has only the room to the visible frame edge", async () => {
  const dom = await load(specView("a", "", false));
  const root = viewOf(dom.window.document, "a");
  const cell = row(root, "response/gain").querySelector(".line");
  const frame = pane(root).querySelector(".tframe");
  cell.dataset.whole = "a longer name";
  cell.getBoundingClientRect = () => ({ left: 34 });
  frame.getBoundingClientRect = () => ({ left: 10 });
  Object.defineProperty(frame, "clientLeft", { value: 1 });
  Object.defineProperty(frame, "clientWidth", { value: 298 });
  cell.dispatchEvent(new dom.window.MouseEvent("mousemove", { bubbles: true }));
  assert.equal(cell.style.getPropertyValue("--bv-name-room"), "275px");
});

test("every row of the table is one line: names whole where they fit, else shortened in the middle", async () => {
  // The fixture's names fit: whole, with nothing to break them.
  {
    const dom = await load(specView("a", "", false));
    const root = viewOf(dom.window.document, "a");
    assert.equal(pane(root).querySelectorAll("table.lines wbr").length, 0);
    assert.deepEqual(
      Array.from(pane(root).querySelectorAll("td.line")).map(
        (t) => t.textContent,
      ),
      ["gain", "high", "level", "settled", "spread", "area"],
    );
  }
  // Names longer than the pane leaves them: their start and their end about
  // an ellipsis, whole on hover and in the detail.
  const test = "a_test_whose_name_runs_on_and_on";
  const label = "a_line_whose_name_is_far_too_long_to_stand_beside_its_strip";
  const conditions = productOf({ corner: ["tt", "ss"] });
  const data = gridData(conditions, () => 1);
  data.tests = {
    [test]: { ...data.tests.grid, e: { [label]: data.tests.grid.e.x } },
  };
  data.results.s.lines = ranked([
    line(
      test,
      label,
      conditions.map(() => cell(1, 0, null)),
      {
        u: "V",
        du: "V",
        lim: "≥ 0 V",
      },
    ),
  ]);
  const dom = await load(specView("a", test + "/" + label, false, data));
  const root = viewOf(dom.window.document, "a");
  const shown = pane(root).querySelector("td.line");
  assert.ok(shown.textContent.length < label.length, shown.textContent);
  assert.ok(shown.textContent.includes("…"));
  const [head, tail] = shown.textContent.split("…");
  assert.ok(label.startsWith(head) && label.endsWith(tail));
  // Whole for the pointer on it, drawn by the style, and its label; no
  // hover text of the browser's besides.
  assert.equal(shown.dataset.whole, label);
  assert.equal(shown.getAttribute("aria-label"), label);
  assert.equal(shown.getAttribute("title"), null);
  // The test's name heads its lines, whole.
  assert.equal(pane(root).querySelector("tr.group .tname").textContent, test);
  // The detail has no title of its own: the row above names its line.
  assert.equal(pane(root).querySelector(".rdetail h3"), null);
});

test("a table that the browser lays out wider than its frame takes the excess from its names, at its width's every change", async () => {
  // A name that the estimate of the other columns lets stand whole, where
  // the browser's figures (bold, of units such as µV/(%/mm)) are wider than
  // estimated: the table, 742 px with it whole, in a frame of 708.
  const label = "correct_decisions_late_clkb";
  const conditions = productOf({ corner: ["tt", "ss"] });
  const data = gridData(conditions, () => 1);
  data.tests.grid.e = { [label]: data.tests.grid.e.x };
  data.results.s.lines = ranked([
    line(
      "grid",
      label,
      conditions.map(() => cell(1, 0, null)),
      { u: "V", du: "V", lim: "≥ 0 V" },
    ),
  ]);
  const dom = await load(specView("a", "", false, data));
  const root = viewOf(dom.window.document, "a");
  const name = () => pane(root).querySelector("td.line").textContent;
  assert.equal(name(), label);
  // The layout's widths, which jsdom doesn't compute: the frame's 708; the
  // table's 742 less 6.9 px for each character that the name gives up.
  const frame = pane(root).querySelector(".tframe");
  const table = frame.querySelector("table.lines");
  let room = 708;
  Object.defineProperty(frame, "clientWidth", { get: () => room });
  Object.defineProperty(table, "offsetWidth", {
    get: () => Math.ceil(742 - (label.length - name().length) * 6.9),
  });
  let width = 728;
  Object.defineProperty(pane(root), "clientWidth", { get: () => width });
  const resized = async () => {
    dom.window.dispatchEvent(new dom.window.Event("resize"));
    for (let i = 0; i < 6; i++) await tick(dom);
  };
  await resized();
  assert.ok(name().includes("…"), name());
  // Within the frame: jsdom computes no padding of the shadow root's
  // stylesheet, which the real-frame check in Chrome holds it to.
  assert.ok(table.offsetWidth <= 708, String(table.offsetWidth));
  assert.equal(pane(root).querySelector("td.line").dataset.whole, label);
  // A window resized at the same width (a host following the page's
  // height as a detail opens) leaves the names as they are fitted, never
  // whole for a frame: no row is made again.
  const fittedName = name();
  let changed = 0;
  const watch = new dom.window.MutationObserver((records) => {
    changed += records.length;
  });
  watch.observe(pane(root).querySelector("table.lines"), {
    childList: true,
    characterData: true,
    subtree: true,
  });
  await resized();
  assert.equal(name(), fittedName);
  assert.equal(changed, 0);
  watch.disconnect();
  // At another width it is fitted anew: whole where the frame has room.
  width = 900;
  room = 880;
  await resized();
  assert.equal(name(), label);
});

test("the frame scrolls only a table that is wider with its names at their shortest; a fitted one never", async () => {
  const label = "correct_decisions_late_clkb";
  const conditions = productOf({ corner: ["tt", "ss"] });
  const data = gridData(conditions, () => 1);
  data.tests.grid.e = { [label]: data.tests.grid.e.x };
  data.results.s.lines = ranked([
    line(
      "grid",
      label,
      conditions.map(() => cell(1, 0, null)),
      { u: "V", du: "V", lim: "≥ 0 V" },
    ),
  ]);
  const dom = await load(specView("a", "", false, data));
  const root = viewOf(dom.window.document, "a");
  const name = () => pane(root).querySelector("td.line").textContent;
  const frame = pane(root).querySelector(".tframe");
  const table = frame.querySelector("table.lines");
  let width = 728;
  // The table's width without its name, and 6.9 px for each character.
  let rest = 742 - label.length * 6.9;
  Object.defineProperty(pane(root), "clientWidth", { get: () => width });
  Object.defineProperty(frame, "clientWidth", { get: () => width - 20 });
  Object.defineProperty(table, "offsetWidth", {
    get: () => Math.ceil(rest + name().length * 6.9),
  });
  const resized = async () => {
    dom.window.dispatchEvent(new dom.window.Event("resize"));
    for (let i = 0; i < 12; i++) await tick(dom);
  };
  // Fitted by its names: no scrolling.
  await resized();
  assert.ok(name().includes("…"), name());
  assert.ok(!frame.classList.contains("wide"));
  // Its other columns alone wider than the frame: the names at their
  // shortest, and the frame scrolls.
  rest = 900;
  width = 729;
  await resized();
  assert.equal(name().length, 8, name());
  assert.ok(frame.classList.contains("wide"));
  // Room again: fitted, and no scrolling.
  rest = 742 - label.length * 6.9;
  width = 900;
  await resized();
  assert.equal(name(), label);
  assert.ok(!frame.classList.contains("wide"));
});

test("a table mounted in a pane that is hidden is fitted once the pane has a width, without the window resized", async () => {
  const label = "correct_decisions_late_clkb";
  const conditions = productOf({ corner: ["tt", "ss"] });
  const data = gridData(conditions, () => 1);
  data.tests.grid.e = { [label]: data.tests.grid.e.x };
  data.results.s.lines = ranked([
    line(
      "grid",
      label,
      conditions.map(() => cell(1, 0, null)),
      { u: "V", du: "V", lim: "≥ 0 V" },
    ),
  ]);
  // No width at first, as a pane of a tab not shown has (jsdom's own).
  const dom = await load(specView("a", "", false, data), "", {
    observers: true,
  });
  const root = viewOf(dom.window.document, "a");
  const name = () => pane(root).querySelector("td.line").textContent;
  assert.equal(name(), label);
  // The pane's width is followed by an observer of the pane.
  const followers = dom.window.resizeObservers.filter((o) =>
    o.targets.includes(pane(root)),
  );
  assert.equal(followers.length, 1);
  // Shown: the pane 728 wide, the table 742 in a frame of 708.
  const frame = pane(root).querySelector(".tframe");
  const table = frame.querySelector("table.lines");
  Object.defineProperty(pane(root), "clientWidth", { get: () => 728 });
  Object.defineProperty(frame, "clientWidth", { get: () => 708 });
  Object.defineProperty(table, "offsetWidth", {
    get: () => Math.ceil(742 - (label.length - name().length) * 6.9),
  });
  followers[0].cb([]);
  for (let i = 0; i < 6; i++) await tick(dom);
  assert.ok(name().includes("…"), name());
  assert.ok(table.offsetWidth <= 708, String(table.offsetWidth));
  // The observer's later calls at that width (the pane's height changing
  // as a detail opens) leave the names as fitted.
  const fittedName = name();
  let changed = 0;
  const watch = new dom.window.MutationObserver((records) => {
    changed += records.length;
  });
  watch.observe(table, { childList: true, characterData: true, subtree: true });
  followers[0].cb([]);
  for (let i = 0; i < 6; i++) await tick(dom);
  assert.equal(name(), fittedName);
  assert.equal(changed, 0);
  watch.disconnect();
});

test("names that the estimate shortened at a narrow width stand whole again at a wider one, though they had given nothing up to the measure", async () => {
  const label = "correct_decisions_late_clkb";
  const conditions = productOf({ corner: ["tt", "ss"] });
  const data = gridData(conditions, () => 1);
  data.tests.grid.e = { [label]: data.tests.grid.e.x };
  data.results.s.lines = ranked([
    line(
      "grid",
      label,
      conditions.map(() => cell(1, 0, null)),
      { u: "V", du: "V", lim: "≥ 0 V" },
    ),
  ]);
  const dom = await load(specView("a", "", false, data));
  const root = viewOf(dom.window.document, "a");
  const name = () => pane(root).querySelector("td.line").textContent;
  assert.equal(name(), label);
  // The table always within its frame as laid out: nothing for the
  // measure to take, so `squeeze` stays at zero throughout.
  let width = 320;
  const frame = pane(root).querySelector(".tframe");
  const table = frame.querySelector("table.lines");
  Object.defineProperty(pane(root), "clientWidth", { get: () => width });
  Object.defineProperty(frame, "clientWidth", { get: () => width - 20 });
  Object.defineProperty(table, "offsetWidth", { get: () => width - 40 });
  const resized = async () => {
    dom.window.dispatchEvent(new dom.window.Event("resize"));
    for (let i = 0; i < 6; i++) await tick(dom);
  };
  // Narrow: shortened by the estimate.
  await resized();
  assert.ok(name().includes("…"), name());
  // Wide again: whole.
  width = 900;
  await resized();
  assert.equal(name(), label);
});

test("spec order heads each test's lines; tightest first names a line alone, its test on hover", async () => {
  // Two tests with a line of one name.
  const data = JSON.parse(JSON.stringify(RESULTS));
  data.tests.sweep.e.gain = data.tests.sweep.e.level;
  for (const k of ["s", "x"]) {
    // After sweep's own, in the spec's order.
    data.results[k].lines.splice(
      4,
      0,
      line(
        "sweep",
        "gain",
        [0.9, 0.95, 0.92].map((v) => cell(v, 0.8, 1.0)),
        {
          u: "V",
          du: "V",
          lim: "0.8 V to 1 V",
        },
      ),
    );
    ranked(data.results[k].lines);
  }
  // A test of a long name, whose Test column a narrow pane has no room for.
  const long = "mismatch_of_the_pair_across_the_die";
  data.tests[long] = data.tests.mismatch;
  delete data.tests.mismatch;
  for (const k of ["s", "x"])
    for (const l of data.results[k].lines) if (l.t === "mismatch") l.t = long;
  const dom = await load(specView("a", "", false, data));
  const root = viewOf(dom.window.document, "a");
  assert.equal(pane(root).querySelectorAll("tr.group").length, 4);
  assert.deepEqual(
    shownOf(
      pane(root).querySelectorAll("table.lines > thead th:not(.chev)"),
    ).map((t) => t.textContent)[0],
    "Line",
  );
  // The arrows skip the heading rows: from the last line of response to
  // the first of sweep.
  await click(dom, cells(row(root, "response/high"))[0]);
  pane(root).dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "ArrowDown",
      bubbles: true,
    }),
  );
  await tick(dom);
  assert.equal(focusOf(root), "sweep/level");
  // Tightest first at a narrow pane: no heading rows and no Test column;
  // a name that two tests' lines have names its test after it, muted.
  Object.defineProperty(pane(root), "clientWidth", {
    value: 640,
    configurable: true,
  });
  await click(dom, button(root, "sort", "tight"));
  assert.equal(shownOf(pane(root).querySelectorAll("tr.group")).length, 0);
  assert.equal(shownOf(pane(root).querySelectorAll("td.test")).length, 0);
  const gain = row(root, "response/gain").querySelector("td.line");
  assert.equal(gain.textContent, "gain · response");
  assert.equal(gain.querySelector(".of").textContent, " · response");
  assert.equal(gain.title, "response / gain");
  const level = row(root, "sweep/level").querySelector("td.line");
  assert.equal(level.textContent, "level");
  assert.equal(level.title, "sweep / level");
  // The arrows move the focus by the rows in their order.
  const keys = rows(root);
  await click(dom, row(root, keys[0]).children[0]);
  pane(root).dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "ArrowDown",
      bubbles: true,
    }),
  );
  await tick(dom);
  assert.equal(focusOf(root), keys[1]);
  // Wide enough for every name whole: the Test column, no suffix.
  Object.defineProperty(pane(root), "clientWidth", {
    value: 1000,
    configurable: true,
  });
  await click(dom, button(root, "sort", "spec"));
  await click(dom, button(root, "sort", "tight"));
  assert.equal(
    shownOf(pane(root).querySelectorAll("td.test")).length,
    keys.length,
  );
  assert.equal(
    row(root, "response/gain").querySelector("td.line").textContent,
    "gain",
  );
  // Spec order keeps its heading rows at any width.
  await click(dom, button(root, "sort", "spec"));
  assert.equal(pane(root).querySelectorAll("tr.group").length, 4);
  assert.equal(shownOf(pane(root).querySelectorAll("td.test")).length, 0);
});

test("a test's heading row opens its facts in place, by its +, and keeps them open", async () => {
  const dom = await load(specView("a", "response/gain", false, FACTS));
  const root = viewOf(dom.window.document, "a");
  const heading = (test) =>
    pane(root).querySelector(`tr.group[data-test="${test}"]`);
  const more = (test) => heading(test).querySelector("button.more");
  // Every heading is one button, its "+" and its name, the name its
  // label, shown always in one look (its CSS); its facts' row beneath it,
  // closed.
  for (const test of ["response", "sweep", "mismatch", "area"]) {
    assert.equal(more(test).tagName, "BUTTON");
    assert.equal(more(test).getAttribute("aria-expanded"), "false");
    assert.equal(more(test).getAttribute("aria-label"), null);
    assert.equal(more(test).textContent, test);
    assert.equal(heading(test).querySelectorAll("button").length, 1);
    assert.notEqual(more(test).tabIndex, -1);
    const closed = nextOf(heading(test));
    assert.ok(
      closed.classList.contains("facts") && !closed.classList.contains("open"),
    );
    assert.ok(closed.querySelector(".fwrap").classList.contains("shut"));
  }
  // Opened: its facts in a row under it, above its lines, a "−" to close.
  const plus = more("sweep");
  // Its glyph drawn, a cross and, open, a bar: strokes of 1 px on whole
  // pixels, in the same 7 px square, which its CSS centres.
  const strokes = () =>
    Array.from(plus.querySelectorAll("svg rect"))
      .filter((r) => r.style.display !== "none")
      .map((r) =>
        ["x", "y", "width", "height"].map((a) => r.getAttribute(a)).join(" "),
      );
  assert.deepEqual(strokes(), ["0 3 7 1", "3 0 1 7"], "a cross");
  await click(dom, plus);
  assert.equal(more("sweep"), plus, "the same button");
  assert.deepEqual(strokes(), ["0 3 7 1"], "a bar");
  assert.equal(
    plus.querySelector(".box").nextElementSibling.className,
    "tname",
    "left of the name",
  );
  assert.equal(plus.getAttribute("aria-expanded"), "true");
  assert.ok(heading("sweep").classList.contains("open"));
  const facts = nextOf(heading("sweep"));
  assert.ok(
    facts.classList.contains("facts") && facts.classList.contains("open"),
  );
  assert.ok(!facts.querySelector(".fwrap").classList.contains("shut"));
  assert.ok(
    facts.compareDocumentPosition(row(root, "sweep/level")) &
      dom.window.Node.DOCUMENT_POSITION_FOLLOWING,
    "above its lines",
  );
  const text = facts.textContent;
  assert.ok(text.includes("4 conditions: tt, ss × −40, 125 °C"), text);
  assert.ok(text.includes("gain := bench().gain, probe on follower"), text);
  // Two at once; kept across a stage's switch and a sort's round trip.
  await click(dom, more("response"));
  await click(dom, button(root, "stage", "s"));
  await click(dom, button(root, "sort", "tight"));
  assert.equal(
    shownOf(pane(root).querySelectorAll("tr.group, tr.facts")).length,
    0,
  );
  await click(dom, button(root, "sort", "spec"));
  assert.deepEqual(
    Array.from(pane(root).querySelectorAll("tr.facts.open")).map(
      (t) => t.dataset.test,
    ),
    ["response", "sweep"],
  );
  // The arrows still move by lines alone.
  await click(dom, cells(row(root, "response/high"))[0]);
  pane(root).dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "ArrowDown",
      bubbles: true,
    }),
  );
  await tick(dom);
  assert.equal(focusOf(root), "sweep/level");
});

test("where every line passes the top row says nothing of the verdict; the files are the first line of what the results rest on", async () => {
  const data = JSON.parse(JSON.stringify(RESULTS));
  data.fl = "amp.spec · amp.bench · nominal supply 1.8 V";
  for (const k of ["s", "x"]) {
    data.results[k].lines = data.results[k].lines.filter(
      (l) => l.p === 1 && l.c.every((c) => "v" in c && c.ok),
    );
    data.results[k].err = [];
  }
  const dom = await load(specView("a", "", false, data));
  const root = viewOf(dom.window.document, "a");
  assert.equal(pane(root).querySelector(".rtop .rfail").style.display, "none");
  assert.equal(
    pane(root).querySelector(".rtop .badge").textContent,
    "amp · test",
  );
  const rest = pane(root).querySelector("details.rnotes");
  const first = Array.from(rest.children).find(
    (c) => c.tagName !== "SUMMARY" && c.tagName !== "TEMPLATE",
  );
  assert.equal(first.className, "files");
  assert.equal(first.textContent, data.fl);
});

test('a test\'s heading is one target: a click on its name toggles its facts as one on its "+" does, the node under the pointer the same', async () => {
  const dom = await load(specView("a", "", false, FACTS));
  const root = viewOf(dom.window.document, "a");
  const heading = () => pane(root).querySelector('tr.group[data-test="sweep"]');
  const name = heading().querySelector(".tname");
  const box = heading().querySelector(".box");
  const button = heading().querySelector("button.more");
  const open = () =>
    pane(root)
      .querySelector('tr.facts[data-test="sweep"]')
      .classList.contains("open");
  await click(dom, name);
  assert.ok(open(), "the name opens");
  assert.equal(button.getAttribute("aria-expanded"), "true");
  assert.ok(heading().querySelector(".tname") === name, "the same node");
  await click(dom, name);
  assert.ok(!open(), "and closes");
  await click(dom, box);
  assert.ok(open(), "the + opens");
  assert.ok(heading().querySelector(".box") === box);
  // Enter and Space on it are the button's own (a browser clicks it): the
  // view's keys leave them alone, so no line opens and nothing is
  // prevented.
  for (const key of ["Enter", " "]) {
    const event = new dom.window.KeyboardEvent("keydown", {
      key,
      bubbles: true,
      cancelable: true,
    });
    button.dispatchEvent(event);
    await tick(dom);
    assert.ok(!event.defaultPrevented, key);
  }
  assert.equal(chosen(root), null);
});

test("an unsimulated line shows 'unsimulated' with its reason on hover while other unchecked lines stay 'not checked'", async () => {
  const data = JSON.parse(JSON.stringify(RESULTS));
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
  const dom = await load(specView("a", "", false, data));
  const root = viewOf(dom.window.document, "a");
  const spreadVal = cells(row(root, "mismatch/spread"))[3].firstChild;
  assert.equal(spreadVal.textContent, "unsimulated");
  assert.equal(spreadVal.className, "dim");
  assert.equal(
    spreadVal.dataset.tip,
    "Its tests of Monte Carlo samples aren't simulated, as its BUILD.bazel lists: kept as an example",
  );
  const areaVal = cells(row(root, "area/area"))[3].firstChild;
  assert.equal(areaVal.textContent, "not checked");
  assert.equal(areaVal.className, "dim");
  assert.equal(areaVal.getAttribute("data-tip"), null);

  // When the stage report recorded a condition-less test-level error for a
  // matching test, the row is not labeled `unsimulated` (nor does its detail
  // claim the test was left unsimulated).
  const errored = JSON.parse(JSON.stringify(data));
  errored.results.x.err = [["test_mismatch", "", "the solver didn't converge"]];
  const edom = await load(
    specView("e", "result:mismatch/spread", false, errored),
  );
  const eroot = viewOf(edom.window.document, "e");
  const errSpreadVal = cells(row(eroot, "mismatch/spread"))[3].firstChild;
  assert.equal(errSpreadVal.textContent, "not checked");
  assert.equal(errSpreadVal.getAttribute("data-tip"), null);
  const enote = eroot.querySelector(".rdetail > p.dim");
  assert.equal(
    enote.textContent,
    "The report holds no measurement of this line after layout.",
  );
});

test("a line whose test the check before layout left out, as it needs the drawn layout, says 'after layout' beside a check after layout, else 'needs layout'", async () => {
  const data = JSON.parse(JSON.stringify(RESULTS));
  const area = data.results.s.lines.find(
    (l) => l.t === "area" && l.l === "area",
  );
  Object.assign(area, { k: 0, p: 0, w: -1, n: 0, f: 0, c: [{}] });
  data.results.s.lt = ["area"];
  const dom = await load(specView("a", "", false, data));
  const root = viewOf(dom.window.document, "a");
  // After layout, its figure, as the check after layout judges it.
  assert.notEqual(
    cells(row(root, "area/area"))[3].firstChild.textContent,
    "after layout",
  );
  await click(dom, button(root, "stage", "s"));
  const areaVal = cells(row(root, "area/area"))[3].firstChild;
  assert.equal(areaVal.textContent, "after layout");
  // Its limit, the spec's, which results.rs gives a line that its check
  // holds nothing of (`stated_limit`), as the stage after layout writes it.
  const limitAndUnit = (r) =>
    cells(row(r, "area/area"))
      .filter((_, i) => [1, 5].includes(i))
      .map((td) => td.textContent);
  assert.deepEqual(limitAndUnit(root), ["≤ 415", "um^2"]);
  assert.equal(areaVal.className, "dim");
  assert.equal(
    areaVal.dataset.tip,
    "Left to the check after layout, as it needs the drawn layout",
  );
  // Another unchecked line stays "not checked".
  const spread = data.results.s.lines.find(
    (l) => l.t === "mismatch" && l.l === "spread",
  );
  Object.assign(spread, { k: 0, p: 0, w: -1, n: 0, f: 0, c: [{}] });

  // A page of the check before layout alone, which can't tell whether the
  // target has a check after layout: it promises none.
  delete data.results.x;
  const sdom = await load(specView("s", "", false, data));
  const sroot = viewOf(sdom.window.document, "s");
  const alone = cells(row(sroot, "area/area"))[3].firstChild;
  assert.equal(alone.textContent, "needs layout");
  assert.equal(
    alone.dataset.tip,
    "Needs the drawn layout, which a check before layout doesn't read",
  );
  assert.deepEqual(limitAndUnit(sroot), ["≤ 415", "um^2"]);
  assert.equal(
    cells(row(sroot, "mismatch/spread"))[3].firstChild.textContent,
    "not checked",
  );
});

test("what the results rest on includes a check's curve-budget note once when shared and per stage when distinct", async () => {
  const budgetNote =
    "Some conditions' curves and figures were left out to keep the page small. A check whose data passes 2 MB keeps curves and figures only for each line's worst condition before and after layout, the nominal one, the worst of every grid slice, and the worst at each corner, passive corner, temperature, supply, and swept parameter value.";

  // Both stages hit the budget with the same note: listed once under rnotes.
  const both = JSON.parse(JSON.stringify(RESULTS));
  both.results.s.cv = { axes: [], calls: {}, bg: "2 MB", note: budgetNote };
  both.results.x.cv = { axes: [], calls: {}, bg: "2 MB", note: budgetNote };
  const domBoth = await load(specView("a", "rest", false, both));
  const restBoth = pane(viewOf(domBoth.window.document, "a")).querySelector(
    "details.rnotes",
  );
  const itemsBoth = Array.from(
    restBoth.querySelectorAll(":scope > ul:first-of-type > li"),
  ).map((li) => li.textContent);
  assert.equal(itemsBoth.filter((t) => t.includes("2 MB")).length, 1);
  assert.ok(itemsBoth.includes(budgetNote), String(itemsBoth));

  // Only after-layout hit the budget: prefixed with "After layout: ".
  const one = JSON.parse(JSON.stringify(RESULTS));
  one.results.s.cv = { axes: [], calls: {}, note: "" };
  one.results.x.cv = { axes: [], calls: {}, bg: "2 MB", note: budgetNote };
  const domOne = await load(specView("b", "rest", false, one));
  const restOne = pane(viewOf(domOne.window.document, "b")).querySelector(
    "details.rnotes",
  );
  const itemsOne = Array.from(
    restOne.querySelectorAll(":scope > ul:first-of-type > li"),
  ).map((li) => li.textContent);
  assert.ok(itemsOne.includes("After layout: " + budgetNote), String(itemsOne));
});

test("the errors list shows test/label for labelled condition errors without repeating label on condition-less refusals", async () => {
  const data = JSON.parse(JSON.stringify(RESULTS));
  delete data.results.x;
  data.results.s.err = [
    [
      "transitions",
      "tt, 27 °C, vdd 3.3 V",
      "spec:10:5: shared derived failed",
      "first",
    ],
    [
      "transitions",
      "tt, 27 °C, vdd 3.3 V",
      "spec:10:5: shared derived failed",
      "second",
    ],
    ["response", "ss, 125 °C, vdd 1.8 V", "the solver didn't converge"],
    ["offset", "", "test_offset/offset is recorded in V and in mV", "offset"],
  ];
  const dom = await load(specView("e", "rest", false, data));
  const items = Array.from(
    pane(viewOf(dom.window.document, "e")).querySelectorAll(".rerr li"),
  ).map((li) => li.textContent);
  assert.deepEqual(items, [
    "transitions/first at tt, 27 °C, vdd 3.3 V: spec:10:5: shared derived failed",
    "transitions/second at tt, 27 °C, vdd 3.3 V: spec:10:5: shared derived failed",
    "response at ss, 125 °C, vdd 1.8 V: the solver didn't converge",
    "offset at : test_offset/offset is recorded in V and in mV",
  ]);
});
