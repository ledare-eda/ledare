// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The symbol legend under the stage: which of its entries the view's scenes
// hold, so that the legend explains what the canvas draws and nothing else.

import {
  isAttachmentCutVisible,
  isLayerVisible,
  resolvePinLayerStyle,
} from "./interface_geom.mjs";
import { interfaceDrawsAttachments } from "./interface_model.mjs";

// Whether a drawn pin's attachment is drawn: its pad or seam on a shown
// layer, or a cut of its on one.
function attachmentShown(data, pin, att) {
  return (
    isLayerVisible(data, att.layer || pin.layer) ||
    (att.cutRects || []).some((cr, ci) =>
      isAttachmentCutVisible(data, att, cr, ci),
    )
  );
}

// The routing scene's entries (Logical and Proportional) that the scene
// holds: a column header's freedom mark, a via and its cut dots, the limits,
// order, ordered lists and symmetry that a focused item's overlays draw, and the block's
// attachments onto its placed children's pins on shown layers.
export function routingLegendKeys(data) {
  const keys = new Set();
  if (!data || (!data.hasLogical && !data.hasProp)) return keys;
  for (const c of data.colHeaders || []) {
    keys.add(
      c.freedom === "anchored"
        ? "anchored"
        : c.freedom === "slot"
          ? "slot"
          : "free",
    );
  }
  for (const v of data.vias || []) {
    if (v.kind !== "via") continue;
    keys.add(v.freeX ? "free-via" : "via");
    keys.add("cuts");
  }
  const noteOverlay = (ov) => {
    if (!ov) return;
    if (ov.k === "wall") keys.add("hard");
    else if (ov.k === "arrow" && !ov.listed) keys.add("nbr");
    else if (ov.k === "list") keys.add("list");
    else if (ov.k === "axis" || ov.k === "mate") keys.add("sym");
  };
  for (const ent of data.entities || []) {
    if ((ent.nbrs || []).length > 0) keys.add("nbr");
    if ((ent.unord || []).length > 0) keys.add("unord");
    if ((ent.mates || []).length > 0) keys.add("sym");
    for (const ov of ent.overlays || []) noteOverlay(ov);
  }
  for (const st of data.statements || []) {
    for (const ov of st.overlays || []) noteOverlay(ov);
  }
  if ((data.axes || []).length > 0) keys.add("sym");
  for (const cb of data.childBoundaries || []) {
    for (const cp of cb.ports || []) {
      for (const pin of cp.pins || []) {
        if (!resolvePinLayerStyle(data, pin.layer).visible) continue;
        if (
          (pin.attachments || []).some((att) => attachmentShown(data, pin, att))
        ) {
          keys.add("attach");
        }
      }
    }
  }
  return keys;
}

// The Interface scene's entries that the scene draws: abutting edges and
// landmarks, and of the pins on shown layers their mating ends, optional
// access, incidental edge metal and violations, and a private subcell cut's
// attachments. A block's own interface draws no attachment (they are its
// wiring onto its children), so its legend has no entry for one.
export function interfaceLegendKeys(data) {
  const keys = new Set();
  const iface = data ? data.interface : null;
  if (!iface || iface.declarationOnly || !iface.hasGeometry) return keys;
  for (const abut of iface.abuttingEdges || []) {
    if (!abut.line) continue;
    keys.add("abut");
    if (abut.status === "violated") keys.add("viol");
  }
  for (const lm of iface.landmarks || []) {
    if (!lm.line) continue;
    keys.add("landmark");
    if (lm.publishedPosition && lm.publishedPosition.status === "violated") {
      keys.add("viol");
    }
  }
  for (const port of iface.ports || []) {
    for (const pin of port.pins || []) {
      if ((pin._loops || []).length === 0) continue;
      if (!resolvePinLayerStyle(data, pin.layer).visible) continue;
      if (pin.optionalPin) keys.add("opt");
      if (pin.status === "violated") keys.add("viol");
      if (
        interfaceDrawsAttachments(iface) &&
        (pin.attachments || []).some((att) => attachmentShown(data, pin, att))
      ) {
        keys.add("attach");
      }
      if (iface.outline && (pin.incidentalEdgeSides || []).length > 0) {
        keys.add("incidental");
      }
      for (const end of pin.designated?.matingEnds || []) {
        if (!Array.isArray(end.endSegment)) continue;
        keys.add(end.continuable ? "cont" : "offer");
        if (end.status === "violated") keys.add("viol");
      }
    }
  }
  return keys;
}

// Shows the legend's entries that the view's scenes hold and hides the rest.
// A view whose scenes hold none has no legend row (`.no-legend`).
export function syncLegend(view) {
  const legend = view.legend;
  if (!legend || view.destroyed) return;
  const stamp = view.data.layers
    .map((layer) => (layer.visible ? "1" : "0"))
    .join("");
  if (view.legendStamp === stamp) return;
  view.legendStamp = stamp;
  const routing = routingLegendKeys(view.data);
  const iface = interfaceLegendKeys(view.data);
  for (const el of legend.querySelectorAll("[data-legend]")) {
    const own =
      typeof el.closest === "function" && el.closest(".legend-interface")
        ? iface
        : routing;
    el.hidden = !own.has(el.dataset.legend);
  }
  if (view.root) {
    view.root.classList.toggle(
      "no-legend",
      routing.size === 0 && iface.size === 0,
    );
  }
}
