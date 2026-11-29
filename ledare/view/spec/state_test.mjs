// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The selection's state as the component holds it, and its transitions:
// a line opened, closed and switched, each line's detail kept while
// closed, the stage and the order the page's, and the keys.
// Of js/state.mjs, with js/detail.mjs's and js/selectors.mjs's
// transitions and js/component.mjs's keys, in Node on a view of results.
import assert from "node:assert/strict";
import test from "node:test";
import { RESULTS, unitView } from "./testing.mjs";

unitView(RESULTS);
const held = await import("./js/state.mjs");
const { component } = await import("./js/component.mjs");
const { closeLine, openLine } = await import("./js/detail.mjs");
const { toggleLine } = await import("./js/selectors.mjs");
const { ordered, rows } = await import("./js/model.mjs");

// The component's state, as Alpine holds it once mounted.
const state = component();
state.$nextTick = () => {};
held.setR(state);
// The state that the modules read, the component once set (a live binding).
const R = state;
const key = (name) =>
  state.key({ key: name, target: { tagName: "DIV" }, preventDefault() {} });

test("a line opens at its condition and tab, another switches to it, and each is as it was left", () => {
  openLine("response/gain", { cond: 2, tab: "across" });
  assert.deepEqual(
    [R.sel, R.cond, R.tab, R.focus],
    ["response/gain", 2, "across", "response/gain"],
  );
  openLine("response/high");
  assert.deepEqual([R.sel, R.cond, R.tab], ["response/high", null, null]);
  R.vec = "v(out)";
  openLine("response/gain");
  assert.deepEqual(
    [R.sel, R.cond, R.tab, R.vec],
    ["response/gain", 2, "across", null],
  );
  // Closed and opened again, the same.
  closeLine();
  assert.equal(R.sel, null);
  openLine("response/gain");
  assert.deepEqual([R.cond, R.tab], [2, "across"]);
  openLine("response/high");
  assert.equal(R.vec, "v(out)");
});

test("a toggle closes the open line and opens another; closing what is closed does nothing", () => {
  openLine("response/gain");
  toggleLine("response/gain");
  assert.equal(R.sel, null);
  toggleLine("response/gain");
  assert.equal(R.sel, "response/gain");
  toggleLine("response/high");
  assert.equal(R.sel, "response/high");
  closeLine();
  closeLine();
  assert.equal(R.sel, null);
});

test("the stage and the order are the page's: a line's detail keeps neither", () => {
  openLine("response/gain");
  R.stage = "s";
  R.sort = "tight";
  openLine("response/high");
  openLine("response/gain");
  assert.deepEqual([R.stage, R.sort], ["s", "tight"]);
  R.stage = "x";
  R.sort = "spec";
});

test("the arrows move the focus over the rows in their order; Enter opens, Escape closes and keeps the focus", () => {
  closeLine();
  state.focus = null;
  const keys = ordered(rows()).map((r) => r.key);
  key("ArrowDown");
  assert.equal(state.focus, keys[0]);
  key("ArrowDown");
  assert.equal(state.focus, keys[1]);
  key("ArrowUp");
  key("ArrowUp");
  assert.equal(state.focus, keys[0]);
  // Past the first, nothing moves.
  key("ArrowUp");
  assert.equal(state.focus, keys[0]);
  key("Enter");
  assert.equal(R.sel, keys[0]);
  key(" ");
  assert.equal(R.sel, null);
  key("Enter");
  key("Escape");
  assert.deepEqual([R.sel, state.focus], [null, keys[0]]);
  // From the last row up: the arrows start at the end.
  state.focus = null;
  key("ArrowUp");
  assert.equal(state.focus, keys[keys.length - 1]);
});
