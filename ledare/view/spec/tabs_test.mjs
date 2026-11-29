// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The tab row: one place for every tab of every line.
// Of js/tabs.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  FIGURES,
  button,
  cells,
  click,
  load,
  pane,
  row,
  specView,
  viewOf,
} from "./testing.mjs";

test("the tab row stands at one place for every tab and every line", async () => {
  const dom = await load(specView("a", "response/gain", false, FIGURES));
  const root = viewOf(dom.window.document, "a");
  const place = () => {
    const detail = pane(root).querySelector(".rdetail");
    const tabs = detail.querySelector(":scope > .dtabs");
    const body = detail.querySelector(":scope > .dbody");
    return {
      before: !!tabs && !!body && !!(tabs.compareDocumentPosition(body) & 4),
      index: Array.from(detail.children).indexOf(tabs),
      inside: detail.querySelectorAll(".dright > .rtabs").length,
    };
  };
  const first = place();
  assert.ok(first.before);
  assert.equal(first.inside, 0);
  for (const tab of ["across", "how", "curve"]) {
    await click(dom, button(root, "tab", tab));
    assert.deepEqual(place(), first, tab);
  }
  await click(dom, cells(row(root, "mismatch/spread"))[1]);
  await click(dom, button(root, "tab", "how"));
  assert.ok(place().before);
  assert.equal(place().inside, 0);
});
