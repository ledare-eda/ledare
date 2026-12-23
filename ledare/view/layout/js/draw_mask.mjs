// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// KLayout layer stipple/stroke helpers and Mask-mode GDS canvas rendering
// plus physical device/net/statement focus highlights.

import * as G from "../gds/gds_render.mjs";
import {
  maskBoxForDevice,
  maskItemVisible,
  maskLayersForItem,
  nonDegenerateBox,
} from "./decode.mjs";
import { worldToDevice } from "./camera.mjs";
import {
  FOCUS_GOLD,
  activeFocus,
  focusColor,
  portFocusNets,
  portFocusPinBoxes,
  shapeRelation,
  statementHasTarget,
} from "./labels.mjs";
import { loopsBounds, traceShapeLoops, useMergedShapes } from "./union.mjs";
import { drawOverlays } from "./draw_overlays.mjs";
import {
  drawAttachmentRectOrSeam,
  isMaskLayerVisible,
  isMatingSeamRect,
  traceInterfaceLoops,
} from "./interface_geom.mjs";
import {
  resolveSelectionFocus,
  selectionShowsIn,
} from "./interface_resolve.mjs";

export function stipplePatternFrom(view, stipples, cache, index, colour) {
  const key = `${index} ${colour}`;
  let pattern = cache.get(key);
  if (pattern) return pattern;
  const rows = stipples[index];
  if (!rows || rows.length === 0 || rows[0].length === 0) return null;
  const source = view.canvas.ownerDocument.createElement("canvas");
  source.width = rows[0].length;
  source.height = rows.length;
  const ctx = source.getContext("2d");
  ctx.fillStyle = colour;
  for (let y = 0; y < rows.length; y++) {
    const row = rows[y];
    for (let x = 0; x < row.length; x++) {
      if (row[x] === "*") ctx.fillRect(x, y, 1, 1);
    }
  }
  pattern = {
    canvasPattern: view.context.createPattern(source, "repeat"),
    period: [rows[0].length, rows.length],
  };
  cache.set(key, pattern);
  return pattern;
}

export function fillLayerPathWith(view, ctx, layer, stipples, cache) {
  if (layer.stipple === -1) return;
  if (layer.stipple === null) {
    ctx.save();
    ctx.globalAlpha = 0.35;
    ctx.fillStyle = layer.fill;
    ctx.fill("nonzero");
    ctx.restore();
    return;
  }
  const pattern = stipplePatternFrom(
    view,
    stipples,
    cache,
    layer.stipple,
    layer.fill,
  );
  if (!pattern) return;
  const ratio = view.ratio;
  const [w, h] = pattern.period;
  if (pattern.canvasPattern && pattern.canvasPattern.setTransform) {
    pattern.canvasPattern.setTransform({
      a: ratio,
      b: 0,
      c: 0,
      d: ratio,
      e: G.modulo(Math.round(view.stippleX), w * ratio),
      f: G.modulo(Math.round(view.stippleY) + layer.offset * ratio, h * ratio),
    });
  }
  ctx.imageSmoothingEnabled = false;
  ctx.fillStyle = pattern.canvasPattern;
  ctx.fill("nonzero");
}

export function fillLayerPath(view, ctx, layer) {
  fillLayerPathWith(view, ctx, layer, view.data.stipples, view.patterns);
}

export function strokeLayerPath(view, ctx, layer) {
  if (layer.width <= 0) return;
  const lw = layer.width * Math.max(1, Math.round(view.ratio));
  ctx.save();
  ctx.strokeStyle = layer.frame;
  ctx.lineWidth = lw === 1 ? 1 + 1 / 1024 : lw;
  if (layer.dash) {
    const pattern = G.dashes(layer.dash, lw);
    if (pattern.length > 0) ctx.setLineDash(pattern);
  }
  ctx.stroke();
  ctx.restore();
}

export function drawLoopsWithLayer(view, loops, layer, stipples, cache) {
  if (!layer || loops.length === 0) return false;
  const ctx = layer.transparent ? G.scratch(view) : view.context;
  if (layer.transparent) {
    const b = loopsBounds(view, loops);
    if (!b.drawn) return false;
    const pad = Math.ceil((layer.width + 2) * view.ratio);
    const bx = Math.max(0, Math.floor(b.minX - pad));
    const by = Math.max(0, Math.floor(b.minY - pad));
    const br = Math.min(view.canvas.width, Math.ceil(b.maxX + pad));
    const bb = Math.min(view.canvas.height, Math.ceil(b.maxY + pad));
    if (br <= bx || bb <= by) return false;
    ctx.clearRect(bx, by, br - bx, bb - by);
    traceShapeLoops(view, ctx, loops);
    fillLayerPathWith(view, ctx, layer, stipples, cache);
    strokeLayerPath(view, ctx, layer);
    G.combine(view, ctx, [bx, by, br - bx, bb - by]);
    return true;
  }
  if (!traceShapeLoops(view, ctx, loops)) return false;
  fillLayerPathWith(view, ctx, layer, stipples, cache);
  strokeLayerPath(view, ctx, layer);
  return true;
}

export function strokeMaskItems(view, items, strokeColor, lineWidth, dash) {
  if (items.length === 0) return false;
  const ctx = view.context;
  const r = view.ratio;
  const loops = [];
  for (const item of items) {
    for (const ring of item.loops) {
      if (ring.length >= 6) loops.push(ring);
    }
  }
  if (loops.length === 0) return false;
  ctx.save();
  ctx.strokeStyle = strokeColor;
  ctx.lineWidth = lineWidth * r;
  if (dash) ctx.setLineDash(dash.map((d) => d * r));
  const drawn = traceShapeLoops(view, ctx, loops);
  if (drawn) ctx.stroke();
  ctx.restore();
  return drawn;
}

export function drawMaskFocus(view, focus) {
  const { data } = view;
  const useMerged = useMergedShapes(focus, data);
  const st = focus.kind === "statement" ? data.statements[focus.index] : null;
  // Use the finished cell hierarchy (`maskPolys`) for net, device, and
  // net/device-only statements so Mask mode highlights child blocks
  // identically in both `<block>_<pdk>_view` and `<block>_<pdk>_gds_view`.
  // When `hasMaskGeometry` is explicit (all Rust-rendered views), devices
  // and device-only statements strictly require finished `maskPolys` rather
  // than falling back to potentially pre-lowering `pMerged` or `pBox`.
  // Keep lowered routing polygons (`pPolys`/`pMerged`) for entity and
  // entity-scoped statement overlays.
  const isDeviceOnlyStmt =
    focus.kind === "statement" &&
    st &&
    (!st.entities || st.entities.length === 0) &&
    (!st.nets || st.nets.length === 0) &&
    (st.devices || []).length > 0;
  const usePhysicalMask =
    (data.maskPolys.length > 0 &&
      (focus.kind === "net" ||
        focus.kind === "port" ||
        focus.kind === "port-group" ||
        focus.kind === "selection" ||
        focus.kind === "device" ||
        focus.kind === "set" ||
        (focus.kind === "statement" &&
          st &&
          (!st.entities || st.entities.length === 0)))) ||
    (data.hasMaskGeometry !== null &&
      (focus.kind === "device" || focus.kind === "set" || isDeviceOnlyStmt));
  const sourcePolys = usePhysicalMask
    ? data.maskPolys
    : useMerged
      ? data.pMerged
      : data.pPolys;

  const unordItems = [];
  const nbrItems = [];
  const mateItems = [];
  const hiItems = [];
  let anyMatched = false;

  // An ordered list has no line here: its other items don't light, and a limit
  // that the line stands for elsewhere does.
  const maskNbrs =
    focus.kind === "entity" ? data.entities[focus.index]?.maskNbrs || [] : [];
  for (const item of sourcePolys) {
    let rel = shapeRelation(item, focus, data);
    if (rel === "listed" || rel === null) {
      rel = maskNbrs.includes(item.entity) ? "nbr" : null;
    }
    if (!rel) continue;
    anyMatched = true;
    if (!maskItemVisible(view, item)) continue;
    if (rel === "unord") unordItems.push(item);
    else if (rel === "nbr") nbrItems.push(item);
    else if (rel === "mate") mateItems.push(item);
    else if (rel === "hi") hiItems.push(item);
  }

  // 1. Unordered peer columns: dashed outline only.
  strokeMaskItems(view, unordItems, "#d1d5db", 1.3, [3.5, 3]);

  // 2. Lift visible primary focus, symmetry mates, and order-only
  //    neighbors at full KLayout brightness in `.lyp` bottom-to-top order.
  const maskLayers = data.mask?.layers || [];
  const maskStipples = data.mask?.stipples || [];
  const liftItems = [...nbrItems, ...mateItems, ...hiItems];
  const byMaskLayer = new Map();
  const byPaletteLayer = new Map();
  for (const item of liftItems) {
    const indices = maskLayersForItem(view, item);
    if (indices !== null && data.maskKeyLayers) {
      for (const mlIdx of indices) {
        if (!maskLayers[mlIdx]?.visible) continue;
        let arr = byMaskLayer.get(mlIdx);
        if (!arr) {
          arr = [];
          byMaskLayer.set(mlIdx, arr);
        }
        for (const ring of item.loops) {
          if (ring.length >= 6) arr.push(ring);
        }
      }
    } else {
      let arr = byPaletteLayer.get(item.layer);
      if (!arr) {
        arr = [];
        byPaletteLayer.set(item.layer, arr);
      }
      for (const ring of item.loops) {
        if (ring.length >= 6) arr.push(ring);
      }
    }
  }
  for (let mlIdx = 0; mlIdx < maskLayers.length; mlIdx++) {
    const loops = byMaskLayer.get(mlIdx);
    if (!loops) continue;
    drawLoopsWithLayer(
      view,
      loops,
      maskLayers[mlIdx],
      maskStipples,
      view.maskPatterns,
    );
  }
  for (let i = 0; i < data.layers.length; i++) {
    const loops = byPaletteLayer.get(i);
    if (!loops) continue;
    drawLoopsWithLayer(
      view,
      loops,
      data.layers[i],
      data.stipples,
      view.patterns,
    );
  }

  // 3. Crisp semantic outlines over the lifted visible polygons.
  strokeMaskItems(view, nbrItems, "#fde68a", 1.4, null);
  strokeMaskItems(view, mateItems, "#93c5fd", 1.6, null);
  strokeMaskItems(view, hiItems, focusColor(focus), 1.5, null);

  // 4. For a `"selection"` focus, draw exact seam-free pin union loops,
  //    landmarks, and attachment boxes over the Mask shapes with a dark halo,
  //    strictly respecting Mask layer visibility.
  if (focus.kind === "selection") {
    const res = resolveSelectionFocus(focus, data);
    const { context } = view;
    const r = view.ratio;
    const loops = [];
    for (const ov of [
      ...(res.rootPinOverlays || []),
      ...(res.childPinOverlays || []),
    ]) {
      if (!isMaskLayerVisible(data, ov.layer)) continue;
      for (const ring of ov.loops || []) loops.push(ring);
    }
    if (loops.length > 0) {
      context.save();
      traceInterfaceLoops(view, context, loops);
      context.fillStyle = "rgba(250, 204, 21, 0.16)";
      context.fill("evenodd");
      context.strokeStyle = "rgba(6, 7, 9, 0.92)";
      context.lineWidth = Math.max(5, 5 * r);
      context.stroke();
      context.strokeStyle = FOCUS_GOLD;
      context.lineWidth = Math.max(2, 2 * r);
      context.stroke();
      context.restore();
    }
    if (res.highlightLinesP.length > 0 && isMaskLayerVisible(data, "")) {
      context.save();
      for (const ln of res.highlightLinesP) {
        const [x0, y0] = worldToDevice(view, ln[0], ln[1]);
        const [x1, y1] = worldToDevice(view, ln[2], ln[3]);
        context.strokeStyle = "rgba(6, 7, 9, 0.92)";
        context.lineWidth = Math.max(5, 5 * r);
        context.setLineDash([]);
        context.beginPath();
        context.moveTo(x0, y0);
        context.lineTo(x1, y1);
        context.stroke();
        context.strokeStyle = FOCUS_GOLD;
        context.lineWidth = Math.max(2, 2 * r);
        context.setLineDash([6 * r, 3 * r]);
        context.beginPath();
        context.moveTo(x0, y0);
        context.lineTo(x1, y1);
        context.stroke();
      }
      context.restore();
    }
    const visibleBoxes = (res.highlightBoxItems || [])
      .filter((item) => isMaskLayerVisible(data, item.layer))
      .map((item) => item.rect);
    if (visibleBoxes.length > 0) {
      drawSetMarkers(view, focus, visibleBoxes, []);
    }
    return;
  }

  // 4b. For a `"port"` or `"port-group"` focus, outline every visible pin
  //     rectangle (preserving split pins) over the highlighted net shapes.
  if (focus.kind === "port" || focus.kind === "port-group") {
    if (!isMaskLayerVisible(data, "")) return;
    const allPinBoxes = portFocusPinBoxes(focus, data);
    if (allPinBoxes.length > 0) {
      const visiblePinBoxes = portFocusPinBoxes(focus, data, (layer) =>
        isMaskLayerVisible(data, layer),
      );
      if (visiblePinBoxes.length > 0) {
        drawSetMarkers(view, focus, visiblePinBoxes, []);
      }
      return;
    }
    if (anyMatched) return;
    const netSet = new Set(portFocusNets(focus, data));
    const fallbackBoxes = [];
    data.entities.forEach((ent) => {
      if (
        ent.net !== null &&
        netSet.has(ent.net) &&
        nonDegenerateBox(ent.pBox)
      ) {
        fallbackBoxes.push(ent.pBox);
      }
    });
    if (fallbackBoxes.length > 0) {
      drawSetMarkers(view, focus, fallbackBoxes, []);
    }
    return;
  }

  // 5. For a host `"set"` focus, always outline its explicit boxes and points
  //    (even when polygons also matched) with a dark halo under the gold stroke
  //    so markers remain legible directly over gold net outlines. For existing
  //    focus kinds (or a set with zero matched polygons), fall back to bounding
  //    boxes without altering the existing fallback geometry.
  if (focus.kind === "set") {
    const setBoxes = Array.isArray(focus.boxes) ? focus.boxes.slice() : [];
    const setPoints = Array.isArray(focus.points) ? focus.points : [];
    if (!anyMatched) {
      if (!usePhysicalMask) {
        for (const di of focus.devices || []) {
          const dev = data.devices[di];
          if (dev && nonDegenerateBox(dev.pBox)) setBoxes.push(dev.pBox);
        }
      }
      if ((focus.nets || []).length > 0) {
        const netSet = new Set(focus.nets);
        data.entities.forEach((ent) => {
          if (
            ent.net !== null &&
            netSet.has(ent.net) &&
            nonDegenerateBox(ent.pBox)
          ) {
            setBoxes.push(ent.pBox);
          }
        });
      }
    }
    drawSetMarkers(view, focus, setBoxes, setPoints);
    return;
  }

  if (anyMatched) return;
  const boxes = [];
  if (focus.kind === "device") {
    if (!usePhysicalMask) {
      const dev = data.devices[focus.index];
      if (dev && nonDegenerateBox(dev.pBox)) boxes.push(dev.pBox);
    }
  } else if (focus.kind === "net") {
    data.entities.forEach((ent) => {
      if (ent.net === focus.index && nonDegenerateBox(ent.pBox)) {
        boxes.push(ent.pBox);
      }
    });
  } else if (focus.kind === "statement") {
    if (st) {
      if (!usePhysicalMask) {
        for (const di of st.devices || []) {
          const box = maskBoxForDevice(view, di, true);
          if (box) boxes.push(box);
        }
      }
      for (const ei of st.entities || []) {
        const ent = data.entities[ei];
        if (ent && nonDegenerateBox(ent.pBox)) boxes.push(ent.pBox);
      }
      if ((st.nets || []).length > 0) {
        const netSet = new Set(st.nets);
        data.entities.forEach((ent) => {
          if (
            ent.net !== null &&
            netSet.has(ent.net) &&
            nonDegenerateBox(ent.pBox)
          ) {
            boxes.push(ent.pBox);
          }
        });
      }
    }
  } else if (focus.kind === "entity") {
    const ent = data.entities[focus.index];
    if (ent && nonDegenerateBox(ent.pBox)) boxes.push(ent.pBox);
  }
  if (boxes.length === 0) return;
  const { context } = view;
  const boxColor = focusColor(focus);
  context.save();
  context.strokeStyle = boxColor;
  context.fillStyle =
    boxColor === FOCUS_GOLD
      ? "rgba(250, 204, 21, 0.14)"
      : "rgba(255, 255, 255, 0.14)";
  context.lineWidth = Math.max(2, 2 * view.ratio);
  for (const box of boxes) {
    const [sx0, sy1] = worldToDevice(view, box[0], box[1]);
    const [sx1, sy0] = worldToDevice(view, box[2], box[3]);
    const rw = Math.max(4, sx1 - sx0);
    const rh = Math.max(4, sy1 - sy0);
    context.fillRect(sx0, sy0, rw, rh);
    context.strokeRect(sx0, sy0, rw, rh);
  }
  context.restore();
}

// Draws a host `"set"` focus's explicit boxes and point markers in the canvas
// with a dark halo underneath the gold outline, so that markers read over
// gold net and device highlights without a new colour. The halo is the rails'
// leaders' technique and dark (`draw_rails.mjs`: 3 px at 0.8), drawn wider and
// more opaque here (5 px at 0.92), as a marker sits on gold and a leader on
// the dimmed layout.
export function drawSetMarkers(view, focus, boxes, points) {
  if (boxes.length === 0 && points.length === 0) return;
  const { context } = view;
  const r = view.ratio;
  const boxColor = focusColor(focus);
  const fillCol =
    boxColor === FOCUS_GOLD
      ? "rgba(250, 204, 21, 0.14)"
      : "rgba(255, 255, 255, 0.14)";
  const haloColor = "rgba(6, 7, 9, 0.92)";
  const strokeW = Math.max(2, 2 * r);
  const haloW = Math.max(5, 5 * r);
  const minSide = Math.max(4, 4 * r);
  const ptSide = Math.max(12, 12 * r);
  const ptHalf = ptSide * 0.5;

  const rects = [];
  const seams = [];
  for (const box of boxes) {
    if (isMatingSeamRect(box)) {
      seams.push(box);
      continue;
    }
    const bx0 = Math.min(box[0], box[2]);
    const by0 = Math.min(box[1], box[3]);
    const bx1 = Math.max(box[0], box[2]);
    const by1 = Math.max(box[1], box[3]);
    const [sx0, sy1] = worldToDevice(view, bx0, by0);
    const [sx1, sy0] = worldToDevice(view, bx1, by1);
    const rw = Math.max(minSide, sx1 - sx0);
    const rh = Math.max(minSide, sy1 - sy0);
    rects.push([(sx0 + sx1 - rw) * 0.5, (sy0 + sy1 - rh) * 0.5, rw, rh]);
  }
  for (const pt of points) {
    const [sx, sy] = worldToDevice(view, pt[0], pt[1]);
    rects.push([sx - ptHalf, sy - ptHalf, ptSide, ptSide]);
  }

  if (rects.length > 0) {
    context.save();
    context.fillStyle = fillCol;
    for (const [rx, ry, rw, rh] of rects) {
      context.fillRect(rx, ry, rw, rh);
    }
    context.strokeStyle = haloColor;
    context.lineWidth = haloW;
    for (const [rx, ry, rw, rh] of rects) {
      context.strokeRect(rx, ry, rw, rh);
    }
    context.strokeStyle = boxColor;
    context.lineWidth = strokeW;
    for (const [rx, ry, rw, rh] of rects) {
      context.strokeRect(rx, ry, rw, rh);
    }
    context.restore();
  }

  for (const seam of seams) {
    drawAttachmentRectOrSeam(view, context, seam, {
      strokeColor: boxColor,
      haloColor,
      selected: true,
    });
  }
}

export function drawMask(view) {
  const { canvas, context, data } = view;
  const mask = data.mask;
  if (!mask) return;
  view.hitTargets = [];
  view.railTagBoxes = [];
  view.lastOverlayTags = [];

  const focus = activeFocus(view);
  const hlLayer =
    focus &&
    focus.kind === "layer" &&
    Boolean(mask.layers[focus.index]?.visible)
      ? focus.index
      : null;

  const scaleToWorld = mask.unit / data.unit;
  const maskView = {
    canvas,
    context,
    data: mask,
    ratio: view.ratio,
    scale: view.scale * scaleToWorld,
    x: view.x,
    y: view.y,
    stippleX: view.stippleX,
    stippleY: view.stippleY,
    highlighted: hlLayer,
    patterns: view.maskPatterns,
    scratch: view.scratch,
    labels: mask.labels,
  };
  G.draw(maskView);
  view.scratch = maskView.scratch;

  if (hlLayer !== null) return;

  const hasMaskFocus =
    focus &&
    focus.kind !== "layer" &&
    (focus.kind !== "statement" ||
      statementHasTarget(data.statements[focus.index])) &&
    (focus.kind !== "selection" ||
      selectionShowsIn(data, resolveSelectionFocus(focus, data), "mask"));
  if (hasMaskFocus) {
    context.save();
    context.globalAlpha = G.HOVER_DIM;
    context.fillStyle = mask.style.background;
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.restore();
    drawMaskFocus(view, focus);
    drawOverlays(view, focus);
  }
}
