// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Placed child `PhysicalInterface` boundary rendering in Logical and
// Proportional views (and smooth morph frames between them):
// - transformed child outlines, abutting edges, landmarks, and `line_at` ticks;
// - exact transformed site polygons in Proportional (seam-free, cavity-preserving)
//   and solved logical site boxes in Logical;
// - actual parent attachments (pads & cuts) visually distinct from unoccupied
//   site metal;
// - offered vs parent-used mating and continuable ends, plus continued-route
//   width-constrained highlights up to their stopping terminal;
// - deconflicted inline / leader / inspector labels distinguishing child-local
//   pin names from parent nets, and physical-scale detail indicators.

import { MONO, lerp } from "./constants.mjs";
import { worldToDevice } from "./camera.mjs";
import {
  anyAttachmentCutVisible,
  drawAttachmentRectOrSeam,
  isAttachmentCutVisible,
  isLayerVisible,
  isValidRectOrSeam,
  resolveSiteLayerStyle,
  traceInterfaceLoops,
} from "./interface_geom.mjs";
import { resolveSelectionFocus, selectionKeyId } from "./interface_model.mjs";
import { FOCUS_GOLD, repelLabels } from "./labels.mjs";

const CHILD_FILL = "rgba(25, 47, 70, 0.34)";
const CHILD_STROKE = "#64748b";
const ABUT_STROKE = "#6ee7b7";
const LANDMARK_STROKE = "#c4a0ff";
const OFFER_STROKE = "#34d399";
const CONT_STROKE = "#2dd4bf";
const VIOLATED_STROKE = "#f87171";
const DETAIL_STROKE = "#fbbf24";

function lerpRect(l, p, t) {
  return [
    lerp(l[0], p[0], t),
    lerp(l[1], p[1], t),
    lerp(l[2], p[2], t),
    lerp(l[3], p[3], t),
  ];
}

function drawBadge(ctx, cx, cy, text, stroke, textColor, r) {
  ctx.save();
  ctx.font = `600 ${8 * r}px ${MONO}`;
  const tw = ctx.measureText(text).width;
  const w = tw + 7 * r;
  const h = 12.5 * r;
  const x = cx - w * 0.5;
  const y = cy - h * 0.5;
  ctx.fillStyle = "rgba(11, 18, 32, 0.92)";
  ctx.strokeStyle = stroke;
  ctx.lineWidth = 0.9 * r;
  ctx.fillRect(x, y, w, h);
  ctx.strokeRect(x, y, w, h);
  ctx.fillStyle = textColor;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(text, cx, cy + 0.3 * r);
  ctx.restore();
  return { x0: x, y0: y, x1: x + w, y1: y + h };
}

// Backdrop pass: draws each placed child's boundary frame, abutting second
// outline, transformed landmarks (`promisedCoincident` emphasized), and
// `line_at` ticks behind parent routing wires.
export function drawChildBoundariesBackdrop(view, focus) {
  const children = view.data.childBoundaries || [];
  if (children.length === 0) return;

  const ctx = view.context;
  const t = view.modeT;
  const r = view.ratio;
  const resolved =
    focus && focus.kind !== "layer"
      ? resolveSelectionFocus(focus, view.data)
      : null;
  const hasFocus = Boolean(focus && focus.kind !== "layer");
  const isSel = (sel) =>
    Boolean(resolved && sel && resolved.selIds.has(selectionKeyId(sel)));

  ctx.save();
  for (const cb of children) {
    const out = lerpRect(cb.lOutline, cb.pOutline, t);
    const [x0, y1] = worldToDevice(view, out[0], out[1]);
    const [x1, y0] = worldToDevice(view, out[2], out[3]);
    const instHi = isSel(cb.selectionKey);
    const childHasActive =
      instHi ||
      (cb.portGroups || []).some((pg) => isSel(pg.selectionKey)) ||
      (cb.ports || []).some(
        (cp) =>
          isSel(cp.selectionKey) ||
          (cp.sites || []).some((cs) => isSel(cs.selectionKey)) ||
          (cp.policyRows || []).some((pr) => isSel(pr.selectionKey)),
      ) ||
      (cb.landmarks || []).some((lm) => isSel(lm.selectionKey)) ||
      (cb.continuedRoutes || []).some((cr) => isSel(cr.selectionKey)) ||
      (cb.detailIndicators || []).some((d) => isSel(d.selectionKey));

    ctx.globalAlpha = hasFocus && !childHasActive ? 0.38 : 1;
    ctx.fillStyle = CHILD_FILL;
    ctx.fillRect(x0, y0, x1 - x0, y1 - y0);

    const frameCol = instHi
      ? FOCUS_GOLD
      : cb.inspector?.status === "violated"
        ? VIOLATED_STROKE
        : CHILD_STROKE;
    ctx.strokeStyle = frameCol;
    ctx.lineWidth = (instHi ? 2.2 : 1.35) * r;
    ctx.setLineDash([]);
    ctx.strokeRect(x0, y0, x1 - x0, y1 - y0);

    // Instance header caption (with mirror/rotation indicator).
    const orientParts = [];
    if (cb.rotation) orientParts.push(`${cb.rotation}°`);
    if (cb.mirror) orientParts.push("mirrored");
    const caption =
      orientParts.length > 0
        ? `${cb.instance} · ${orientParts.join(" ")}`
        : cb.instance;
    if (x1 - x0 >= 32 * r && y1 - y0 >= 18 * r) {
      ctx.font = `600 ${8.5 * r}px ${MONO}`;
      ctx.fillStyle = instHi ? FOCUS_GOLD : "#cbd5e1";
      ctx.textAlign = "left";
      ctx.textBaseline = "top";
      ctx.fillText(caption, x0 + 4 * r, y0 + 3 * r);
    }

    if (cb.selectionKey) {
      view.hitTargets.push({
        kind: "selection",
        sel: cb.selectionKey,
        id: selectionKeyId(cb.selectionKey),
        x0,
        y0,
        x1: Math.min(x1, x0 + 88 * r),
        y1: Math.min(y1, y0 + 16 * r),
        priority: 5,
      });
    }

    // Child abutting edges (second outline offset outward).
    for (const abut of cb.abuttingEdges || []) {
      const ln = lerpRect(abut.lLine, abut.pLine, t);
      const [ax0, ay0] = worldToDevice(view, ln[0], ln[1]);
      const [ax1, ay1] = worldToDevice(view, ln[2], ln[3]);
      const aHi = isSel(abut.selectionKey);
      const off = 3.5 * r;
      let dx = 0;
      let dy = 0;
      if (abut.edge === "left") dx = -off;
      else if (abut.edge === "right") dx = off;
      else if (abut.edge === "top") dy = -off;
      else if (abut.edge === "bottom") dy = off;
      ctx.strokeStyle = aHi ? FOCUS_GOLD : ABUT_STROKE;
      ctx.lineWidth = (aHi ? 2.2 : 1.5) * r;
      ctx.beginPath();
      ctx.moveTo(ax0 + dx, ay0 + dy);
      ctx.lineTo(ax1 + dx, ay1 + dy);
      ctx.stroke();

      if (abut.selectionKey) {
        view.hitTargets.push({
          kind: "selection",
          sel: abut.selectionKey,
          id: selectionKeyId(abut.selectionKey),
          hitType: "segment",
          x0: ax0 + dx,
          y0: ay0 + dy,
          x1: ax1 + dx,
          y1: ay1 + dy,
          tol: 5 * r,
          priority: 6,
        });
      }
    }

    // Transformed child landmarks & `line_at` ticks.
    for (const lm of cb.landmarks || []) {
      const ln = lerpRect(lm.lLine, lm.pLine, t);
      const [lx0, ly0] = worldToDevice(view, ln[0], ln[1]);
      const [lx1, ly1] = worldToDevice(view, ln[2], ln[3]);
      const lmHi =
        isSel(lm.selectionKey) ||
        Boolean(
          lm.publishedPosition && isSel(lm.publishedPosition.selectionKey),
        );
      const strokeCol = lmHi
        ? FOCUS_GOLD
        : lm.promisedCoincident
          ? "#d8b4fe"
          : LANDMARK_STROKE;
      ctx.strokeStyle = strokeCol;
      ctx.lineWidth = (lmHi ? 2.1 : lm.promisedCoincident ? 1.6 : 1.1) * r;
      ctx.setLineDash([5 * r, 3.5 * r]);
      ctx.beginPath();
      ctx.moveTo(lx0, ly0);
      ctx.lineTo(lx1, ly1);
      ctx.stroke();
      ctx.setLineDash([]);

      if (lm.publishedPosition) {
        const tick = lm.publishedPosition;
        const [tx, ty] = worldToDevice(
          view,
          lerp(tick.lTick[0], tick.pTick[0], t),
          lerp(tick.lTick[1], tick.pTick[1], t),
        );
        const sz = 4 * r;
        ctx.fillStyle = "#0b1220";
        ctx.strokeStyle = strokeCol;
        ctx.lineWidth = 1.3 * r;
        ctx.beginPath();
        ctx.moveTo(tx, ty - sz);
        ctx.lineTo(tx + sz, ty);
        ctx.lineTo(tx, ty + sz);
        ctx.lineTo(tx - sz, ty);
        ctx.closePath();
        ctx.fill();
        ctx.stroke();
        if (tick.selectionKey) {
          view.hitTargets.push({
            kind: "selection",
            sel: tick.selectionKey,
            id: selectionKeyId(tick.selectionKey),
            x0: tx - 7 * r,
            y0: ty - 7 * r,
            x1: tx + 7 * r,
            y1: ty + 7 * r,
            priority: 8,
          });
        }
      }

      if (lm.selectionKey) {
        view.hitTargets.push({
          kind: "selection",
          sel: lm.selectionKey,
          id: selectionKeyId(lm.selectionKey),
          hitType: "segment",
          x0: lx0,
          y0: ly0,
          x1: lx1,
          y1: ly1,
          tol: 5 * r,
          priority: 6,
        });
      }
    }
  }
  ctx.restore();
}

function detailIndicatorVisible(data, ind) {
  const keys = ind.selectionKeys || [];
  if (keys.length === 0) return true;
  const index = data.ifaceIndex;
  if (!index) return true;
  let referencedSites = 0;
  let visibleSites = 0;
  for (const sk of keys) {
    const entry = index.byId.get(selectionKeyId(sk));
    if (entry && entry.site) {
      referencedSites += 1;
      if (isLayerVisible(data, entry.site.layer)) visibleSites += 1;
    }
  }
  return referencedSites === 0 || visibleSites > 0;
}

// Foreground pass: draws exact transformed child site polygons (Proportional)
// or solved logical boxes (Logical), actual parent attachments (pads & cuts)
// vs unoccupied metal, mating/continuable end marks, continued-route highlights,
// deconflicted site labels, and physical-scale detail indicators.
export function drawChildBoundariesForeground(view, focus) {
  view.childLabelBoxes = [];
  view.childAttachmentBoxes = [];
  const children = view.data.childBoundaries || [];
  if (children.length === 0) return;

  const ctx = view.context;
  const t = view.modeT;
  const r = view.ratio;
  const isProp = t >= 0.5;
  const resolved =
    focus && focus.kind !== "layer"
      ? resolveSelectionFocus(focus, view.data)
      : null;
  const hasFocus = Boolean(focus && focus.kind !== "layer");
  const isSel = (sel) =>
    Boolean(resolved && sel && resolved.selIds.has(selectionKeyId(sel)));

  const inlineLabels = [];
  const labelObstacles = [];

  ctx.save();
  for (const cb of children) {
    // 0. Lift focused child boundary frame above the dimming veil when selected.
    if (hasFocus && isSel(cb.selectionKey)) {
      const out = lerpRect(cb.lOutline, cb.pOutline, t);
      const [ox0, oy1] = worldToDevice(view, out[0], out[1]);
      const [ox1, oy0] = worldToDevice(view, out[2], out[3]);
      ctx.save();
      ctx.strokeStyle = FOCUS_GOLD;
      ctx.lineWidth = 2.2 * r;
      ctx.strokeRect(ox0, oy0, ox1 - ox0, oy1 - oy0);
      ctx.restore();
    }

    // 1. Continued-route highlights (width-constrained parent segments from a
    //    child's continuable end up to its stopping terminal).
    for (const cr of cb.continuedRoutes || []) {
      if (!isLayerVisible(view.data, cr.layer)) continue;
      const crHi = isSel(cr.selectionKey);
      ctx.save();
      ctx.globalAlpha = hasFocus && !crHi ? 0.32 : 1;
      for (const piece of cr.pieces || []) {
        const rect = isProp ? piece.pRect : piece.lRect;
        if (!Array.isArray(rect) || rect[2] <= rect[0] || rect[3] <= rect[1]) {
          continue;
        }
        const [px0, py1] = worldToDevice(view, rect[0], rect[1]);
        const [px1, py0] = worldToDevice(view, rect[2], rect[3]);
        const w = Math.max(4 * r, px1 - px0);
        const h = Math.max(4 * r, py1 - py0);
        ctx.fillStyle = crHi
          ? "rgba(250, 204, 21, 0.22)"
          : "rgba(45, 212, 191, 0.2)";
        ctx.fillRect(px0, py0, w, h);
        ctx.strokeStyle = crHi ? FOCUS_GOLD : CONT_STROKE;
        ctx.lineWidth = (crHi ? 2.2 : 1.5) * r;
        ctx.setLineDash([4 * r, 2.5 * r]);
        ctx.strokeRect(px0, py0, w, h);
        ctx.setLineDash([]);

        if (cr.selectionKey) {
          view.hitTargets.push({
            kind: "selection",
            sel: cr.selectionKey,
            id: selectionKeyId(cr.selectionKey),
            x0: px0 - 3 * r,
            y0: py0 - 3 * r,
            x1: px0 + w + 3 * r,
            y1: py0 + h + 3 * r,
            priority: 7,
          });
        }
      }
      if (crHi && (cr.pieces || []).length > 0) {
        const p0 = cr.pieces[0];
        const rect = isProp ? p0.pRect : p0.lRect;
        if (rect && rect[2] > rect[0]) {
          const [mx, my] = worldToDevice(
            view,
            (rect[0] + rect[2]) * 0.5,
            (rect[1] + rect[3]) * 0.5,
          );
          drawBadge(
            ctx,
            mx,
            my - 12 * r,
            `cont ${cr.widthNm} nm → ${cr.stoppingTerminal || "end"}`,
            FOCUS_GOLD,
            FOCUS_GOLD,
            r,
          );
        }
      }
      ctx.restore();
    }

    // 2. Child ports, sites, attachments, mating ends, and labels.
    for (const cp of cb.ports || []) {
      const portHi = isSel(cp.selectionKey);
      for (const site of cp.sites || []) {
        const style = resolveSiteLayerStyle(view.data, site.layer);
        if (!style.visible) continue;
        const siteHi = portHi || isSel(site.selectionKey);
        const isViol = site.status === "violated";

        ctx.save();
        ctx.globalAlpha = hasFocus && !siteHi ? 0.32 : 1;

        if (isProp && (site._pLoops || []).length > 0) {
          // Exact seam-free transformed union polygon preserving holes/notches.
          traceInterfaceLoops(view, ctx, site._pLoops);
          if (site.unoccupiedMetalPresent) {
            ctx.fillStyle = style.fill;
            ctx.globalAlpha = hasFocus && !siteHi ? 0.25 : 0.45;
            ctx.fill("evenodd");
            ctx.globalAlpha = hasFocus && !siteHi ? 0.35 : 1;
          }
          ctx.strokeStyle = siteHi
            ? FOCUS_GOLD
            : isViol
              ? VIOLATED_STROKE
              : style.frame;
          ctx.lineWidth = (siteHi ? 2.2 : isViol ? 1.8 : 1.3) * r;
          ctx.setLineDash(site.optionalSite ? [4 * r, 3 * r] : []);
          ctx.stroke();
          ctx.setLineDash([]);

          if (site.selectionKey) {
            view.hitTargets.push({
              kind: "selection",
              sel: site.selectionKey,
              id: selectionKeyId(site.selectionKey),
              hitType: "site-loops",
              loops: site._pLoops,
              hitRects: site.pHitRects || [],
              priority: 7,
            });
          }
        } else {
          // Logical projection (or mid-morph toward physical bounds).
          const box =
            site.pBounds && t > 0
              ? lerpRect(site.lBox, site.pBounds, t)
              : site.lBox;
          const [sx0, sy1] = worldToDevice(view, box[0], box[1]);
          const [sx1, sy0] = worldToDevice(view, box[2], box[3]);
          const rw = Math.max(5 * r, sx1 - sx0);
          const rh = Math.max(5 * r, sy1 - sy0);
          const bx = (sx0 + sx1 - rw) * 0.5;
          const by = (sy0 + sy1 - rh) * 0.5;
          ctx.fillStyle = style.fill;
          ctx.globalAlpha = hasFocus && !siteHi ? 0.22 : 0.38;
          ctx.fillRect(bx, by, rw, rh);
          ctx.globalAlpha = hasFocus && !siteHi ? 0.35 : 1;
          ctx.strokeStyle = siteHi
            ? FOCUS_GOLD
            : isViol
              ? VIOLATED_STROKE
              : style.frame;
          ctx.lineWidth = (siteHi ? 2.1 : isViol ? 1.7 : 1.2) * r;
          ctx.setLineDash(site.optionalSite ? [3.5 * r, 2.5 * r] : []);
          ctx.strokeRect(bx, by, rw, rh);
          ctx.setLineDash([]);

          if (site.selectionKey) {
            view.hitTargets.push({
              kind: "selection",
              sel: site.selectionKey,
              id: selectionKeyId(site.selectionKey),
              x0: bx - 2 * r,
              y0: by - 2 * r,
              x1: bx + rw + 2 * r,
              y1: by + rh + 2 * r,
              priority: 7,
            });
          }
        }

        // Actual parent attachments (distinct from unoccupied metal!).
        for (const att of site.attachments || []) {
          const attLayerVis = isLayerVisible(
            view.data,
            att.layer || site.layer,
          );
          if (isProp) {
            let drewPad = false;
            if (attLayerVis) {
              const pads =
                (att.padRects || []).length > 0
                  ? att.padRects
                  : isValidRectOrSeam(att.pRect)
                    ? [att.pRect]
                    : [];
              for (const pr of pads) {
                const drawnBox = drawAttachmentRectOrSeam(view, ctx, pr, {
                  strokeColor: siteHi ? FOCUS_GOLD : "#f8fafc",
                  fillColor: "rgba(248, 250, 252, 0.28)",
                  selected: siteHi,
                });
                if (!drawnBox) continue;
                drewPad = true;
                view.childAttachmentBoxes.push({
                  instance: cb.instance,
                  port: cp.childPort,
                  siteKey: site.key,
                  x0: drawnBox.x0,
                  y0: drawnBox.y0,
                  x1: drawnBox.x1,
                  y1: drawnBox.y1,
                });
                labelObstacles.push({
                  x0: drawnBox.x0 - 1.5 * r,
                  y0: drawnBox.y0 - 1.5 * r,
                  x1: drawnBox.x1 + 1.5 * r,
                  y1: drawnBox.y1 + 1.5 * r,
                });
                if (
                  site.selectionKey &&
                  (drawnBox.kind === "vertical_seam" ||
                    drawnBox.kind === "horizontal_seam")
                ) {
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
                  });
                }
              }
            }
            ctx.fillStyle = "#facc15";
            const cuts = att.cutRects || [];
            for (let ci = 0; ci < cuts.length; ci++) {
              const cr = cuts[ci];
              if (!isAttachmentCutVisible(view.data, att, cr, ci)) continue;
              const [cx0, cy1] = worldToDevice(view, cr[0], cr[1]);
              const [cx1, cy0] = worldToDevice(view, cr[2], cr[3]);
              const cw = Math.max(2.5 * r, cx1 - cx0);
              const ch = Math.max(2.5 * r, cy1 - cy0);
              ctx.fillRect(cx0, cy0, cw, ch);
              labelObstacles.push({
                x0: cx0 - 1.5 * r,
                y0: cy0 - 1.5 * r,
                x1: cx0 + cw + 1.5 * r,
                y1: cy0 + ch + 1.5 * r,
              });
              if (!drewPad) {
                view.childAttachmentBoxes.push({
                  instance: cb.instance,
                  port: cp.childPort,
                  siteKey: site.key,
                  x0: cx0,
                  y0: cy0,
                  x1: cx0 + cw,
                  y1: cy0 + ch,
                });
              }
            }
          } else if (attLayerVis && Array.isArray(att.lPoint)) {
            const [ax, ay] = worldToDevice(view, att.lPoint[0], att.lPoint[1]);
            const hs = 3.6 * r;
            ctx.fillStyle = "#0b1220";
            ctx.strokeStyle = siteHi ? FOCUS_GOLD : "#f8fafc";
            ctx.lineWidth = 1.4 * r;
            ctx.fillRect(ax - hs, ay - hs, hs * 2, hs * 2);
            ctx.strokeRect(ax - hs, ay - hs, hs * 2, hs * 2);
            if (att.cutCount > 0 && anyAttachmentCutVisible(view.data, att)) {
              ctx.fillStyle = "#facc15";
              ctx.beginPath();
              ctx.arc(ax, ay, 1.4 * r, 0, Math.PI * 2);
              ctx.fill();
            }
            view.childAttachmentBoxes.push({
              instance: cb.instance,
              port: cp.childPort,
              siteKey: site.key,
              x0: ax - hs,
              y0: ay - hs,
              x1: ax + hs,
              y1: ay + hs,
            });
            labelObstacles.push({
              x0: ax - hs - 1.5 * r,
              y0: ay - hs - 1.5 * r,
              x1: ax + hs + 1.5 * r,
              y1: ay + hs + 1.5 * r,
            });
          }
        }

        // Missing required feed marker (`×`) when violated and unattached.
        if (isViol && (site.attachments || []).length === 0) {
          const anchor = isProp && site.pAnchor ? site.pAnchor : site.lAnchor;
          if (anchor) {
            const [vx, vy] = worldToDevice(view, anchor[0], anchor[1]);
            ctx.strokeStyle = VIOLATED_STROKE;
            ctx.lineWidth = 1.8 * r;
            const d = 3.5 * r;
            ctx.beginPath();
            ctx.moveTo(vx - d, vy - d);
            ctx.lineTo(vx + d, vy + d);
            ctx.moveTo(vx + d, vy - d);
            ctx.lineTo(vx - d, vy + d);
            ctx.stroke();
            labelObstacles.push({
              x0: vx - d - 1.5 * r,
              y0: vy - d - 1.5 * r,
              x1: vx + d + 1.5 * r,
              y1: vy + d + 1.5 * r,
            });
          }
        }

        // Offered / used mating and continuable end marks.
        for (const end of site.designated?.matingEnds || []) {
          const seg = lerpRect(end.lEndSegment, end.pEndSegment, t);
          const [ex0, ey0] = worldToDevice(view, seg[0], seg[1]);
          const [ex1, ey1] = worldToDevice(view, seg[2], seg[3]);
          const endHi = siteHi || isSel(end.selectionKey);
          const dir = end.outwardDirection || [0, 0];
          const dx = dir[0] || 0;
          const dy = -(dir[1] || 0);
          const col = endHi
            ? FOCUS_GOLD
            : end.usedByParent
              ? CONT_STROKE
              : OFFER_STROKE;
          ctx.strokeStyle = col;
          ctx.fillStyle = col;
          ctx.lineWidth = (endHi ? 2.6 : 1.9) * r;
          ctx.beginPath();
          ctx.moveTo(ex0, ey0);
          ctx.lineTo(ex1, ey1);
          ctx.stroke();
          if (end.continuable) {
            const mx = (ex0 + ex1) * 0.5;
            const my = (ey0 + ey1) * 0.5;
            const tipX = mx + dx * 8 * r;
            const tipY = my + dy * 8 * r;
            ctx.lineWidth = 1.4 * r;
            ctx.beginPath();
            ctx.moveTo(mx, my);
            ctx.lineTo(tipX, tipY);
            ctx.stroke();
            const px = -dy * 2.8 * r;
            const py = dx * 2.8 * r;
            ctx.beginPath();
            ctx.moveTo(tipX, tipY);
            ctx.lineTo(tipX - dx * 3.5 * r + px, tipY - dy * 3.5 * r + py);
            ctx.lineTo(tipX - dx * 3.5 * r - px, tipY - dy * 3.5 * r - py);
            ctx.closePath();
            if (end.usedByParent) ctx.fill();
            else {
              ctx.fillStyle = "#0b1220";
              ctx.fill();
              ctx.stroke();
            }
          }
          if (end.selectionKey) {
            view.hitTargets.push({
              kind: "selection",
              sel: end.selectionKey,
              id: selectionKeyId(end.selectionKey),
              hitType: "segment",
              x0: ex0,
              y0: ey0,
              x1: ex1,
              y1: ey1,
              tol: 6 * r,
              priority: 8,
            });
          }
        }

        // Deconflicted site labels (`inline`, `leader`, or `inspector`).
        const anchorWorld =
          isProp && site.pAnchor ? site.pAnchor : site.lAnchor;
        if (anchorWorld && site.labelText) {
          const [ax, ay] = worldToDevice(view, anchorWorld[0], anchorWorld[1]);
          if (site.labelPlacement === "leader" && !isProp && site.leaderL) {
            const [lx, ly] = worldToDevice(
              view,
              site.leaderL[0],
              site.leaderL[1],
            );
            ctx.strokeStyle = siteHi ? FOCUS_GOLD : "rgba(148, 163, 184, 0.75)";
            ctx.lineWidth = 0.9 * r;
            ctx.setLineDash([2 * r, 2 * r]);
            ctx.beginPath();
            ctx.moveTo(ax, ay);
            ctx.lineTo(lx, ly);
            ctx.stroke();
            ctx.setLineDash([]);
            const box = drawBadge(
              ctx,
              lx,
              ly,
              site.labelText,
              siteHi ? FOCUS_GOLD : "#64748b",
              siteHi ? FOCUS_GOLD : "#e2e8f0",
              r,
            );
            view.childLabelBoxes.push({
              instance: cb.instance,
              port: cp.childPort,
              siteKey: site.key,
              text: site.labelText,
              ...box,
              ax,
              ay,
            });
            labelObstacles.push(box);
          } else if (site.labelPlacement !== "inspector" || siteHi) {
            ctx.font = `600 ${8 * r}px ${MONO}`;
            inlineLabels.push({
              instance: cb.instance,
              port: cp.childPort,
              siteKey: site.key,
              ax,
              ay,
              w: ctx.measureText(site.labelText).width + 7 * r,
              h: 12.5 * r,
              text: site.labelText,
              siteHi,
              isViol,
              priority: siteHi ? 10 : isViol ? 8 : 5,
            });
          }
        }
        ctx.restore();
      }
    }

    // 3. Physical-scale detail indicators (nonrectangular cavity or unpreserved
    //    Logical relation).
    for (const ind of cb.detailIndicators || []) {
      if (!detailIndicatorVisible(view.data, ind)) continue;
      const indHi = isSel(ind.selectionKey);
      ctx.save();
      ctx.globalAlpha = hasFocus && !indHi ? 0.45 : 1;
      if (isProp && Array.isArray(ind.pBox)) {
        const [bx0, by1] = worldToDevice(view, ind.pBox[0], ind.pBox[1]);
        const [bx1, by0] = worldToDevice(view, ind.pBox[2], ind.pBox[3]);
        ctx.strokeStyle = indHi ? FOCUS_GOLD : DETAIL_STROKE;
        ctx.lineWidth = (indHi ? 2 : 1.3) * r;
        ctx.setLineDash([3 * r, 2 * r]);
        ctx.strokeRect(
          bx0,
          by0,
          Math.max(6 * r, bx1 - bx0),
          Math.max(6 * r, by1 - by0),
        );
        ctx.setLineDash([]);
        if (indHi) {
          drawBadge(
            ctx,
            (bx0 + bx1) * 0.5,
            by0 - 10 * r,
            `detail: ${ind.kind}`,
            FOCUS_GOLD,
            FOCUS_GOLD,
            r,
          );
        }
      } else if (Array.isArray(ind.lAnchor)) {
        const [dx, dy] = worldToDevice(view, ind.lAnchor[0], ind.lAnchor[1]);
        const box = drawBadge(
          ctx,
          dx,
          dy - 13 * r,
          "detail",
          indHi ? FOCUS_GOLD : DETAIL_STROKE,
          indHi ? FOCUS_GOLD : "#fde68a",
          r,
        );
        labelObstacles.push(box);
        if (ind.selectionKey) {
          view.hitTargets.push({
            kind: "selection",
            sel: ind.selectionKey,
            id: selectionKeyId(ind.selectionKey),
            x0: box.x0,
            y0: box.y0,
            x1: box.x1,
            y1: box.y1,
            priority: 8,
          });
        }
      }
      ctx.restore();
    }
  }

  // Place inline child site labels with 2D collision repulsion while keeping
  // reserved attachment markers, missing-feed marks, and detail badges clear.
  const placed = repelLabels(
    inlineLabels,
    view.canvas.width,
    view.canvas.height,
    r,
    labelObstacles,
  );
  for (const lbl of placed) {
    if (hasFocus && !lbl.siteHi && placed.length > 10) continue;
    ctx.globalAlpha = hasFocus && !lbl.siteHi ? 0.45 : 1;
    const dist = Math.hypot(lbl.x - lbl.ax, lbl.y - lbl.ay);
    if (dist > 4 * r) {
      // Draw a subtle leader from the shifted label stopping short of any
      // attachment marker centered at the anchor.
      const stopBack = Math.min(dist * 0.45, 5.5 * r);
      const ux = (lbl.ax - lbl.x) / dist;
      const uy = (lbl.ay - lbl.y) / dist;
      ctx.save();
      ctx.strokeStyle = lbl.siteHi ? FOCUS_GOLD : "rgba(148, 163, 184, 0.65)";
      ctx.lineWidth = 0.85 * r;
      ctx.setLineDash([2 * r, 2 * r]);
      ctx.beginPath();
      ctx.moveTo(lbl.x, lbl.y);
      ctx.lineTo(lbl.ax - ux * stopBack, lbl.ay - uy * stopBack);
      ctx.stroke();
      ctx.restore();
    }
    const box = drawBadge(
      ctx,
      lbl.x,
      lbl.y,
      lbl.text,
      lbl.siteHi ? FOCUS_GOLD : lbl.isViol ? VIOLATED_STROKE : "#64748b",
      lbl.siteHi ? FOCUS_GOLD : lbl.isViol ? VIOLATED_STROKE : "#e2e8f0",
      r,
    );
    view.childLabelBoxes.push({
      instance: lbl.instance,
      port: lbl.port,
      siteKey: lbl.siteKey,
      text: lbl.text,
      ...box,
      ax: lbl.ax,
      ay: lbl.ay,
    });
  }
  ctx.restore();
}
