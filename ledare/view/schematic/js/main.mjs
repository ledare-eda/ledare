// Entry point for the interactive schematic view (ledare/view/schematic),
// bundled by esbuild into one inline zero-global browser IIFE.
//
// The drawing's zoom and pan are plain script, which work without Alpine;
// the panel, the inspector and the intents, is an Alpine component, which
// the script mounts from its <template> once the host page's Alpine is there:
// at once where `window.Alpine` is, else on `alpine:init`, so that Alpine
// initializes it once, whether it starts before or after this script runs.

import { mountAlpineTemplate } from "../../common/js/alpine.mjs";
import { clearListeners } from "../../common/js/listeners.mjs";
import { attachShadow, findMountHost } from "../../common/js/shadow.mjs";
import { component } from "./panel.mjs";
import { zoomer } from "./zoom.mjs";

/* global __ledareHost, __ledareHostId */
const explicitHost = typeof __ledareHost !== "undefined" ? __ledareHost : null;
const hostId = typeof __ledareHostId === "string" ? __ledareHostId : null;
const host = findMountHost(
  document,
  "schematic-view",
  "_schematicView",
  explicitHost,
  hostId,
);
if (host) mount(host);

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
  const alpine = mountAlpineTemplate({
    root,
    sr,
    doc,
    win,
    cleanups: view.cleanups,
    selector: ".body > template.panes",
    attach: (panes) => {
      // What the panel's `x-data` calls: no global name, a property of its
      // own element. Inside a Shadow Root, Alpine's body observer doesn't
      // walk the shadow tree automatically, so `mountAlpineTemplate` calls
      // `initTree` directly.
      panes.ledareSchematicView = () => component(view);
      view.panel = panes;
    },
  });
  view.destroy = () => {
    if (view.destroyed) return;
    view.destroyed = true;
    clearListeners(view.cleanups);
    alpine.destroy();
    view.panel = null;
    view.zoom.destroy();
  };
  root._schematicView = view;
}
