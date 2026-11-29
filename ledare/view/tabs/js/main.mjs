// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Entry point for Ledare's top-level tab view (ledare/view/tabs), bundled by
// esbuild into one inline zero-global browser IIFE.
//
// Tab switching runs in plain script with no Alpine dependency so hidden panels
// stay collapsed from first paint and static fragments need no Alpine, while
// child fragments remain in light DOM (projected via per-tab named slots
// `<slot name="panel-<i>">`) so their own Declarative Shadow DOM,
// `document.currentScript`, Alpine lifecycle, and `ledare:select`
// cross-probing work natively. When dynamically inserted via `innerHTML` or
// inside an outer Shadow Root, `activateEmbeddedViews` recursively upgrades
// and mounts any unmounted child Ledare fragments.

import { addListener, clearListeners } from "../../common/js/listeners.mjs";
import {
  activateEmbeddedViews,
  attachShadow,
  findMountHost,
} from "../../common/js/shadow.mjs";

function mount(root) {
  const doc = root.ownerDocument;
  const win = doc.defaultView || globalThis;
  const sr = attachShadow(root) || root;
  activateEmbeddedViews(root);
  const tabs = Array.from(
    sr.querySelectorAll('.tab-bar > button.tab[role="tab"]'),
  );
  const panels = Array.from(
    sr.querySelectorAll('.tab-stage > .tab-panel[role="tabpanel"]'),
  );
  const panes = Array.from(
    root.querySelectorAll(':scope > .tab-pane[slot^="panel-"]'),
  );
  if (tabs.length === 0 || tabs.length !== panels.length) return;

  const cleanups = [];
  let active = Math.max(
    0,
    tabs.findIndex((tab) => tab.getAttribute("aria-selected") === "true"),
  );

  const activate = (next, { focus = false } = {}) => {
    if (!Number.isInteger(next) || next < 0 || next >= tabs.length) return;
    const changed = next !== active;
    if (changed && panes[active]) {
      for (const view of panes[active].querySelectorAll(".schematic-view")) {
        view._schematicView?.zoom?.capture?.();
      }
    }
    active = next;
    for (let i = 0; i < tabs.length; i++) {
      const selected = i === active;
      tabs[i].setAttribute("aria-selected", selected ? "true" : "false");
      tabs[i].tabIndex = selected ? 0 : -1;
      panels[i].hidden = !selected;
      if (panes[i]) panes[i].hidden = !selected;
    }
    if (focus && typeof tabs[active].focus === "function") {
      try {
        tabs[active].focus({ preventScroll: true });
      } catch {
        tabs[active].focus();
      }
    }
    if (typeof tabs[active].scrollIntoView === "function") {
      tabs[active].scrollIntoView({ inline: "nearest", block: "nearest" });
    }
    if (changed && typeof win.Event === "function") {
      win.dispatchEvent(new win.Event("resize"));
    }
  };

  for (let i = 0; i < tabs.length; i++) {
    addListener(cleanups, tabs[i], "click", () => activate(i));
    addListener(cleanups, tabs[i], "keydown", (event) => {
      if (event.altKey || event.ctrlKey || event.metaKey) return;
      let next = null;
      if (event.key === "ArrowRight") next = (i + 1) % tabs.length;
      else if (event.key === "ArrowLeft")
        next = (i - 1 + tabs.length) % tabs.length;
      else if (event.key === "Home") next = 0;
      else if (event.key === "End") next = tabs.length - 1;
      if (next === null) return;
      event.preventDefault();
      activate(next, { focus: true });
    });
  }

  root._tabView = {
    get active() {
      return active;
    },
    select: (index) => activate(index),
    destroy() {
      clearListeners(cleanups);
      delete root._tabView;
    },
  };
}

/* global __ledareHost, __ledareHostId */
const explicitHost = typeof __ledareHost !== "undefined" ? __ledareHost : null;
const hostId = typeof __ledareHostId === "string" ? __ledareHostId : null;
const root = findMountHost(
  document,
  "tab-view",
  "_tabView",
  explicitHost,
  hostId,
);
if (root) {
  mount(root);
}
