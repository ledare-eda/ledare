// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Selectors and the hash: what `--focus`, the page's hash and a link
// name, the hash kept as the last line opened or changed, and the page's
// `ledare:select` lighting the roles that bind a selected net.

import { probeGroupOf } from "../../common/js/probe.mjs";
import {
  data,
  judged,
  keyOf,
  lineOf,
  listen,
  page,
  root,
  sr,
  unescapeName,
  win,
} from "./context.mjs";
import { closeLine, openLine } from "./detail.mjs";
import { model, rows } from "./model.mjs";
import { R } from "./state.mjs";
import { wholeSoon } from "./whole_pixels.mjs";

// The number that `text` writes, as a selector's condition writes one:
// digits, signed, with a point and an exponent or without, and nothing
// else; else null (select.rs, `number`).
const NUMBER = /^[+-]?(\d+(\.\d*)?|\.\d+)([eE][+-]?\d+)?$/;
const number = (text) => (NUMBER.test(text) ? Number(text) : null);

// The index of the condition of `test` that `named` names, as select.rs's
// `condition_index` reads it: its index, digits alone, `worst`, or words,
// split at `,`, trimmed and in small letters, that it alone has: a corner,
// a passive corner, a temperature in °C, a number and `°c`, `c`, `°` or
// nothing after it, a supply as a scale, a number and `x`, and an axis of
// the block's own as `name=value`.
function conditionIndex(test, named, line) {
  const conditions = (data.tests[test] || {}).c || [];
  if (/^\d+$/.test(named)) {
    const i = Number(named);
    return i < conditions.length ? i : null;
  }
  if (named === "worst") {
    const found = lineOf(judged(), line) || lineOf("s", line);
    return found && found.w >= 0 ? found.w : null;
  }
  const words = named
    .toLowerCase()
    .split(",")
    .map((w) => w.trim())
    .filter(Boolean);
  const matches = (c, word) => {
    const degrees = number(word.replace(/(°c|c|°)$/, "").trim());
    const scale = /x$/.test(word) ? number(word.slice(0, -1).trim()) : null;
    const swept = c[6].toLowerCase().split(", ").filter(Boolean);
    return (
      word === c[1] ||
      (c[2] !== "" && word === c[2]) ||
      (degrees !== null && degrees === c[3]) ||
      (scale !== null && Math.abs(scale - c[4]) < 1e-9) ||
      swept.some((s) => s === word || s.replace(/ /g, "") === word)
    );
  };
  const found = [];
  conditions.forEach((c, i) => {
    if (words.every((w) => matches(c, w))) found.push(i);
  });
  return found.length === 1 ? found[0] : null;
}

// The first line, in the spec's order, that a measurement measures that
// `reads` holds of its name.
function firstLine(reads) {
  for (const row of model())
    if (
      (row.spec ? row.spec.m : []).some((m) =>
        reads((row.measures[m] || [])[0]),
      )
    )
      return row.key;
  return null;
}

// The test and the key of the line that `written`, `test/row` of a
// selector, names, its row's name decoded, or null of no test (select.rs,
// `line_of`).
function lineNamed(written) {
  const slash = written.indexOf("/");
  if (slash <= 0) return null;
  const test = written.slice(0, slash);
  return { test, key: keyOf(test, unescapeName(written.slice(slash + 1))) };
}

// Whether `map`, of the page's data, has its own `key`, as no inherited
// property of an object is a name of the view.
const has = (map, key) => Object.prototype.hasOwnProperty.call(map || {}, key);

// The key that `selector` names, as select.rs resolves it, or null:
// `results`, `rest`, `test:<name>`, a line `result:<test>/<label>` and
// its condition, `@<index>`, or `how:<test>/<label>`; and of the
// sections that the view no longer has, the nearest thing. It is split at
// its delimiters as written, a leading `#`, its prefix's `:`, its line's
// `/` and its condition's `@`, then its row's name and its condition
// decoded, as a row's name writes them escaped (`escapeName`).
export function resolve(selector) {
  let s = (selector || "").trim();
  if (s[0] === "#") s = s.slice(1);
  if (s === "") return null;
  if (s === "results" || s === "rest") return s;
  const colon = s.indexOf(":");
  const prefix = colon > 0 ? s.slice(0, colon) : "";
  const name = colon > 0 ? s.slice(colon + 1) : s;
  const lines = model().map((r) => r.key);
  const at = name.indexOf("@");
  if (
    (prefix === "" || prefix === "result" || prefix === "expect") &&
    at >= 0
  ) {
    const line = lineNamed(name.slice(0, at));
    if (!line || lines.indexOf(line.key) < 0) return null;
    const index = conditionIndex(
      line.test,
      unescapeName(name.slice(at + 1)),
      line.key,
    );
    const n = ((data.tests[line.test] || {}).c || []).length;
    if (index === null || index >= n) return null;
    return "result:" + line.key + "@" + index;
  }
  const how = (line) => (line ? "how:" + line : null);
  const measured = (m) => how(firstLine((instance) => instance === m));
  const fixtured = (f) =>
    how(
      firstLine(
        (instance) => (data.measurements[instance] || {}).fixture === f,
      ),
    );
  // The line that the name names, under `of`, where the view has it.
  const line = (of) => {
    const found = lineNamed(name);
    return found && lines.indexOf(found.key) >= 0 ? of + ":" + found.key : null;
  };
  if (prefix === "result" || prefix === "expect") return line("result");
  if (prefix === "how") return line("how");
  if (prefix === "test") return has(data.tests, name) ? s : null;
  if (prefix === "measurement") return measured(name);
  if (prefix === "fixture") return fixtured(name);
  if (prefix === "state" || prefix === "activity") return "rest";
  if (prefix === "list")
    return name === "spec" || name === "bench" ? "results" : null;
  if (prefix) return null;
  if (name === "overview") return "rest";
  if (name.indexOf("/") >= 0) return line("result");
  if (has(data.tests, name)) return "test:" + name;
  if (has(data.measurements, name)) return measured(name);
  if (has(data.fixtures, name)) return fixtured(name);
  // A DC state's or an activity's name, as `--focus` takes it
  // (select.rs): what the results rest on.
  if ((data.hk || []).indexOf(name) >= 0) return "rest";
  return null;
}

// The page's views' selection, `ledare:select` on the window
// ({kind, name, source}), which the fixtures' views tell and follow
// themselves: a net of a fixture that the block under test's port is on
// is the block's net of the port's name; a fixture's own nets and
// sources have no counterpart in another view. What it names lights the
// roles that bind it, of its fixture, and of every fixture where it is a
// port's net.
export let selected = null;
// What the selection names in `fixture`: `{kind, name}` in its own
// names, or null; and the net inside the block that it names, `inner`.
// A fixture's view that tells no `local` shows the block's drawing, which
// its block under test opened: what it names is the block's, as any other
// view's is.
function namedIn(fixture) {
  if (!selected) return null;
  // The view that told it, where it is a copy in this view's shadow root.
  const holder = selected.source && sr.getElementById(selected.source);
  const slot = holder && holder.closest(".slot");
  if (slot && slot.dataset.fixture === fixture && selected.local !== undefined)
    return selected.local;
  if (selected.kind !== "net") return null;
  const ports = (data.fixtures[fixture] || {}).p || {};
  const net = Object.keys(ports).find(
    (n) => ports[n].indexOf(selected.name) >= 0,
  );
  return { kind: "net", name: net || null, inner: selected.name };
}
// Whether the role [field, binds, names, on] binds what `it` names: a
// probe the net inside the block that its path names, of a device's
// terminal or an instance's port the net that it is on (`on`, by its
// position; proposals/done/names_and_terminals.md, step 5).
function binds([, kind, names, on], it) {
  if (!it) return false;
  if (kind === "source") return it.kind === "part" && names.includes(it.name);
  if (kind === "probe")
    return names.some(
      (n, k) =>
        (it.kind === "part" && n.split("/")[0] === it.name) ||
        (it.inner &&
          ((on && on[k]) || n.split("/").slice(1).join(".")) === it.inner),
    );
  return it.kind === "net" && names.includes(it.name);
}
// The roles of the measurements' accounts in `container` that the
// selection names.
export function showNamed(container) {
  for (const tr of container.querySelectorAll("table.roles tr[data-role]")) {
    const holder = tr.closest(".slot[data-card]");
    const m = holder && data.measurements[holder.dataset.card];
    const role = m && m.roles.find((r) => r[0] === tr.dataset.role);
    tr.classList.toggle("hl", !!role && binds(role, namedIn(m.fixture)));
  }
}
// The page's `ledare:select`, which lights the roles that bind what
// another view selected.
export function listenSelect() {
  const group = probeGroupOf(root);
  listen("ledare:select", (event) => {
    const detail = event.detail;
    // Of the block's views' probe group alone, or, where the view has none,
    // of its own copies; an unrelated circuit's selection lights nothing.
    if (
      !detail ||
      (group
        ? detail.group !== group
        : !(detail.source && sr.getElementById(detail.source)))
    )
      return;
    selected = detail.source ? detail : null;
    if (selected && !selected.kind && !selected.local) selected = null;
    showNamed(sr);
  });
}

// In a page of its own, the hash's changes.
export function listenHash() {
  if (page) {
    listen("hashchange", () => {
      const key = resolve(win.location.hash);
      if (key && key !== shownKey) show(key, true);
    });
  }
}

// A line's row clicked or chosen by the keyboard: its detail opened, or
// closed where it is the open one.
export function toggleLine(line) {
  if (R.sel === line) {
    closeLine(true);
    R.focus = line;
    changed({ closed: true });
  } else {
    openLine(line, { user: true });
    changed();
  }
}

// The lines that the open one or the focus names where the check has
// them; else none.
function settle() {
  const all = rows();
  if (R.sel !== null && !all.some((r) => r.key === R.sel)) R.sel = null;
  if (R.focus !== null && !all.some((r) => r.key === R.focus)) R.focus = null;
}

// The key of what the results pane shows.
const resultKey = () =>
  R.sel === null
    ? "results"
    : "result:" + R.sel + (R.cond !== null ? "@" + R.cond : "");

let shownKey = null;

// In a page of its own, the page's hash the key of what it shows.
function keep(key) {
  shownKey = key;
  if (page && win.history && win.history.replaceState) {
    win.history.replaceState(null, "", "#" + key);
  }
}

// The state changed: the lines settled, the hash kept (but where a
// detail closed: it names the line last opened or changed), and the
// page's height a whole pixel once Alpine has drawn it.
export function changed({ closed = false } = {}) {
  settle();
  if (!closed) keep(resultKey());
  wholeSoon();
}

// Shows what `key` names (`resolve`): the table, a line's detail open at
// its condition, or under "How it is measured", a test's heading row
// open, or "What the results rest on" open; `user` where the reader
// followed a link.
export function show(key, user = false) {
  if (!key) return false;
  let match;
  if (key === "rest") {
    R.rest = true;
  } else if (key.indexOf("test:") === 0) {
    // Its heading, in the spec's order, where heading rows are.
    R.sort = "spec";
    R.open.add(key.slice(5));
  } else if ((match = /^how:(.+)$/.exec(key))) {
    openLine(match[1], { tab: "how", user });
  } else if ((match = /^result:(.+?)(?:@(\d+))?$/.exec(key))) {
    openLine(match[1], {
      cond: match[2] === undefined ? undefined : Number(match[2]),
      user,
    });
  } else if (key === "results") {
    // The table alone: no line's detail open.
    closeLine(user);
  } else {
    return false;
  }
  changed();
  return true;
}
