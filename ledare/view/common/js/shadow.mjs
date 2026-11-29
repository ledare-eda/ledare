// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Declarative Shadow DOM helper shared by Ledare's interactive HTML views.
//
// Modern browsers parse `<template shadowrootmode="open">` natively into
// `host.shadowRoot`. In environments that don't (such as jsdom or fragments
// inserted via `innerHTML`), this upgrades the template into an open Shadow
// Root at mount time.

export function attachShadow(host) {
  if (host.shadowRoot) return host.shadowRoot;
  const tpl = host.querySelector(":scope > template[shadowrootmode]");
  if (!tpl) return null;
  const sr = host.attachShadow({ mode: "open" });
  sr.appendChild(tpl.content);
  tpl.remove();
  return sr;
}

/**
 * Upgrades and mounts any unmounted Ledare view fragments nested inside
 * `container` (for dynamic `innerHTML` or outer-Shadow-Root embedding, where
 * browsers do not parse `<template shadowrootmode>` or execute inline
 * `<script>` tags automatically).
 *
 * Runs in document order so nested helpers (such as `.schematic-views` and
 * `.layout-embed` inside `.bench-view`) activate before their enclosing view.
 * Already-mounted descendants are skipped, so static page loads are a no-op
 * and repeated calls are idempotent.
 */
export function activateEmbeddedViews(container) {
  if (!container || typeof container.querySelectorAll !== "function") return;
  const doc = container.ownerDocument;
  const win = (doc && doc.defaultView) || globalThis;
  for (const view of container.querySelectorAll(".ledare-view")) {
    attachShadow(view);
  }
  for (const script of Array.from(
    container.querySelectorAll("script:not([type])"),
  )) {
    const parent = script.parentElement;
    if (!parent || parent === container) continue;
    const mountable =
      (parent.classList.contains("schematic-views") &&
        !parent.ledareSchematicViews) ||
      (parent.classList.contains("schematic-view") && !parent._schematicView) ||
      (parent.classList.contains("layout-view") && !parent._layoutView) ||
      (parent.classList.contains("bench-view") && !parent._benchView) ||
      (parent.classList.contains("parameters-view") &&
        !parent._parametersView) ||
      (parent.classList.contains("signoff-view") && !parent._signoffView) ||
      (parent.classList.contains("tab-view") && !parent._tabView);
    if (!mountable) continue;
    if (typeof win.Function === "function") {
      new win.Function(script.textContent).call(parent);
    }
  }
}

/**
 * Like `Element.prototype.closest`, but walks up across open Shadow DOM
 * boundaries (`rootNode.host`) until reaching the document root.
 */
export function closestAcrossShadows(node, selector) {
  let cur = node;
  while (cur) {
    if (typeof cur.closest === "function") {
      const hit = cur.closest(selector);
      if (hit) return hit;
    }
    const rootNode =
      typeof cur.getRootNode === "function" ? cur.getRootNode() : null;
    cur = rootNode && rootNode.host ? rootNode.host : null;
  }
  return null;
}

/**
 * Resolves the deepest focused element across open Shadow Roots.
 */
export function deepActiveElement(doc) {
  let el = doc ? doc.activeElement : null;
  while (el && el.shadowRoot && el.shadowRoot.activeElement) {
    el = el.shadowRoot.activeElement;
  }
  return el;
}

/**
 * Returns whether `node` equals `ancestor` or lies inside `ancestor` across
 * any number of nested open Shadow DOM boundaries.
 */
export function containsAcrossShadows(ancestor, node) {
  let cur = node;
  while (cur) {
    if (cur === ancestor) return true;
    if (
      ancestor &&
      typeof ancestor.contains === "function" &&
      ancestor.contains(cur)
    ) {
      return true;
    }
    const rootNode =
      typeof cur.getRootNode === "function" ? cur.getRootNode() : null;
    cur = rootNode && rootNode.host ? rootNode.host : null;
  }
  return false;
}

/**
 * Returns whether more than one element matching `selector` exists across
 * `doc` and all reachable open Shadow Roots (exiting as soon as two are found
 * and skipping inside matched viewers' own shadow trees).
 */
export function hasMultipleMatchesAcrossShadows(doc, selector) {
  if (!doc || typeof doc.querySelectorAll !== "function") return false;
  let count = 0;
  const queue = [doc];
  while (queue.length > 0) {
    const root = queue.shift();
    if (!root || typeof root.querySelectorAll !== "function") continue;
    const hits = root.querySelectorAll(selector);
    count += hits.length;
    if (count > 1) return true;
    const hitSet = hits.length > 0 ? new Set(hits) : null;
    for (const el of root.querySelectorAll("*")) {
      if (el.shadowRoot && (!hitSet || !hitSet.has(el))) {
        queue.push(el.shadowRoot);
      }
    }
  }
  return false;
}

/**
 * Resolves the exact host element to mount for a viewer's inline `<script>`.
 *
 * Resolution order:
 * 1. Explicit element binding (`explicitHost`, passed when a host activates a
 *    fragment via `new Function(script.textContent).call(host)`).
 * 2. Light-DOM `document.currentScript.parentElement`.
 * 3. Inside an outer Shadow Root where HTML5 sets `document.currentScript` to
 *    `null`, an unambiguous unique match for `hostId` across `doc` and all open
 *    Shadow Roots (including already-mounted hosts and duplicate IDs inside a
 *    single Shadow Root). If more than one copy shares `hostId`, returns `null`
 *    rather than guessing; duplicate copies require explicit host binding.
 */
export function findMountHost(
  doc,
  viewClass,
  mountedProp,
  explicitHost = null,
  hostId = null,
) {
  if (explicitHost) {
    return explicitHost.classList &&
      explicitHost.classList.contains(viewClass) &&
      !explicitHost[mountedProp]
      ? explicitHost
      : null;
  }
  const current = doc && doc.currentScript;
  if (current) {
    const parent = current.parentElement;
    return parent &&
      parent.classList &&
      parent.classList.contains(viewClass) &&
      !parent[mountedProp]
      ? parent
      : null;
  }
  if (!hostId || !doc) return null;
  const selector = `.ledare-view.${viewClass}`;
  let match = null;
  const queue = [doc];
  while (queue.length > 0) {
    const node = queue.shift();
    if (!node || typeof node.querySelectorAll !== "function") continue;
    for (const candidate of node.querySelectorAll(selector)) {
      if (candidate.id === hostId) {
        if (match && match !== candidate) return null;
        match = candidate;
      }
    }
    for (const el of node.querySelectorAll("*")) {
      if (el.shadowRoot) queue.push(el.shadowRoot);
    }
  }
  return match && !match[mountedProp] ? match : null;
}
