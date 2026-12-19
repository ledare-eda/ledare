// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The schematic view's Alpine panel component: hover, selection, intent
// pinning, inspector/sidebar panes per level, and `ledare:select`
// cross-probing. Level switching itself lives in plain script (`levels.mjs`)
// and drawing marking/probing in `select.mjs`.
//
// Every property is declared, as a component that a host's own Alpine
// component holds shares any property that it doesn't declare.

import { addListener, clearListeners } from "../../common/js/listeners.mjs";
import { createLevels } from "./levels.mjs";
import { followed, named, own, same, tell } from "./select.mjs";

// What the panel says of a link of its inspector, or of a row.
function linked(el) {
  if (!el) return null;
  if (el.dataset.net !== undefined)
    return { kind: "net", name: el.dataset.net };
  if (el.dataset.part !== undefined)
    return { kind: "part", name: el.dataset.part };
  if (el.dataset.intent !== undefined)
    return { kind: "intent", name: el.dataset.intent };
  if (el.dataset.portGroup !== undefined)
    return { kind: "port-group", name: el.dataset.portGroup };
  return null;
}

function isLocalOnly(sel) {
  return !!sel && (sel.kind === "intent" || sel.kind === "port-group");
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
  const { sr, win } = view;
  const cleanups = [];
  let nav = null;

  // The intent whose row the list was last scrolled to: a pinned intent's
  // row is shown once, when it is pinned, and the reader scrolls on freely.
  let revealed = null;
  // One pinned while the list wasn't laid out, in a host not shown: its row
  // is shown when the list gets its size, which `sized` watches for. Not at
  // a later paint, which the pointer on another row would cause, moving the
  // list under it.
  let pending = null;
  let pendingModule = 0;
  let sized = null;
  const observedPanels = new Set();

  const awaitSize = (targetPanel) => {
    if (!targetPanel || typeof win.ResizeObserver !== "function") return;
    if (!sized) {
      sized = new win.ResizeObserver(() => {
        if (pending === null || !nav) return;
        const level = nav.levelAt(pendingModule);
        if (!level || !level.panel) return;
        const row = level.panel.querySelector(
          `.row-btn[data-intent="${pending}"]`,
        );
        if (!row || reveal(level.panel, row)) pending = null;
      });
      cleanups.push(() => sized.disconnect());
    }
    if (!observedPanels.has(targetPanel)) {
      observedPanels.add(targetPanel);
      sized.observe(targetPanel);
    }
  };

  return {
    // What the pointer is on in the drawing or the list of intents,
    // which the inspector shows.
    hover: null,
    // What the pointer is on among the inspector's links, which the
    // drawing marks and the inspector doesn't follow, so that it stays.
    peeked: null,
    // What is selected: a part, a net, a port group or an intent, by kind and
    // name (an intent's name is its index in the file's list).
    sel: null,
    // Active sidebar tab: "intents" by default, or "ports".
    tab: "intents",
    // Collapsed port groups keyed by "<moduleIndex>:<groupName>".
    collapsed: {},
    // Index of the active module (0 = root, 1.. = distinct drawn child modules).
    moduleIndex: 0,
    // Active navigation stack of frames (mirrored from `levels.mjs` for Alpine
    // reactivity on parent-net bindings).
    path: [],

    init() {
      const panesEl = sr.querySelector(".body > .panes");
      const rootPane =
        (panesEl && panesEl.querySelector('.level-pane[data-module="0"]')) ||
        panesEl;

      const attachSvg = (svg) => {
        addListener(cleanups, svg, "pointerover", (event) => {
          const hit = named(svg, event.target);
          if (!same(hit, this.hover)) this.hover = hit;
        });
        addListener(cleanups, svg, "pointerleave", () => {
          if (this.hover && !isLocalOnly(this.hover)) this.hover = null;
        });
      };

      nav = createLevels(view, {
        onInitLevel: (level, fragment) => {
          let pane = rootPane;
          if (level.moduleIndex > 0 && fragment && panesEl) {
            pane = fragment.querySelector(".level-pane");
            if (pane) {
              pane.hidden = true;
              panesEl.appendChild(pane);
              if (win.Alpine && typeof win.Alpine.initTree === "function") {
                win.Alpine.initTree(pane);
              }
            }
          }
          level.pane = pane;
          level.panel = pane
            ? pane.querySelector(".sidebar > .panel.intents-panel")
            : null;
          attachSvg(level.svg);
        },
        onLeave: () => {
          // Clears the level's selection before the view leaves it, and says
          // so in the level's probe group, so that no view that follows this
          // one keeps showing what it no longer does.
          this.hover = null;
          this.peeked = null;
          if (!this.sel) return;
          const told = !isLocalOnly(this.sel);
          this.sel = null;
          if (told) this.announce();
        },
        onChange: ({
          action,
          moduleIndex,
          path,
          prevLevel,
          level,
          restoredInstance,
        }) => {
          if (prevLevel && prevLevel.pane) prevLevel.pane.hidden = true;
          if (level && level.pane) level.pane.hidden = false;
          this.path = path;
          this.moduleIndex = moduleIndex;
          revealed = null;
          pending = null;
          if (action === "goTo" && restoredInstance) {
            this.sel = { kind: "part", name: restoredInstance };
            this.announce();
          }
        },
      });

      addListener(cleanups, view.scroller, "click", (event) => {
        if (view.zoom.takeDrag()) return;
        const level = nav.currentLevel();
        if (!level) return;
        this.select(named(level.svg, event.target));
      });
      addListener(cleanups, view.scroller, "dblclick", (event) => {
        const level = nav.currentLevel();
        if (!level) return;
        const hit = named(level.svg, event.target);
        if (hit && hit.kind === "part") {
          this.open(hit.name);
        }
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
      view.enter = () => {
        if (this.sel && this.sel.kind === "part") {
          return this.open(this.sel.name);
        }
        return false;
      };
      view.up = () => this.up();
    },

    destroy() {
      if (nav) {
        nav.destroy();
        nav = null;
      }
      clearListeners(cleanups);
      view.escape = () => false;
      view.enter = () => false;
      view.up = () => false;
    },

    // Descendable child metadata for `instanceName` in the active module, or null.
    childOf(instanceName) {
      return nav ? nav.childOf(instanceName) : null;
    },

    // Descends into `instanceName` if its drawing was supplied.
    open(instanceName) {
      return nav ? nav.open(instanceName) : false;
    },

    // Ascends to breadcrumb `depth` (0 = root).
    goTo(depth) {
      return nav ? nav.goTo(depth) : false;
    },

    // Ascends one level up.
    up() {
      return nav ? nav.up() : false;
    },

    // Parent net bound to a child port in the active navigation frame, or "".
    parentNet(el) {
      const frame =
        this.path.length > 0 ? this.path[this.path.length - 1] : null;
      if (!frame || !el) return "";
      const port = el.dataset.port;
      return (port && own(frame.pinNets, port)) || "";
    },

    // Display name of the immediate parent module in the active navigation frame.
    parentName() {
      const frame =
        this.path.length > 0 ? this.path[this.path.length - 1] : null;
      return frame ? frame.parentTitle : "";
    },

    // Active cross-probing group: root's host attribute at depth 0, or the
    // child module's own `<child block>@<pdk>` group when descended.
    probeGroup() {
      return nav ? nav.probeGroup() : "";
    },

    // What the inspector shows: what is pointed at, else what is
    // selected, else the block.
    get focus() {
      return this.hover || this.sel;
    },

    shows(el) {
      const pane = el.closest(".level-pane");
      if (pane && Number(pane.dataset.module) !== this.moduleIndex) {
        return false;
      }
      const focus = this.focus;
      if (!focus) return el.dataset.kind === "idle";
      return el.dataset.kind === focus.kind && el.dataset.name === focus.name;
    },

    setTab(name) {
      if (name === "intents" || name === "ports") {
        this.tab = name;
      }
    },

    isCollapsed(group) {
      return !!own(this.collapsed, `${this.moduleIndex}:${group}`);
    },

    toggleGroup(group) {
      const key = `${this.moduleIndex}:${group}`;
      this.collapsed = {
        ...this.collapsed,
        [key]: !own(this.collapsed, key),
      };
    },

    pinned(el) {
      const pane = el.closest(".level-pane");
      if (pane && Number(pane.dataset.module) !== this.moduleIndex) {
        return false;
      }
      const it = linked(el);
      return !!it && same(it, this.sel);
    },

    point(el) {
      this.hover = el ? linked(el) : null;
    },

    pin(el) {
      const it = linked(el);
      this.sel = same(it, this.sel) ? null : it;
      this.announce();
    },

    // Selects `it`, a part or a net of the drawing, or nothing. What is
    // selected stays so when it is clicked again: a click on nothing lets
    // it go, so that a second click, as a double-click's, changes nothing.
    select(it) {
      if (it && same(it, this.sel)) return;
      this.sel = it || null;
      this.announce();
    },

    jump(event) {
      const openBtn =
        event.target && event.target.closest
          ? event.target.closest("button.open-btn")
          : null;
      if (openBtn && openBtn.dataset.open) {
        this.open(openBtn.dataset.open);
        return;
      }
      const button =
        event.target && event.target.closest
          ? event.target.closest("button.jump")
          : null;
      if (!button) return;
      this.peeked = null;
      this.hover = null;
      const it = linked(button);
      if (it) {
        if (it.kind === "intent") this.tab = "intents";
        else if (it.kind === "port-group") this.tab = "ports";
        this.sel = it;
        this.announce();
      }
    },

    peek(event) {
      const button =
        event && event.target && event.target.closest
          ? event.target.closest("button.jump")
          : null;
      const it = button ? linked(button) : null;
      if (!same(it, this.peeked)) this.peeked = it;
    },

    // Tells the page's other views in the active probe group what is
    // selected (select.mjs, `tell`).
    announce() {
      tell(
        view,
        this.sel && !isLocalOnly(this.sel) ? this.sel : null,
        this.probeGroup(),
      );
    },

    // Follows another view's selection within the active probe group, where
    // the active drawing has what it names (select.mjs, `followed`).
    follow(detail) {
      if (!nav) return;
      const next = followed(view, detail, this.sel, {
        data: nav.currentModule(),
        group: nav.probeGroup(),
      });
      if (!same(next, this.sel)) this.sel = next;
    },

    // Marks the active drawing (select.mjs, `painter`), and shows a pinned
    // intent's row.
    paint() {
      const modIndex = this.moduleIndex;
      const sel = this.sel;
      const hover = this.hover;
      const peeked = this.peeked;
      const level = nav && nav.levelAt(modIndex);
      if (!level) return;
      level.paint(sel, hover, peeked);
      // A pinned intent's row is in view in its list, however it was pinned:
      // by its row, which is in view already, by a link in the inspector, or
      // by a script; in the compact and narrow layouts the list shows only
      // some of its rows.
      const pinned = sel && sel.kind === "intent" ? sel.name : null;
      if (pinned !== revealed) {
        pending = null;
        const row =
          pinned === null || !level.panel
            ? null
            : level.panel.querySelector(`.row-btn[data-intent="${pinned}"]`);
        if (row && !reveal(level.panel, row)) {
          pending = pinned;
          pendingModule = modIndex;
          awaitSize(level.panel);
        }
      }
      revealed = pinned;
    },
  };
}
