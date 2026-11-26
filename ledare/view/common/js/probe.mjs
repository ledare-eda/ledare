// Shared cross-probing (`ledare:select`) helpers across Ledare's interactive
// views (`schematic_view` and `layout_view`).
//
// Each view resolves its probe group from `data-probe-group` on its host
// element, falling back to the nearest ancestor carrying `[data-probe-group]`
// or an explicit fallback (e.g. `title:pdk`). Only events carrying a matching
// non-empty `group` from a different `source` id are applied, so unrelated
// circuits on the same page never cross-select or clear each other's pins.

import { closestAcrossShadows } from "./shadow.mjs";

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

export function announceProbe(win, root, { kind, name, group }) {
  if (!group || typeof win.CustomEvent !== "function") return;
  win.dispatchEvent(
    new win.CustomEvent("ledare:select", {
      detail: { kind, name, source: root.id, group },
    }),
  );
}

export function matchesProbe(root, detail, group) {
  return Boolean(
    detail && detail.source !== root.id && group && detail.group === group,
  );
}
