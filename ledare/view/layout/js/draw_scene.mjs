// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Logical / Proportional Canvas 2D rendering pipeline, backdrop, vias,
// frame scheduling, and hit testing.

import * as G from "../gds/gds_render.mjs";
import { BG, COL_COS, COL_SIN, MONO, lerp } from "./constants.mjs";
import {
  atLogicalEnd,
  atPhysicalEnd,
  currentCellBox,
  deviceToWorld,
  modeAvailable,
  showsSnapshotScene,
  visualFromModeT,
  worldToDevice,
} from "./camera.mjs";
import {
  FOCUS_GOLD,
  activeFocus,
  entityRelation,
  focusColor,
  netInFocus,
  portFocusPinBoxes,
  shapeRelation,
  staggeredLines,
  statementHasTarget,
} from "./labels.mjs";
import {
  collectShapeLoops,
  loopsBounds,
  traceShapeLoops,
  useMergedShapes,
} from "./union.mjs";
import {
  drawMask,
  drawSetMarkers,
  fillLayerPath,
  strokeLayerPath,
} from "./draw_mask.mjs";
import { drawOverlays } from "./draw_overlays.mjs";
import { drawRails } from "./draw_rails.mjs";
import { drawInterface, syncDeclarationBanner } from "./draw_interface.mjs";
import {
  childPinMetal,
  drawChildBoundariesBackdrop,
  drawChildBoundariesForeground,
} from "./draw_children.mjs";
import {
  distanceToSegment,
  isLayerVisible,
  pointInPinGeometry,
  traceInterfaceLoops,
} from "./interface_geom.mjs";
import {
  resolveSelectionFocus,
  selectionShowsIn,
} from "./interface_resolve.mjs";
import { syncLegend } from "./legend.mjs";

export function drawShapeSet(
  view,
  layerIndex,
  predicate,
  merged,
  ignoreVisible,
) {
  const layer = view.data.layers[layerIndex];
  if (!layer || (!ignoreVisible && !layer.visible)) return false;
  const loops = collectShapeLoops(view, layerIndex, predicate, merged);
  if (loops.length === 0) return false;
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
    fillLayerPath(view, ctx, layer);
    strokeLayerPath(view, ctx, layer);
    G.combine(view, ctx, [bx, by, br - bx, bb - by]);
    return true;
  }
  if (!traceShapeLoops(view, ctx, loops)) return false;
  fillLayerPath(view, ctx, layer);
  strokeLayerPath(view, ctx, layer);
  return true;
}

// Draw outline-only emphasis strokes for focused / mate / order-only limit /
// unordered peer columns and wires (matching the mock's `.bar.hi`,
// `.bar.hi-mate`, `.bar.hi-nbr`, `.bar.unord` grammar).
export function drawShapeEmphasis(
  view,
  predicate,
  strokeColor,
  lineWidth,
  dash,
  merged,
  layerVisibleFn,
) {
  const ctx = view.context;
  const r = view.ratio;
  let drawn = false;
  ctx.save();
  ctx.strokeStyle = strokeColor;
  ctx.lineWidth = lineWidth * r;
  if (dash) ctx.setLineDash(dash.map((d) => d * r));
  for (let i = 0; i < view.data.layers.length; i++) {
    const vis = layerVisibleFn
      ? layerVisibleFn(i)
      : Boolean(view.data.layers[i]?.visible);
    if (!vis) continue;
    const loops = collectShapeLoops(view, i, predicate, merged);
    if (traceShapeLoops(view, ctx, loops)) {
      ctx.stroke();
      drawn = true;
    }
  }
  ctx.restore();
  return drawn;
}

// The names of frames that stand side by side. In Logical, where one frame can
// stand beside the middle of another, they stand together under the lowest of
// them, clear of the wiring; in Proportional each stands under its own.
function drawFrameNames(view, boxes) {
  const ctx = view.context;
  const r = view.ratio;
  const t = view.modeT;
  const named = boxes.filter((b) => b.name);
  if (named.length === 0) return;
  ctx.setLineDash([]);
  ctx.fillStyle = "#94a3b8";
  ctx.font = `600 ${9 * r}px ${MONO}`;
  ctx.textAlign = "center";
  ctx.textBaseline = "top";
  const lowest = Math.max(...boxes.map((b) => b.bottom));
  const texts = named.map((b) => `frame: ${b.name}`);
  const lines = staggeredLines(
    named.map((b, i) => {
      const half = ctx.measureText(texts[i]).width * 0.5;
      return [b.x - half, b.x + half];
    }),
    6 * r,
  );
  named.forEach((b, i) => {
    const together = lowest + 11 * r * lines[i];
    ctx.fillText(texts[i], b.x, lerp(together, b.bottom, t) + 6 * r);
  });
}

export function drawBackdrop(view) {
  const ctx = view.context;
  const t = view.modeT;
  const r = view.ratio;
  ctx.save();

  // 1. Subtle dashed cell outline (`cell-box`).
  const cb = currentCellBox(view);
  const [cx0, cy1] = worldToDevice(view, cb[0], cb[1]);
  const [cx1, cy0] = worldToDevice(view, cb[2], cb[3]);
  ctx.strokeStyle = "#2a303b";
  ctx.lineWidth = Math.max(1, r);
  ctx.setLineDash([4 * r, 4 * r]);
  ctx.strokeRect(cx0, cy0, cx1 - cx0, cy1 - cy0);

  // 2. Multi-frame outline boxes + bottom `frame: <name>` captions.
  if (view.data.frames.length > 1) {
    const boxes = [];
    for (const f of view.data.frames) {
      const [fx0, fy1] = worldToDevice(
        view,
        lerp(f.l[0], f.p[0], t),
        lerp(f.l[1], f.p[1], t),
      );
      const [fx1, fy0] = worldToDevice(
        view,
        lerp(f.l[2], f.p[2], t),
        lerp(f.l[3], f.p[3], t),
      );
      ctx.fillStyle = "rgba(255, 255, 255, 0.015)";
      ctx.fillRect(fx0, fy0, fx1 - fx0, fy1 - fy0);
      ctx.strokeStyle = "#334155";
      ctx.lineWidth = Math.max(1, r);
      ctx.setLineDash([5 * r, 3 * r]);
      ctx.strokeRect(fx0, fy0, fx1 - fx0, fy1 - fy0);
      boxes.push({ name: f.name, x: (fx0 + fx1) * 0.5, bottom: fy1 });
    }
    drawFrameNames(view, boxes);
  }

  // 3. Row-owned track territory boxes (`{row} + own tracks`), fading softly
  //    in Proportional mode (`1 - 0.65 * w`).
  const groupAlpha = Math.max(0.25, 1 - 0.65 * visualFromModeT(view, t));
  for (const rg of view.data.rowGroups) {
    const [gx0, gy1] = worldToDevice(
      view,
      lerp(rg.l[0], rg.p[0], t),
      lerp(rg.l[1], rg.p[1], t),
    );
    const [gx1, gy0] = worldToDevice(
      view,
      lerp(rg.l[2], rg.p[2], t),
      lerp(rg.l[3], rg.p[3], t),
    );
    ctx.fillStyle = `rgba(255, 255, 255, ${(0.028 * groupAlpha).toFixed(3)})`;
    ctx.fillRect(gx0, gy0, gx1 - gx0, gy1 - gy0);
    ctx.strokeStyle = `rgba(255, 255, 255, ${(0.14 * groupAlpha).toFixed(3)})`;
    ctx.lineWidth = 0.9 * r;
    ctx.setLineDash([3 * r, 3 * r]);
    ctx.strokeRect(gx0, gy0, gx1 - gx0, gy1 - gy0);
    ctx.setLineDash([]);
    ctx.fillStyle = `rgba(105, 115, 132, ${groupAlpha.toFixed(2)})`;
    ctx.font = `${8 * r}px ${MONO}`;
    ctx.textAlign = "left";
    ctx.textBaseline = "top";
    ctx.fillText(rg.label, gx0 + 4 * r, gy0 + 2 * r);
  }

  // 4. Always-visible faint dash-dot symmetry axis line(s).
  for (const ax of view.data.axes) {
    const [ax0, ay0] = worldToDevice(
      view,
      lerp(ax.l[0], ax.p[0], t),
      lerp(ax.l[1], ax.p[1], t),
    );
    const [ax1, ay1] = worldToDevice(
      view,
      lerp(ax.l[2], ax.p[2], t),
      lerp(ax.l[3], ax.p[3], t),
    );
    ctx.strokeStyle = "#768092";
    ctx.lineWidth = 0.9 * r;
    ctx.setLineDash([8 * r, 3 * r, 2 * r, 3 * r]);
    ctx.beginPath();
    ctx.moveTo(ax0, ay0);
    ctx.lineTo(ax1, ay1);
    ctx.stroke();
  }
  ctx.restore();
}

// Calm informative via, free-end, and edge-triangle glyphs matching mock.
//
// With `lit` alone those that the focus lights, which stand in the scene already:
// again over what was drawn since.
export function drawVias(view, focus, { lit = false } = {}) {
  const vias = view.data.vias;
  if (!vias || vias.length === 0) return;
  const ctx = view.context;
  const t = view.modeT;
  const r = view.ratio;
  const hasFocus = focus !== null && focus.kind !== "layer";
  const hiCol = focusColor(focus);

  ctx.save();
  for (const v of vias) {
    const [vx, vy] = worldToDevice(
      view,
      lerp(v.lx, v.px, t),
      lerp(v.ly, v.py, t),
    );
    if (
      vx < -16 * r ||
      vy < -16 * r ||
      vx > view.canvas.width + 16 * r ||
      vy > view.canvas.height + 16 * r
    ) {
      continue;
    }

    let rel = hasFocus ? entityRelation(v.entity, focus, view.data) : null;
    const netMatch = hasFocus && netInFocus(v.net, focus, view.data);
    const active = rel !== null || netMatch;
    if (lit && !active) continue;
    if (rel === null && netMatch) rel = "hi";
    ctx.globalAlpha = hasFocus && !active ? 0.42 : 1;

    if (v.kind === "via") {
      const hs = (v.colVia ? 4.2 : 3.5) * r;
      if (v.noEndPad) {
        ctx.strokeStyle = "rgba(245, 158, 11, 0.78)";
        ctx.lineWidth = 0.9 * r;
        ctx.setLineDash([]);
        ctx.strokeRect(
          vx - hs - 1.6 * r,
          vy - hs - 1.6 * r,
          (hs + 1.6 * r) * 2,
          (hs + 1.6 * r) * 2,
        );
      }
      ctx.fillStyle = rel === "hi" ? "#1e293b" : "#0b0d11";
      ctx.fillRect(vx - hs, vy - hs, hs * 2, hs * 2);

      if (rel === "hi") {
        ctx.strokeStyle = hiCol;
        ctx.lineWidth = 1.9 * r;
        ctx.setLineDash([]);
      } else if (rel === "mate") {
        ctx.strokeStyle = "#93c5fd";
        ctx.lineWidth = 1.7 * r;
        ctx.setLineDash([]);
      } else if (rel === "nbr" || rel === "listed") {
        ctx.strokeStyle = "#fde68a";
        ctx.lineWidth = 1.5 * r;
        ctx.setLineDash([]);
      } else if (rel === "unord") {
        ctx.strokeStyle = "#d1d5db";
        ctx.lineWidth = 1.2 * r;
        ctx.setLineDash([2 * r, 2 * r]);
      } else if (v.freeX) {
        ctx.strokeStyle = "#f8fafc";
        ctx.lineWidth = 1.15 * r;
        ctx.setLineDash([2 * r, 1.3 * r]);
      } else {
        ctx.strokeStyle = "#cbd5e1";
        ctx.lineWidth = 1.1 * r;
        ctx.setLineDash([]);
      }
      ctx.strokeRect(vx - hs, vy - hs, hs * 2, hs * 2);
      ctx.setLineDash([]);

      // Cut dots: `·` 1-cut, `··` 2×X, `:` 2×Y
      ctx.fillStyle = "#e2e8f0";
      const dr = 1.1 * r;
      const off = 1.65 * r;
      if (v.way === "x") {
        ctx.beginPath();
        ctx.arc(vx - off, vy, dr, 0, Math.PI * 2);
        ctx.arc(vx + off, vy, dr, 0, Math.PI * 2);
        ctx.fill();
      } else if (v.way === "y") {
        ctx.beginPath();
        ctx.arc(vx, vy - off, dr, 0, Math.PI * 2);
        ctx.arc(vx, vy + off, dr, 0, Math.PI * 2);
        ctx.fill();
      } else {
        ctx.beginPath();
        ctx.arc(vx, vy, dr, 0, Math.PI * 2);
        ctx.fill();
      }
    } else if (v.kind === "end") {
      ctx.beginPath();
      ctx.arc(vx, vy, 3.2 * r, 0, Math.PI * 2);
      ctx.fillStyle = rel === "hi" ? "#334155" : "#0b0d11";
      ctx.fill();
      ctx.strokeStyle =
        rel === "mate" ? "#93c5fd" : rel === "hi" ? hiCol : "#ffffff";
      ctx.lineWidth = (rel === "hi" ? 2.2 : 1.4) * r;
      ctx.stroke();
    } else if (v.kind === "point") {
      // A cell's pin or a junction that an ordered list names.
      const hs = 4 * r;
      ctx.beginPath();
      ctx.moveTo(vx, vy - hs);
      ctx.lineTo(vx + hs, vy);
      ctx.lineTo(vx, vy + hs);
      ctx.lineTo(vx - hs, vy);
      ctx.closePath();
      ctx.fillStyle = rel === "hi" ? "#1e293b" : "#0b0d11";
      ctx.fill();
      ctx.strokeStyle =
        rel === "hi"
          ? hiCol
          : rel === "nbr" || rel === "listed"
            ? "#fde68a"
            : rel === "mate"
              ? "#93c5fd"
              : "#cbd5e1";
      ctx.lineWidth = (rel === "hi" ? 1.9 : 1.2) * r;
      ctx.stroke();
    } else if (v.kind === "top" || v.kind === "bot") {
      const dir = v.kind === "top" ? -1 : 1;
      ctx.beginPath();
      ctx.moveTo(vx, vy + dir * 4 * r);
      ctx.lineTo(vx - 3.6 * r, vy - dir * 2.5 * r);
      ctx.lineTo(vx + 3.6 * r, vy - dir * 2.5 * r);
      ctx.closePath();
      ctx.fillStyle = rel === "hi" ? hiCol : "#cbd5e1";
      ctx.fill();
    }

    if (lit) continue;
    view.hitTargets.push({
      kind: "entity",
      index: v.entity,
      x0: vx - 7 * r,
      y0: vy - 7 * r,
      x1: vx + 7 * r,
      y1: vy + 7 * r,
      priority: 10,
    });
  }
  ctx.restore();
}

// A selection's outlines, boxes and lines over the routing scene. They are
// given in the physical frame or in the logical one, so each is drawn at its
// own end of the morph and neither between the ends.
function drawSelectionSceneOverlays(view, focus) {
  const res = resolveSelectionFocus(focus, view.data);
  if (!res.active) return;
  const ctx = view.context;
  const r = view.ratio;
  const isProp = atPhysicalEnd(view);
  if (!isProp && !atLogicalEnd(view)) return;
  if (isProp) {
    const loops = [];
    for (const ov of [
      ...(res.rootPinOverlays || []),
      ...(res.childPinOverlays || []),
    ]) {
      if (!isLayerVisible(view.data, ov.layer)) continue;
      for (const ring of ov.loops || []) loops.push(ring);
    }
    if (loops.length > 0) {
      ctx.save();
      traceInterfaceLoops(view, ctx, loops);
      ctx.strokeStyle = "rgba(6, 7, 9, 0.92)";
      ctx.lineWidth = Math.max(5, 5 * r);
      ctx.stroke();
      ctx.strokeStyle = FOCUS_GOLD;
      ctx.lineWidth = Math.max(2, 2 * r);
      ctx.stroke();
      ctx.restore();
    }
    const visibleBoxes = (res.highlightBoxItems || [])
      .filter((item) => isLayerVisible(view.data, item.layer))
      .map((item) => item.rect);
    if (visibleBoxes.length > 0) {
      drawSetMarkers(view, focus, visibleBoxes, []);
    }
  } else {
    const visibleBoxesL = (res.highlightBoxItemsL || [])
      .filter((item) => isLayerVisible(view.data, item.layer))
      .map((item) => item.rect);
    if (visibleBoxesL.length > 0) {
      drawSetMarkers(view, focus, visibleBoxesL, []);
    }
  }
  const lines = isProp ? res.highlightLinesP : res.highlightLinesL;
  if (lines.length > 0) {
    ctx.save();
    for (const ln of lines) {
      const [x0, y0] = worldToDevice(view, ln[0], ln[1]);
      const [x1, y1] = worldToDevice(view, ln[2], ln[3]);
      ctx.strokeStyle = "rgba(6, 7, 9, 0.9)";
      ctx.lineWidth = 4.5 * r;
      ctx.setLineDash([]);
      ctx.beginPath();
      ctx.moveTo(x0, y0);
      ctx.lineTo(x1, y1);
      ctx.stroke();
      ctx.strokeStyle = FOCUS_GOLD;
      ctx.lineWidth = 2 * r;
      ctx.setLineDash([6 * r, 3 * r]);
      ctx.beginPath();
      ctx.moveTo(x0, y0);
      ctx.lineTo(x1, y1);
      ctx.stroke();
    }
    ctx.restore();
  }
}

// How much of a morph's time a snapshot scene's picture takes to dissolve
// into the routing scene, or out of it. The morph eases in and out, so the
// scene under the dissolve has moved by a tenth of its way at most.
const MORPH_DISSOLVE = 0.3;

// The opacity of a transition's picture at the transition's time `progress`
// in `[0, 1]`. During a morph the picture of what the view left (`"out"`)
// leaves over the first frames and the snapshot scene that the view arrives
// in (`"in"`) arrives over the last. A switch within one frame has no morph:
// the picture of what the view left (`"cross"`) leaves over the whole of it.
export function morphOverlayAlpha(kind, progress) {
  const u = Math.min(1, Math.max(0, progress));
  const k =
    kind === "out"
      ? 1 - u / MORPH_DISSOLVE
      : kind === "in"
        ? (u - (1 - MORPH_DISSOLVE)) / MORPH_DISSOLVE
        : kind === "cross"
          ? 1 - u
          : 0;
  const a = Math.min(1, Math.max(0, k));
  return a * a * (3 - 2 * a);
}

// The camera that a transition's picture was taken at, in device pixels.
export function overlayCameraKey(view) {
  return `${view.scale} ${view.x} ${view.y}`;
}

// Whether a running transition shows any of its pictures now: the canvas
// then holds more than the scene alone.
export function morphOverlayVisible(view) {
  const overlay = view.morphOverlay;
  if (!overlay) return false;
  return overlay.pictures.some(
    (pic) => pic.canvas && morphOverlayAlpha(pic.kind, overlay.progress) > 0,
  );
}

// Dissolves a transition's pictures over the scene: `view.morphOverlay` is
// `{ progress, pictures }`, each picture `{ kind, canvas, cam }`. A `"cross"`
// picture was taken at the camera the view arrived with and is dropped once
// the camera has moved from it.
function drawMorphOverlay(view) {
  const overlay = view.morphOverlay;
  if (!overlay) return;
  const { canvas, context } = view;
  for (const pic of overlay.pictures) {
    if (
      !pic.canvas ||
      pic.canvas.width !== canvas.width ||
      pic.canvas.height !== canvas.height
    ) {
      continue;
    }
    if (pic.kind === "cross" && pic.cam !== overlayCameraKey(view)) continue;
    const alpha = morphOverlayAlpha(pic.kind, overlay.progress);
    if (alpha <= 0) continue;
    context.save();
    context.globalAlpha = alpha;
    context.drawImage(pic.canvas, 0, 0);
    context.restore();
  }
}

// The scenes that are drawn at rest alone, by the mode they are the scene of.
const SNAPSHOT_SCENES = { mask: drawMask, interface: drawInterface };

export function draw(view) {
  if (view.destroyed) return;
  syncLegend(view);
  syncDeclarationBanner(view);
  if (showsSnapshotScene(view) && modeAvailable(view, view.mode)) {
    SNAPSHOT_SCENES[view.mode](view);
  } else {
    drawRoutingScene(view);
  }
  drawMorphOverlay(view);
}

// The focus as the routing scene takes it. A layer of Mask's own list, hovered
// during a morph into Mask, is no layer of this scene's.
function routingFocus(view) {
  const focus = activeFocus(view);
  return focus && focus.kind === "layer" && view.mode === "mask" ? null : focus;
}

// Logical, Proportional and the morph between them, which a switch between
// Logical and any other mode runs: the routing scene.
function drawRoutingScene(view) {
  const { canvas, context, data } = view;
  view.hitTargets = [];
  view.railTagBoxes = [];
  view.lastOverlayTags = [];
  view.childLabelBoxes = [];
  view.childAttachmentBoxes = [];
  context.fillStyle = BG;
  context.fillRect(0, 0, canvas.width, canvas.height);

  drawBackdrop(view);

  const focus = routingFocus(view);
  const hasActiveHighlight =
    focus !== null &&
    (focus.kind !== "layer" || Boolean(data.layers[focus.index]?.visible)) &&
    (focus.kind !== "statement" ||
      statementHasTarget(data.statements[focus.index])) &&
    // A selection with nothing to light in this scene (the contract, a
    // landmark of the block's own in Logical) leaves it undimmed.
    (focus.kind !== "selection" ||
      selectionShowsIn(
        data,
        resolveSelectionFocus(focus, data),
        atPhysicalEnd(view)
          ? "physical"
          : atLogicalEnd(view)
            ? "logical"
            : "morph",
      ));

  drawChildBoundariesBackdrop(view, hasActiveHighlight ? focus : null);

  // The placed children's pin metal is drawn among the block's own shapes,
  // layer by layer from the stack's bottom: a child's pin under the block's
  // shapes on its layer, and both under every higher layer's. The marks on
  // the pins, the vias and the rails are drawn over the whole.
  const childMetal = childPinMetal(view, hasActiveHighlight ? focus : null);

  if (!hasActiveHighlight) {
    for (let i = 0; i < data.layers.length; i++) {
      childMetal.layer(i);
      drawShapeSet(view, i, () => true, true);
    }
    childMetal.rest();
    drawChildBoundariesForeground(view, null);
    drawVias(view, null);
    drawRails(view, null);
    return;
  }

  const useMerged = useMergedShapes(focus, data);

  // 1. Background pass: keep merged net polygons (`lMerged` / `pMerged`) so
  //    hovering a via, column, or track never splits nearby metal traces back
  //    into per-entity seam boxes. Only nets/rows containing an `unord` peer
  //    split to per-entity polygons so unordered peers stay hollow dashed
  //    outlines instead of solid fills.
  const unordNets = new Set();
  let unordHasNullNet = false;
  if (!useMerged && focus.kind === "entity") {
    const ent = data.entities[focus.index];
    for (const ui of ent?.unord || []) {
      const uEnt = data.entities[ui];
      if (!uEnt) continue;
      if (uEnt.net === null || uEnt.net === undefined) {
        unordHasNullNet = true;
      } else {
        unordNets.add(uEnt.net);
      }
    }
  }
  const bgSplitNeeded = !useMerged && (unordNets.size > 0 || unordHasNullNet);
  for (let i = 0; i < data.layers.length; i++) {
    // The pins that the focus leaves, under the veil with these shapes.
    childMetal.layer(i, "dimmed");
    if (!bgSplitNeeded) {
      drawShapeSet(
        view,
        i,
        (item) =>
          useMerged ? shapeRelation(item, focus, data) === null : true,
        true,
      );
    } else {
      drawShapeSet(
        view,
        i,
        (item) =>
          item.net === null ? !unordHasNullNet : !unordNets.has(item.net),
        true,
      );
      drawShapeSet(
        view,
        i,
        (item) =>
          (item.net === null ? unordHasNullNet : unordNets.has(item.net)) &&
          shapeRelation(item, focus, data) === null,
        false,
      );
    }
  }
  childMetal.rest("dimmed");

  // 2. Gentle dimming veil (`G.HOVER_DIM = 0.48`).
  context.save();
  context.globalAlpha = G.HOVER_DIM;
  context.fillStyle = BG;
  context.fillRect(0, 0, canvas.width, canvas.height);
  context.restore();

  // 3. Unordered peer columns: dashed outline only (no solid fill!).
  drawShapeEmphasis(
    view,
    (item) => shapeRelation(item, focus, data) === "unord",
    "#d1d5db",
    1.3,
    [3.5, 3],
    useMerged,
  );

  // 4. Lifted foreground pass: order-only limits, symmetry mates, and
  //    primary focus at full KLayout brightness.
  for (let i = 0; i < data.layers.length; i++) {
    // The pins that the focus lights, among the shapes it lights.
    childMetal.layer(i, "lit");
    drawShapeSet(
      view,
      i,
      (item) => {
        const rel = shapeRelation(item, focus, data);
        return (
          rel === "hi" || rel === "mate" || rel === "nbr" || rel === "listed"
        );
      },
      useMerged,
    );
  }
  childMetal.rest("lit");

  // Emphasis strokes for order-only limits (amber), symmetry mates
  // (sky blue), and the focus itself in its colour, as Mask strokes them:
  // gold for a net, a device or a statement, white for a routing item.
  if (focus.kind !== "layer") {
    drawShapeEmphasis(
      view,
      (item) => {
        const rel = shapeRelation(item, focus, data);
        return rel === "nbr" || rel === "listed";
      },
      "#fde68a",
      1.4,
      null,
      useMerged,
    );
    drawShapeEmphasis(
      view,
      (item) => shapeRelation(item, focus, data) === "mate",
      "#93c5fd",
      1.6,
      null,
      useMerged,
    );
    drawShapeEmphasis(
      view,
      (item) => shapeRelation(item, focus, data) === "hi",
      focusColor(focus),
      1.6,
      null,
      useMerged,
    );
  }

  // 5. The marks on placed children's pins, static vias, header rails, and
  //    semantic overlays.
  drawChildBoundariesForeground(view, focus);
  drawVias(view, focus);
  drawRails(view, focus);
  // An ordered list's items over the tracks' names, some of which stand inside
  // the diagram.
  if (focus.kind === "entity" && data.entities[focus.index]?.listed.length) {
    drawVias(view, focus, { lit: true });
  }
  drawOverlays(view, focus);
  if (focus.kind === "selection") {
    drawSelectionSceneOverlays(view, focus);
  }
  if (atPhysicalEnd(view)) {
    if (focus.kind === "set") {
      drawSetMarkers(view, focus, focus.boxes || [], focus.points || []);
    } else if (focus.kind === "port" || focus.kind === "port-group") {
      const pinBoxes = portFocusPinBoxes(focus, data, (layer) =>
        isLayerVisible(data, layer),
      );
      if (pinBoxes.length > 0) drawSetMarkers(view, focus, pinBoxes, []);
    }
  }
}

export function requestDraw(view) {
  if (view.destroyed) return;
  const raf = view.window.requestAnimationFrame;
  if (!raf) {
    draw(view);
    return;
  }
  if (view.pending) return;
  view.pending = true;
  view.drawRafId = raf.call(view.window, () => {
    view.pending = false;
    view.drawRafId = null;
    if (view.destroyed || !view.root.isConnected) {
      if (view.destroy) view.destroy();
      return;
    }
    draw(view);
  });
}

// How far, in CSS pixels, the pointer may leave the hovered target's hit area
// before the hover leaves it: a pointer resting on the area's edge does not
// flicker between the target and its neighbour.
const HOVER_SLACK = 3;

function sameHitFocus(ht, focus) {
  if (!focus || ht.kind !== focus.kind) return false;
  return ht.kind === "selection"
    ? ht.id === focus.id
    : ht.index === focus.index;
}

// Whether the pointer is on the target, widened by `slack` device pixels, and
// how far from it: `null` where it is not.
function measureHit(view, ht, px, py, slack) {
  if (ht.hitType === "pin-loops") {
    const [wx, wy] = deviceToWorld(view, px, py);
    if (pointInPinGeometry(ht.loops, ht.hitRects, wx, wy)) return 0;
    if (slack > 0) {
      const d = slack / view.scale;
      for (const [ox, oy] of [
        [d, 0],
        [-d, 0],
        [0, d],
        [0, -d],
      ]) {
        if (pointInPinGeometry(ht.loops, ht.hitRects, wx + ox, wy + oy)) {
          return 0;
        }
      }
    }
    return null;
  }
  if (ht.hitType === "segment") {
    const d = distanceToSegment(px, py, ht.x0, ht.y0, ht.x1, ht.y1);
    return d <= (ht.tol || 6) + slack ? d : null;
  }
  if (ht.angled) {
    const cDist = Math.hypot(px - ht.cx, py - ht.cy);
    if (cDist <= 7 * ht.r + slack) return cDist;
    const dx = px - ht.ax;
    const dy = py - ht.ay;
    const u = dx * COL_COS - dy * COL_SIN;
    const v = dx * COL_SIN + dy * COL_COS;
    if (
      u >= -4 * ht.r - slack &&
      u <= ht.len + 4 * ht.r + slack &&
      Math.abs(v) <= ht.pad + slack &&
      py >= 0
    ) {
      return Math.abs(v);
    }
    return null;
  }
  if (
    px >= ht.x0 - slack &&
    px <= ht.x1 + slack &&
    py >= ht.y0 - slack &&
    py <= ht.y1 + slack
  ) {
    return Math.hypot(px - (ht.x0 + ht.x1) * 0.5, py - (ht.y0 + ht.y1) * 0.5);
  }
  return null;
}

function hitKey(ht) {
  return ht.kind === "selection" ? `s ${ht.id}` : `${ht.kind} ${ht.index}`;
}

// The order of two targets under the pointer, the same whichever of them the
// scene drew last: one that the pointer hovers over one that a click alone
// reaches (`clickOnly`), then the higher priority (a marker over the pin it
// sits on, a pin over a line through it), then the nearer, then a marker
// that stands on its own pin's metal under the pointer over one shared with
// a neighbour, then the smaller pin, then the pin on the later layer, then
// the one already hovered, then the earlier key.
function betterHit(a, b) {
  const aClick = Boolean(a.ht.clickOnly);
  if (aClick !== Boolean(b.ht.clickOnly)) return !aClick;
  if (a.ht.priority !== b.ht.priority) return a.ht.priority > b.ht.priority;
  if (Math.abs(a.dist - b.dist) > 1e-6) return a.dist < b.dist;
  if (a.owns !== b.owns) return a.owns;
  const aArea = a.ht.area ?? Infinity;
  const bArea = b.ht.area ?? Infinity;
  if (aArea !== bArea) return aArea < bArea;
  const aRank = a.ht.rank ?? -1;
  const bRank = b.ht.rank ?? -1;
  if (aRank !== bRank) return aRank > bRank;
  if (a.held !== b.held) return a.held;
  return hitKey(a.ht) < hitKey(b.ht);
}

// Hit-tests explicit screen-space targets only: vias / free ends / edge pins
// inside the diagram, plus margin headers (or docked edge icons) and
// interior-frame header pills. Rows, columns, and tracks are not hoverable
// across their in-diagram geometry, and neither is what a placed child draws
// across it: its pins' metal, their mating ends and seams, its landmarks'
// lines, its abutting edges and its continued routes, nor what Interface mode
// draws across its scene under its labels. Those targets are marked
// `clickOnly`: the pointer passes over them without a hover, which would dim
// the scene at every step of a sweep, and a click on one pins it.
//
// `held` is the focus the pointer hovers now, if any: its targets are hit a
// little beyond their edges, so that the hover holds while the pointer stays
// on them.
//
// By default the hit is what a click at the place pins: what the pointer
// hovers there, and a `clickOnly` target where it hovers nothing. With
// `hover` it is what the pointer hovers alone.
export function hitTest(view, px, py, held = null, { hover = false } = {}) {
  const slack = HOVER_SLACK * (view.ratio || 1);
  let best = null;
  for (const ht of view.hitTargets) {
    if (hover && ht.clickOnly) continue;
    const isHeld = sameHitFocus(ht, held);
    const dist = measureHit(view, ht, px, py, isHeld ? slack : 0);
    if (dist === null) continue;
    let owns = false;
    if (ht.ownerLoops || ht.ownerRects) {
      const [wx, wy] = deviceToWorld(view, px, py);
      owns = pointInPinGeometry(ht.ownerLoops, ht.ownerRects, wx, wy);
    }
    const cand = { ht, dist, owns, held: isHeld };
    if (!best || betterHit(cand, best)) best = cand;
  }
  if (!best) return null;
  const target = best.ht;
  if (target.kind === "selection") {
    return { kind: "selection", sel: target.sel, id: target.id };
  }
  return { kind: target.kind, index: target.index };
}

// Safely render inline backtick spans (`foo`) as `<code>foo</code>`.
