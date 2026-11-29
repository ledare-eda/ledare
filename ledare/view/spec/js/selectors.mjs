// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Selectors and the hash: what `--focus`, the page's hash and a link
// name, the hash kept as the last line opened or changed, and the page's
// `ledare:select` lighting the roles that bind a selected net.

import { probeGroupOf } from "../../common/js/probe.mjs";
import {
  data,
  judged,
  lineOf,
  listen,
  page,
  root,
  sr,
  win,
} from "./context.mjs";
import { closeLine, openLine } from "./detail.mjs";
import { model, rows } from "./model.mjs";
import { R } from "./state.mjs";
import { wholeSoon } from "./whole_pixels.mjs";

// The index of the condition of `test` that `named` names, as select.rs
// resolves it: its index, `worst`, or words that it alone has.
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
    const degrees = word.replace(/°?c$/, "").replace(/°$/, "");
    const swept = c[6].toLowerCase().split(", ").filter(Boolean);
    return (
      word === c[1] ||
      (c[2] && word === c[2]) ||
      (degrees !== "" && Number(degrees) === c[3]) ||
      (/x$/.test(word) && Math.abs(Number(word.slice(0, -1)) - c[4]) < 1e-9) ||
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

// The key that `selector` names, as select.rs resolves it, or null:
// `results`, `rest`, `test:<name>`, a line `result:<test>/<label>` and
// its condition, `@<index>`, or `how:<test>/<label>`; and of the
// sections that the view no longer has, the nearest thing.
export function resolve(selector) {
  let s = (selector || "").trim().replace(/^#/, "");
  try {
    s = decodeURIComponent(s);
  } catch {
    // Left as written.
  }
  if (s === "") return null;
  if (s === "results" || s === "rest") return s;
  if (s === "overview") return "rest";
  if (/^list:(spec|bench)$/.test(s)) return "results";
  const lines = model().map((r) => r.key);
  const at = s
    .replace(/^result:/, "")
    .replace(/^expect:/, "")
    .split("@");
  if (at.length === 2 && at[0].indexOf("/") > 0) {
    const test = at[0].slice(0, at[0].indexOf("/"));
    const index = conditionIndex(test, at[1], at[0]);
    const n = ((data.tests[test] || {}).c || []).length;
    if (index === null || lines.indexOf(at[0]) < 0 || index >= n) return null;
    return "result:" + at[0] + "@" + index;
  }
  const colon = s.indexOf(":");
  const prefix = colon > 0 ? s.slice(0, colon) : "";
  const name = colon > 0 ? s.slice(colon + 1) : s;
  const how = (line) => (line ? "how:" + line : null);
  const measured = (m) => how(firstLine((instance) => instance === m));
  const fixtured = (f) =>
    how(
      firstLine(
        (instance) => (data.measurements[instance] || {}).fixture === f,
      ),
    );
  if (prefix === "result" || prefix === "expect")
    return lines.indexOf(name) >= 0 ? "result:" + name : null;
  if (prefix === "how") return lines.indexOf(name) >= 0 ? s : null;
  if (prefix === "test") return data.tests[name] ? s : null;
  if (prefix === "measurement") return measured(name);
  if (prefix === "fixture") return fixtured(name);
  if (prefix === "state" || prefix === "activity") return "rest";
  if (prefix) return null;
  if (name.indexOf("/") >= 0)
    return lines.indexOf(name) >= 0 ? "result:" + name : null;
  if (data.tests[name]) return "test:" + name;
  if (data.measurements[name]) return measured(name);
  if (data.fixtures[name]) return fixtured(name);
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
// Whether the role [field, binds, names] binds what `it` names.
function binds([, kind, names], it) {
  if (!it) return false;
  if (kind === "source") return it.kind === "part" && names.includes(it.name);
  if (kind === "probe")
    return names.some(
      (n) =>
        (it.kind === "part" && n.split(".")[0] === it.name) ||
        (it.inner && n.split(".").slice(1).join(".") === it.inner),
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
