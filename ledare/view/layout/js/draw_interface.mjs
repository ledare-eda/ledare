// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Interface-mode Canvas 2D renderer: cell outline, abutting edges (second
// outline), named axis landmarks, `line_at` ticks, DrawingBindings
// shared-source highlights, exact seam-free nonrectangular site unions with
// cavity-excluding hit testing, required vs optional access, offered mating
// (`reaches`) and outward-arrow `continuable` ends vs incidental edge metal,
// a private subcell cut's attachments, per-side coverage badges, private
// subcell cut indicator, and declaration-only failed-drawing state.
//
// The pointer hovers the scene's labels and its `line_at` ticks, and nothing
// of what is drawn across it: a site's metal, its mating ends and seams, a
// landmark's line and an abutting edge are hit by a click alone (`clickOnly`),
// which pins what they belong to. A label stands where it stands at rest
// whatever is focused: the focus changes a label's colours and which is drawn
// on top, and neither its place nor its size.

import * as G from "../gds/gds_render.mjs";
import { BG, MONO } from "./constants.mjs";
import { worldToDevice } from "./camera.mjs";
import {
  drawAttachmentRectOrSeam,
  edgeTouchIntervals,
  inLayerStackOrder,
  isAttachmentCutVisible,
  isLayerVisible,
  isValidRectOrSeam,
  loopsWorldBounds,
  resolveSiteLayerStyle,
  traceInterfaceLoops,
} from "./interface_geom.mjs";
import {
  interfaceDrawsAttachments,
  interfaceVerdictBadge,
  resolveInterfaceVerdict,
  selectionKeyId,
  statusMeta,
} from "./interface_model.mjs";
import { resolveSelectionFocus } from "./interface_resolve.mjs";
import {
  FOCUS_GOLD,
  activeFocus,
  placeLineLabels,
  repelLabels,
} from "./labels.mjs";
import { drawSetMarkers, stipplePatternFrom } from "./draw_mask.mjs";

const OUTLINE_FILL = "#0d1624";
const OUTLINE_STROKE = "#64748b";
const ABUT_STROKE = "#6ee7b7";
const LANDMARK_STROKE = "#c4a0ff";
const SHARED_SOURCE_STROKE = "#38bdf8";
const OFFER_STROKE = "#34d399";
const CONT_STROKE = "#2dd4bf";
const VIOLATED_STROKE = "#f87171";
const INCIDENTAL_STROKE = "#94a3b8";

function fillSiteLoops(view, ctx, loops, layerStyle, alpha = 0.42) {
  if (!traceInterfaceLoops(view, ctx, loops)) return false;
  ctx.save();
  const layer = layerStyle.layer;
  if (layer && layer.stipple !== null && layer.stipple >= 0) {
    const pat = stipplePatternFrom(
      view,
      view.data.stipples,
      view.patterns,
      layer.stipple,
      layer.fill,
    );
    if (pat && pat.canvasPattern) {
      const ratio = view.ratio;
      const [w, h] = pat.period;
      if (pat.canvasPattern.setTransform) {
        pat.canvasPattern.setTransform({
          a: ratio,
          b: 0,
          c: 0,
          d: ratio,
          e: G.modulo(Math.round(view.stippleX), w * ratio),
          f: G.modulo(
            Math.round(view.stippleY) + (layer.offset || 0) * ratio,
            h * ratio,
          ),
        });
      }
      ctx.globalAlpha = Math.min(1, alpha + 0.35);
      ctx.imageSmoothingEnabled = false;
      ctx.fillStyle = pat.canvasPattern;
      ctx.fill("evenodd");
      ctx.restore();
      return true;
    }
  }
  ctx.globalAlpha = alpha;
  ctx.fillStyle = layerStyle.fill;
  ctx.fill("evenodd");
  ctx.restore();
  return true;
}

// A site's extent in square nanometres, by which overlapping sites are told
// apart under the pointer: its slabs' areas, or its bounds' where it has none.
function siteArea(site, loops) {
  const rects = site.hitRects || [];
  if (rects.length > 0) {
    let sum = 0;
    for (const b of rects) {
      sum += Math.abs((b[2] - b[0]) * (b[3] - b[1]));
    }
    return sum;
  }
  const b = site.bounds || loopsWorldBounds(loops);
  return b ? Math.abs((b[2] - b[0]) * (b[3] - b[1])) : Infinity;
}

// A pill's width and height for `text`, as `drawPill` draws it.
function pillSize(ctx, text, r) {
  ctx.save();
  ctx.font = `600 ${8.5 * r}px ${MONO}`;
  const w = ctx.measureText(text).width + 8 * r;
  ctx.restore();
  return { w, h: 13.5 * r };
}

function drawPill(
  ctx,
  cx,
  cy,
  text,
  stroke,
  fillText,
  r,
  bg = "#0b1220",
  align = "center",
) {
  const { w, h } = pillSize(ctx, text, r);
  ctx.save();
  ctx.font = `600 ${8.5 * r}px ${MONO}`;
  const x = align === "left" ? cx : align === "right" ? cx - w : cx - w * 0.5;
  const y = cy - h * 0.5;
  ctx.fillStyle = bg;
  ctx.strokeStyle = stroke;
  ctx.lineWidth = 1 * r;
  ctx.fillRect(x, y, w, h);
  ctx.strokeRect(x, y, w, h);
  ctx.fillStyle = fillText;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(text, x + w * 0.5, cy + 0.3 * r);
  ctx.restore();
  return { x0: x, y0: y, x1: x + w, y1: y + h };
}

function drawMatingEndMark(view, ctx, end, isFocused, r) {
  const seg = end.endSegment;
  if (!Array.isArray(seg) || seg.length < 4) return null;
  const [ax, ay] = worldToDevice(view, seg[0], seg[1]);
  const [bx, by] = worldToDevice(view, seg[2], seg[3]);
  const dir = end.outwardDirection || [0, 0];
  // Convert world outward direction (Y up) to device pixels (Y down).
  const dx = dir[0] || 0;
  const dy = -(dir[1] || 0);
  const color = isFocused
    ? FOCUS_GOLD
    : end.status === "violated"
      ? VIOLATED_STROKE
      : end.continuable
        ? CONT_STROKE
        : OFFER_STROKE;

  ctx.save();
  ctx.strokeStyle = color;
  ctx.fillStyle = color;
  ctx.lineWidth = (isFocused ? 3.2 : 2.4) * r;
  ctx.setLineDash([]);

  // Bar along the actual conductor end width.
  ctx.beginPath();
  ctx.moveTo(ax, ay);
  ctx.lineTo(bx, by);
  ctx.stroke();

  const mx = (ax + bx) * 0.5;
  const my = (ay + by) * 0.5;
  const segLen = Math.hypot(bx - ax, by - ay);
  const tx = segLen > 1e-6 ? (bx - ax) / segLen : -dy;
  const ty = segLen > 1e-6 ? (by - ay) / segLen : dx;

  if (end.continuable) {
    // Outward width-matched continuation arrows: two arrowheads spanning the
    // conductor's actual width when wide enough, else one centered arrow.
    const arrowLen = 10 * r;
    const headLen = 4.2 * r;
    const headHalf = 3.2 * r;
    const offsets =
      segLen >= 18 * r
        ? [-Math.min(segLen * 0.32, 12 * r), Math.min(segLen * 0.32, 12 * r)]
        : [0];
    for (const off of offsets) {
      const sx = mx + tx * off;
      const sy = my + ty * off;
      const ex = sx + dx * arrowLen;
      const ey = sy + dy * arrowLen;
      ctx.lineWidth = (isFocused ? 2 : 1.5) * r;
      ctx.beginPath();
      ctx.moveTo(sx, sy);
      ctx.lineTo(ex, ey);
      ctx.stroke();

      ctx.beginPath();
      ctx.moveTo(ex, ey);
      ctx.lineTo(
        ex - dx * headLen + tx * headHalf,
        ey - dy * headLen + ty * headHalf,
      );
      ctx.lineTo(
        ex - dx * headLen - tx * headHalf,
        ey - dy * headLen - ty * headHalf,
      );
      ctx.closePath();
      if (end.usedByParent) {
        ctx.fill();
      } else {
        ctx.fillStyle = "#0b1220";
        ctx.fill();
        ctx.stroke();
      }
    }
  } else {
    // Non-continuable `reaches` mating offer: outward-facing mating bracket
    // (visually distinct from continuable outward arrows and incidental metal).
    const capOut = 5 * r;
    ctx.lineWidth = (isFocused ? 2 : 1.4) * r;
    ctx.beginPath();
    ctx.moveTo(ax, ay);
    ctx.lineTo(ax + dx * capOut, ay + dy * capOut);
    ctx.lineTo(bx + dx * capOut, by + dy * capOut);
    ctx.lineTo(bx, by);
    ctx.stroke();
  }
  ctx.restore();

  return {
    ax,
    ay,
    bx,
    by,
    tipX: mx + dx * (end.continuable ? 10 : 5) * r,
    tipY: my + dy * (end.continuable ? 10 : 5) * r,
  };
}

function drawIncidentalEdgeTick(view, ctx, outline, site, side, r) {
  if (!outline || !site) return;
  const intervals = edgeTouchIntervals(
    outline,
    site._loops,
    site.hitRects,
    side,
  );
  if (intervals.length === 0) return;
  const horiz = side === "bottom" || side === "top";
  const edgeVal =
    side === "bottom"
      ? outline[1]
      : side === "top"
        ? outline[3]
        : side === "left"
          ? outline[0]
          : outline[2];
  ctx.save();
  ctx.strokeStyle = INCIDENTAL_STROKE;
  ctx.lineWidth = 1.4 * r;
  ctx.setLineDash([2 * r, 2.5 * r]);
  for (const [lo, hi] of intervals) {
    const [x0, y0] = horiz
      ? worldToDevice(view, lo, edgeVal)
      : worldToDevice(view, edgeVal, lo);
    const [x1, y1] = horiz
      ? worldToDevice(view, hi, edgeVal)
      : worldToDevice(view, edgeVal, hi);
    ctx.beginPath();
    ctx.moveTo(x0, y0);
    ctx.lineTo(x1, y1);
    ctx.stroke();
  }
  ctx.restore();
}

function drawDeclarationOnlyCanvas(view, iface) {
  const { canvas, context: ctx, ratio: r } = view;
  const cw = canvas.width;
  const ch = canvas.height;
  const verdict = resolveInterfaceVerdict(iface);
  ctx.save();
  ctx.fillStyle = BG;
  ctx.fillRect(0, 0, cw, ch);

  const cardW = Math.min(cw - 32 * r, 520 * r);
  const cardH = Math.min(ch - 32 * r, 220 * r);
  const cx = cw * 0.5;
  const cy = ch * 0.5;
  const x0 = cx - cardW * 0.5;
  const y0 = cy - cardH * 0.5;

  ctx.fillStyle = "#0e1726";
  ctx.strokeStyle = verdict === "violated" ? VIOLATED_STROKE : "#475569";
  ctx.lineWidth = 1.5 * r;
  ctx.setLineDash([6 * r, 4 * r]);
  ctx.strokeRect(x0, y0, cardW, cardH);
  ctx.setLineDash([]);
  ctx.fillRect(x0 + 1, y0 + 1, cardW - 2, cardH - 2);

  let y = y0 + 26 * r;
  ctx.fillStyle = "#f1f5f9";
  ctx.font = `700 ${13 * r}px ${MONO}`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText("Declaration-only interface (no drawn geometry)", cx, y);
  y += 22 * r;

  const statusText =
    verdict === "violated"
      ? "STATUS: FAILED"
      : verdict === "unchecked"
        ? "STATUS: UNCHECKED"
        : verdict === "passed"
          ? "STATUS: PASSED"
          : "STATUS: DECLARATION ONLY";
  ctx.fillStyle =
    verdict === "violated"
      ? VIOLATED_STROKE
      : verdict === "unchecked"
        ? "#fbbf24"
        : verdict === "passed"
          ? OFFER_STROKE
          : "#38bdf8";
  ctx.font = `700 ${10.5 * r}px ${MONO}`;
  ctx.fillText(statusText, cx, y);
  y += 22 * r;

  ctx.fillStyle = "#cbd5e1";
  ctx.font = `500 ${10 * r}px ${MONO}`;
  const summary =
    iface.reportSummary ||
    `${(iface.ports || []).length} declared port(s), ${(iface.guarantees || []).length} guarantee(s), ${(iface.diagnostics || []).length} diagnostic(s).`;
  ctx.fillText(summary.slice(0, 74), cx, y);
  y += 20 * r;

  const diags = (iface.diagnostics || []).slice(0, 3);
  ctx.font = `500 ${9.5 * r}px ${MONO}`;
  ctx.fillStyle = "#fda4af";
  for (const d of diags) {
    const line = `[${d.rule || "diag"}] ${(d.message || d.key).slice(0, 66)}`;
    ctx.fillText(line, cx, y);
    y += 17 * r;
  }

  ctx.fillStyle = "#94a3b8";
  ctx.font = `500 ${9.5 * r}px ${MONO}`;
  ctx.fillText(
    "Inspect named declarations and diagnostics in the sidebar.",
    cx,
    y0 + cardH - 20 * r,
  );
  ctx.restore();
}

export function syncDeclarationBanner(view) {
  const el = view.declBanner;
  if (!el) return;
  const iface = view.data.interface;
  const show = Boolean(
    view.mode === "interface" &&
    iface &&
    (iface.declarationOnly || !iface.hasGeometry),
  );
  el.hidden = !show;
  if (!show) {
    el.textContent = "";
    return;
  }
  const verdict = resolveInterfaceVerdict(iface);
  const statusLabel =
    verdict === "violated"
      ? "FAILED"
      : verdict === "unchecked"
        ? "UNCHECKED"
        : verdict === "passed"
          ? "PASSED"
          : "DECLARATION ONLY";
  const countSummary = `${(iface.ports || []).length} port(s), ${(iface.guarantees || []).length} guarantee(s), ${(iface.diagnostics || []).length} diagnostic(s)`;
  el.textContent = `[${statusLabel}] Declaration-only interface — no drawn geometry (${countSummary})${iface.reportSummary ? `: ${iface.reportSummary}` : ""}`;
}

// What a focus highlights of the Interface scene: the sites it draws, each
// with whether the focus lights it, and whether the focus lights anything at
// all. A focus with nothing to show there (a statement, a device, a placed
// child's internals) leaves the scene undimmed. With `respectVisibility`
// false, a site on a hidden layer counts as shown: the scene holds it, and
// showing its layer shows it.
function interfaceFocusState(view, focus, respectVisibility) {
  const data = view.data;
  const iface = data.interface;
  const focusLayerIdx =
    focus && focus.kind === "layer" && data.layers[focus.index]?.visible
      ? focus.index
      : null;
  const isSetFocus = Boolean(focus && focus.kind === "set");
  const setNetNames = isSetFocus ? new Set(focus.netNames || []) : null;
  const setLayers =
    isSetFocus && Array.isArray(focus.layers) ? focus.layers : null;
  const setMatchesSite = (port, style) => {
    if (!isSetFocus) return false;
    if (setNetNames && setNetNames.size > 0) {
      return (
        setNetNames.has(port.name) &&
        (!setLayers || setLayers.includes(style.index))
      );
    }
    if (
      setLayers &&
      setLayers.length > 0 &&
      (focus.devices || []).length === 0
    ) {
      return setLayers.includes(style.index);
    }
    return false;
  };
  const resolved =
    focus && focus.kind !== "layer" && !isSetFocus
      ? resolveSelectionFocus(focus, data)
      : null;
  const isSelected = (sel) =>
    Boolean(resolved && sel && resolved.selIds.has(selectionKeyId(sel)));
  const isSecondary = (sel) =>
    Boolean(resolved && sel && resolved.secondaryIds.has(selectionKeyId(sel)));

  const siteRecords = [];
  let lit = false;
  const hasGeometry = Boolean(
    iface && !iface.declarationOnly && iface.hasGeometry,
  );
  if (hasGeometry) {
    for (const port of iface.ports || []) {
      for (const site of port.sites || []) {
        const style = resolveSiteLayerStyle(data, site.layer);
        if (respectVisibility && !style.visible) continue;
        const selHi =
          isSelected(site.selectionKey) || setMatchesSite(port, style);
        const secHi = isSecondary(site.selectionKey);
        const layerHi = focusLayerIdx !== null && style.index === focusLayerIdx;
        const active = selHi || secHi || layerHi;
        const drawn = (site._loops || []).length > 0;
        if (drawn && active) lit = true;
        if (
          drawn &&
          (site.designated?.matingEnds || []).some((end) =>
            isSelected(end.selectionKey),
          )
        ) {
          lit = true;
        }
        siteRecords.push({ port, site, style, selHi, secHi, active });
      }
    }
    for (const abut of iface.abuttingEdges || []) {
      if (abut.line && isSelected(abut.selectionKey)) lit = true;
    }
    for (const lm of iface.landmarks || []) {
      if (!lm.line) continue;
      const tick = lm.publishedPosition || null;
      if (
        isSelected(lm.selectionKey) ||
        isSecondary(lm.selectionKey) ||
        Boolean(tick && isSelected(tick.selectionKey))
      ) {
        lit = true;
      }
    }
    if (
      isSetFocus &&
      ((focus.boxes || []).length > 0 || (focus.points || []).length > 0)
    ) {
      lit = true;
    }
  }
  return {
    isSetFocus,
    resolved,
    isSelected,
    isSecondary,
    siteRecords,
    hasFocus: lit,
  };
}

// Whether Interface mode has anything to show for `focus`: a site, a mating
// end, a landmark, an abutting edge, or a host focus's own markers.
export function interfaceShowsFocus(view, focus) {
  if (!focus) return false;
  return interfaceFocusState(view, focus, false).hasFocus;
}

export function drawInterface(view) {
  const { canvas, context: ctx, data, ratio: r } = view;
  view.hitTargets = [];
  view.railTagBoxes = [];
  view.lastOverlayTags = [];
  view.childLabelBoxes = [];
  view.childAttachmentBoxes = [];

  const iface = data.interface;
  syncDeclarationBanner(view);

  if (!iface) {
    ctx.fillStyle = BG;
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    return;
  }

  if (iface.declarationOnly || !iface.hasGeometry) {
    drawDeclarationOnlyCanvas(view, iface);
    return;
  }

  ctx.fillStyle = BG;
  ctx.fillRect(0, 0, canvas.width, canvas.height);

  const focus = activeFocus(view);
  const {
    isSetFocus,
    resolved,
    isSelected,
    isSecondary,
    siteRecords,
    hasFocus,
  } = interfaceFocusState(view, focus, true);

  // 1. Cell outline.
  const outline = iface.outline;
  if (outline) {
    const [ox0, oy1] = worldToDevice(view, outline[0], outline[1]);
    const [ox1, oy0] = worldToDevice(view, outline[2], outline[3]);
    ctx.save();
    ctx.fillStyle = OUTLINE_FILL;
    ctx.fillRect(ox0, oy0, ox1 - ox0, oy1 - oy0);
    ctx.strokeStyle = OUTLINE_STROKE;
    ctx.lineWidth = 1.5 * r;
    ctx.strokeRect(ox0, oy0, ox1 - ox0, oy1 - oy0);
    ctx.restore();
  }

  // 2. Abutting edges drawn as a distinct second outline with outward hatches.
  for (const abut of iface.abuttingEdges || []) {
    if (!abut.line) continue;
    const [x0, y0] = worldToDevice(view, abut.line[0], abut.line[1]);
    const [x1, y1] = worldToDevice(view, abut.line[2], abut.line[3]);
    const selHi = isSelected(abut.selectionKey);
    const offset = 4.5 * r;
    let dx = 0;
    let dy = 0;
    if (abut.edge === "left") dx = -offset;
    else if (abut.edge === "right") dx = offset;
    else if (abut.edge === "top") dy = -offset;
    else if (abut.edge === "bottom") dy = offset;
    const sx0 = x0 + dx;
    const sy0 = y0 + dy;
    const sx1 = x1 + dx;
    const sy1 = y1 + dy;

    ctx.save();
    ctx.globalAlpha = hasFocus && !selHi ? 0.4 : 1;
    const color = selHi
      ? FOCUS_GOLD
      : abut.status === "violated"
        ? VIOLATED_STROKE
        : ABUT_STROKE;
    ctx.strokeStyle = color;
    ctx.lineWidth = (selHi ? 2.6 : 1.8) * r;
    ctx.setLineDash([]);
    ctx.beginPath();
    ctx.moveTo(sx0, sy0);
    ctx.lineTo(sx1, sy1);
    ctx.stroke();

    // Outward diagonal ticks along the second outline.
    const len = Math.hypot(sx1 - sx0, sy1 - sy0);
    const steps = Math.max(2, Math.floor(len / (12 * r)));
    ctx.lineWidth = 1.1 * r;
    for (let i = 1; i < steps; i++) {
      const u = i / steps;
      const hx = sx0 + (sx1 - sx0) * u;
      const hy = sy0 + (sy1 - sy0) * u;
      ctx.beginPath();
      ctx.moveTo(hx, hy);
      ctx.lineTo(
        hx + (dx !== 0 ? Math.sign(dx) * 4 * r : -3 * r),
        hy + (dy !== 0 ? Math.sign(dy) * 4 * r : -3 * r),
      );
      ctx.stroke();
    }
    ctx.restore();

    const mx = (sx0 + sx1) * 0.5 + (dx !== 0 ? Math.sign(dx) * 14 * r : 0);
    const my = (sy0 + sy1) * 0.5 + (dy !== 0 ? Math.sign(dy) * 10 * r : 0);
    ctx.save();
    ctx.globalAlpha = hasFocus && !selHi ? 0.4 : 1;
    const pillBox = drawPill(
      ctx,
      mx,
      my,
      abut.status === "violated" ? "abut !" : "abut",
      color,
      color,
      r,
    );
    ctx.restore();

    if (abut.selectionKey) {
      view.hitTargets.push({
        kind: "selection",
        sel: abut.selectionKey,
        id: selectionKeyId(abut.selectionKey),
        hitType: "segment",
        x0: sx0,
        y0: sy0,
        x1: sx1,
        y1: sy1,
        tol: 6 * r,
        priority: 6,
        clickOnly: true,
      });
      view.hitTargets.push({
        kind: "selection",
        sel: abut.selectionKey,
        id: selectionKeyId(abut.selectionKey),
        x0: pillBox.x0,
        y0: pillBox.y0,
        x1: pillBox.x1,
        y1: pillBox.y1,
        priority: 9,
      });
    }
  }

  // 3. Exact-region nonrectangular sites (background & highlighted passes).
  //    The attachment markers that the labels keep clear of are gathered for
  //    each site and joined in the stack's order below: the focus changes the
  //    order in which the sites are drawn, and must not change the labels'
  //    places with it.
  const siteObstacles = new Map();
  const drawsAttachments = interfaceDrawsAttachments(iface);
  // A seam's marker is wider where its site is focused. The labels keep clear
  // of the wider one, focused or not.
  const seamCap = 3.5 * r;

  const drawSiteRecord = (rec, lifted) => {
    const { site, style, selHi, secHi } = rec;
    const loops = site._loops || [];
    if (loops.length === 0) return;
    const attachmentObstacles = [];
    siteObstacles.set(rec, attachmentObstacles);

    ctx.save();
    ctx.globalAlpha = lifted ? 1 : hasFocus ? 0.32 : 1;
    fillSiteLoops(view, ctx, loops, style, lifted ? 0.55 : 0.4);

    // Exact seam-free exterior + hole outline.
    traceInterfaceLoops(view, ctx, loops);
    const isViol = site.status === "violated";
    if (selHi) {
      ctx.strokeStyle = FOCUS_GOLD;
      ctx.lineWidth = 2.4 * r;
      ctx.setLineDash(site.optionalSite ? [5 * r, 3 * r] : []);
    } else if (secHi) {
      ctx.strokeStyle = SHARED_SOURCE_STROKE;
      ctx.lineWidth = 2.1 * r;
      ctx.setLineDash([4 * r, 2.5 * r]);
    } else if (isViol) {
      ctx.strokeStyle = VIOLATED_STROKE;
      ctx.lineWidth = 2.1 * r;
      ctx.setLineDash(site.optionalSite ? [4 * r, 3 * r] : []);
    } else {
      ctx.strokeStyle = style.frame;
      ctx.lineWidth = (site.optionalSite ? 1.3 : 1.6) * r;
      ctx.setLineDash(site.optionalSite ? [4 * r, 3 * r] : []);
    }
    ctx.stroke();
    ctx.setLineDash([]);

    // Highlight designated conductor strip when focused.
    if ((selHi || secHi) && site.designated?.rect) {
      const dr = site.designated.rect;
      const [dx0, dy1] = worldToDevice(view, dr[0], dr[1]);
      const [dx1, dy0] = worldToDevice(view, dr[2], dr[3]);
      ctx.strokeStyle = "rgba(255, 255, 255, 0.72)";
      ctx.lineWidth = 1.1 * r;
      ctx.setLineDash([3 * r, 2 * r]);
      ctx.strokeRect(dx0, dy0, dx1 - dx0, dy1 - dy0);
      ctx.setLineDash([]);
    }

    // Incidental edge metal (visually muted compared to mating offers),
    // derived from exact metal intervals touching the outline edge.
    for (const side of site.incidentalEdgeSides || []) {
      drawIncidentalEdgeTick(view, ctx, outline, site, side, r);
    }

    // Offered mating (`reaches`) and `continuable` end marks.
    for (const end of site.designated?.matingEnds || []) {
      const endHi = isSelected(end.selectionKey) || selHi;
      const geom = drawMatingEndMark(view, ctx, end, endHi, r);
      if (geom && end.selectionKey) {
        view.hitTargets.push({
          kind: "selection",
          sel: end.selectionKey,
          id: selectionKeyId(end.selectionKey),
          hitType: "segment",
          x0: geom.ax,
          y0: geom.ay,
          x1: geom.bx,
          y1: geom.by,
          tol: 7 * r,
          priority: 9,
          clickOnly: true,
        });
      }
    }

    // Actual attachment markers (pads, direct mating seams, and cuts) distinct
    // from unoccupied metal, where the scene is a placed cut's.
    for (const att of drawsAttachments ? site.attachments || [] : []) {
      const attLayerVis = isLayerVisible(data, att.layer || site.layer);
      if (attLayerVis) {
        const pads =
          (att.padRects || []).length > 0
            ? att.padRects
            : isValidRectOrSeam(att.rect)
              ? [att.rect]
              : [];
        for (const pr of pads) {
          const drawnBox = drawAttachmentRectOrSeam(view, ctx, pr, {
            strokeColor: selHi ? FOCUS_GOLD : "#f8fafc",
            fillColor: "rgba(248, 250, 252, 0.24)",
            selected: selHi,
          });
          if (!drawnBox) continue;
          const isSeam =
            drawnBox.kind === "vertical_seam" ||
            drawnBox.kind === "horizontal_seam";
          attachmentObstacles.push(
            isSeam
              ? {
                  x0: Math.min(drawnBox.ax, drawnBox.bx) - seamCap,
                  y0: Math.min(drawnBox.ay, drawnBox.by) - seamCap,
                  x1: Math.max(drawnBox.ax, drawnBox.bx) + seamCap,
                  y1: Math.max(drawnBox.ay, drawnBox.by) + seamCap,
                }
              : {
                  x0: drawnBox.x0,
                  y0: drawnBox.y0,
                  x1: drawnBox.x1,
                  y1: drawnBox.y1,
                },
          );
          if (site.selectionKey && isSeam) {
            // A seam is the attachment of both sites that mate at it: each
            // has a target on it, and the one whose own metal the pointer is
            // over is the one hit.
            view.hitTargets.push({
              kind: "selection",
              sel: site.selectionKey,
              id: selectionKeyId(site.selectionKey),
              hitType: "segment",
              x0: drawnBox.ax,
              y0: drawnBox.ay,
              x1: drawnBox.bx,
              y1: drawnBox.by,
              tol: 6 * r,
              priority: 8,
              clickOnly: true,
              ownerLoops: loops,
              ownerRects: site.hitRects || [],
            });
          }
        }
      }
      ctx.fillStyle = "#facc15";
      const cuts = att.cutRects || [];
      for (let ci = 0; ci < cuts.length; ci++) {
        const cr = cuts[ci];
        if (!isAttachmentCutVisible(data, att, cr, ci)) continue;
        const [cx0, cy1] = worldToDevice(view, cr[0], cr[1]);
        const [cx1, cy0] = worldToDevice(view, cr[2], cr[3]);
        const cw = Math.max(2.5 * r, cx1 - cx0);
        const ch = Math.max(2.5 * r, cy1 - cy0);
        ctx.fillRect(cx0, cy0, cw, ch);
        attachmentObstacles.push({
          x0: cx0,
          y0: cy0,
          x1: cx0 + cw,
          y1: cy0 + ch,
        });
      }
    }

    ctx.restore();

    // Cavity-excluding exact site hit target (never inflates into notches/holes).
    // Where sites overlap, the smallest is hit, then the one on the later
    // layer: neither depends on which of them is drawn last.
    if (site.selectionKey) {
      view.hitTargets.push({
        kind: "selection",
        sel: site.selectionKey,
        id: selectionKeyId(site.selectionKey),
        hitType: "site-loops",
        loops,
        hitRects: site.hitRects || [],
        priority: 7,
        clickOnly: true,
        area: siteArea(site, loops),
        rank: style.index,
      });
    }
  };

  // The sites are drawn from the stack's bottom to its top, so that a higher
  // layer's metal lies over a lower's whatever the order of their ports.
  const stacked = inLayerStackOrder(data, siteRecords, (rec) => rec.site.layer);
  for (const rec of stacked) {
    if (!hasFocus || !rec.active) drawSiteRecord(rec, !hasFocus);
  }
  if (hasFocus) {
    for (const rec of stacked) {
      if (rec.active) drawSiteRecord(rec, true);
    }
  }
  const attachmentObstacles = stacked.flatMap(
    (rec) => siteObstacles.get(rec) || [],
  );

  // 4. Named landmarks, `line_at` ticks, and DrawingBindings shared-source links.
  //    Each landmark's badge stands at its line's end, with a diamond prefix
  //    (`◇`) so a landmark named `signal` never looks identical to a port
  //    named `signal`. The badges of landmarks whose lines end at one place
  //    (two names for one line) are set apart across their lines, a
  //    horizontal line's up or down and a vertical line's left or right, each
  //    led to from its line's end. The lines are drawn first and the badges
  //    over them, so that no line crosses another landmark's name.
  const landmarkMarks = [];
  for (const lm of iface.landmarks || []) {
    if (!lm.line) continue;
    const [lx0, ly0] = worldToDevice(view, lm.line[0], lm.line[1]);
    const [lx1, ly1] = worldToDevice(view, lm.line[2], lm.line[3]);
    const dx = lx1 - lx0;
    const dy = ly1 - ly0;
    const len = Math.hypot(dx, dy) || 1;
    const ux = (dx / len) * 10 * r;
    const uy = (dy / len) * 10 * r;
    const horizontal = Math.abs(dx) >= Math.abs(dy);
    const text = `◇ ${lm.name}`;
    landmarkMarks.push({
      lm,
      lx0,
      ly0,
      lx1,
      ly1,
      ex0: lx0 - ux,
      ey0: ly0 - uy,
      ex1: lx1 + ux,
      ey1: ly1 + uy,
      text,
      label: {
        x: lx1 + ux + (horizontal ? 18 * r : 0),
        y: ly1 + uy + (horizontal ? 0 : -8 * r),
        axis: horizontal ? "y" : "x",
        ...pillSize(ctx, text, r),
      },
    });
  }
  const landmarkPlaces = placeLineLabels(
    landmarkMarks.map((mark) => mark.label),
    canvas.width,
    canvas.height,
    r,
  );
  const landmarkState = (lm) => {
    const lmHi = isSelected(lm.selectionKey);
    const lmSec = isSecondary(lm.selectionKey);
    const tick = lm.publishedPosition || null;
    const tickHi = Boolean(tick && isSelected(tick.selectionKey));
    const active = lmHi || lmSec || tickHi;
    const failed = tick && tick.status === "violated";
    const strokeCol =
      lmHi || tickHi
        ? FOCUS_GOLD
        : failed
          ? VIOLATED_STROKE
          : lmSec
            ? SHARED_SOURCE_STROKE
            : LANDMARK_STROKE;
    return { tick, tickHi, active, failed, strokeCol };
  };
  landmarkMarks.forEach((mark, mi) => {
    const { ex0, ey0, ex1, ey1, label } = mark;
    const { active, strokeCol } = landmarkState(mark.lm);
    const place = landmarkPlaces[mi];
    ctx.save();
    ctx.globalAlpha = hasFocus && !active ? 0.35 : 1;
    ctx.strokeStyle = strokeCol;
    ctx.lineWidth = (active ? 2.1 : 1.5) * r;
    ctx.setLineDash([7 * r, 4 * r]);
    ctx.beginPath();
    ctx.moveTo(ex0, ey0);
    ctx.lineTo(ex1, ey1);
    ctx.stroke();
    ctx.setLineDash([]);
    if (place.moved) {
      // The leader: from the line's end to the badge's nearest edge.
      const nx = Math.max(
        place.x - label.w * 0.5,
        Math.min(place.x + label.w * 0.5, ex1),
      );
      const ny = Math.max(
        place.y - label.h * 0.5,
        Math.min(place.y + label.h * 0.5, ey1),
      );
      if (Math.hypot(nx - ex1, ny - ey1) > 0.5) {
        ctx.lineWidth = (active ? 1.8 : 1.3) * r;
        ctx.beginPath();
        ctx.moveTo(ex1, ey1);
        ctx.lineTo(nx, ny);
        ctx.stroke();
      }
    }
    ctx.restore();
  });
  landmarkMarks.forEach((mark, mi) => {
    const { lm, lx0, ly0, lx1, ly1, ex0, ey0, ex1, ey1 } = mark;
    const { tick, tickHi, active, failed, strokeCol } = landmarkState(lm);
    const place = landmarkPlaces[mi];

    ctx.save();
    ctx.globalAlpha = hasFocus && !active ? 0.35 : 1;
    const pillBox = drawPill(
      ctx,
      place.x,
      place.y,
      mark.text,
      strokeCol,
      strokeCol,
      r,
    );

    if (lm.selectionKey) {
      view.hitTargets.push({
        kind: "selection",
        sel: lm.selectionKey,
        id: selectionKeyId(lm.selectionKey),
        hitType: "segment",
        x0: ex0,
        y0: ey0,
        x1: ex1,
        y1: ey1,
        tol: 6 * r,
        priority: 6,
        clickOnly: true,
      });
      view.hitTargets.push({
        kind: "selection",
        sel: lm.selectionKey,
        id: selectionKeyId(lm.selectionKey),
        x0: pillBox.x0,
        y0: pillBox.y0,
        x1: pillBox.x1,
        y1: pillBox.y1,
        priority: 8,
      });
    }

    // `line_at` tick + callout on the landmark relative to local origin.
    if (tick) {
      const [tx, ty] = tick.tickPoint
        ? worldToDevice(view, tick.tickPoint[0], tick.tickPoint[1])
        : [(lx0 + lx1) * 0.5, (ly0 + ly1) * 0.5];
      const tickCol = tickHi
        ? FOCUS_GOLD
        : failed
          ? VIOLATED_STROKE
          : LANDMARK_STROKE;
      const sz = 5 * r;
      ctx.strokeStyle = tickCol;
      ctx.fillStyle = failed ? VIOLATED_STROKE : "#0b1220";
      ctx.lineWidth = 1.6 * r;
      ctx.beginPath();
      ctx.moveTo(tx, ty - sz);
      ctx.lineTo(tx + sz, ty);
      ctx.lineTo(tx, ty + sz);
      ctx.lineTo(tx - sz, ty);
      ctx.closePath();
      ctx.fill();
      ctx.stroke();

      // Draw faint origin reference crosshair when focused.
      if (active && Array.isArray(tick.localOriginNm)) {
        const [ox, oy] = worldToDevice(
          view,
          tick.localOriginNm[0],
          tick.localOriginNm[1],
        );
        ctx.strokeStyle = "rgba(196, 160, 255, 0.7)";
        ctx.lineWidth = 1 * r;
        ctx.beginPath();
        ctx.moveTo(ox - 5 * r, oy);
        ctx.lineTo(ox + 5 * r, oy);
        ctx.moveTo(ox, oy - 5 * r);
        ctx.lineTo(ox, oy + 5 * r);
        ctx.stroke();
      }

      const callout = failed
        ? `line_at ${tick.actualNm}≠${tick.requestedNm} nm !`
        : `line_at ${tick.requestedNm} nm`;
      const calloutBox = drawPill(
        ctx,
        tx,
        ty - 14 * r,
        callout,
        tickCol,
        tickCol,
        r,
      );

      if (tick.selectionKey) {
        for (const box of [
          {
            x0: tx - 9 * r,
            y0: ty - 9 * r,
            x1: tx + 9 * r,
            y1: ty + 9 * r,
          },
          calloutBox,
        ]) {
          view.hitTargets.push({
            kind: "selection",
            sel: tick.selectionKey,
            id: selectionKeyId(tick.selectionKey),
            x0: box.x0,
            y0: box.y0,
            x1: box.x1,
            y1: box.y1,
            priority: 10,
          });
        }
      }
    }

    // Shared-source connector links (strictly from `DrawingBindings`).
    if (active && (lm.sharedSources || []).length > 0) {
      const midX = (lx0 + lx1) * 0.5;
      const midY = (ly0 + ly1) * 0.5;
      for (const ss of lm.sharedSources) {
        const entry = data.ifaceIndex?.byId.get(
          selectionKeyId(ss.selectionKey),
        );
        const anchor = entry?.site?.anchor;
        if (!anchor) continue;
        const [ax, ay] = worldToDevice(view, anchor[0], anchor[1]);
        ctx.strokeStyle = SHARED_SOURCE_STROKE;
        ctx.lineWidth = 1.4 * r;
        ctx.setLineDash([3 * r, 3 * r]);
        ctx.beginPath();
        ctx.moveTo(midX, midY);
        ctx.lineTo(ax, ay);
        ctx.stroke();
        ctx.setLineDash([]);
        drawPill(
          ctx,
          (midX + ax) * 0.5,
          (midY + ay) * 0.5,
          `source: ${ss.handle}`,
          SHARED_SOURCE_STROKE,
          SHARED_SOURCE_STROKE,
          r,
        );
      }
    }
    ctx.restore();
  });

  // 5. Per-side coverage indicators for the active port (when focused).
  if (
    outline &&
    resolved &&
    resolved.activePortIndex !== null &&
    resolved.activePortIndex !== undefined
  ) {
    const port = iface.ports?.[resolved.activePortIndex];
    if (port && (port.sideCoverage || []).length > 0) {
      const [ox0, oy1] = worldToDevice(view, outline[0], outline[1]);
      const [ox1, oy0] = worldToDevice(view, outline[2], outline[3]);
      const midX = (ox0 + ox1) * 0.5;
      const midY = (oy0 + oy1) * 0.5;
      for (const sc of port.sideCoverage) {
        if ((sc.offeredSites || []).length === 0 && !sc.coversAll) continue;
        const badge = sc.coversAll
          ? `${sc.side}: full ✓`
          : `${sc.side}: partial (${(sc.missingChoices || []).length} miss)`;
        const col = sc.coversAll ? OFFER_STROKE : "#fbbf24";
        let bx = midX;
        let by = midY;
        if (sc.side === "left") {
          bx = ox0 - 34 * r;
          by = midY;
        } else if (sc.side === "right") {
          bx = ox1 + 34 * r;
          by = midY;
        } else if (sc.side === "top") {
          bx = midX;
          by = oy0 - 16 * r;
        } else if (sc.side === "bottom") {
          bx = midX;
          by = oy1 + 16 * r;
        }
        drawPill(ctx, bx, by, badge, col, col, r);
      }
    }
  }

  // 6. Deconflicted site labels anchored strictly inside metal (never in cavity).
  //    The labels are placed by what the scene holds alone: their texts, their
  //    anchors, whether a site is violated, and the attachment markers. The
  //    focus has no part in it, so a label that is hovered, and its
  //    neighbours, stay where they are. Each label is a hover target.
  const labelCandidates = [];
  for (const rec of siteRecords) {
    const { port, site, selHi, secHi } = rec;
    if (!site.anchor) continue;
    const [ax, ay] = worldToDevice(view, site.anchor[0], site.anchor[1]);
    const text = site.optionalSite
      ? `${site.displayName || port.name} (opt)`
      : site.displayName || port.name;
    labelCandidates.push({
      ax,
      ay,
      ...pillSize(ctx, text, r),
      text,
      site,
      selHi,
      secHi,
      optional: Boolean(site.optionalSite),
      violated: site.status === "violated",
      priority: site.status === "violated" ? 8 : 5,
    });
  }
  const placedLabels = repelLabels(
    labelCandidates,
    canvas.width,
    canvas.height,
    r,
    attachmentObstacles,
  );
  // A focused site whose label found no free place among the others is named
  // at its anchor, over them: none of them moves for it.
  const placedSites = new Set(placedLabels.map((lbl) => lbl.site));
  for (const lbl of labelCandidates) {
    if (!(lbl.selHi || lbl.secHi) || placedSites.has(lbl.site)) continue;
    const hw = lbl.w * 0.5;
    const hh = lbl.h * 0.5;
    placedLabels.push({
      ...lbl,
      x: Math.max(hw, Math.min(canvas.width - hw, lbl.ax)),
      y: Math.max(hh, Math.min(canvas.height - hh, lbl.ay)),
    });
  }
  const drawSiteLabel = (lbl) => {
    const lit = lbl.selHi || lbl.secHi;
    const stroke = lbl.selHi
      ? FOCUS_GOLD
      : lbl.secHi
        ? SHARED_SOURCE_STROKE
        : lbl.violated
          ? VIOLATED_STROKE
          : lbl.optional
            ? "#94a3b8"
            : "#64748b";
    const fillText = lbl.selHi
      ? FOCUS_GOLD
      : lbl.violated
        ? VIOLATED_STROKE
        : "#e2e8f0";
    ctx.save();
    ctx.globalAlpha = hasFocus && !lit ? 0.45 : 1;
    const pillBox = drawPill(ctx, lbl.x, lbl.y, lbl.text, stroke, fillText, r);
    ctx.restore();
    if (lbl.site.selectionKey) {
      view.hitTargets.push({
        kind: "selection",
        sel: lbl.site.selectionKey,
        id: selectionKeyId(lbl.site.selectionKey),
        x0: pillBox.x0,
        y0: pillBox.y0,
        x1: pillBox.x1,
        y1: pillBox.y1,
        priority: 10,
      });
    }
  };
  // The focused labels are drawn last, over the dimmed ones.
  for (const lbl of placedLabels) {
    if (!(lbl.selHi || lbl.secHi)) drawSiteLabel(lbl);
  }
  for (const lbl of placedLabels) {
    if (lbl.selHi || lbl.secHi) drawSiteLabel(lbl);
  }

  // 6b. Host set-focus box & point markers in Interface mode.
  if (isSetFocus) {
    drawSetMarkers(view, focus, focus.boxes || [], focus.points || []);
  }

  // 7. Top corner badges: private subcell cut / external GDS / a report
  //    verdict that is not a pass.
  let badgeY = 14 * r;
  if (iface.isPrivateSubcell) {
    const label = iface.occurrencePath
      ? `PRIVATE CUT · ${iface.occurrencePath}`
      : "PRIVATE SUBCELL CUT";
    drawPill(
      ctx,
      8 * r,
      badgeY,
      label,
      "#c4b5fd",
      "#e9d5ff",
      r,
      "#0b1220",
      "left",
    );
    badgeY += 18 * r;
  }
  if (iface.externalGdsCell) {
    drawPill(
      ctx,
      8 * r,
      badgeY,
      `UNCHECKED EXTERNAL GDS · ${iface.externalGdsCell}`,
      "#fbbf24",
      "#fde68a",
      r,
      "#0b1220",
      "left",
    );
  }
  // The contract's verdict where it is not a pass: a failure or a missing
  // check is marked, and a clean layout has no stamp over it.
  const verdictStatus = resolveInterfaceVerdict(iface);
  if (verdictStatus && verdictStatus !== "passed") {
    const vm = statusMeta(verdictStatus);
    drawPill(
      ctx,
      canvas.width - 8 * r,
      14 * r,
      `CONTRACT: ${interfaceVerdictBadge(verdictStatus)}`,
      vm.color,
      vm.color,
      r,
      "#0b1220",
      "right",
    );
  }
}
