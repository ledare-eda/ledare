// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Margin rail rendering: angled column headers, docked edge icons, track
// headers, and right-rail row badges.

import { COL_ANGLE, COL_COS, MONO, lerp } from "./constants.mjs";
import {
  columnLayout,
  currentCellBox,
  visualFromModeT,
  worldToDevice,
} from "./camera.mjs";
import {
  badgeStyleFor,
  focusColor,
  focusTone,
  drawPillBadge,
  entityRelation,
  labelColorForRel,
  netInFocus,
  spreadPositions,
  strokeRailLeader,
} from "./labels.mjs";
import { drawOverlayTag } from "./draw_overlays.mjs";

// The leader from an inner frame's row to its label in the right margin,
// which crosses the frames to its right: over a dark halo, so that it reads
// over their layers, and the idle line lighter than a plain leader's.
function strokeFrameLeader(ctx, rel, hasFocus, r, hiCol, points) {
  const trace = () => {
    ctx.beginPath();
    ctx.moveTo(points[0][0], points[0][1]);
    for (const [x, y] of points.slice(1)) ctx.lineTo(x, y);
  };
  ctx.save();
  ctx.strokeStyle = "rgba(6, 7, 9, 0.8)";
  ctx.lineWidth = 3 * r;
  ctx.setLineDash([]);
  trace();
  ctx.stroke();
  strokeRailLeader(ctx, rel, hasFocus, r, 0.9, hiCol);
  if (!rel) ctx.strokeStyle = "rgba(148, 163, 184, 0.9)";
  trace();
  ctx.stroke();
  ctx.restore();
}

// How a header of relation `link` lights: another item of the focus's ordered
// lists as an order-only limit does. But no label of it is kept for that, which
// the list's line does without.
function litAs(link) {
  return link === "listed" ? "nbr" : link;
}

export function drawRails(view, focus) {
  const ctx = view.context;
  const d = view.data;
  const t = view.modeT;
  const r = view.ratio;
  const cw = view.canvas.width;
  const ch = view.canvas.height;
  const hasFocus = focus !== null && focus.kind !== "layer";
  const hiCol = focusColor(focus);
  const cb = currentCellBox(view);
  const [cellLeftPx, cellBotPx] = worldToDevice(view, cb[0], cb[1]);
  const [cellRightPx, cellTopPx] = worldToDevice(view, cb[2], cb[3]);
  const deferredTags = [];

  const naturalGlyphY = cellTopPx - 12 * r;
  const colDockY = 10 * r;
  const colDocked = d.colHeaders.length > 0 && naturalGlyphY < colDockY;
  const topSafeY = colDocked ? 24 * r : 8 * r;

  ctx.save();

  // 1. Top Column Header Rail (`●` anchored / `◐` slot / `○` free).
  const colLay = columnLayout(view);
  if (colLay && naturalGlyphY <= ch + 24 * r) {
    const { angled, rawRelXs, spreadRelXs, textWs } = colLay;
    const rawXs = rawRelXs.map((rx) => rx + view.x);
    const colMeta = d.colHeaders.map((c, i) => {
      const wx = lerp(c.lx, c.px, t);
      const yA = worldToDevice(view, wx, lerp(c.ly1, c.py1, t))[1];
      const yB = worldToDevice(view, wx, lerp(c.ly0, c.py0, t))[1];
      const colTopPx = Math.min(yA, yB);
      const colBotPx = Math.max(yA, yB);
      const link = hasFocus ? entityRelation(c.entity, focus, d) : null;
      const rel = litAs(link);
      const keepOffscreen = link === "hi" || link === "mate" || link === "nbr";
      const visibleY = colBotPx >= 0 && colTopPx <= ch;
      return {
        i,
        c,
        cxPx: rawXs[i],
        colTopPx,
        colBotPx,
        rel,
        keepOffscreen,
        visibleY,
      };
    });

    const dockXByIndex = new Map();
    if (colDocked) {
      const visibleCols = colMeta.filter((m) => m.visibleY || m.keepOffscreen);
      if (visibleCols.length > 0) {
        let dLo = cellLeftPx - 4 * r;
        let dHi = cellRightPx + 4 * r;
        const dNeed = (visibleCols.length - 1) * 9 * r;
        if (dNeed > dHi - dLo) {
          const dMid = (dLo + dHi) * 0.5;
          dLo = dMid - dNeed * 0.5;
          dHi = dMid + dNeed * 0.5;
        }
        const spread = spreadPositions(
          visibleCols.map((m) => m.cxPx),
          9 * r,
          dLo,
          dHi,
        );
        for (let k = 0; k < visibleCols.length; k++) {
          dockXByIndex.set(visibleCols[k].i, spread[k]);
        }
      }
    }

    for (const cm of colMeta) {
      const { i, c, cxPx, colTopPx, rel, keepOffscreen, visibleY } = cm;
      if (!visibleY && !keepOffscreen) continue;
      const active = rel !== null || (hasFocus && netInFocus(c.net, focus, d));
      const txt = c.pin ? `${c.name} · pin` : c.name;
      const glyphCol =
        rel === "hi"
          ? hiCol
          : rel === "mate"
            ? "#93c5fd"
            : rel === "nbr"
              ? "#fde68a"
              : hasFocus && !active
                ? "rgba(209, 213, 219, 0.4)"
                : "#d1d5db";

      if (colDocked) {
        const dxPx = dockXByIndex.get(i);
        if (dxPx === undefined || dxPx < -6 * r || dxPx > cw + 6 * r) {
          continue;
        }

        // When focused/mate/order-only limit, draw the crisp leader line from the
        // docked circle down to the column top (matching unzoomed hover!).
        if (keepOffscreen) {
          const leadEndY =
            colTopPx > colDockY + 4.5 * r
              ? Math.min(ch, colTopPx)
              : Math.abs(dxPx - cxPx) > 1.5 * r
                ? colDockY + 12 * r
                : null;
          if (leadEndY !== null) {
            ctx.save();
            strokeRailLeader(ctx, rel, hasFocus, r, 0.55, hiCol);
            ctx.beginPath();
            ctx.moveTo(dxPx, colDockY + 4.5 * r);
            if (colTopPx > colDockY + 10 * r) {
              ctx.lineTo(cxPx, Math.min(leadEndY, colDockY + 14 * r));
            }
            ctx.lineTo(cxPx, leadEndY);
            ctx.stroke();
            ctx.restore();
          }
        }

        // Compact icon-only docked circle with dark halo backing.
        ctx.beginPath();
        ctx.arc(dxPx, colDockY, 5.2 * r, 0, Math.PI * 2);
        ctx.fillStyle = "rgba(6, 7, 9, 0.9)";
        ctx.fill();

        const gr = 3.3 * r;
        ctx.beginPath();
        ctx.arc(dxPx, colDockY, gr, 0, Math.PI * 2);
        if (c.freedom === "anchored") {
          ctx.fillStyle = glyphCol;
          ctx.fill();
        } else if (c.freedom === "slot") {
          ctx.fillStyle = "#060709";
          ctx.fill();
          ctx.strokeStyle = glyphCol;
          ctx.lineWidth = 1.2 * r;
          ctx.stroke();
          ctx.beginPath();
          ctx.arc(dxPx, colDockY, gr, Math.PI * 0.5, Math.PI * 1.5);
          ctx.closePath();
          ctx.fillStyle = glyphCol;
          ctx.fill();
        } else {
          ctx.fillStyle = "#060709";
          ctx.fill();
          ctx.strokeStyle = glyphCol;
          ctx.lineWidth = 1.2 * r;
          ctx.stroke();
        }

        if (rel === "hi") {
          deferredTags.push({
            x: dxPx,
            y: 25 * r,
            text: txt,
            tone: focusTone(focus),
            align: "mid",
          });
        }
        view.hitTargets.push({
          kind: "entity",
          index: c.entity,
          x0: dxPx - 6 * r,
          y0: 0,
          x1: dxPx + 6 * r,
          y1: 20 * r,
          priority: 11,
        });
        continue;
      }

      const lxPx = spreadRelXs[i] + view.x;
      const tw = textWs[i];
      const leftX = angled ? lxPx - 10 * r : lxPx - tw * 0.5 - 6 * r;
      const rightX = angled
        ? lxPx + tw * COL_COS + 12 * r
        : lxPx + tw * 0.5 + 6 * r;
      if (rightX < -4 * r || leftX > cw + 4 * r) continue;

      const glyphY = naturalGlyphY;

      // Dotted leader guide bending from spread header X to true column X.
      ctx.save();
      strokeRailLeader(ctx, rel, hasFocus, r, hasFocus ? 0.35 : 0.55, hiCol);
      ctx.beginPath();
      ctx.moveTo(lxPx, glyphY + 4.5 * r);
      ctx.lineTo(cxPx, Math.min(colTopPx, cellTopPx - 2 * r));
      ctx.lineTo(cxPx, colTopPx);
      ctx.stroke();
      ctx.restore();

      // 3-state freedom glyph (`●`, `◐`, `○`).
      const gr = 3.2 * r;
      ctx.beginPath();
      ctx.arc(lxPx, glyphY, gr, 0, Math.PI * 2);
      if (c.freedom === "anchored") {
        ctx.fillStyle = glyphCol;
        ctx.fill();
      } else if (c.freedom === "slot") {
        ctx.fillStyle = "#060709";
        ctx.fill();
        ctx.strokeStyle = glyphCol;
        ctx.lineWidth = 1.2 * r;
        ctx.stroke();
        ctx.beginPath();
        ctx.arc(lxPx, glyphY, gr, Math.PI * 0.5, Math.PI * 1.5);
        ctx.closePath();
        ctx.fillStyle = glyphCol;
        ctx.fill();
      } else {
        ctx.fillStyle = "#060709";
        ctx.fill();
        ctx.strokeStyle = glyphCol;
        ctx.lineWidth = 1.2 * r;
        ctx.stroke();
      }

      // Column text label (`name` + `· pin` when exported).
      const weight = rel === "hi" ? "700" : rel === "mate" ? "600" : "500";
      const italic = rel === "unord" ? "italic " : "";
      ctx.font = `${italic}${weight} ${9.5 * r}px ${MONO}`;
      ctx.fillStyle = labelColorForRel(
        rel || (active ? "hi" : null),
        hasFocus,
        "#c6cdd8",
        hiCol,
      );

      if (angled) {
        ctx.save();
        ctx.translate(lxPx, glyphY - 7 * r);
        ctx.rotate(-COL_ANGLE);
        ctx.textAlign = "left";
        ctx.textBaseline = "middle";
        ctx.fillText(txt, 0, 0);
        ctx.restore();
        view.hitTargets.push({
          kind: "entity",
          index: c.entity,
          angled: true,
          cx: lxPx,
          cy: glyphY,
          ax: lxPx,
          ay: glyphY - 7 * r,
          len: tw,
          pad: 6.5 * r,
          r,
          priority: 9,
        });
      } else {
        ctx.textAlign = "center";
        ctx.textBaseline = "bottom";
        ctx.fillText(txt, lxPx, glyphY - 7 * r);
        view.hitTargets.push({
          kind: "entity",
          index: c.entity,
          x0: lxPx - Math.max(tw * 0.5 + 4 * r, 10 * r),
          y0: Math.max(0, glyphY - 20 * r),
          x1: lxPx + Math.max(tw * 0.5 + 4 * r, 10 * r),
          y1: glyphY + 8 * r,
          priority: 9,
        });
      }
    }
  }

  // 2. Left Track Margin (outer left for frame 0; halo-stroked inline for inner frames).
  const visT = visualFromModeT(view, t);
  const outerTracks = d.trackHeaders.filter((tr) => tr.margin);
  const innerTracks = d.trackHeaders.filter((tr) => !tr.margin);
  if (outerTracks.length > 0) {
    const trueYs = outerTracks.map(
      (tr) =>
        worldToDevice(view, lerp(tr.lx, tr.px, t), lerp(tr.ly, tr.py, t))[1],
    );
    // Never push dense track labels upward into the top column-header strip;
    // let overflow extend below the bottom edge (revealed when zooming in).
    const tLo = d.colHeaders.length > 0 ? cellTopPx : cellTopPx - 8 * r;
    const tNeed = (outerTracks.length - 1) * 10.5 * r;
    const tHi = Math.max(cellBotPx + 8 * r, tLo + tNeed);
    const spreadYs = spreadPositions(trueYs, 10.5 * r, tLo, tHi);
    const naturalTrackX = cellLeftPx - 9 * r;
    const trackDocked = naturalTrackX < 16 * r;

    for (let i = 0; i < outerTracks.length; i++) {
      const tr = outerTracks[i];
      const tyTrue = trueYs[i];
      const tyDraw = spreadYs[i];
      const link = hasFocus ? entityRelation(tr.entity, focus, d) : null;
      const rel = litAs(link);
      const keepOffscreen = link === "hi" || link === "mate" || link === "nbr";
      const active = rel !== null || (hasFocus && netInFocus(tr.net, focus, d));
      const txt = tr.pin ? `${tr.name} · pin` : tr.name;
      const wireLeftPx = worldToDevice(
        view,
        lerp(tr.lx, tr.px, t),
        lerp(tr.ly, tr.py, t),
      )[0];

      if (trackDocked) {
        if (tyDraw < topSafeY || tyDraw > ch - 8 * r) continue;
        // Draw white/yellow/blue leader line from docked tick to wire start
        // when focused/mate/order-only limit (matching unzoomed tracklead!).
        if (keepOffscreen && wireLeftPx > 17 * r) {
          ctx.save();
          strokeRailLeader(ctx, rel, hasFocus, r, 0.52, hiCol);
          ctx.beginPath();
          ctx.moveTo(15 * r, tyDraw);
          ctx.lineTo(Math.min(cw, wireLeftPx - 3 * r), tyTrue);
          ctx.stroke();
          ctx.restore();
        }

        ctx.fillStyle = "rgba(6, 7, 9, 0.9)";
        ctx.fillRect(2 * r, tyDraw - 4 * r, 14 * r, 8 * r);
        const tickCol =
          rel === "hi"
            ? hiCol
            : rel === "mate"
              ? "#93c5fd"
              : rel === "nbr"
                ? "#fde68a"
                : hasFocus && !active
                  ? "rgba(148, 163, 184, 0.35)"
                  : "rgba(148, 163, 184, 0.85)";
        ctx.fillStyle = tickCol;
        ctx.fillRect(4 * r, tyDraw - 2 * r, 10 * r, 4 * r);
        if (rel === "hi") {
          deferredTags.push({
            x: 19 * r,
            y: tyDraw,
            text: txt,
            tone: focusTone(focus),
            align: "start",
          });
        }
        view.hitTargets.push({
          kind: "entity",
          index: tr.entity,
          x0: 0,
          y0: tyDraw - 6 * r,
          x1: 18 * r,
          y1: tyDraw + 6 * r,
          priority: 11,
        });
        continue;
      }

      if (
        tyDraw < (colDocked ? topSafeY : -12 * r) ||
        tyDraw > ch - 5 * r ||
        naturalTrackX > cw + 120 * r
      ) {
        continue;
      }

      // Dotted `tracklead` whenever spread shifts a label, in Proportional, or on focus.
      const shifted = Math.abs(tyDraw - tyTrue) > 1.5 * r;
      if (shifted || visT > 0.02 || active) {
        ctx.save();
        strokeRailLeader(
          ctx,
          rel,
          hasFocus,
          r,
          0.52 * Math.max(visT, shifted ? 0.75 : 0, active ? 0.85 : 0),
          hiCol,
        );
        ctx.beginPath();
        ctx.moveTo(naturalTrackX + 3 * r, tyDraw);
        ctx.lineTo(wireLeftPx - 3 * r, tyTrue);
        ctx.stroke();
        ctx.restore();
      }

      ctx.font = `${rel === "hi" ? "700" : "500"} ${9 * r}px ${MONO}`;
      ctx.fillStyle = labelColorForRel(
        rel || (active ? "hi" : null),
        hasFocus,
        "#94a3b8",
        hiCol,
      );
      ctx.textAlign = "right";
      ctx.textBaseline = "middle";
      ctx.fillText(txt, naturalTrackX, tyDraw);
      const tw = ctx.measureText(txt).width;
      view.hitTargets.push({
        kind: "entity",
        index: tr.entity,
        x0: Math.max(0, naturalTrackX - tw - 4 * r),
        y0: tyDraw - 6.5 * r,
        x1: naturalTrackX + 4 * r,
        y1: tyDraw + 6.5 * r,
        priority: 8,
      });
    }
  }
  for (const tr of innerTracks) {
    const [fx, fy] = worldToDevice(
      view,
      lerp(tr.frameLx, tr.framePx, t),
      lerp(tr.ly, tr.py, t),
    );
    if (fx < 0 || fy < 4 * r || fx > cw || fy > ch) {
      continue;
    }
    const link = hasFocus ? entityRelation(tr.entity, focus, d) : null;
    const rel = litAs(link);
    const txt = tr.pin ? `${tr.name} · pin` : tr.name;
    ctx.font = `${rel === "hi" ? "700" : "500"} ${8 * r}px ${MONO}`;
    ctx.textAlign = "left";
    ctx.textBaseline = "bottom";
    ctx.lineWidth = 3 * r;
    ctx.strokeStyle = "#060709";
    ctx.strokeText(txt, fx + 3 * r, fy - 2 * r);
    ctx.fillStyle = labelColorForRel(rel, hasFocus, "#94a3b8", hiCol);
    ctx.fillText(txt, fx + 3 * r, fy - 2 * r);
    const tw = ctx.measureText(txt).width;
    view.hitTargets.push({
      kind: "entity",
      index: tr.entity,
      x0: fx,
      y0: fy - 12 * r,
      x1: fx + tw + 6 * r,
      y1: fy + 2 * r,
      priority: 8,
    });
  }

  // 3. Right Row Margin (`[P]`/`[N]`/`[T]`/`[C]`/`[R]`/`[D]`/`[X]`/`[·]` badges +
  //    names), every frame's rows. As the column headers do, a row is
  //    labelled where its box meets the viewport, or where it is the focus,
  //    its mate or an order-only limit of it; only those labels are spread.
  //    A row of a frame left of the rightmost one is led to from its frame's
  //    right edge, so that its leader says which frame it is in.
  const rowLabelYs = [];
  let topHiddenRowMaxY = -Infinity;
  let botHiddenRowMinY = Infinity;
  const rowTopClip = colDocked ? topSafeY : -12 * r;
  const rowBotClip = ch - 6 * r;
  const naturalRowX = cellRightPx + 10 * r;
  const rowDockX = cw - 21 * r;
  const rowDocked = naturalRowX > rowDockX;
  const rowMeta = [];
  for (const rh of d.rowHeaders) {
    const link = hasFocus ? entityRelation(rh.entity, focus, d) : null;
    const rel = litAs(link);
    const keepOffscreen = link === "hi" || link === "mate" || link === "nbr";
    const [frameRightPx, ryTrue] = worldToDevice(
      view,
      lerp(rh.lx, rh.px, t),
      lerp(rh.ly, rh.py, t),
    );
    const ent = d.entities[rh.entity];
    let inView = ryTrue >= 0 && ryTrue <= ch;
    if (ent && ent.lBox && ent.pBox) {
      const [x0, y0] = worldToDevice(
        view,
        lerp(ent.lBox[0], ent.pBox[0], t),
        lerp(ent.lBox[1], ent.pBox[1], t),
      );
      const [x1, y1] = worldToDevice(
        view,
        lerp(ent.lBox[2], ent.pBox[2], t),
        lerp(ent.lBox[3], ent.pBox[3], t),
      );
      inView =
        Math.max(x0, x1) >= 0 &&
        Math.min(x0, x1) <= cw &&
        Math.max(y0, y1) >= 0 &&
        Math.min(y0, y1) <= ch;
    }
    if (!inView && !keepOffscreen) {
      // A row out of view frees no room for a gap label beside it.
      if (ryTrue < 0) topHiddenRowMaxY = Math.max(topHiddenRowMaxY, ryTrue);
      else botHiddenRowMinY = Math.min(botHiddenRowMinY, ryTrue);
      continue;
    }
    rowMeta.push({ rh, rel, keepOffscreen, ryTrue, frameRightPx });
  }
  // A row of the rightmost frame is led to from the cell's edge, as before;
  // a row of a frame left of it from its own frame's edge.
  const lastFrameRightPx = Math.max(
    -Infinity,
    ...d.rowHeaders.map(
      (rh) => worldToDevice(view, lerp(rh.lx, rh.px, t), 0)[0],
    ),
  );
  if (rowMeta.length > 0) {
    const rowPitch = 14 * r;
    const rLo = Math.max(
      d.colHeaders.length > 0 ? cellTopPx + 4 * r : cellTopPx - 4 * r,
      (rowDocked ? topSafeY : rowTopClip) + 6 * r,
    );
    const rNeed = (rowMeta.length - 1) * rowPitch;
    // Labels pack upward from the viewport's bottom first, and overflow it
    // only where the viewport can't hold them all.
    const rHi = Math.min(
      Math.max(cellBotPx + 4 * r, rLo + rNeed),
      Math.max(rLo, rowBotClip - 2 * r),
    );
    const rowSpreadYs = spreadPositions(
      rowMeta.map((m) => m.ryTrue),
      rowPitch,
      rLo,
      rHi,
    );

    for (let i = 0; i < rowMeta.length; i++) {
      const { rh, rel, keepOffscreen, ryTrue, frameRightPx } = rowMeta[i];
      const inner = frameRightPx < lastFrameRightPx - 1.5 * r;
      const leadX = inner ? frameRightPx : cellRightPx;
      const ry = rowSpreadYs[i];
      const txt = rh.pin ? `${rh.name} · pin` : rh.name;
      const badge = rh.badge || "·";
      const bs = badgeStyleFor(rh.badgeKind, rel, hiCol);
      if (rowDocked) {
        if (ry < topSafeY || ry > ch - 8 * r) continue;
        const rowEnt = d.entities[rh.entity];
        if (inner && frameRightPx < rowDockX - 6 * r) {
          // A row of an inner frame is led to from its frame's edge, as
          // where the margin isn't docked, so that its leader says which
          // frame it is in.
          strokeFrameLeader(ctx, rel, hasFocus, r, hiCol, [
            [Math.max(0, frameRightPx + 2 * r), ryTrue],
            [rowDockX - 12 * r, ryTrue],
            [rowDockX - 3 * r, ry],
          ]);
        } else if (keepOffscreen && rowEnt && rowEnt.lBox && rowEnt.pBox) {
          // Connect docked row badge back to the row's right edge when
          // focused.
          const rowRightPx = worldToDevice(
            view,
            lerp(rowEnt.lBox[2], rowEnt.pBox[2], t),
            0,
          )[0];
          if (rowRightPx < rowDockX - 6 * r) {
            ctx.save();
            strokeRailLeader(ctx, rel, hasFocus, r, 0.52, hiCol);
            ctx.beginPath();
            ctx.moveTo(Math.max(0, rowRightPx + 3 * r), ryTrue);
            ctx.lineTo(rowDockX - 3 * r, ry);
            ctx.stroke();
            ctx.restore();
          }
        }
        const bw = 15 * r;
        const bh = 12 * r;
        ctx.fillStyle = "rgba(6, 7, 9, 0.9)";
        ctx.fillRect(
          rowDockX - 2 * r,
          ry - bh * 0.5 - 2 * r,
          bw + 4 * r,
          bh + 4 * r,
        );
        drawPillBadge(ctx, rowDockX, ry - bh * 0.5, bw, bh, badge, bs, r);
        if (rel === "hi") {
          deferredTags.push({
            x: rowDockX - 5 * r,
            y: ry,
            text: txt,
            tone: focusTone(focus),
            align: "end",
          });
        }
        view.hitTargets.push({
          kind: "entity",
          index: rh.entity,
          x0: rowDockX - 3 * r,
          y0: ry - 8 * r,
          x1: cw,
          y1: ry + 8 * r,
          priority: 11,
        });
        continue;
      }

      // Always record every labelled row's spread Y so a row hiding at the
      // viewport edge never frees room for a crowded gap label to pop back
      // in, and track hidden-row thresholds so no gap label above a top-hidden
      // row (or below a bottom-hidden row) can appear.
      rowLabelYs.push(ry);
      if (ry < rowTopClip) {
        topHiddenRowMaxY = Math.max(topHiddenRowMaxY, ryTrue, ry);
        continue;
      }
      if (ry > rowBotClip) {
        botHiddenRowMinY = Math.min(botHiddenRowMinY, ryTrue, ry);
        continue;
      }
      if (naturalRowX < -120 * r) {
        continue;
      }
      if (inner) {
        strokeFrameLeader(ctx, rel, hasFocus, r, hiCol, [
          [leadX + 2 * r, ryTrue],
          [cellRightPx, ryTrue],
          [naturalRowX - 2 * r, ry],
        ]);
      } else if (Math.abs(ry - ryTrue) > 1.5 * r) {
        ctx.save();
        strokeRailLeader(ctx, rel, hasFocus, r, 0.45, hiCol);
        ctx.beginPath();
        ctx.moveTo(leadX + 2 * r, ryTrue);
        ctx.lineTo(naturalRowX - 2 * r, ry);
        ctx.stroke();
        ctx.restore();
      }
      const bw = 15 * r;
      const bh = 12 * r;
      drawPillBadge(ctx, naturalRowX, ry - bh * 0.5, bw, bh, badge, bs, r);
      const textX = naturalRowX + bw + 5 * r;
      const isTap = rh.badgeKind === "tap";
      ctx.font = `${isTap ? "italic " : ""}${rel === "hi" ? "700" : "600"} ${(isTap ? 8.5 : 9.5) * r}px ${MONO}`;
      ctx.fillStyle = labelColorForRel(
        rel,
        hasFocus,
        isTap ? "#8b95a5" : "#d8dee9",
        hiCol,
      );
      ctx.textAlign = "left";
      ctx.textBaseline = "middle";
      ctx.fillText(txt, textX, ry);
      const tw = ctx.measureText(txt).width;
      view.hitTargets.push({
        kind: "entity",
        index: rh.entity,
        x0: naturalRowX - 3 * r,
        y0: ry - 8 * r,
        x1: Math.min(cw, textX + tw + 4 * r),
        y1: ry + 8 * r,
        priority: 8,
      });
    }
  }

  // 4. Row gap annotations (in right margin, scrolling off with row names) &
  //    inter-frame gap badges.
  for (const g of d.gapLabels) {
    const txt = visT < 0.5 ? g.lText : g.pText;
    if (!txt) continue;
    if (g.vert) {
      if (rowDocked || naturalRowX + 2 * r > cw - 4 * r) continue;
      const [, gy] = worldToDevice(
        view,
        lerp(g.lx, g.px, t),
        lerp(g.ly, g.py, t),
      );
      const gapTopClip = colDocked ? topSafeY : 8 * r;
      if (
        gy < gapTopClip ||
        gy > rowBotClip ||
        gy <= topHiddenRowMaxY ||
        gy >= botHiddenRowMinY
      ) {
        continue;
      }
      if (rowLabelYs.some((ry) => Math.abs(ry - gy) < 10.5 * r)) continue;
      ctx.font = `${g.exact ? "600 " : ""}${8 * r}px ${MONO}`;
      ctx.fillStyle = g.exact ? "#fbbf24" : "#6b7485";
      ctx.textAlign = "left";
      ctx.textBaseline = "middle";
      ctx.fillText(txt, naturalRowX + 2 * r, gy);
    } else {
      const [gx, gy] = worldToDevice(
        view,
        lerp(g.lx, g.px, t),
        lerp(g.ly, g.py, t),
      );
      ctx.font = `600 ${8.5 * r}px ${MONO}`;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.lineWidth = 3 * r;
      ctx.strokeStyle = "#060709";
      ctx.strokeText(txt, gx, gy);
      ctx.fillStyle = "#fbbf24";
      ctx.fillText(txt, gx, gy);
    }
  }

  for (const tag of deferredTags) {
    const box = drawOverlayTag(
      ctx,
      tag.x,
      tag.y,
      tag.text,
      tag.tone,
      tag.align,
      cw,
      ch,
      r,
    );
    view.railTagBoxes.push(box);
  }

  ctx.restore();
}
