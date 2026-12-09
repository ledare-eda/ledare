// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The view's elements and its data: its root, the shadow host, which the
// inline script finds from where it stands or is bound to (html.rs,
// `fragment`), and its shadow root, where the view's elements are; the
// page's data, the templates and the embedded views that the server wrote,
// and the words that every module shares.

import {
  activateEmbeddedViews,
  attachShadow,
  findMountHost,
} from "../../common/js/shadow.mjs";

// A row's name as a selector and a key write it: each of its characters
// that a selector reads otherwise, its delimiters `/`, `@` and `:`, the
// escape's `%`, and whitespace and control characters, which a selector's
// ends are trimmed of, percent-encoded as `encodeURIComponent` writes it.
// A label holds none of them, but a key that only the run knows, which
// `{}` expands, may (select.rs, `escape`).
export const escapeName = (name) =>
  String(name).replace(/[%/@:\s\p{Cc}]/gu, (c) => encodeURIComponent(c));
// A row's name or a condition of a selector, percent-decoded, or as
// written where it is no percent-encoding of UTF-8 text (select.rs,
// `unescape`).
export function unescapeName(part) {
  try {
    return decodeURIComponent(part);
  } catch {
    return part;
  }
}
// The key of the row `name` of `test`, its name escaped (select.rs,
// `line_key`).
export const keyOf = (test, name) => test + "/" + escapeName(name);
// A line's row's key, of its test and its row's name: its row id where a
// label is several rows' (`r`, results.rs `assign_rows`), else its label.
export const rowKey = (line) => keyOf(line.t, line.r || line.l);

export const SVG_NS = "http://www.w3.org/2000/svg";
export const CORNERS = ["tt", "ff", "ss", "fs", "sf"];
export const STAGES = { s: "before layout", x: "after layout" };
// A cell's error where the report holds nothing at its condition.
export const NONE = "no measurement at this condition";
// A cell's error where a post-layout check omitted the condition via `after_layout`.
export const NOT_RUN_AFTER_LAYOUT = "not run after layout";
export const MARGIN_NOTE =
  "The limit differs between conditions: this strip shows the margin, the headroom to the bound that applies, positive inside it, with the bound at 0.";

/* global __ledareHost, __ledareHostId */
export const root = findMountHost(
  document,
  "bench-view",
  "_benchView",
  typeof __ledareHost !== "undefined" ? __ledareHost : null,
  typeof __ledareHostId === "string" ? __ledareHostId : null,
);
// The shadow root, which holds the view's style and markup; its data, the
// fixtures' views and the layout's stay in the host's light DOM.
export const sr = root && attachShadow(root);
// When dynamically inserted (via `innerHTML` or inside an outer Shadow Root),
// activate `.schematic-views` and `.layout-embed` before reading `placer`.
if (root) activateEmbeddedViews(root);
// The views that the page holds, the fixtures' and the layout's, where
// it waits or shows, whose elements, classes and events are their own.
const EMBEDDED = ".schematic-view, .layout-embed, .layout-slot";
export const inEmbedded = (node) =>
  !!(node && node.closest && node.closest(EMBEDDED));
export const own = (selector) =>
  Array.from(sr.querySelectorAll(selector)).filter(
    (el) => !(el.parentElement && inEmbedded(el.parentElement)),
  );
const dataEl =
  root && root.querySelector(':scope > script[type="application/json"]');
export const data = dataEl
  ? JSON.parse(dataEl.textContent)
  : { fixtures: {}, measurements: {} };
data.tests = data.tests || {};
data.results = data.results || {};
// The component's element, once Alpine has mounted it.
export let results = null;
export function setResults(el) {
  results = el;
}
// Each measurement's account, which "How it is measured" shows.
export const cards = sr && sr.querySelector(".shell > template.cards");
// Where each line's limit comes from (live.rs, `limits`): by a row's
// key (`data-limit`), or by an expectation's key that is no label
// (`data-limit-of`), apart, as a key that only the run knows may name a
// row as such an expectation's key is.
const limits = sr && sr.querySelector(".shell > template.limits");
const limitBy = (field, key) =>
  (limits &&
    Array.from(limits.content.children).find(
      (c) => c.dataset[field] === key,
    )) ||
  null;
export const limitOfLine = (key) => limitBy("limit", key);
// A row's account of its limit, as the server names it (live.rs,
// `limit_names`): by its row's key, its own, or by its expectation's key,
// which every row of it, of a collection's keys too, has: `#` and its
// position apart, else its label, which names its own row's account.
export const limitOfRow = (row) => {
  if (!row) return null;
  const own = limitOfLine(row.key);
  if (own || !row.ekey) return own;
  const expectation = keyOf(row.test, row.ekey);
  return limitBy("limitOf", expectation) || limitOfLine(expectation);
};
// The fixtures' views, of which the schematic view's script places
// copies (schematic_view.js, `place`).
const fixtureViews = root && root.querySelector(":scope > .schematic-views");
export const placer = fixtureViews && fixtureViews.ledareSchematicViews;
// The layout's view, which a line that reads the layout shows under its
// "Layout" tab, and where it waits, hidden, while none does.
const layoutHost = root && root.querySelector(":scope > .layout-embed");
export const layoutView = layoutHost && layoutHost.firstElementChild;
export const page = !!root && root.dataset.page === "1";
export const win = document.defaultView;

// A listener of the window's `type` events while the view is on the page:
// removed as soon as its host leaves the page, or an enclosing shadow
// host does, which observers of each root that holds them see: the host's
// own root node, each enclosing shadow host's, up to the document (the
// view's changes, in its own shadow root, wake none), observed again where
// the host moves; and no later event need come. Where no observer is, at
// the first event after it has left.
const listening = [];
let watching = null;
let watched = [];
function letGoAll() {
  for (const [type, handler] of listening.splice(0))
    win.removeEventListener(type, handler);
  if (watching) watching.disconnect();
  watching = null;
  watched = [];
}
// The roots that hold the host: its root node, and each enclosing shadow
// host's, to the document, or to a tree that no document holds.
function chain() {
  const found = [];
  for (let node = root; node;) {
    const at = node.getRootNode();
    found.push(at);
    node = at.host || null;
  }
  return found;
}
function watch() {
  const now = chain();
  if (now.length === watched.length && now.every((at, i) => at === watched[i]))
    return;
  watching.disconnect();
  watched = now;
  for (const at of now)
    watching.observe(at, { childList: true, subtree: true });
}
export function listen(type, handler) {
  const once = (event) => {
    if (!root.isConnected) {
      letGoAll();
      return;
    }
    handler(event);
  };
  win.addEventListener(type, once);
  listening.push([type, once]);
  if (!watching && typeof win.MutationObserver === "function") {
    watching = new win.MutationObserver(() => {
      if (!root.isConnected) letGoAll();
      else watch();
    });
    watch();
  }
}
export const stages = ["s", "x"].filter((k) => data.results[k]);

// The line of `check` of the row's key `key` (`rowKey`).
export function lineOf(check, key) {
  const found = data.results[check];
  if (!found) return undefined;
  return found.lines.find((l) => rowKey(l) === key);
}

// The check whose figures a line's worst and `@worst` are: after layout
// where the view has it.
export const judged = () => (stages.indexOf("x") >= 0 ? "x" : stages[0]);
