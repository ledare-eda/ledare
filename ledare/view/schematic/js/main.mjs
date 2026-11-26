// Entry point for the interactive schematic view (ledare/view/schematic),
// bundled by esbuild into one inline zero-global browser IIFE.
//
// The drawing's zoom and pan are plain script, which work without Alpine;
// the panel, the inspector and the intents, is an Alpine component, which
// the script mounts from its <template> once the host page's Alpine is there:
// at once where `window.Alpine` is, else on `alpine:init`, so that Alpine
// initializes it once, whether it starts before or after this script runs.

import { addListener, clearListeners } from "../../common/js/listeners.mjs";
import { attachShadow } from "../../common/js/shadow.mjs";
import { component } from "./panel.mjs";
import { zoomer } from "./zoom.mjs";

const current = document.currentScript;
const host = current && current.parentElement;
if (host && host.classList.contains("schematic-view")) mount(host);

function mount(root) {
  const doc = root.ownerDocument;
  const win = doc.defaultView || globalThis;
  const sr = attachShadow(root) || root;
  const dataNode = root.querySelector(
    ':scope > script[type="application/json"]',
  );
  const scroller = sr.querySelector(".frame > .scroller");
  const svg = scroller && scroller.querySelector("svg.schematic");
  if (!dataNode || !svg) return;
  const view = {
    root,
    sr,
    doc,
    win,
    svg,
    scroller,
    data: JSON.parse(dataNode.textContent),
    zoom: null,
    panel: null,
    // What the panel answers, once it is mounted.
    escape: () => false,
    cleanups: [],
    destroyed: false,
  };
  view.zoom = zoomer(view);
  view.destroy = () => {
    if (view.destroyed) return;
    view.destroyed = true;
    clearListeners(view.cleanups);
    if (
      view.panel &&
      win.Alpine &&
      typeof win.Alpine.destroyTree === "function"
    ) {
      win.Alpine.destroyTree(view.panel);
    }
    view.zoom.destroy();
  };
  root._schematicView = view;

  const initPanel = () => {
    if (!view.panel || view.destroyed || !root.isConnected) return;
    if (
      !view.panel._x_dataStack &&
      win.Alpine &&
      typeof win.Alpine.initTree === "function"
    ) {
      win.Alpine.initTree(view.panel);
    }
  };
  const mountPanel = () => {
    if (view.destroyed || !root.isConnected) return;
    if (!view.panel) {
      const template = sr.querySelector(".body > template.panes");
      if (!template) return;
      const content = doc.importNode(template.content, true);
      const panes = content.querySelector(".panes");
      if (!panes) return;
      // What the panel's `x-data` calls: no global name, a property of its
      // own element. Inside a Shadow Root, Alpine's body observer doesn't
      // walk the shadow tree automatically, so we call `initTree` directly.
      panes.ledareSchematicView = () => component(view);
      view.panel = panes;
      template.replaceWith(content);
    }
    initPanel();
  };
  if (win.Alpine) {
    mountPanel();
    if (view.panel && !view.panel._x_dataStack) {
      addListener(view.cleanups, doc, "alpine:init", initPanel, {
        once: true,
      });
    }
  } else {
    addListener(view.cleanups, doc, "alpine:init", mountPanel, {
      once: true,
    });
  }
}
