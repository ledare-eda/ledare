// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The Across conditions tab.
// Of js/tab_across.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import { cells, click, load, pane, row, specView, viewOf } from "./testing.mjs";

test("across conditions: a line a corner against temperature, or a row a condition", async () => {
  const dom = await load(specView("a", "response/gain@worst", false));
  const root = viewOf(dom.window.document, "a");
  const detail = pane(root).querySelector(".rdetail");
  assert.equal(
    detail.querySelector('[data-set="tab"][aria-pressed="true"]').dataset.v,
    "across",
  );
  const plot = detail.querySelector("svg.plot");
  assert.equal(plot.querySelectorAll("polyline").length, 2);
  assert.equal(plot.querySelectorAll("polyline.main").length, 1);
  assert.equal(plot.querySelectorAll("circle.pt").length, 4);
  assert.equal(plot.querySelector("circle.pt.pick").dataset.cond, "1");
  // A point chooses its condition and keeps the tab.
  await click(dom, plot.querySelector('circle.pt[data-cond="3"]'));
  assert.equal(pane(root).querySelector(".cgrid td.pick").dataset.cond, "3");
  assert.ok(pane(root).querySelector(".rdetail svg.plot"));
  // Conditions of another axis: a list, the tightest first, and a dot plot.
  await click(dom, cells(row(root, "sweep/level"))[1]);
  const list = pane(root).querySelector(".rdetail table.cgrid.list");
  const names = Array.from(list.querySelectorAll("td.nm")).map(
    (t) => t.textContent,
  );
  assert.deepEqual(names, ["iin 20 uA", "1.1x supply, iin 5 uA", "iin 5 uA"]);
  assert.ok(list.querySelector("td.out"));
  assert.equal(
    pane(root).querySelectorAll(".rdetail svg.plot circle.pt").length,
    3,
  );
});
