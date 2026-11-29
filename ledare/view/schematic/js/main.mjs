// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Entry point for the interactive schematic view (ledare/view/schematic),
// bundled by esbuild into one inline zero-global browser IIFE.
//
// The drawing's zoom and pan are plain script, which work without Alpine;
// the panel, the inspector and the intents, is an Alpine component, which
// the script mounts from its <template> once the host page's Alpine is there:
// at once where `window.Alpine` is, else on `alpine:init`, so that Alpine
// initializes it once, whether it starts before or after this script runs.
// A view without a panel, as of a scene alone, marks, tells and follows what
// is pointed at and selected in plain script (select.mjs, `plain`).
//
// A host that holds several views may hold the script once, after them, in
// an element `.schematic-views` that holds them in a template (html.rs,
// `shared`): the script then gives that element
// `ledareSchematicViews.place(id, copyId, into)`, which puts a copy of the
// view `id`, as `copyId`, in `into` and mounts it. Every mounted view's root
// has `_schematicView`, whose `annotate(notes)` draws a host's annotations
// over its drawing (notes.mjs).
//
// That element may hold, once, the levels that its views open (html.rs,
// `shared_levels`): a template of each level's drawing and, in a
// `<script class="levels">`, what the script knows of each. A copy imports
// a level's drawing when it opens it (levels.mjs), and a view whose own
// drawing is a level (`data.level`, html.rs `level_fragment`) imports it
// when it is placed, so that a block's drawing is held once however many
// views show it.

import { mountAlpineTemplate } from "../../common/js/alpine.mjs";
import { clearListeners } from "../../common/js/listeners.mjs";
import { attachShadow, findMountHost } from "../../common/js/shadow.mjs";
import { annotator } from "./notes.mjs";
import { component } from "./panel.mjs";
import { indexDrawing, plain } from "./select.mjs";
import { zoomer } from "./zoom.mjs";

/* global __ledareHost, __ledareHostId */
const explicitHost = typeof __ledareHost !== "undefined" ? __ledareHost : null;
const hostId = typeof __ledareHostId === "string" ? __ledareHostId : null;
const current = document.currentScript;
const shared =
  explicitHost && explicitHost.classList.contains("schematic-views")
    ? explicitHost
    : !explicitHost &&
        current &&
        current.parentElement &&
        current.parentElement.classList.contains("schematic-views")
      ? current.parentElement
      : null;
if (shared) {
  if (!shared.ledareSchematicViews) {
    shared.ledareSchematicViews = {
      place: (id, copyId, into) => place(shared, id, copyId, into),
    };
  }
} else {
  const host = findMountHost(
    document,
    "schematic-view",
    "_schematicView",
    explicitHost,
    hostId,
  );
  if (host) mount(host);
}

// The levels that `container` holds once (html.rs, `shared_levels`), read
// once: what the script knows of each and its template by its index; null
// where it holds none.
function sharedLevels(container) {
  if (container._levels !== undefined) return container._levels;
  const node = container.querySelector(
    ':scope > script.levels[type="application/json"]',
  );
  container._levels = node
    ? {
        modules: JSON.parse(node.textContent).modules || [],
        template: (index) =>
          container.querySelector(
            `:scope > template.level-tpl[data-module="${Number(index)}"]`,
          ),
      }
    : null;
  return container._levels;
}

// A copy of the view `id` of `container`'s template, as `copyId`, its
// Shadow Root's template made one again (html.rs, `shared`), at the end of
// `into`, mounted; its view, or null where `container` has no view `id` or
// `copyId` is no id.
function place(container, id, copyId, into) {
  const valid = /^[A-Za-z][\w-]*$/;
  if (!valid.test(id) || !valid.test(copyId)) return null;
  const template = container.querySelector(":scope > template");
  const source = template && template.content.querySelector("#" + id);
  if (!source) return null;
  const copy = into.ownerDocument.importNode(source, true);
  copy.id = copyId;
  const inner = copy.querySelector(":scope > template[data-shadowrootmode]");
  if (inner) {
    inner.setAttribute("shadowrootmode", inner.dataset.shadowrootmode);
    inner.removeAttribute("data-shadowrootmode");
  }
  into.appendChild(copy);
  mount(copy, sharedLevels(container));
  return copy._schematicView || null;
}

function mount(root, shared = null) {
  const doc = root.ownerDocument;
  const win = doc.defaultView || globalThis;
  const sr = attachShadow(root) || root;
  const dataNode = root.querySelector(
    ':scope > script[type="application/json"]',
  );
  const scroller = sr.querySelector(".frame > .scroller");
  if (!dataNode || !scroller) return;
  let data = JSON.parse(dataNode.textContent);
  // A view whose drawing is its host's level: the level's drawing in its
  // frame, and what the script knows of the level its own, with what its
  // host gave the view itself.
  if (data.level !== undefined) {
    const mod = shared && shared.modules[data.level - 1];
    const tpl = shared && shared.template(data.level);
    const empty = scroller.querySelector(":scope > .content[data-level]");
    const content =
      tpl && doc.importNode(tpl.content, true).querySelector(".content");
    if (!mod || !content || !empty) return;
    content.dataset.module = "0";
    empty.replaceWith(content);
    data = { ...mod, ...data, title: data.title || mod.title };
  }
  const svg = scroller.querySelector("svg.schematic");
  if (!svg) return;
  const view = {
    root,
    sr,
    doc,
    win,
    svg,
    scroller,
    shared,
    data,
    index: indexDrawing(svg),
    zoom: null,
    panel: null,
    // What the panel answers, once it is mounted.
    escape: () => false,
    enter: () => false,
    up: () => false,
    cleanups: [],
    destroyed: false,
  };
  view.zoom = zoomer(view);
  view.annotate = annotator(view);
  view.annotate(view.data.notes || []);
  if (!sr.querySelector(".body > template.panes")) {
    plain(view);
    view.destroy = () => {
      if (view.destroyed) return;
      view.destroyed = true;
      clearListeners(view.cleanups);
      view.zoom.destroy();
    };
    root._schematicView = view;
    return;
  }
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
