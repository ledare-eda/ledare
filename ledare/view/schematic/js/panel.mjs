// The schematic view's Alpine panel component: hover, selection, intent
// pinning, drawing highlight painting, and `ledare:select` cross-probing.
//
// Every property is declared, as a component that a host's own Alpine
// component holds shares any property that it doesn't declare.

import { addListener, clearListeners } from "../../common/js/listeners.mjs";
import { followed, named, painter, same, tell } from "./select.mjs";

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
  const { svg, sr, win } = view;
  const paintWith = painter(view);
  const cleanups = [];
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
      view.selection = () => this.sel;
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

    // Tells the page's other views in the same probe group what is
    // selected (select.mjs, `tell`).
    announce() {
      tell(view, this.sel && this.sel.kind !== "intent" ? this.sel : null);
    },

    // Follows another view's selection within the same probe group, where
    // this drawing has what it names (select.mjs, `followed`).
    follow(detail) {
      const next = followed(view, detail, this.sel);
      if (next !== this.sel) this.sel = next;
    },

    // Marks the drawing (select.mjs, `painter`), and shows a pinned
    // intent's row.
    paint() {
      const sel = this.sel;
      paintWith(sel, this.hover, this.peeked);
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
    },
  };
}
