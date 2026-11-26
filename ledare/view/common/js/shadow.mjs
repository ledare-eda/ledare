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
