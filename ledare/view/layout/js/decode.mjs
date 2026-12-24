// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Scene and Mask JSON decoding plus active-mode palette/group accessors.

import * as G from "../gds/gds_render.mjs";
import {
  buildInterfaceIndex,
  normalizeChildBoundaries,
  normalizeInterfaceScene,
} from "./interface_model.mjs";

export function activeLayers(view) {
  return view.mode === "mask" && view.data.mask
    ? view.data.mask.layers
    : view.data.layers;
}

export function activeStipples(view) {
  return view.mode === "mask" && view.data.mask
    ? view.data.mask.stipples
    : view.data.stipples;
}

export function activeGroups(view) {
  return view.mode === "mask" && view.data.mask
    ? view.data.mask.groups
    : view.data.groups;
}

export function maskLayersForItem(view, item) {
  const maskLayers = view.data.mask?.layers;
  if (!maskLayers || maskLayers.length === 0) return null;
  const keyMap = view.data.maskKeyLayers;
  if (keyMap) {
    if (!item.gdsKey) return null;
    return keyMap[item.gdsKey] || [];
  }
  // Legacy fallback for hand-crafted JS fixtures that omit `maskKeyLayers`.
  const layer = view.data.layers[item.layer];
  if (!layer) return [];
  const matched = [];
  for (let i = 0; i < maskLayers.length; i++) {
    const ml = maskLayers[i];
    if (ml.layer === layer.layer && ml.datatype === layer.datatype) {
      matched.push(i);
    }
  }
  return matched.length > 0 ? matched : null;
}

export function maskItemVisible(view, item) {
  const maskLayers = view.data.mask?.layers;
  if (!maskLayers || maskLayers.length === 0) return true;
  const indices = maskLayersForItem(view, item);
  if (indices === null) {
    // Unmapped items (e.g. without `--pdk-descriptor` or synthetic child-cell
    // footprints) stay hidden once every Mask layer is hidden.
    return maskLayers.some((ml) => Boolean(ml.visible));
  }
  return indices.some((idx) => Boolean(maskLayers[idx]?.visible));
}

export function nonDegenerateBox(box) {
  return (
    Array.isArray(box) &&
    box.length === 4 &&
    (box[2] > box[0] || box[3] > box[1])
  );
}

export function maskBoxForDevice(view, devIndex, requireVisible = false) {
  const data = view.data;
  if (data.maskPolys.length > 0 || data.hasMaskGeometry !== null) {
    let x0 = Infinity;
    let y0 = Infinity;
    let x1 = -Infinity;
    let y1 = -Infinity;
    for (const p of data.maskPolys) {
      if (p.device !== devIndex) continue;
      if (requireVisible && !maskItemVisible(view, p)) continue;
      for (const ring of p.loops) {
        for (let k = 0; k + 1 < ring.length; k += 2) {
          const rx = ring[k];
          const ry = ring[k + 1];
          if (rx < x0) x0 = rx;
          if (ry < y0) y0 = ry;
          if (rx > x1) x1 = rx;
          if (ry > y1) y1 = ry;
        }
      }
    }
    return x1 > x0 || y1 > y0 ? [x0, y0, x1, y1] : null;
  }
  const dev = data.devices[devIndex];
  return dev && nonDegenerateBox(dev.pBox) ? dev.pBox : null;
}

export function deviceHasMaskGeometry(view, devIndex) {
  const data = view.data;
  if (data.maskPolys.length > 0 || data.hasMaskGeometry !== null) {
    return data.maskPolys.some((p) => p.device === devIndex);
  }
  if (data.pMerged.some((p) => p.device === devIndex)) return true;
  const dev = data.devices[devIndex];
  return Boolean(dev && nonDegenerateBox(dev.pBox));
}

// The mask's data, with `labels` on it: whether its view draws the file's
// text labels. A layer that holds labels alone is empty where they aren't
// drawn, as it would show nothing.
export function decodeMask(raw, labels = true) {
  const mask = G.decode(raw);
  if (!mask) return null;
  mask.labels = labels;
  const usedMaskSources = new Set();
  for (const st of mask.structures) {
    for (const [src, sh] of st.byLayer.entries()) {
      if (
        sh.rectangles.length > 0 ||
        sh.polygons.length > 0 ||
        sh.absolute.length > 0
      ) {
        usedMaskSources.add(src);
      }
    }
    if (labels) {
      for (const lbl of st.labels) {
        usedMaskSources.add(lbl.layer);
      }
    }
  }
  for (const layer of mask.layers) {
    layer.empty = !layer.sources.some((src) => usedMaskSources.has(src));
    if (layer.empty) layer.visible = false;
  }
  return mask;
}

export function decode(raw) {
  const layers = (raw.layers || []).map(
    ([
      layer,
      datatype,
      name,
      fill,
      frame,
      visible,
      stipple,
      width,
      dash,
      transparent,
      xfill,
      group,
      sources,
      offset,
    ]) => ({
      layer,
      datatype,
      name,
      fill,
      frame,
      visible: visible === 1,
      stipple,
      width,
      dash,
      transparent: transparent === 1,
      xfill: xfill === 1,
      group,
      sources,
      offset,
    }),
  );
  const decodePolys = (list) =>
    list.map(([layer, loops, net, device, entity, gdsKey = null]) => ({
      layer,
      loops,
      net,
      device,
      entity,
      gdsKey,
    }));
  const morph = (raw.morph || []).map(
    ([layer, l0, l1, l2, l3, p0, p1, p2, p3, net, device, entity, group]) => ({
      layer,
      l: [l0, l1, l2, l3],
      p: [p0, p1, p2, p3],
      net,
      device,
      entity,
      group: group === undefined ? null : group,
    }),
  );
  const morphByLayer = layers.map(() => []);
  for (const item of morph) {
    if (item.layer >= 0 && item.layer < morphByLayer.length) {
      morphByLayer[item.layer].push(item);
    }
  }
  const labels = (raw.labels || []).map(
    ([
      text,
      kind,
      lx,
      ly,
      px,
      py,
      color,
      layer,
      net,
      device,
      entity,
      priority,
    ]) => ({
      text,
      kind,
      l: [lx, ly],
      p: [px, py],
      color,
      layer,
      net,
      device,
      entity,
      priority,
    }),
  );
  const entities = (raw.entities || []).map((e) => ({
    ...e,
    freedom: e.freedom || "",
    heldBy: e.heldBy || [],
    leftOpen: e.leftOpen || [],
    propNote: e.propNote || "",
    mates: e.mates || [],
    nbrs: e.nbrs || [],
    unord: e.unord || [],
    listed: e.listed || [],
    maskNbrs: e.maskNbrs || [],
    statements: e.statements || [],
    overlays: e.overlays || [],
  }));
  const lPolys = decodePolys(raw.lPolys || []);
  const pPolys = decodePolys(raw.pPolys || []);
  const lMerged = raw.lMerged ? decodePolys(raw.lMerged) : lPolys;
  const pMerged = raw.pMerged ? decodePolys(raw.pMerged) : pPolys;
  const maskPolys = decodePolys(raw.maskPolys || []);
  const maskKeyLayers =
    raw.maskKeyLayers && typeof raw.maskKeyLayers === "object"
      ? raw.maskKeyLayers
      : null;
  const layerIndices =
    raw.layerIndices && typeof raw.layerIndices === "object"
      ? raw.layerIndices
      : {};
  const instances = (raw.instances || []).map(
    ([path, cell, x, y, rotation, mirror]) => ({
      path,
      cell,
      x,
      y,
      rotation,
      mirror: Boolean(mirror),
    }),
  );
  const iface = normalizeInterfaceScene(raw.interface);
  const childBoundaries = normalizeChildBoundaries(raw.childBoundaries);
  const usedLayers = new Set();
  for (const item of lPolys) usedLayers.add(item.layer);
  for (const item of pPolys) usedLayers.add(item.layer);
  for (const item of lMerged) usedLayers.add(item.layer);
  for (const item of pMerged) usedLayers.add(item.layer);
  for (const item of morph) usedLayers.add(item.layer);
  const markLayerName = (name) => {
    if (!name) return;
    const indices = layerIndices[name];
    if (Array.isArray(indices) && indices.length > 0) {
      for (const idx of indices) usedLayers.add(idx);
      return;
    }
    for (let i = 0; i < layers.length; i++) {
      if (layers[i].name === name) usedLayers.add(i);
    }
  };
  // An attachment is on its own layer and on those that the scene names for
  // its cuts: a cut layer whose only geometry is an attachment's cut is in use.
  const markAttachmentLayers = (att) => {
    if (!att || typeof att !== "object") return;
    markLayerName(att.layer);
    markLayerName(att.cutLayer);
    for (const name of Array.isArray(att.cutLayers) ? att.cutLayers : []) {
      markLayerName(name);
    }
  };
  const markInterfaceLayers = (scene, isChildBoundary = false) => {
    if (!scene || typeof scene !== "object") return;
    if (!isChildBoundary && scene.declarationOnly && !scene.hasGeometry) return;
    for (const port of scene.ports || []) {
      for (const pin of port.pins || []) {
        markLayerName(pin.layer);
        if (pin.designated) markLayerName(pin.designated.layer);
        for (const att of pin.attachments || []) markAttachmentLayers(att);
      }
      for (const row of port.policyRows || []) {
        for (const att of row.attachments || []) markAttachmentLayers(att);
      }
    }
    for (const lm of scene.landmarks || []) markLayerName(lm.layer);
    for (const chk of scene.internalChecks || []) {
      for (const att of chk.attachments || []) markAttachmentLayers(att);
    }
    for (const cr of scene.continuedRoutes || []) markLayerName(cr.layer);
  };
  markInterfaceLayers(iface, false);
  for (const cb of childBoundaries) markInterfaceLayers(cb, true);
  layers.forEach((layer, idx) => {
    layer.empty = !usedLayers.has(idx);
    if (layer.empty) layer.visible = false;
  });
  const hasInterface = Boolean(raw.hasInterface || iface);
  const hasLogical = raw.hasLogical !== false;
  const hasProp = Boolean(raw.hasProp);
  const hasMaskGeometry =
    raw.hasMaskGeometry === undefined ? null : Boolean(raw.hasMaskGeometry);
  // The file's labels name its pins and nets, which a view that lists the
  // nets shows in its Nets tab and by selecting; a bare GDS file's view has
  // no other names for them, and draws them.
  const mask = decodeMask(raw.mask, (raw.nets || []).length === 0);
  const topCell =
    raw.topCell ||
    (mask && mask.tops && mask.tops.length > 0
      ? mask.structures[mask.tops[0]]?.name || ""
      : "");
  const initialMode =
    raw.initialMode ||
    (hasLogical
      ? "logical"
      : hasProp
        ? "prop"
        : hasInterface && !mask
          ? "interface"
          : mask
            ? "mask"
            : hasInterface
              ? "interface"
              : "logical");
  const decoded = {
    title: raw.title || "",
    pdk: raw.pdk || "",
    topCell,
    hasInterface,
    hasLogical,
    hasProp,
    hasMaskGeometry,
    initialMode,
    unit: raw.unit || 1e-3,
    lExtent: raw.lExtent || [-100, -100, 100, 100],
    pExtent: raw.pExtent || [-1000, -1000, 1000, 1000],
    cellL: raw.cellL || raw.lExtent || [-100, -100, 100, 100],
    cellP: raw.cellP || raw.pExtent || [-1000, -1000, 1000, 1000],
    layers,
    layerIndices,
    stipples: raw.stipples || [],
    groups: raw.groups || [],
    interface: iface,
    childBoundaries,
    frames: raw.frames || [],
    rowGroups: raw.rowGroups || [],
    axes: raw.axes || [],
    colHeaders: raw.colHeaders || [],
    trackHeaders: raw.trackHeaders || [],
    rowHeaders: raw.rowHeaders || [],
    gapLabels: raw.gapLabels || [],
    vias: raw.vias || [],
    morph,
    morphByLayer,
    lPolys,
    pPolys,
    lMerged,
    pMerged,
    maskPolys,
    maskKeyLayers,
    devices: raw.devices || [],
    nets: raw.nets || [],
    ports: raw.ports || [],
    portGroups: raw.portGroups || [],
    instances,
    statements: raw.statements || [],
    entities,
    labels,
    mask,
    ifaceIndex: null,
  };
  decoded.ifaceIndex = buildInterfaceIndex(decoded);
  return decoded;
}

// Reserve dynamic CSS-pixel margins for top column headers, left tracks,
// right rows, and bottom multi-frame captions. Shared across Logical,
// Proportional, and Mask modes so Mask's Fit zoom and position match
// Proportional 1:1 with zero shift when toggling between them.
