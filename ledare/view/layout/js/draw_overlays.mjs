// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Pre-lowering constraint overlays (range bands, hard limits, order-only arrows,
// symmetry mates, statement bands) and collision-free tag placement.

import { MONO, SVG_NS, lerp } from "./constants.mjs";
import { showsMaskScene, worldToDevice } from "./camera.mjs";
import { maskBoxForDevice } from "./decode.mjs";
import { drawLists } from "./draw_lists.mjs";
import { FOCUS_GOLD, FOCUS_WHITE, focusColor, focusTone } from "./labels.mjs";

export function overlayTagColors(tone) {
  // A focused item's tag, in its focus colour (labels.mjs, `focusTone`).
  if (tone === "focusGold") return { stroke: FOCUS_GOLD, fill: FOCUS_GOLD };
  if (tone === "focusWhite") return { stroke: FOCUS_WHITE, fill: FOCUS_WHITE };
  const stroke =
    tone === "nbr"
      ? "#fde68a"
      : tone === "sym"
        ? "#93c5fd"
        : tone === "stmt" || tone === "detail"
          ? "#fbbf24"
          : tone === "bnd"
            ? "#6ee7b7"
            : tone === "continued"
              ? "#2dd4bf"
              : "#e2e8f0";
  const fill =
    tone === "nbr"
      ? "#fef08a"
      : tone === "sym"
        ? "#bfdbfe"
        : tone === "stmt" || tone === "detail"
          ? "#fde68a"
          : tone === "bnd"
            ? "#a7f3d0"
            : tone === "continued"
              ? "#5eead4"
              : "#f8fafc";
  return { stroke, fill };
}

export const OVERLAY_ICON_SPEC = {
  left_of: { key: "left_of", label: "left_of", order: 0 },
  right_of: { key: "right_of", label: "right_of", order: 1 },
  above: { key: "above", label: "above", order: 2 },
  below: { key: "below", label: "below", order: 3 },
  "1×": { key: "cut_1", label: "1× cut", order: 4 },
  "2×X": { key: "cut_2x", label: "2×X cuts", order: 5 },
  "2×Y": { key: "cut_2y", label: "2×Y cuts", order: 6 },
};

export function iconKeysForLabels(labels) {
  const keys = [];
  for (const raw of labels) {
    const spec = OVERLAY_ICON_SPEC[raw];
    if (!spec) return null;
    if (!keys.includes(spec.key)) keys.push(spec.key);
  }
  return keys.length > 0 ? keys : null;
}

export function paintOverlayIcon(ctx, cx, cy, size, iconKey, color, r) {
  const half = size * 0.5;
  const x = cx - half;
  const y = cy - half;
  ctx.save();
  ctx.strokeStyle = color;
  ctx.fillStyle = color;
  ctx.lineWidth = 0.9 * r;
  if (
    iconKey === "left_of" ||
    iconKey === "right_of" ||
    iconKey === "above" ||
    iconKey === "below"
  ) {
    ctx.strokeRect(x, y, size, size);
    if (iconKey === "left_of") {
      ctx.fillRect(x, y, half, size);
    } else if (iconKey === "right_of") {
      ctx.fillRect(x + half, y, half, size);
    } else if (iconKey === "above") {
      ctx.fillRect(x, y, size, half);
    } else {
      ctx.fillRect(x, y + half, size, half);
    }
  } else if (iconKey === "cut_1") {
    ctx.beginPath();
    ctx.arc(cx, cy, 1.8 * r, 0, Math.PI * 2);
    ctx.fill();
  } else if (iconKey === "cut_2x") {
    const off = 2.2 * r;
    ctx.beginPath();
    ctx.arc(cx - off, cy, 1.55 * r, 0, Math.PI * 2);
    ctx.arc(cx + off, cy, 1.55 * r, 0, Math.PI * 2);
    ctx.fill();
  } else if (iconKey === "cut_2y") {
    const off = 2.2 * r;
    ctx.beginPath();
    ctx.arc(cx, cy - off, 1.55 * r, 0, Math.PI * 2);
    ctx.arc(cx, cy + off, 1.55 * r, 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.restore();
}

export function overlayIconSvg(doc, iconKey, tone) {
  const { stroke, fill } = overlayTagColors(tone);
  const svg = doc.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 14 14");
  svg.setAttribute("aria-hidden", "true");
  const add = (tag, attrs) => {
    const el = doc.createElementNS(SVG_NS, tag);
    for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, String(v));
    svg.append(el);
  };
  add("rect", {
    x: 0.75,
    y: 0.75,
    width: 12.5,
    height: 12.5,
    rx: 2,
    fill: "#0d1017",
    stroke,
    "stroke-width": 1,
  });
  if (
    iconKey === "left_of" ||
    iconKey === "right_of" ||
    iconKey === "above" ||
    iconKey === "below"
  ) {
    add("rect", {
      x: 3.25,
      y: 3.25,
      width: 7.5,
      height: 7.5,
      fill: "none",
      stroke: fill,
      "stroke-width": 1,
    });
    if (iconKey === "left_of") {
      add("rect", { x: 3.25, y: 3.25, width: 3.75, height: 7.5, fill });
    } else if (iconKey === "right_of") {
      add("rect", { x: 7, y: 3.25, width: 3.75, height: 7.5, fill });
    } else if (iconKey === "above") {
      add("rect", { x: 3.25, y: 3.25, width: 7.5, height: 3.75, fill });
    } else {
      add("rect", { x: 3.25, y: 7, width: 7.5, height: 3.75, fill });
    }
  } else if (iconKey === "cut_1") {
    add("circle", { cx: 7, cy: 7, r: 2.1, fill });
  } else if (iconKey === "cut_2x") {
    add("circle", { cx: 4.5, cy: 7, r: 1.75, fill });
    add("circle", { cx: 9.5, cy: 7, r: 1.75, fill });
  } else if (iconKey === "cut_2y") {
    add("circle", { cx: 7, cy: 4.5, r: 1.75, fill });
    add("circle", { cx: 7, cy: 9.5, r: 1.75, fill });
  }
  return svg;
}

export function measureOverlayTag(ctx, text, r, icons) {
  if (icons && icons.length > 0) {
    const n = icons.length;
    return { w: (n === 1 ? 13 : n * 10 + 4) * r, h: 13 * r };
  }
  ctx.font = `600 ${8.5 * r}px ${MONO}`;
  const tw = ctx.measureText(text).width;
  return { w: Math.max(24 * r, tw + 10 * r), h: 14.5 * r };
}

export function paintOverlayTag(ctx, bx, by, w, h, text, tone, r, icons) {
  const { stroke, fill } = overlayTagColors(tone);
  ctx.save();
  ctx.fillStyle = "#0d1017";
  ctx.strokeStyle = stroke;
  ctx.lineWidth = 0.9 * r;
  ctx.fillRect(bx, by, w, h);
  ctx.strokeRect(bx, by, w, h);
  if (icons && icons.length > 0) {
    const iconSize = 7.2 * r;
    const step = w / icons.length;
    for (let i = 0; i < icons.length; i++) {
      paintOverlayIcon(
        ctx,
        bx + step * (i + 0.5),
        by + h * 0.5,
        iconSize,
        icons[i],
        fill,
        r,
      );
    }
    ctx.restore();
    return;
  }
  ctx.font = `600 ${8.5 * r}px ${MONO}`;
  ctx.fillStyle = fill;
  ctx.textAlign = "left";
  ctx.textBaseline = "middle";
  ctx.fillText(text, bx + 5 * r, by + h * 0.5 + 0.3 * r);
  ctx.restore();
}

export function drawOverlayTag(
  ctx,
  x,
  y,
  text,
  tone,
  align,
  canvasW,
  canvasH,
  r,
) {
  ctx.save();
  const { w, h } = measureOverlayTag(ctx, text, r);
  let bx = x;
  if (align === "end") bx = x - w;
  else if (align === "mid") bx = x - w * 0.5;
  bx = Math.max(4 * r, Math.min(canvasW - w - 4 * r, bx));
  const by = Math.max(4 * r, Math.min(canvasH - h - 4 * r, y - h * 0.5));
  ctx.restore();
  paintOverlayTag(ctx, bx, by, w, h, text, tone, r);
  return { x: bx + w * 0.5, y: by + h * 0.5, w, h, text };
}

// Place overlay tags without overlapping one another or docked rail pills.
// Essential tags (focused entity/device/wall/mate/band, or sparse sets <= 8)
// search a wider nearby spiral so every constraint label stays legible; dense
// statement label sets (> 8) only nudge within a tight local radius and omit
// redundant crowded boxes rather than scattering labels far from their arrows.
export function placeOverlayTags(ctx, candidates, cw, ch, r, occupied) {
  const hasIcons = candidates.some((c) => c.icons && c.icons.length > 0);
  const pad = (hasIcons ? 2 : 3) * r;
  const dense = candidates.length > 8;
  const ordered = candidates
    .filter(
      (c) =>
        c.anchorX >= -16 * r &&
        c.anchorX <= cw + 16 * r &&
        c.anchorY >= -16 * r &&
        c.anchorY <= ch + 16 * r,
    )
    .map((c, idx) => {
      const { w, h } = measureOverlayTag(ctx, c.text, r, c.icons);
      let prefX = c.x;
      if (c.align === "end") prefX = c.x - w * 0.5;
      else if (c.align === "start") prefX = c.x + w * 0.5;
      const hw = w * 0.5 + 4 * r;
      const hh = h * 0.5 + 4 * r;
      prefX = Math.max(hw, Math.min(cw - hw, prefX));
      const prefY = Math.max(hh, Math.min(ch - hh, c.y));
      return { ...c, w, h, prefX, prefY, _idx: idx };
    })
    .sort((a, b) => b.priority - a.priority || a._idx - b._idx);

  const boxes = occupied.map((b) => ({ x: b.x, y: b.y, w: b.w, h: b.h }));
  const overlapArea = (cx, cy, w, h) => {
    let total = 0;
    for (const b of boxes) {
      const ox = (w + b.w) * 0.5 + pad - Math.abs(cx - b.x);
      const oy = (h + b.h) * 0.5 + pad - Math.abs(cy - b.y);
      if (ox > 0 && oy > 0) total += ox * oy;
    }
    return total;
  };

  const placed = [];
  for (const item of ordered) {
    const hw = item.w * 0.5 + 4 * r;
    const hh = item.h * 0.5 + 4 * r;
    const clampX = (v) => Math.max(hw, Math.min(cw - hw, v));
    const clampY = (v) => Math.max(hh, Math.min(ch - hh, v));
    const stepY = item.h + pad;
    const stepX = item.icons
      ? item.w + pad
      : Math.max(item.w * 0.55 + pad, 20 * r);
    const keepAll = item.required || !dense;

    const offsets = [];
    if (keepAll) {
      const ys = [0, -1, 1, -2, 2, -3, 3, -4, 4];
      const xs = [0, -0.5, 0.5, -1, 1, -1.5, 1.5];
      for (const ky of ys) {
        for (const kx of xs) {
          const ox = kx * stepX;
          const oy = ky * stepY;
          offsets.push([ox, oy, Math.hypot(ox, oy)]);
        }
      }
    } else {
      const local = [
        [0, 0],
        [0, -stepY],
        [0, stepY],
        [-stepX, 0],
        [stepX, 0],
        [-stepX, -stepY],
        [stepX, -stepY],
        [-stepX, stepY],
        [stepX, stepY],
      ];
      for (const [ox, oy] of local) {
        offsets.push([ox, oy, Math.hypot(ox, oy)]);
      }
    }
    offsets.sort((a, b) => a[2] - b[2]);

    let chosen = null;
    let bestOverlap = Infinity;
    let bestFallback = null;
    for (const [ox, oy] of offsets) {
      const cx = clampX(item.prefX + ox);
      const cy = clampY(item.prefY + oy);
      const area = overlapArea(cx, cy, item.w, item.h);
      if (area === 0) {
        chosen = { ...item, cx, cy };
        break;
      }
      if (keepAll && area < bestOverlap) {
        bestOverlap = area;
        bestFallback = { ...item, cx, cy };
      }
    }
    if (!chosen && keepAll) {
      chosen = bestFallback;
    }
    if (chosen) {
      boxes.push({ x: chosen.cx, y: chosen.cy, w: chosen.w, h: chosen.h });
      placed.push(chosen);
    }
  }
  return placed;
}

export function drawOverlays(view, focus) {
  view.lastOverlayTags = [];
  if (!focus) return;
  let overlays = [];
  if (focus.kind === "statement") {
    const st = view.data.statements[focus.index];
    const rawOverlays = st?.overlays || [];
    if (
      showsMaskScene(view) &&
      st &&
      (st.devices || []).length > 0 &&
      (!st.entities || st.entities.length === 0) &&
      rawOverlays.length === st.devices.length &&
      rawOverlays.every((ov) => ov.k === "band")
    ) {
      overlays = [];
      for (let i = 0; i < st.devices.length; i++) {
        const box = maskBoxForDevice(view, st.devices[i], true);
        if (box) {
          overlays.push({ ...rawOverlays[i], l: box, p: box });
        }
      }
    } else {
      overlays = rawOverlays;
    }
  } else if (focus.kind === "entity") {
    overlays = view.data.entities[focus.index]?.overlays || [];
  } else if (focus.kind === "device") {
    const dev = view.data.devices[focus.index];
    if (showsMaskScene(view)) {
      const box = maskBoxForDevice(view, focus.index, true);
      if (dev && box) {
        overlays = [
          {
            k: "band",
            l: box,
            p: box,
            label: dev.name,
            tone: "info",
          },
        ];
        if (dev.mate) {
          const mateIdx = view.data.devices.findIndex(
            (d) => d.name === dev.mate,
          );
          const mateBox =
            mateIdx >= 0 ? maskBoxForDevice(view, mateIdx, true) : null;
          if (mateBox) {
            overlays.push({
              k: "band",
              l: mateBox,
              p: mateBox,
              label: dev.mate,
              tone: "sym",
            });
          }
        }
      }
    } else if (
      dev &&
      (dev.lBox[2] > dev.lBox[0] || dev.pBox[2] > dev.pBox[0])
    ) {
      overlays = [
        {
          k: "band",
          l: dev.lBox,
          p: dev.pBox,
          label: dev.name,
          tone: "info",
        },
      ];
      if (dev.mate) {
        const mate = view.data.devices.find((d) => d.name === dev.mate);
        if (
          mate &&
          (mate.lBox[2] > mate.lBox[0] || mate.pBox[2] > mate.pBox[0])
        ) {
          overlays.push({
            k: "band",
            l: mate.lBox,
            p: mate.pBox,
            label: mate.name,
            tone: "sym",
          });
        }
      }
    }
  } else if (focus.kind === "set" && (focus.devices || []).length > 0) {
    const devSet = new Set(focus.devices);
    const seenMates = new Set();
    for (const di of focus.devices) {
      const dev = view.data.devices[di];
      if (!dev) continue;
      if (showsMaskScene(view)) {
        const box = maskBoxForDevice(view, di, true);
        if (box) {
          overlays.push({
            k: "band",
            l: box,
            p: box,
            label: dev.name,
            tone: "info",
          });
        }
        if (dev.mate) {
          const mateIdx = view.data.devices.findIndex(
            (d) => d.name === dev.mate,
          );
          if (mateIdx >= 0 && !devSet.has(mateIdx) && !seenMates.has(mateIdx)) {
            seenMates.add(mateIdx);
            const mateBox = maskBoxForDevice(view, mateIdx, true);
            if (mateBox) {
              overlays.push({
                k: "band",
                l: mateBox,
                p: mateBox,
                label: dev.mate,
                tone: "sym",
              });
            }
          }
        }
      } else if (dev.lBox[2] > dev.lBox[0] || dev.pBox[2] > dev.pBox[0]) {
        overlays.push({
          k: "band",
          l: dev.lBox,
          p: dev.pBox,
          label: dev.name,
          tone: "info",
        });
        if (dev.mate) {
          const mateIdx = view.data.devices.findIndex(
            (d) => d.name === dev.mate,
          );
          if (mateIdx >= 0 && !devSet.has(mateIdx) && !seenMates.has(mateIdx)) {
            seenMates.add(mateIdx);
            const mate = view.data.devices[mateIdx];
            if (
              mate &&
              (mate.lBox[2] > mate.lBox[0] || mate.pBox[2] > mate.pBox[0])
            ) {
              overlays.push({
                k: "band",
                l: mate.lBox,
                p: mate.pBox,
                label: mate.name,
                tone: "sym",
              });
            }
          }
        }
      }
    }
  }
  const ctx = view.context;
  const t = view.modeT;
  const r = view.ratio;
  const cw = view.canvas.width;
  const ch = view.canvas.height;
  const isEntityFocus = focus.kind === "entity";
  // An item's ordered lists, which Mask, where no single via shows, leaves out,
  // so that the limits that they stand for keep their arrows there.
  const showsLists = isEntityFocus && !showsMaskScene(view);
  const isEssentialFocus = focus.kind === "entity" || focus.kind === "device";

  // Compute visible device span of the focused entity's range box so zoomed-in
  // horizontal/vertical constraint arrows stay visible on-screen.
  // A strip's narrow dimension is the item's own, too narrow to hold its
  // arrows, which stand beside the item: across it, an arrow is kept on the
  // screen while the item is, by the viewport (`stripAxes`, `itemDev`).
  let entityRangeDev = null;
  let stripAxes = null;
  let itemDev = null;
  const devBox = (boxL, boxP) => {
    const [rx0, ry1] = worldToDevice(
      view,
      lerp(boxL[0], boxP[0], t),
      lerp(boxL[1], boxP[1], t),
    );
    const [rx1, ry0] = worldToDevice(
      view,
      lerp(boxL[2], boxP[2], t),
      lerp(boxL[3], boxP[3], t),
    );
    return [
      Math.min(rx0, rx1),
      Math.min(ry0, ry1),
      Math.max(rx0, rx1),
      Math.max(ry0, ry1),
    ];
  };
  if (isEntityFocus) {
    const rangeOv = overlays.find((ov) => ov.k === "range");
    const ent = view.data.entities[focus.index];
    const boxL = rangeOv ? rangeOv.l : ent?.lBox;
    const boxP = rangeOv ? rangeOv.p : ent?.pBox;
    if (boxL && boxP) entityRangeDev = devBox(boxL, boxP);
    if (rangeOv && (rangeOv.axes === "x" || rangeOv.axes === "y")) {
      stripAxes = rangeOv.axes;
    }
    if (ent?.lBox && ent?.pBox) itemDev = devBox(ent.lBox, ent.pBox);
  }

  const tagCandidates = [];
  const badgeGroups = new Map();
  let clampedHorizArrows = 0;
  let clampedVertArrows = 0;

  ctx.save();
  for (const ov of overlays) {
    if (ov.k === "range") {
      // Where the item may stand, as far as its nearest limits say: a strip
      // along the one direction in which it is free, as wide as the item and
      // capped at each limit, or one rectangle for both directions, outlined
      // so that it reads against the black. Its other extent is the item's
      // own, never a pad that means nothing.
      const box = (l, p) => {
        const [x0, y1] = worldToDevice(
          view,
          lerp(l[0], p[0], t),
          lerp(l[1], p[1], t),
        );
        const [x1, y0] = worldToDevice(
          view,
          lerp(l[2], p[2], t),
          lerp(l[3], p[3], t),
        );
        return [
          Math.min(x0, x1),
          Math.min(y0, y1),
          Math.max(x0, x1),
          Math.max(y0, y1),
        ];
      };
      // A strip is at least as wide as the item's glyph on the screen.
      const minAcross = 8 * r;
      const widen = ([x0, y0, x1, y1]) => {
        if (ov.axes === "y" && x1 - x0 < minAcross) {
          const cx = (x0 + x1) * 0.5;
          return [cx - minAcross / 2, y0, cx + minAcross / 2, y1];
        }
        if (ov.axes === "x" && y1 - y0 < minAcross) {
          const cy = (y0 + y1) * 0.5;
          return [x0, cy - minAcross / 2, x1, cy + minAcross / 2];
        }
        return [x0, y0, x1, y1];
      };
      const [rx0, ry0, rx1, ry1] = widen(box(ov.l, ov.p));
      // Optional wider span across to the hard limits beyond an order-only
      // neighbour, over the region's own extent up and down.
      if (ov.hardL && ov.hardP) {
        const [hx0, , hx1] = box(ov.hardL, ov.hardP);
        if (hx1 - hx0 > rx1 - rx0 + 4 * r) {
          ctx.fillStyle = "rgba(255, 255, 255, 0.045)";
          ctx.fillRect(hx0, ry0, hx1 - hx0, ry1 - ry0);
          ctx.strokeStyle = "rgba(255, 255, 255, 0.25)";
          ctx.lineWidth = 0.9 * r;
          ctx.setLineDash([2 * r, 3 * r]);
          ctx.strokeRect(hx0, ry0, hx1 - hx0, ry1 - ry0);
          ctx.setLineDash([]);
        }
      }
      ctx.fillStyle = "rgba(255, 255, 255, 0.09)";
      ctx.fillRect(rx0, ry0, rx1 - rx0, ry1 - ry0);
      ctx.setLineDash([]);
      if (ov.axes === "xy") {
        ctx.strokeStyle = "rgba(255, 255, 255, 0.32)";
        ctx.lineWidth = 1 * r;
        ctx.strokeRect(rx0, ry0, rx1 - rx0, ry1 - ry0);
      } else {
        // A cap at each limit, a little wider than the strip.
        const cap = 3 * r;
        ctx.strokeStyle = "rgba(255, 255, 255, 0.7)";
        ctx.lineWidth = 1.2 * r;
        ctx.beginPath();
        if (ov.axes === "y") {
          for (const y of [ry0, ry1]) {
            ctx.moveTo(rx0 - cap, y);
            ctx.lineTo(rx1 + cap, y);
          }
        } else {
          for (const x of [rx0, rx1]) {
            ctx.moveTo(x, ry0 - cap);
            ctx.lineTo(x, ry1 + cap);
          }
        }
        ctx.stroke();
      }
    } else if (ov.k === "axis") {
      const [x0, y0] = worldToDevice(
        view,
        lerp(ov.l[0], ov.p[0], t),
        lerp(ov.l[1], ov.p[1], t),
      );
      const [x1, y1] = worldToDevice(
        view,
        lerp(ov.l[2], ov.p[2], t),
        lerp(ov.l[3], ov.p[3], t),
      );
      ctx.strokeStyle = "#93c5fd";
      ctx.lineWidth = 1.6 * r;
      ctx.setLineDash([7 * r, 3 * r, 2 * r, 3 * r]);
      ctx.beginPath();
      ctx.moveTo(x0, y0);
      ctx.lineTo(x1, y1);
      ctx.stroke();
      ctx.setLineDash([]);
      if (ov.label) {
        const ty = Math.max(24 * r, Math.min(y0, y1) + 12 * r);
        tagCandidates.push({
          x: x1,
          y: ty,
          anchorX: x1,
          anchorY: ty,
          text: ov.label,
          tone: "sym",
          align: "mid",
          priority: 10,
          required: true,
        });
      }
    } else if (ov.k === "mate") {
      const [x0, y0] = worldToDevice(
        view,
        lerp(ov.l[0], ov.p[0], t),
        lerp(ov.l[1], ov.p[1], t),
      );
      const [x1, y1] = worldToDevice(
        view,
        lerp(ov.l[2], ov.p[2], t),
        lerp(ov.l[3], ov.p[3], t),
      );
      const mx = (x0 + x1) * 0.5;
      const dist = Math.hypot(x1 - x0, y1 - y0);
      const lift = Math.min(34 * r, Math.max(14 * r, dist * 0.16));
      const cy = Math.min(y0, y1) - lift;
      ctx.strokeStyle = "#93c5fd";
      ctx.lineWidth = 1.5 * r;
      ctx.setLineDash([4 * r, 2.5 * r]);
      ctx.beginPath();
      ctx.moveTo(x0, y0);
      ctx.quadraticCurveTo(mx, cy, x1, y1);
      ctx.stroke();
      ctx.setLineDash([]);
      if (ov.label) {
        tagCandidates.push({
          x: mx,
          y: cy + 4 * r,
          anchorX: mx,
          anchorY: (y0 + y1) * 0.5 - lift * 0.5,
          text: ov.label,
          tone: "sym",
          align: "mid",
          priority: 9,
          required: isEssentialFocus,
        });
      }
    } else if (ov.k === "wall") {
      const [x0, y0] = worldToDevice(
        view,
        lerp(ov.l[0], ov.p[0], t),
        lerp(ov.l[1], ov.p[1], t),
      );
      const [x1, y1] = worldToDevice(
        view,
        lerp(ov.l[2], ov.p[2], t),
        lerp(ov.l[3], ov.p[3], t),
      );
      const horiz = Boolean(ov.horiz);
      const side = ov.side || -1;
      ctx.strokeStyle = "#ffffff";
      ctx.lineWidth = 2 * r;
      ctx.setLineDash([]);
      ctx.beginPath();
      ctx.moveTo(x0, y0);
      ctx.lineTo(x1, y1);
      ctx.stroke();

      // Outward diagonal hatch ticks marking a hard limit.
      ctx.strokeStyle = "rgba(255, 255, 255, 0.78)";
      ctx.lineWidth = 1.1 * r;
      if (horiz) {
        const loX = Math.min(x0, x1);
        const hiX = Math.max(x0, x1);
        const dir = side < 0 ? -4 * r : 4 * r;
        for (let xx = loX + 6 * r; xx < hiX - 4 * r; xx += 11 * r) {
          ctx.beginPath();
          ctx.moveTo(xx, y0);
          ctx.lineTo(xx - 3 * r, y0 + dir);
          ctx.stroke();
        }
        if (ov.label) {
          const ax = Math.max(24 * r, Math.min(cw - 24 * r, hiX - 4 * r));
          tagCandidates.push({
            x: ax,
            y: side < 0 ? y0 - 11 * r : y0 + 11 * r,
            anchorX: ax,
            anchorY: y0,
            text: ov.label,
            tone: "",
            align: "end",
            priority: 10,
            required: true,
          });
        }
      } else {
        const loY = Math.min(y0, y1);
        const hiY = Math.max(y0, y1);
        const dir = side < 0 ? -4 * r : 4 * r;
        for (let yy = loY + 5 * r; yy < hiY - 3 * r; yy += 9 * r) {
          ctx.beginPath();
          ctx.moveTo(x0, yy);
          ctx.lineTo(x0 + dir, yy - 3 * r);
          ctx.stroke();
        }
        if (ov.label) {
          const ay = Math.max(28 * r, Math.min(ch - 18 * r, hiY + 11 * r));
          tagCandidates.push({
            x: side < 0 ? x0 - 6 * r : x0 + 6 * r,
            y: ay,
            anchorX: x0,
            anchorY: Math.max(24 * r, Math.min(ch - 24 * r, hiY)),
            text: ov.label,
            tone: "",
            align: side < 0 ? "end" : "start",
            priority: 10,
            required: true,
          });
        }
      }
    } else if (ov.k === "arrow") {
      if (ov.listed && showsLists) continue;
      let [x0, y0] = worldToDevice(
        view,
        lerp(ov.l[0], ov.p[0], t),
        lerp(ov.l[1], ov.p[1], t),
      );
      let [x1, y1] = worldToDevice(
        view,
        lerp(ov.l[2], ov.p[2], t),
        lerp(ov.l[3], ov.p[3], t),
      );
      // When zoomed into part of a focused column/track, keep its yellow
      // constraint arrows riding inside the visible portion of its span.
      if (isEntityFocus && entityRangeDev) {
        const [rL, rT, rR, rB] = entityRangeDev;
        if (Math.abs(y1 - y0) < 0.5 * r) {
          if (y0 < 28 * r || y0 > ch - 20 * r) {
            const acrossStrip =
              stripAxes === "x" &&
              itemDev &&
              itemDev[3] >= 0 &&
              itemDev[1] <= ch;
            const visT = acrossStrip ? 34 * r : Math.max(rT + 14 * r, 34 * r);
            const visB = acrossStrip
              ? ch - 20 * r
              : Math.min(rB - 14 * r, ch - 20 * r);
            if (visT <= visB) {
              const base = Math.max(visT, Math.min(visB, y0));
              const shift = clampedHorizArrows * 18 * r;
              const ny =
                base + shift <= visB
                  ? base + shift
                  : Math.max(visT, base - shift);
              y0 = ny;
              y1 = ny;
              clampedHorizArrows += 1;
            }
          }
        } else if (Math.abs(x1 - x0) < 0.5 * r) {
          if (x0 < 28 * r || x0 > cw - 28 * r) {
            const acrossStrip =
              stripAxes === "y" &&
              itemDev &&
              itemDev[2] >= 0 &&
              itemDev[0] <= cw;
            const visL = acrossStrip ? 34 * r : Math.max(rL + 18 * r, 34 * r);
            const visR = acrossStrip
              ? cw - 34 * r
              : Math.min(rR - 18 * r, cw - 34 * r);
            if (visL <= visR) {
              const base = Math.max(visL, Math.min(visR, x0));
              const shift = clampedVertArrows * 28 * r;
              const nx =
                base + shift <= visR
                  ? base + shift
                  : Math.max(visL, base - shift);
              x0 = nx;
              x1 = nx;
              clampedVertArrows += 1;
            }
          }
        }
      }
      const dx = x1 - x0;
      const dy = y1 - y0;
      const dist = Math.hypot(dx, dy);
      if (dist > 2 * r) {
        const ux = dx / dist;
        const uy = dy / dist;
        const tipX = x1 - ux * 3.5 * r;
        const tipY = y1 - uy * 3.5 * r;
        ctx.strokeStyle = "#fde68a";
        ctx.fillStyle = "#fde68a";
        ctx.lineWidth = 1.35 * r;
        ctx.setLineDash([4 * r, 2.5 * r]);
        ctx.beginPath();
        ctx.moveTo(x0, y0);
        ctx.lineTo(tipX, tipY);
        ctx.stroke();
        ctx.setLineDash([]);
        const head = 5.5 * r;
        const ang = Math.atan2(dy, dx);
        ctx.beginPath();
        ctx.moveTo(tipX, tipY);
        ctx.lineTo(
          tipX - head * Math.cos(ang - 0.5),
          tipY - head * Math.sin(ang - 0.5),
        );
        ctx.lineTo(
          tipX - head * Math.cos(ang + 0.5),
          tipY - head * Math.sin(ang + 0.5),
        );
        ctx.closePath();
        ctx.fill();
      }
      if (ov.label) {
        const icons =
          focus.kind === "statement" ? iconKeysForLabels([ov.label]) : null;
        const isHoriz = Math.abs(dx) >= Math.abs(dy);
        let tx;
        let ty;
        let al;
        let anchorX;
        let anchorY;
        if (icons) {
          tx = (x0 + x1) * 0.5;
          ty = (y0 + y1) * 0.5;
          al = "mid";
          anchorX = tx;
          anchorY = ty;
        } else if (isHoriz) {
          const tight = dist < 64 * r;
          tx = tight ? (dx < 0 ? x1 - 4 * r : x1 + 4 * r) : (x0 + x1) * 0.5;
          ty = tight ? (dx < 0 ? y0 - 11 * r : y0 + 11 * r) : y0 - 10 * r;
          al = tight ? (dx < 0 ? "end" : "start") : "mid";
          anchorX = (x0 + x1) * 0.5;
          anchorY = y0;
        } else {
          // Vertical arrow: place upward arrow's label above its tip and
          // downward arrow's label below its tip so opposing track bounds
          // naturally sit apart instead of colliding.
          tx = x1;
          ty = dy < 0 ? Math.min(y0, y1) - 10 * r : Math.max(y0, y1) + 10 * r;
          al = "mid";
          anchorX = x1;
          anchorY = y1;
        }
        tagCandidates.push({
          x: tx,
          y: ty,
          anchorX,
          anchorY,
          text: ov.label,
          icons,
          tone: "nbr",
          align: al,
          priority: isEssentialFocus ? 9.5 : 5 + Math.min(3, dist / (40 * r)),
          required: isEssentialFocus,
        });
      }
    } else if (ov.k === "band") {
      const [dx0, dy1] = worldToDevice(
        view,
        lerp(ov.l[0], ov.p[0], t),
        lerp(ov.l[1], ov.p[1], t),
      );
      const [dx1, dy0] = worldToDevice(
        view,
        lerp(ov.l[2], ov.p[2], t),
        lerp(ov.l[3], ov.p[3], t),
      );
      // A band of the focus itself (a device's box, a statement's) takes the
      // focus colour; a mate's, a warning's and a clearance's keep theirs.
      const isFocusBand =
        ov.tone !== "warn" && ov.tone !== "clear" && ov.tone !== "sym";
      const strokeCol =
        ov.tone === "warn"
          ? "#fbbf24"
          : ov.tone === "clear"
            ? "#34d399"
            : ov.tone === "sym"
              ? "#93c5fd"
              : focusColor(focus);
      ctx.fillStyle =
        ov.tone === "sym"
          ? "rgba(147, 197, 253, 0.12)"
          : ov.tone === "warn"
            ? "rgba(251, 191, 36, 0.1)"
            : ov.tone === "clear"
              ? "rgba(255, 255, 255, 0.1)"
              : focusColor(focus) === FOCUS_GOLD
                ? "rgba(250, 204, 21, 0.1)"
                : "rgba(255, 255, 255, 0.1)";
      ctx.fillRect(dx0, dy0, dx1 - dx0, dy1 - dy0);
      ctx.strokeStyle = strokeCol;
      ctx.lineWidth = 1.6 * r;
      ctx.setLineDash(
        ov.tone === "sym" || ov.tone === "warn" ? [4 * r, 2 * r] : [],
      );
      ctx.strokeRect(dx0, dy0, dx1 - dx0, dy1 - dy0);
      ctx.setLineDash([]);
      if (ov.label) {
        tagCandidates.push({
          x: (dx0 + dx1) * 0.5,
          y: dy0 - 9 * r,
          anchorX: (dx0 + dx1) * 0.5,
          anchorY: dy0,
          text: ov.label,
          tone:
            ov.tone === "sym"
              ? "sym"
              : ov.tone === "warn"
                ? "stmt"
                : isFocusBand
                  ? focusTone(focus)
                  : "bnd",
          align: "mid",
          priority: 10,
          required: true,
        });
      }
    } else if (ov.k === "badge") {
      const [x, y] = worldToDevice(
        view,
        lerp(ov.l[0], ov.p[0], t),
        lerp(ov.l[1], ov.p[1], t),
      );
      const tone = ov.tone === "warn" ? "stmt" : "sym";
      const key = `${Math.round(x / (3 * r))},${Math.round(y / (3 * r))},${tone}`;
      const prev = badgeGroups.get(key);
      if (prev) {
        if (!prev.labels.includes(ov.label)) prev.labels.push(ov.label);
      } else {
        badgeGroups.set(key, { x, y, tone, labels: [ov.label] });
      }
    }
  }

  for (const bg of badgeGroups.values()) {
    const icons =
      focus.kind === "statement" ? iconKeysForLabels(bg.labels) : null;
    tagCandidates.push({
      x: bg.x,
      y: bg.y - (icons ? 12 : 14) * r,
      anchorX: bg.x,
      anchorY: bg.y,
      text: bg.labels.join(" · "),
      icons,
      tone: bg.tone,
      align: "mid",
      priority: 6,
      required: isEssentialFocus,
    });
  }

  const listBoxes = showsLists ? drawLists(view, focus, overlays) : [];
  const placed = placeOverlayTags(ctx, tagCandidates, cw, ch, r, [
    ...(view.railTagBoxes || []),
    ...listBoxes,
  ]);
  for (const p of placed) {
    const bx = p.cx - p.w * 0.5;
    const by = p.cy - p.h * 0.5;
    const nearX = Math.max(bx, Math.min(bx + p.w, p.anchorX));
    const nearY = Math.max(by, Math.min(by + p.h, p.anchorY));
    if (Math.hypot(nearX - p.anchorX, nearY - p.anchorY) > 12 * r) {
      const { stroke } = overlayTagColors(p.tone);
      ctx.save();
      ctx.strokeStyle = stroke;
      ctx.globalAlpha = 0.6;
      ctx.lineWidth = 0.85 * r;
      ctx.setLineDash([2 * r, 2 * r]);
      ctx.beginPath();
      ctx.moveTo(nearX, nearY);
      ctx.lineTo(p.anchorX, p.anchorY);
      ctx.stroke();
      ctx.restore();
    }
    paintOverlayTag(ctx, bx, by, p.w, p.h, p.text, p.tone, r, p.icons);
    view.lastOverlayTags.push({
      x: p.cx,
      y: p.cy,
      w: p.w,
      h: p.h,
      text: p.text,
      icons: p.icons || null,
    });
  }
  ctx.restore();
}

// Returns the Mask `.lyp` layer indices that draw `item`'s exact GDS source
// key, or `null` when `item` has no GDS mapping (e.g. without a PDK
// descriptor, or a synthetic child-cell footprint box), in which case
// `maskItemVisible` shows it while at least one Mask layer is visible.
