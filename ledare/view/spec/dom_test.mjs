// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Updating in place: a click's node stays the same.
// Of js/dom.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  button,
  cells,
  click,
  load,
  opView,
  pane,
  row,
  viewOf,
} from "./testing.mjs";

test("a click updates the results in place: the tab, the row, the grid's cell and the switch that it was on stay the same node", async () => {
  const dom = await load(opView(), "#result:response/gain@0");
  const root = viewOf(dom.window.document, "a");
  const same = async (find, what) => {
    const before = find();
    assert.ok(before, what);
    await click(dom, before);
    assert.equal(find(), before, what + " is the same node");
    assert.ok(before.isConnected, what);
  };
  await same(() => button(root, "tab", "schem"), "the Schematic tab");
  await same(() => button(root, "tab", "how"), "How it is measured");
  await same(() => button(root, "tab", "across"), "Across conditions");
  await same(() => cells(row(root, "response/high"))[0], "a row's name");
  await same(() => cells(row(root, "response/gain"))[3], "a row's value");
  same(
    () => pane(root).querySelector('.rdetail [data-cond="1"]'),
    "a cell of the conditions",
  );
  await same(() => button(root, "stage", "s"), "the stage's switch");
  await same(() => button(root, "sort", "tight"), "the order's switch");
  await same(() => button(root, "sort", "spec"), "the order's switch back");
  // And the table's rows are where they were, but for a new order.
  const first = pane(root).querySelector("tr.row");
  await click(dom, cells(row(root, "sweep/level"))[0]);
  assert.equal(pane(root).querySelector("tr.row"), first);
});
