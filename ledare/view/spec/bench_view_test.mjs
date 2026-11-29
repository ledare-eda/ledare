// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The page: one view with results or without, the checks before and
// after layout, what the results rest on, two views on one page.
// Of the page that html.rs writes, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  FACTS,
  HOSTILE,
  RESULTS,
  button,
  cells,
  check,
  chosen,
  click,
  load,
  pane,
  row,
  shownOf,
  specView,
  styled,
  tick,
  view,
  viewOf,
} from "./testing.mjs";

test("the check before layout gives the dots, the verdict and the detail", async () => {
  const dom = await load(specView("a", "response/gain", false));
  const root = viewOf(dom.window.document, "a");
  await click(dom, button(root, "stage", "s"));
  assert.equal(
    pane(root).querySelector(".rtop .rfail").textContent,
    "✕ 2 of 6 lines fail before layout",
  );
  const gain = row(root, "response/gain");
  assert.equal(cells(gain)[3].textContent, "31");
  assert.equal(gain.querySelector(".unit").textContent, "dB");
  assert.equal(cells(row(root, "sweep/settled"))[3].textContent, "holds");
  assert.ok(
    pane(root)
      .querySelector(".rdetail .readout")
      .textContent.includes("after layout 30.07 dB"),
  );
});

test("a spec view of one check has no stage to choose and no other range", async () => {
  const one = { ...RESULTS, results: { s: check(false) } };
  const dom = await load(specView("a", "", false, one));
  const root = viewOf(dom.window.document, "a");
  assert.equal(pane(root).querySelectorAll('[data-set="stage"]').length, 0);
  assert.equal(pane(root).querySelectorAll(".rng.o, .otyp, .odot").length, 0);
  assert.ok(
    pane(root)
      .querySelector(".rtop .rfail")
      .textContent.includes("before layout"),
  );
});

test("what the results rest on lists what no line judges and what sign-off assumes", async () => {
  const data = JSON.parse(JSON.stringify(RESULTS));
  data.un = [["noise", "probe", "follower"]];
  data.as = ["no_activity: biased at DC"];
  const dom = await load(specView("a", "rest", false, data));
  const root = viewOf(dom.window.document, "a");
  const rest = pane(root).querySelector("details.rnotes");
  assert.ok(rest.open, "rest opens it");
  // The check's notes, of both stages, and the two lists.
  // Its heading, the other views' panel heading: its title and its count.
  assert.deepEqual(
    Array.from(rest.querySelectorAll("summary > span")).map((s) => [
      s.className,
      s.textContent,
    ]),
    [
      ["title", "What the results rest on"],
      ["count", "4"],
    ],
  );
  assert.deepEqual(
    Array.from(rest.querySelectorAll("h5")).map((h) => h.textContent),
    ["Measured but not judged", "What sign-off assumes"],
  );
  assert.equal(
    rest.querySelector("ul.unjudged li").textContent,
    "noise, probe on follower",
  );
  assert.equal(
    rest.querySelector("ul.assumed li").textContent,
    "no_activity: biased at DC",
  );
  assert.equal(rest.querySelector("ul.unsimulated"), null);
});

test("what the results rest on lists left-unsimulated reasons and counts them when data.us is set", async () => {
  const data = JSON.parse(JSON.stringify(RESULTS));
  data.un = [["noise", "probe", "follower"]];
  data.as = ["no_activity: biased at DC"];
  data.us = {
    gradients: ["under the gradients across the die", "kept as an example"],
    monte_carlo: ["of Monte Carlo samples", "kept as an example"],
  };
  const dom = await load(specView("a", "rest", false, data));
  const root = viewOf(dom.window.document, "a");
  const rest = pane(root).querySelector("details.rnotes");
  assert.ok(rest.open, "rest opens it");
  assert.deepEqual(
    Array.from(rest.querySelectorAll("summary > span")).map((s) => [
      s.className,
      s.textContent,
    ]),
    [
      ["title", "What the results rest on"],
      ["count", "5"],
    ],
  );
  assert.deepEqual(
    Array.from(rest.querySelectorAll("h5")).map((h) => h.textContent),
    ["Left unsimulated", "Measured but not judged", "What sign-off assumes"],
  );
  assert.deepEqual(
    Array.from(rest.querySelectorAll("ul.unsimulated li")).map(
      (li) => li.textContent,
    ),
    [
      "Its tests of Monte Carlo samples and under the gradients across the die aren't simulated, as its BUILD.bazel lists: kept as an example",
    ],
  );
});

test("a view without results is the same view: Line and Limit, the heading rows, How it is measured", async () => {
  const dom = await load(view("a", "", false));
  const root = viewOf(dom.window.document, "a");
  assert.deepEqual(
    shownOf(
      pane(root).querySelectorAll("table.lines > thead th:not(.chev)"),
    ).map((t) => t.textContent),
    ["Line", "Limit"],
  );
  assert.equal(
    shownOf(pane(root).querySelectorAll(".lv-strip, .rbar, .rlegend")).length,
    0,
  );
  assert.equal(pane(root).querySelectorAll("tr.group button.more").length, 4);
  assert.equal(cells(row(root, "response/gain"))[1].textContent, "≥ 30 dB");
  // No notice, nothing failing: the pill alone at the top; the files in
  // what the bench rests on.
  assert.equal(pane(root).querySelector(".rtop .rfail").style.display, "none");
  assert.equal(
    pane(root).querySelector(".rtop .badge").textContent,
    "amp · test",
  );
  assert.equal(
    pane(root).getAttribute("aria-label"),
    "amp on test: bench and spec",
  );
  // A line's detail opens on How it is measured, its only tab.
  assert.equal(chosen(root), null);
  await click(dom, cells(row(root, "response/gain"))[0]);
  assert.equal(chosen(root), "response/gain");
  assert.deepEqual(
    Array.from(pane(root).querySelectorAll('[data-set="tab"]')).map(
      (b) => b.dataset.v,
    ),
    ["how"],
  );
  assert.ok(pane(root).querySelector(".slot[data-card] .mcard"));
  assert.ok(pane(root).querySelector(".slot[data-pic] > .schematic-view"));
  // And its bottom: what the bench rests on.
  assert.ok(
    pane(root)
      .querySelector("details.rnotes summary")
      .textContent.startsWith("What the bench rests on"),
  );
});

test("two views on one page share no state: each its own line, order, headings and disclosures", async () => {
  const dom = await load(
    HOSTILE +
      styled(specView("a", "response/gain", false, FACTS)) +
      specView("b", "sweep/level", false, FACTS),
  );
  const doc = dom.window.document;
  const style = (el) => dom.window.getComputedStyle(el);
  const a = viewOf(doc, "a");
  const b = viewOf(doc, "b");
  assert.equal(chosen(a), "response/gain");
  assert.equal(chosen(b), "sweep/level");
  await click(dom, cells(row(a, "mismatch/spread"))[0]);
  await click(dom, button(b, "sort", "tight"));
  await click(
    dom,
    pane(a).querySelector('tr.group[data-test="area"] button.more'),
  );
  await click(dom, pane(b).querySelector('.cgrid td[data-cond="1"]'));
  const rest = pane(a).querySelector("details.rnotes");
  rest.open = true;
  rest.dispatchEvent(new dom.window.Event("toggle"));
  await tick(dom);
  // Each changed its own alone.
  assert.equal(chosen(a), "mismatch/spread");
  assert.equal(chosen(b), "sweep/level");
  assert.equal(button(a, "sort", "spec").getAttribute("aria-pressed"), "true");
  assert.equal(button(b, "sort", "tight").getAttribute("aria-pressed"), "true");
  assert.ok(pane(a).querySelector('tr.facts.open[data-test="area"]'));
  assert.equal(pane(b).querySelector("tr.facts.open"), null);
  assert.ok(
    pane(b)
      .querySelector(".rdetail .readout")
      .title.startsWith("tt, 27 °C, iin 20 uA"),
  );
  assert.ok(!pane(b).querySelector("details.rnotes").open);
  // Their components are two, and neither names anything on the window.
  assert.notEqual(pane(a)._x_dataStack[0], pane(b)._x_dataStack[0]);
  assert.deepEqual(
    Object.keys(dom.window).filter((k) => /ledare|spec|bench|results/i.test(k)),
    [],
  );
  // The page's rules reach into neither view, and the view's own reach
  // nothing of the page's: its rules, in its shadow root, style its heading
  // rows and its code alone.
  for (const root of [a, b]) {
    assert.notEqual(style(pane(root)).display, "none");
    const cell = pane(root).querySelector("table.lines td");
    assert.notEqual(style(cell).color, "rgb(255, 0, 0)");
  }
  const ours = pane(a).querySelector("tr.group > td");
  assert.equal(style(ours).fontWeight, "600");
  assert.equal(style(ours).fontSize, "12px");
  const claim = pane(a).querySelector(".rdetail code.claim");
  assert.notEqual(style(claim).fontSize, "40px");
  const theirs = doc.getElementById("their-td");
  assert.equal(style(theirs).color, "rgb(255, 0, 0)");
  assert.notEqual(style(theirs).fontWeight, "600");
  assert.notEqual(style(theirs).fontSize, "12px");
  assert.equal(style(doc.getElementById("their-code")).fontSize, "40px");
});

test("a view whose data can't be read keeps what the server wrote, and the page's other view works", async () => {
  // Its own data, the host's last JSON, cut short.
  const whole = specView("a", "", false);
  const at = whole.lastIndexOf('<script type="application/json">');
  const end = whole.indexOf("</script>", at);
  const broken =
    whole.slice(0, at) +
    '<script type="application/json">{"fixtures": ' +
    whole.slice(end);
  const dom = await load(broken + specView("b", "response/gain", false));
  const a = viewOf(dom.window.document, "a");
  // Its lines and sentence as the server wrote them, no component.
  assert.equal(pane(a), null);
  assert.ok(a.querySelector(".shell > .static .needs"));
  // The other view is its own: mounted, its line open.
  const b = viewOf(dom.window.document, "b");
  assert.equal(chosen(b), "response/gain");
});
