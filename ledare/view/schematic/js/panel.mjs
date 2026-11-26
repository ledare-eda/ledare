// The schematic view's Alpine panel component: hover, selection, intent
// pinning, drawing highlight painting, and `ledare:select` cross-probing.
//
// Every property is declared, as a component that a host's own Alpine
// component holds shares any property that it doesn't declare.

import { addListener, clearListeners } from "../../common/js/listeners.mjs";
import {
  announceProbe,
  matchesProbe,
  probeGroupOf,
} from "../../common/js/probe.mjs";

// The part or net that a drawing's element names, nearest it.
function named(svg, target) {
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

function same(a, b) {
  return a === b || (!!a && !!b && a.kind === b.kind && a.name === b.name);
}

// The drawing's elements of each net and each part, which a paint marks.
function indexDrawing(svg) {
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

// What the panel says of a link of its inspector, or of a row.
function linked(el) {
  if (!el) return null;
  if (el.dataset.net !== undefined)
    return { kind: "net", name: el.dataset.net };
  if (el.dataset.part !== undefined)
    return { kind: "part", name: el.dataset.part };
  if (el.dataset.intent !== undefined)
    return { kind: "intent", name: el.dataset.intent };
  return null;
}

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

// Scrolls the list of intents, `panel`, where the row `row` isn't whole in
// it, as little as shows the row with `ROOM` of the list beyond it: up and
// down where the list stands as a column, across where it is the narrow
// layout's strip. A row that is whole in the list leaves it where it is. The
// list alone is scrolled, by its own offsets: `scrollIntoView` would scroll
// every ancestor too, the page that holds the view among them. A host may
// scale the view, so the rectangles' distances, in the page's pixels, are
// taken in the list's own, in which its offsets count. Under a transform
// that is no scale, a turn or a skew, the rectangles don't say where the
// row is in the list: a scroll that left the row further out is undone, so
// that the list is never worse off. Returns whether the list was laid out to
// measure: one that isn't, in a host not shown, has rectangles of no size.
const ROOM = 6;

// The part of the list's rectangle `list` that shows its rows, within its
// borders and scrollbars, at the scales `across` and `down`; `list` itself
// where the list's own box can't be read.
function showing(panel, list, across, down) {
  if (!(panel.clientWidth > 0 && panel.clientHeight > 0)) return list;
  const left = list.left + panel.clientLeft * across;
  const top = list.top + panel.clientTop * down;
  return {
    left,
    top,
    right: left + panel.clientWidth * across,
    bottom: top + panel.clientHeight * down,
  };
}

// How far `at` reaches out of `within`, across and down together.
function out(within, at) {
  return (
    Math.max(0, within.left - at.left) +
    Math.max(0, at.right - within.right) +
    Math.max(0, within.top - at.top) +
    Math.max(0, at.bottom - within.bottom)
  );
}

function reveal(panel, row) {
  const list = panel.getBoundingClientRect();
  if (!(list.width > 0 && list.height > 0)) return false;
  const across = panel.offsetWidth > 0 ? list.width / panel.offsetWidth : 1;
  const down = panel.offsetHeight > 0 ? list.height / panel.offsetHeight : 1;
  const within = showing(panel, list, across, down);
  const at = row.getBoundingClientRect();
  const before = [panel.scrollLeft, panel.scrollTop, out(within, at)];
  if (at.top < within.top) {
    panel.scrollTop -= (within.top - at.top) / down + ROOM;
  } else if (at.bottom > within.bottom) {
    panel.scrollTop += (at.bottom - within.bottom) / down + ROOM;
  }
  if (at.left < within.left) {
    panel.scrollLeft -= (within.left - at.left) / across + ROOM;
  } else if (at.right > within.right) {
    panel.scrollLeft += (at.right - within.right) / across + ROOM;
  }
  if (out(within, row.getBoundingClientRect()) > before[2]) {
    panel.scrollLeft = before[0];
    panel.scrollTop = before[1];
  }
  return true;
}

export function component(view) {
  const { svg, root, sr, win, data } = view;
  const marks = sr.querySelector("svg.marks");
  const index = indexDrawing(svg);
  const copies = copyWires(svg, marks);
  const cleanups = [];
  let marked = [];
  let shownMarks = [];
  // The intent whose row the list was last scrolled to: a pinned intent's
  // row is shown once, when it is pinned, and the reader scrolls on freely.
  let revealed = null;
  // One pinned while the list wasn't laid out, in a host not shown: its row
  // is shown when the list gets its size, which `sized` watches for. Not at
  // a later paint, which the pointer on another row would cause, moving the
  // list under it.
  let pending = null;
  let sized = null;
  const panel = sr.querySelector(".sidebar > .panel");
  const rowOf = (name) =>
    panel && panel.querySelector(`.row-btn[data-intent="${name}"]`);
  const await_size = () => {
    if (sized || !panel || typeof win.ResizeObserver !== "function") return;
    sized = new win.ResizeObserver(() => {
      if (pending === null) return;
      const row = rowOf(pending);
      if (!row || reveal(panel, row)) pending = null;
    });
    sized.observe(panel);
    cleanups.push(() => sized.disconnect());
  };

  return {
    // What the pointer is on in the drawing or the list of intents,
    // which the inspector shows.
    hover: null,
    // What the pointer is on among the inspector's links, which the
    // drawing marks and the inspector doesn't follow, so that it stays.
    peeked: null,
    // What is selected: a part, a net or an intent, by kind and name (an
    // intent's name is its index in the file's list).
    sel: null,

    init() {
      addListener(cleanups, svg, "pointerover", (event) => {
        const hit = named(svg, event.target);
        if (!same(hit, this.hover)) this.hover = hit;
      });
      addListener(cleanups, svg, "pointerleave", () => {
        if (this.hover && this.hover.kind !== "intent") this.hover = null;
      });
      addListener(cleanups, view.scroller, "click", (event) => {
        if (view.zoom.takeDrag()) return;
        this.select(named(svg, event.target));
      });
      addListener(cleanups, win, "ledare:select", (event) =>
        this.follow(event.detail),
      );
      view.escape = () => {
        if (!this.sel) return false;
        this.sel = null;
        this.announce();
        return true;
      };
    },

    destroy() {
      clearListeners(cleanups);
      view.escape = () => false;
    },

    // What the inspector shows: what is pointed at, else what is
    // selected, else the block.
    get focus() {
      return this.hover || this.sel;
    },

    shows(el) {
      const focus = this.focus;
      if (!focus) return el.dataset.kind === "idle";
      return el.dataset.kind === focus.kind && el.dataset.name === focus.name;
    },

    pinned(el) {
      return (
        !!this.sel &&
        this.sel.kind === "intent" &&
        this.sel.name === el.dataset.intent
      );
    },

    point(el) {
      this.hover = el ? linked(el) : null;
    },

    pin(el) {
      const it = linked(el);
      this.sel = same(it, this.sel) ? null : it;
      this.announce();
    },

    // Selects `it`, a part or a net, or nothing; again, nothing.
    select(it) {
      this.sel = !it || same(it, this.sel) ? null : it;
      this.announce();
    },

    jump(event) {
      const button =
        event.target.closest && event.target.closest("button.jump");
      if (!button) return;
      this.peeked = null;
      this.hover = null;
      const it = linked(button);
      if (it) {
        this.sel = it;
        this.announce();
      }
    },

    peek(event) {
      const button =
        event && event.target.closest
          ? event.target.closest("button.jump")
          : null;
      const it = button ? linked(button) : null;
      if (!same(it, this.peeked)) this.peeked = it;
    },

    // Tells the page's other views in the same probe group what is selected,
    // as `ledare:select` on the window: a part's or a net's name, or nothing.
    announce() {
      const sel = this.sel && this.sel.kind !== "intent" ? this.sel : null;
      announceProbe(win, root, {
        kind: sel ? sel.kind : null,
        name: sel ? sel.name : null,
        group: probeGroupOf(root),
      });
    },

    // Follows another view's selection within the same probe group, where
    // this drawing has what it names.
    follow(detail) {
      if (!matchesProbe(root, detail, probeGroupOf(root))) return;
      if (!detail.kind) {
        if (this.sel && this.sel.kind !== "intent") this.sel = null;
        return;
      }
      const known =
        (detail.kind === "part" && data.parts.includes(detail.name)) ||
        (detail.kind === "net" && data.nets.includes(detail.name));
      if (known) this.sel = { kind: detail.kind, name: detail.name };
    },

    // Marks the drawing: what is selected, what is pointed at, and an
    // intent's parts, nets and marks, each in its colour. The rest stays
    // as it is drawn: dimming it made the drawing's overlapping lines
    // show through each other, and the colours are plain enough.
    paint() {
      const sel = this.sel;
      const hover = this.hover;
      const peeked = this.peeked;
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
        const it = data.intents[Number(name)];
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
      if (sel) {
        if (sel.kind === "part") mark(index.parts.get(sel.name), "is-sel");
        else if (sel.kind === "net") mark(index.nets.get(sel.name), "is-sel");
        else if (sel.kind === "intent") intent(sel.name);
      }
      for (const it of [hover, peeked]) {
        if (!it) continue;
        if (it.kind === "intent") intent(it.name);
        else if (it.kind === "part") mark(index.parts.get(it.name), "is-hover");
        else if (it.kind === "net") mark(index.nets.get(it.name), "is-hover");
      }
      // A pinned intent's row is in view in its list, however it was pinned:
      // by its row, which is in view already, by a link in the inspector, or
      // by a script; in the compact and narrow layouts the list shows only
      // some of its rows.
      const pinned = sel && sel.kind === "intent" ? sel.name : null;
      if (pinned !== revealed) {
        pending = null;
        const row = pinned === null ? null : rowOf(pinned);
        if (row && !reveal(panel, row)) {
          pending = pinned;
          await_size();
        }
      }
      revealed = pinned;
      // A net that is selected or pointed at keeps its own colour inside an
      // intent's boxes too: its copies there yield to it, so the whole net
      // shows.
      for (const it of [sel, hover, peeked]) {
        if (it && it.kind === "net") mark(copies.get(it.name), "yields");
      }
    },
  };
}
