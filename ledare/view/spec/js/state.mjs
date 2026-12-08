// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The selection's state, which the Alpine component holds once mounted,
// and its defaults before; the memos that keep what the markup binds the
// same while the selection is; and the detail's element.

import { judged } from "./context.mjs";

// What the results pane shows: the check whose figures it judges, the
// lines' order, the chosen line (`test/label`), its chosen condition, or
// its worst where none is chosen, and the detail's tab.
// The selection's state: its defaults until the component, its reactive
// object, holds it.
export let R = {
  stage: judged(),
  sort: "spec",
  sel: null,
  cond: null,
  tab: null,
  // The vector that the Curve tab shows, where one is chosen.
  vec: null,
  // What the Curve tab shows where a line has both: its type's figure,
  // "figure", or the saved vectors, "vectors".
  cview: "figure",
  // What the Schematic tab shows of a noise line: each device's share of
  // the noise, "noise", or the voltages and currents, "v"; and the device
  // chosen in it.
  ov: null,
  opm: null,
  dev: null,
  // The chosen member on the Samples tab of an `every(...)` line, or null
  // for the judged member.
  member: null,
  // The line that the keyboard's marker is on.
  focus: null,
  // The tests whose heading rows are open, whether the top-row Children box
  // is open, whether "What the results rest on" is, whether a line's detail's
  // test's facts are, and whether where its limit comes from is.
  open: new Set(),
  childrenOpen: false,
  rest: false,
  more: false,
  read: false,
  // The characters that the line names give up so that the table fits its
  // frame, as the browser lays it out (table.mjs, `fitTable`).
  squeeze: 0,
  // The pane's width that the table is fitted to, 0 before it has one.
  fitWidth: 0,
  // Whether the open detail's claim stands shortened on its line.
  cut: false,
};

// The value of `make()` kept while `key` is the same, by `name`: what the
// template binds many times over, made once per state of the selection.
const memos = new Map();
export function memo(name, key, make) {
  const last = memos.get(name);
  if (last && last.key === key) return last.value;
  const value = make();
  memos.set(name, { key, value });
  return value;
}

// An object that Alpine's proxies leave as it is: the page's data and
// what is made of it, which the component reads and never watches.
export const unwatched = (value) => {
  if (
    value &&
    typeof value === "object" &&
    !Object.isFrozen(value) &&
    !Object.prototype.hasOwnProperty.call(value, "__v_skip")
  )
    Object.defineProperty(value, "__v_skip", { value: true });
  return value;
};

// The selection state's own object, unwatched, where a function must read
// it without the component's effects depending on what it reads: the
// object that `component` gave Alpine, which Alpine's reactive proxy
// wraps and writes through (`this` in its methods is a proxy of the
// proxies, which `Alpine.raw` doesn't unwrap); before mount, the defaults.
export let unwatchedState = null;
export function setR(state) {
  R = state;
}
export function setUnwatched(state) {
  unwatchedState = state;
}
export const quiet = () => unwatchedState || R;

// The detail's element, which moves into the open line's row, and where
// it waits while none is open.
export let detailEl = null;
export let detailHold = null;
export function setDetail(el, hold) {
  detailEl = el;
  detailHold = hold;
}
