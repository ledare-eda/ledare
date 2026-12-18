// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// What the schematic view marks, tells and follows of what is pointed at and
// selected: one code for the Alpine panel's component (panel.mjs) and for a
// view without a panel, as of a scene alone (`plain`), which runs in plain
// script, as no Alpine need be on its page.

import { addListener } from "../../common/js/listeners.mjs";
import {
  matchesProbe,
  probeGroupOf,
  tagProbeDetail,
} from "../../common/js/probe.mjs";
import { createLevels } from "./levels.mjs";

// The gap kept below the breadcrumb's row at the fit, in CSS pixels, as
// the row stands that far from the frame's top.
const ROW_GAP = 6;

// The part or net that a drawing's element names, nearest it.
export function named(svg, target) {
  const el =
    target && typeof target.closest === "function"
      ? target.closest("[data-part], [data-net]")
      : null;
  if (!el || !svg.contains(el)) return null;
  if (el.dataset.net !== undefined && !el.dataset.part) {
    return { kind: "net", name: el.dataset.net };
  }
  return { kind: "part", name: el.dataset.part };
}

export function same(a, b) {
  return a === b || (!!a && !!b && a.kind === b.kind && a.name === b.name);
}

// `object[key]` where `key` is the object's own: a part, a net or a port may
// be named as a property that every object inherits, `constructor`.
export function own(object, key) {
  return object && Object.hasOwn(object, key) ? object[key] : undefined;
}

// The drawing's elements of each net and each part, which a paint marks.
export function indexDrawing(svg) {
  const nets = new Map();
  const parts = new Map();
  const add = (map, key, el) => {
    if (!map.has(key)) map.set(key, []);
    map.get(key).push(el);
  };
  svg
    .querySelectorAll(
      ".wire[data-net], .junction[data-net], .label[data-net], .flag[data-net], .pin-target[data-net]",
    )
    .forEach((el) => add(nets, el.dataset.net, el));
  svg
    .querySelectorAll(".part[data-part]")
    .forEach((el) => add(parts, el.dataset.part, el));
  return { nets, parts };
}

// What a view marks on its drawing: what is selected, what is pointed
// at, and an intent's parts, nets and marks, each in its colour. The rest
// stays as it is drawn: dimming it made the drawing's overlapping lines
// show through each other, and the colours are plain enough.
// Fills the marks' `frame-wires`, clipped to the boxes of the intents that are
// shown, with a copy of each of the drawing's wires and junctions, so that
// inside a dashed box the wires take the intent's colour as its parts do.
// Returns the copies of each net.
function copyWires(svg, marks) {
  const copies = new Map();
  const group = marks && marks.querySelector(":scope > g.frame-wires");
  if (!group) return copies;
  const originals = svg.querySelectorAll(
    ".wire[data-net], .junction[data-net]",
  );
  for (const el of originals) {
    const copy = el.cloneNode(false);
    group.appendChild(copy);
    if (!copies.has(el.dataset.net)) copies.set(el.dataset.net, []);
    copies.get(el.dataset.net).push(copy);
  }
  // The drawing's own wires are hidden inside the boxes of the intents that
  // are shown, where their copies stand for them: a copy drawn over its wire
  // would show the wire's soft edge around it. Masked after they are copied,
  // as a copy that carried the mask would be hidden with its wire.
  const outside = marks.querySelector(":scope > mask.outside");
  if (outside) {
    for (const el of originals) el.setAttribute("mask", `url(#${outside.id})`);
  }
  return copies;
}

export function painter(target) {
  const { svg, sr, data, index } = target;
  const marks =
    target.marks !== undefined
      ? target.marks
      : sr && sr.querySelector("svg.marks");
  const copies = copyWires(svg, marks);
  let marked = [];
  let shownMarks = [];
  return (sel, hover, peeked) => {
    for (const el of marked) {
      el.classList.remove("is-sel", "is-hover", "is-intent", "yields");
    }
    for (const el of shownMarks) el.classList.remove("on");
    marked = [];
    shownMarks = [];
    const mark = (els, cls) => {
      for (const el of els || []) {
        el.classList.add(cls);
        marked.push(el);
      }
    };
    const intent = (name) => {
      const it = (data.intents || [])[Number(name)];
      if (!it || !it.present) return;
      for (const part of it.parts) mark(index.parts.get(part), "is-intent");
      for (const net of it.nets) mark(index.nets.get(net), "is-intent");
      const g =
        marks &&
        marks.querySelector(`:scope > g[data-intent="${Number(name)}"]`);
      if (g) {
        g.classList.add("on");
        shownMarks.push(g);
      }
      // Its boxes: holes in the mask of the drawing's wires, and shown in
      // the clip path of their copies.
      const boxes = marks
        ? marks.querySelectorAll(
            `:scope > mask.outside > g[data-intent="${Number(name)}"], ` +
              `:scope > clipPath.inside > rect[data-intent="${Number(name)}"]`,
          )
        : [];
      for (const el of boxes) {
        el.classList.add("on");
        shownMarks.push(el);
      }
    };
    const markPortGroup = (name, cls) => {
      const members = own(data.portGroups, name) || [];
      for (const net of members) mark(index.nets.get(net), cls);
    };
    if (sel) {
      if (sel.kind === "part") mark(index.parts.get(sel.name), "is-sel");
      else if (sel.kind === "net") mark(index.nets.get(sel.name), "is-sel");
      else if (sel.kind === "port-group") markPortGroup(sel.name, "is-sel");
      else if (sel.kind === "intent") intent(sel.name);
    }
    for (const it of [hover, peeked]) {
      if (!it) continue;
      if (it.kind === "intent") intent(it.name);
      else if (it.kind === "part") mark(index.parts.get(it.name), "is-hover");
      else if (it.kind === "net") mark(index.nets.get(it.name), "is-hover");
      else if (it.kind === "port-group") markPortGroup(it.name, "is-hover");
    }
    // A net (or port group's member nets) that is selected or pointed at keeps
    // its own colour inside an intent's boxes too: its copies there yield to
    // it, so the whole net shows.
    for (const it of [sel, hover, peeked]) {
      if (!it) continue;
      if (it.kind === "net") {
        mark(copies.get(it.name), "yields");
      } else if (it.kind === "port-group") {
        for (const net of own(data.portGroups, it.name) || []) {
          mark(copies.get(net), "yields");
        }
      }
    }
  };
}

// The kind and the name of `key`, `net:<name>` or `part:<name>`.
function split(key) {
  const at = key.indexOf(":");
  return at > 0 ? [key.slice(0, at), key.slice(at + 1)] : [null, null];
}

// Tells the page's other views in the same probe group what is selected,
// `sel`, as `ledare:select` on the window: a part's or a net's name, or
// nothing. A view whose host gave the names by which the page's other views
// know its nets and parts (`outside`) tells the first of them, or nothing
// where it has none, and its own as `local`, whether or not it has a group.
export function tell(view, sel, group = probeGroupOf(view.root)) {
  const { win, root, data } = view;
  if ((!group && !data.outside) || typeof win.CustomEvent !== "function")
    return;
  const detail = tagProbeDetail(root, {
    kind: sel ? sel.kind : null,
    name: sel ? sel.name : null,
    source: root.id,
    group,
  });
  if (data.outside) {
    const names = (sel && own(data.outside, sel.kind + ":" + sel.name)) || [];
    [detail.kind, detail.name] = names.length ? split(names[0]) : [null, null];
    detail.local = sel ? { kind: sel.kind, name: sel.name } : null;
  }
  win.dispatchEvent(new win.CustomEvent("ledare:select", { detail }));
}

// What is selected once another view's selection in the same probe group,
// `detail`, is followed where this drawing has what it names, from `sel`:
// nothing but an intent where it tells nothing selected. A view with
// `outside` follows a name by them, and selects nothing where none is the
// name.
export function followed(view, detail, sel, options = {}) {
  const { root } = view;
  const data = options.data || view.data;
  const group =
    options.group !== undefined ? options.group : probeGroupOf(root);
  if (!matchesProbe(root, detail, group)) return sel;
  const kept =
    sel && (sel.kind === "intent" || sel.kind === "port-group") ? sel : null;
  if (!detail.kind) return kept;
  if (data.outside) {
    const key = detail.kind + ":" + detail.name;
    const match = Object.keys(data.outside).find(
      (k) => data.outside[k].indexOf(key) >= 0,
    );
    if (!match) return kept;
    const [kind, name] = split(match);
    return { kind, name };
  }
  const known =
    (detail.kind === "part" && data.parts.includes(detail.name)) ||
    (detail.kind === "net" && data.nets.includes(detail.name));
  return known ? { kind: detail.kind, name: detail.name } : sel;
}

// A view without a panel: what is pointed at and what is selected,
// marked, told and followed as the panel's component does, in plain
// script; its selection, `view.selection()`, and a selection told before
// the view was placed, followed on its host's call, `view.follow(detail)`.
// Its host may be told what is pointed at and what is selected, each a
// part's or a net's name or null, by setting `view.onPoint` and
// `view.onSelect`, and may select, `view.choose(sel)`, as a click does.
//
// Where its parts open levels (`data.instances`, of its own or of its
// host's, `view.shared`), it descends as the panel's view does: a
// double-click on a block, or `Enter` with one selected, opens it; its
// breadcrumb, in its frame, and `Backspace` go up. All of the above is of
// the level shown: what is pointed at and selected is named in its names,
// told and followed in its probe group, and the host is told each change of
// level, `view.onLevel({ path, title })`, `path` the instances entered from
// the root, after which `view.annotate` draws on the level shown. The host
// may go there itself: `view.open(name)`, `view.goTo(depth)`, `view.up()`,
// `view.openPath(names)`, and `view.path()` says where it is. Its frame
// keeps its size at every level (html.rs, `Height::Drawing`).
export function plain(view) {
  const { scroller, win, sr } = view;
  const state = { hover: null, sel: null };
  let nav = null;
  const level = () => (nav ? nav.currentLevel() : null);
  const group = () => (nav ? nav.probeGroup() : probeGroupOf(view.root));
  const update = (hover, sel) => {
    const pointed = !same(hover, state.hover);
    const chosen = !same(sel, state.sel);
    state.hover = hover;
    state.sel = sel;
    const shown = level();
    if (shown) shown.paint(sel, hover, null);
    if (pointed && typeof view.onPoint === "function") view.onPoint(hover);
    if (chosen && typeof view.onSelect === "function") view.onSelect(sel);
  };
  const svgShown = () => (level() || view).svg;
  const attach = (svg) => {
    addListener(view.cleanups, svg, "pointerover", (event) => {
      const hit = named(svg, event.target);
      if (!same(hit, state.hover)) update(hit, state.sel);
    });
    addListener(view.cleanups, svg, "pointerleave", () => {
      if (state.hover) update(null, state.sel);
    });
  };
  // The height of the frame's top row that the breadcrumb and the zoom's
  // buttons stand in, with the gap below them, where the breadcrumb shows.
  const crumbsEl = sr.querySelector(".frame > .crumbs");
  const crumbsRow = () => {
    if (!crumbsEl || crumbsEl.hidden) return 0;
    const float = sr.querySelector(".frame > .float");
    const bottom = (el) => (el ? el.offsetTop + el.offsetHeight : 0);
    const row = Math.max(bottom(crumbsEl), bottom(float));
    return row > 0 ? row + ROW_GAP : 0;
  };
  // Below the root, the breadcrumb's row is kept free at the fit: the level
  // and its annotations fitted beneath it, clear of the breadcrumb and the
  // zoom's buttons, which share the row; at the root, where none shows, the
  // fit is the drawing's own. Measured at each fit, as a copy placed before
  // it is laid out has no row to measure yet.
  if (crumbsEl) view.zoom.setInset(crumbsRow);
  nav = createLevels(view, {
    crumbsEl,
    onInitLevel: (initial) => attach(initial.svg),
    // What is selected and pointed at in the level left is let go, and
    // said so in its probe group, so that no view that follows this one
    // keeps showing what it no longer does.
    onLeave: () => {
      const told = !!state.sel;
      const was = group();
      update(null, null);
      if (told) tell(view, null, was);
    },
    onChange: ({ action, path, restoredInstance }) => {
      // Back at a parent, the block that was open is selected.
      if (action === "goTo" && restoredInstance) {
        const sel = { kind: "part", name: restoredInstance };
        update(state.hover, sel);
        tell(view, sel, group());
      }
      if (typeof view.onLevel === "function") {
        view.onLevel({
          path: path.map((frame) => frame.instance),
          title: nav.currentModule().title,
        });
      }
    },
  });
  view.choose = (sel) => {
    const next = sel ? { kind: sel.kind, name: sel.name } : null;
    if (same(next, state.sel)) return;
    update(state.hover, next);
    tell(view, next, group());
  };
  addListener(view.cleanups, scroller, "click", (event) => {
    if (view.zoom.takeDrag()) return;
    // What is selected stays so when clicked again; a click on nothing lets it go.
    view.choose(named(svgShown(), event.target));
  });
  addListener(view.cleanups, scroller, "dblclick", (event) => {
    const hit = named(svgShown(), event.target);
    if (hit && hit.kind === "part") nav.open(hit.name);
  });
  view.follow = (detail) => {
    const next = followed(view, detail, state.sel, { group: group() });
    if (!same(next, state.sel)) update(state.hover, next);
  };
  addListener(view.cleanups, win, "ledare:select", (event) =>
    view.follow(event.detail),
  );
  view.escape = () => {
    if (!state.sel) return false;
    update(state.hover, null);
    tell(view, null, group());
    return true;
  };
  view.enter = () =>
    !!state.sel && state.sel.kind === "part" && nav.open(state.sel.name);
  view.up = () => nav.up();
  view.open = (name) => nav.open(name);
  view.goTo = (depth) => nav.goTo(depth);
  view.openPath = (names) => nav.openPath(names);
  view.path = () => nav.path();
  view.selection = () => state.sel;
  view.cleanups.push(() => nav.destroy());
}
