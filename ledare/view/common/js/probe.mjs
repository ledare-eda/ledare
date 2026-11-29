// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Shared cross-probing (`ledare:select`) helpers across Ledare's interactive
// views (`schematic_view` and `layout_view`).
//
// Each view resolves its probe group from `data-probe-group` on its host
// element, falling back to the nearest ancestor carrying `[data-probe-group]`
// or an explicit fallback (e.g. `title:pdk`). Only events carrying a matching
// non-empty `group` from a different `source` id are applied, so unrelated
// circuits on the same page never cross-select or clear each other's pins.

import { closestAcrossShadows } from "./shadow.mjs";

// Shared across independently bundled viewer IIFEs via the global symbol
// registry so repeated copies of the same fragment (identical `root.id`) still
// cross-probe each other while ignoring their own events. Non-enumerable so
// `JSON.stringify(event.detail)` and `{ ...event.detail }` keep the plain
// `{ kind, name, source, group }` schema without serializing DOM nodes.
const PROBE_ORIGIN = Symbol.for("ledare.probeOrigin");

export function probeGroupOf(root, fallback = "") {
  if (root && root.dataset && root.dataset.probeGroup) {
    return root.dataset.probeGroup;
  }
  const ancestor = closestAcrossShadows(
    root,
    '[data-probe-group]:not([data-probe-group=""])',
  );
  if (ancestor && ancestor.dataset && ancestor.dataset.probeGroup) {
    return ancestor.dataset.probeGroup;
  }
  return fallback || "";
}

export function tagProbeDetail(root, detail) {
  Object.defineProperty(detail, PROBE_ORIGIN, {
    value: root,
    enumerable: false,
    configurable: false,
    writable: false,
  });
  return detail;
}

export function announceProbe(win, root, { kind, name, group }) {
  if (!group || typeof win.CustomEvent !== "function") return;
  const detail = tagProbeDetail(root, { kind, name, source: root.id, group });
  win.dispatchEvent(new win.CustomEvent("ledare:select", { detail }));
}

export function matchesProbe(root, detail, group) {
  if (!detail || !group || detail.group !== group) return false;
  if (PROBE_ORIGIN in detail) return detail[PROBE_ORIGIN] !== root;
  return detail.source !== root.id;
}
