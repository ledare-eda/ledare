// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Focus relation predicates, 1D/2D label collision repulsion, and rail badge helpers.

import { BADGE_STYLE, MONO } from "./constants.mjs";
import { resolveSelectionFocus } from "./interface_resolve.mjs";

export function spreadPositions(xs, minGap, lo, hi) {
  const n = xs.length;
  if (n === 0) return [];
  const order = xs.map((v, i) => ({ v, i })).sort((a, b) => a.v - b.v);
  const out = order.map((o) => o.v);
  for (let k = 1; k < n; k++) {
    if (out[k] - out[k - 1] < minGap) out[k] = out[k - 1] + minGap;
  }
  if (out[n - 1] > hi) {
    out[n - 1] = hi;
    for (let k = n - 2; k >= 0; k--) {
      if (out[k + 1] - out[k] < minGap) out[k] = out[k + 1] - minGap;
    }
  }
  if (out[0] < lo) {
    out[0] = lo;
    for (let k = 1; k < n; k++) {
      if (out[k] - out[k - 1] < minGap) out[k] = out[k - 1] + minGap;
    }
  }
  const res = new Array(n);
  for (let k = 0; k < n; k++) res[order[k].i] = out[k];
  return res;
}

// Of texts side by side, each `[left, right]`, the line that each stands on so
// that none runs into another: the first where `gap` is free, from the left.
export function staggeredLines(spans, gap) {
  const lines = spans.map(() => 0);
  const ends = [];
  const order = spans
    .map((_, i) => i)
    .sort((a, b) => spans[a][0] - spans[b][0]);
  for (const i of order) {
    let line = ends.findIndex((end) => end + gap <= spans[i][0]);
    if (line < 0) line = ends.length;
    ends[line] = spans[i][1];
    lines[i] = line;
  }
  return lines;
}

export function repelLabels(items, canvasW, canvasH, ratio, obstacles = []) {
  const pad = 3 * ratio;
  const obsPad = 2 * ratio;
  const normalizedObstacles = (obstacles || [])
    .map((ob) => {
      if (!ob || typeof ob !== "object") return null;
      if (ob.x0 !== undefined && ob.x1 !== undefined) {
        const x0 = Math.min(ob.x0, ob.x1);
        const y0 = Math.min(ob.y0, ob.y1);
        const x1 = Math.max(ob.x0, ob.x1);
        const y1 = Math.max(ob.y0, ob.y1);
        return {
          x: (x0 + x1) * 0.5,
          y: (y0 + y1) * 0.5,
          w: x1 - x0,
          h: y1 - y0,
        };
      }
      if (
        Number.isFinite(ob.x) &&
        Number.isFinite(ob.y) &&
        Number.isFinite(ob.w) &&
        Number.isFinite(ob.h)
      ) {
        return ob;
      }
      return null;
    })
    .filter(Boolean);

  const ordered = items
    .map((item, idx) => ({ ...item, _idx: idx }))
    .sort((a, b) => b.priority - a.priority || a._idx - b._idx);

  const placed = [];
  const collidesPlaced = (x, y, w, h) => {
    for (const p of placed) {
      if (
        Math.abs(x - p.x) < (w + p.w) * 0.5 + pad &&
        Math.abs(y - p.y) < (h + p.h) * 0.5 + pad
      ) {
        return true;
      }
    }
    return false;
  };
  const collidesObstacles = (x, y, w, h) => {
    for (const ob of normalizedObstacles) {
      if (
        Math.abs(x - ob.x) < (w + ob.w) * 0.5 + obsPad &&
        Math.abs(y - ob.y) < (h + ob.h) * 0.5 + obsPad
      ) {
        return true;
      }
    }
    return false;
  };
  const collides = (x, y, w, h) =>
    collidesPlaced(x, y, w, h) || collidesObstacles(x, y, w, h);

  for (const item of ordered) {
    const hw = item.w * 0.5 + pad;
    const hh = item.h * 0.5 + pad;
    const clampX = (v) => Math.max(hw, Math.min(canvasW - hw, v));
    const clampY = (v) => Math.max(hh, Math.min(canvasH - hh, v));
    const stepY = item.h + pad;
    const stepX = item.w * 0.6 + pad;
    const candidates = [
      [item.ax, item.ay],
      [item.ax, item.ay - stepY],
      [item.ax, item.ay + stepY],
      [item.ax - stepX, item.ay],
      [item.ax + stepX, item.ay],
      [item.ax, item.ay - 2 * stepY],
      [item.ax, item.ay + 2 * stepY],
      [item.ax - stepX, item.ay - stepY],
      [item.ax + stepX, item.ay - stepY],
      [item.ax - stepX, item.ay + stepY],
      [item.ax + stepX, item.ay + stepY],
    ];
    if (item.priority >= 8 || normalizedObstacles.length > 0) {
      candidates.push(
        [item.ax, item.ay - 3 * stepY],
        [item.ax, item.ay + 3 * stepY],
        [item.ax - 2 * stepX, item.ay],
        [item.ax + 2 * stepX, item.ay],
      );
    }
    // Add obstacle-clearing positions around any obstacle overlapping the
    // anchor so large attachment pads never trap an inline label.
    for (const ob of normalizedObstacles) {
      if (
        Math.abs(item.ax - ob.x) < (item.w + ob.w) * 0.5 + obsPad + stepX &&
        Math.abs(item.ay - ob.y) < (item.h + ob.h) * 0.5 + obsPad + stepY
      ) {
        const clearAbove = ob.y - (ob.h + item.h) * 0.5 - pad;
        const clearBelow = ob.y + (ob.h + item.h) * 0.5 + pad;
        const clearLeft = ob.x - (ob.w + item.w) * 0.5 - pad;
        const clearRight = ob.x + (ob.w + item.w) * 0.5 + pad;
        candidates.push(
          [item.ax, clearAbove],
          [item.ax, clearBelow],
          [clearLeft, item.ay],
          [clearRight, item.ay],
          [ob.x, clearAbove],
          [ob.x, clearBelow],
          [clearLeft, ob.y],
          [clearRight, ob.y],
        );
      }
    }

    let found = null;
    for (const [rawX, rawY] of candidates) {
      const cx = clampX(rawX);
      const cy = clampY(rawY);
      if (!collides(cx, cy, item.w, item.h)) {
        found = { ...item, x: cx, y: cy };
        break;
      }
    }
    if (found) {
      placed.push(found);
    } else if (item.priority >= 9) {
      // Never obscure reserved attachment obstacles even on high-priority fallback.
      let fallback = null;
      for (const [rawX, rawY] of candidates) {
        const cx = clampX(rawX);
        const cy = clampY(rawY);
        if (!collidesObstacles(cx, cy, item.w, item.h)) {
          fallback = { ...item, x: cx, y: cy };
          break;
        }
      }
      placed.push(
        fallback || { ...item, x: clampX(item.ax), y: clampY(item.ay) },
      );
    }
  }
  return placed;
}

// Places the labels of lines so that none lies on another. A label is a box
// about (`x`, `y`) that may be moved along one axis alone (`axis`: `"y"` for
// the label at the end of a horizontal line, `"x"` for a vertical line's), so
// that it stays beside the line it names. The labels are placed in their
// order, which the focus does not change: each keeps its place where that is
// free, and otherwise takes the nearest place along its axis that clears the
// labels before it, the later side of two equally near. Every label lies
// inside the canvas. Returns each label's centre, and whether it was moved.
export function placeLineLabels(items, canvasW, canvasH, ratio) {
  const edge = 2 * ratio;
  const gap = 4 * ratio;
  const placed = [];
  const hits = (x, y, w, h, p) =>
    Math.abs(x - p.x) < (w + p.w) * 0.5 + gap - 1e-6 &&
    Math.abs(y - p.y) < (h + p.h) * 0.5 + gap - 1e-6;
  for (const item of items) {
    const { w, h } = item;
    const along = item.axis === "x";
    const clampX = (v) =>
      Math.max(edge + w * 0.5, Math.min(canvasW - edge - w * 0.5, v));
    const clampY = (v) =>
      Math.max(edge + h * 0.5, Math.min(canvasH - edge - h * 0.5, v));
    const x0 = clampX(item.x);
    const y0 = clampY(item.y);
    const free = (x, y) => !placed.some((p) => hits(x, y, w, h, p));
    let x = x0;
    let y = y0;
    if (!free(x0, y0)) {
      // The places just beyond each label that stands in this one's way.
      const base = along ? x0 : y0;
      const places = [];
      for (const p of placed) {
        const reach = along ? (w + p.w) * 0.5 + gap : (h + p.h) * 0.5 + gap;
        const at = along ? p.x : p.y;
        for (const raw of [at + reach, at - reach]) {
          const v = along ? clampX(raw) : clampY(raw);
          places.push({ v, d: Math.abs(v - base), later: v > base });
        }
      }
      places.sort((a, b) => a.d - b.d || Number(b.later) - Number(a.later));
      for (const { v } of places) {
        const cx = along ? v : x0;
        const cy = along ? y0 : v;
        if (free(cx, cy)) {
          x = cx;
          y = cy;
          break;
        }
      }
    }
    placed.push({ x, y, w, h });
  }
  return placed.map((p, i) => ({
    x: p.x,
    y: p.y,
    moved: Math.abs(p.x - items[i].x) > 0.5 || Math.abs(p.y - items[i].y) > 0.5,
  }));
}

// The colour that marks what is focused, the same in every mode: gold for a
// net, a device or a statement, and white for a routing item (a track, a
// column, a row, a via), whose order-only limits are amber (`#fde68a`), a
// colour too near gold to tell apart at a glance.
export const FOCUS_GOLD = "#facc15";
export const FOCUS_WHITE = "#ffffff";

export function focusColor(focus) {
  return focus && focus.kind === "entity" ? FOCUS_WHITE : FOCUS_GOLD;
}

// The tone of a focused item's tag (draw_overlays.mjs, `overlayTagColors`),
// in its focus colour.
export function focusTone(focus) {
  return focus && focus.kind === "entity" ? "focusWhite" : "focusGold";
}

// Member net indices for a `"port"` or `"port-group"` focus.
export function portFocusNets(focus, data) {
  if (!focus) return [];
  if (focus.kind === "port") {
    const port = (data.ports || [])[focus.index];
    return port && port.net !== null && port.net !== undefined
      ? [port.net]
      : [];
  }
  if (focus.kind === "port-group") {
    const group = (data.portGroups || [])[focus.index];
    if (!group) return [];
    const nets = [];
    for (const pi of group.ports || []) {
      const port = (data.ports || [])[pi];
      if (
        port &&
        port.net !== null &&
        port.net !== undefined &&
        !nets.includes(port.net)
      ) {
        nets.push(port.net);
      }
    }
    return nets;
  }
  return [];
}

// Physical pin rectangles (in nm) for a `"port"` or `"port-group"` focus,
// preserving split pins as separate rectangles and optionally filtering by
// pin layer visibility.
export function portFocusPinBoxes(focus, data, layerVisibleFn = null) {
  if (!focus) return [];
  const boxes = [];
  const addPort = (port) => {
    if (!port || !Array.isArray(port.pins)) return;
    for (const pin of port.pins) {
      if (
        pin &&
        Array.isArray(pin.rect) &&
        pin.rect.length === 4 &&
        (!layerVisibleFn || layerVisibleFn(pin.layer || ""))
      ) {
        boxes.push(pin.rect);
      }
    }
  };
  if (focus.kind === "port") {
    addPort((data.ports || [])[focus.index]);
  } else if (focus.kind === "port-group") {
    const group = (data.portGroups || [])[focus.index];
    if (group) {
      for (const pi of group.ports || []) {
        addPort((data.ports || [])[pi]);
      }
    }
  }
  return boxes;
}

// Whether `net` is among what the focus marks: the focused net, one of a
// focused port or port group's nets, one of a focused statement's nets, or one
// of a set focus's nets, as `shapeRelation` marks their shapes.
export function netInFocus(net, focus, data) {
  if (!focus || net === null || net === undefined) return false;
  if (focus.kind === "net") return net === focus.index;
  if (focus.kind === "port" || focus.kind === "port-group") {
    return portFocusNets(focus, data).includes(net);
  }
  if (focus.kind === "statement") {
    const st = data.statements[focus.index];
    return Boolean(st && (st.nets || []).includes(net));
  }
  if (focus.kind === "set") {
    return (focus.nets || []).includes(net);
  }
  if (focus.kind === "selection") {
    return resolveSelectionFocus(focus, data).netIndices.includes(net);
  }
  return false;
}

export function activeFocus(view) {
  if (view.hover) return view.hover;
  if (view.focusedLayer !== null) {
    return { kind: "layer", index: view.focusedLayer };
  }
  return view.pinned || null;
}

// Classify how an entity relates to the active focus:
// "hi" | "mate" | "nbr" | "listed" | "unord" | null, where "nbr" is a nearest
// limit of the focused item that is order only: a column, a track or a row that
// the lowering places too; and "listed" is another item of an ordered list that
// it is in, which lights as those do, and has no label for it.
export function entityRelation(entityIdx, focus, data) {
  if (!focus || entityIdx === null || entityIdx === undefined) return null;
  if (focus.kind === "entity") {
    if (entityIdx === focus.index) return "hi";
    const ent = data.entities[focus.index];
    if (!ent) return null;
    if (ent.mates.includes(entityIdx)) return "mate";
    if (ent.nbrs.includes(entityIdx)) return "nbr";
    if ((ent.listed || []).includes(entityIdx)) return "listed";
    if (ent.unord.includes(entityIdx)) return "unord";
    return null;
  }
  if (focus.kind === "statement") {
    // A statement marks its entities, and those on its nets or devices, as
    // `shapeRelation` marks their shapes.
    const st = data.statements[focus.index];
    if (!st) return null;
    if ((st.entities || []).includes(entityIdx)) return "hi";
    const ent = data.entities[entityIdx];
    if (!ent) return null;
    if (netInFocus(ent.net, focus, data)) return "hi";
    if (
      ent.device !== null &&
      ent.device !== undefined &&
      (st.devices || []).includes(ent.device)
    ) {
      return "hi";
    }
    return null;
  }
  if (focus.kind === "net") {
    const ent = data.entities[entityIdx];
    if (ent && ent.net === focus.index) return "hi";
    return null;
  }
  if (focus.kind === "port" || focus.kind === "port-group") {
    const ent = data.entities[entityIdx];
    if (ent && netInFocus(ent.net, focus, data)) return "hi";
    return null;
  }
  if (focus.kind === "set") {
    const ent = data.entities[entityIdx];
    if (!ent) return null;
    if (
      ent.device !== null &&
      ent.device !== undefined &&
      (focus.devices || []).includes(ent.device)
    ) {
      return "hi";
    }
    if (
      ent.net !== null &&
      ent.net !== undefined &&
      (focus.nets || []).includes(ent.net) &&
      (!Array.isArray(focus.layers) ||
        (ent.layer !== null &&
          ent.layer !== undefined &&
          focus.layers.includes(ent.layer)))
    ) {
      return "hi";
    }
    return null;
  }
  if (focus.kind === "selection") {
    const res = resolveSelectionFocus(focus, data);
    if (!res.active) return null;
    const ent = data.entities[entityIdx];
    if (!ent) return null;
    if (
      ent.device !== null &&
      ent.device !== undefined &&
      res.deviceIndices.includes(ent.device)
    ) {
      return "hi";
    }
    if (
      ent.net !== null &&
      ent.net !== undefined &&
      res.netIndices.includes(ent.net)
    ) {
      return "hi";
    }
    return null;
  }
  return null;
}

// Classify a shape (poly or morph rect) relative to focus:
// "hi" | "mate" | "nbr" | "unord" | null
export function shapeRelation(item, focus, data) {
  if (!focus) return "hi";
  if (focus.kind === "layer") return item.layer === focus.index ? "hi" : null;
  if (focus.kind === "device") {
    if (item.device === focus.index) return "hi";
    const dev = data.devices[focus.index];
    if (dev && dev.mate && item.device !== null) {
      const other = data.devices[item.device];
      if (other && other.name === dev.mate) return "mate";
    }
    return null;
  }
  if (focus.kind === "net") {
    if (item.net === focus.index) return "hi";
    const net = data.nets[focus.index];
    if (net && net.mate && item.net !== null) {
      const other = data.nets[item.net];
      if (other && other.name === net.mate) return "mate";
    }
    return null;
  }
  if (focus.kind === "port" || focus.kind === "port-group") {
    if (
      item.net !== null &&
      item.net !== undefined &&
      portFocusNets(focus, data).includes(item.net)
    ) {
      return "hi";
    }
    return null;
  }
  if (focus.kind === "entity") {
    const rel = entityRelation(item.entity, focus, data);
    if (rel) return rel;
    return null;
  }
  if (focus.kind === "statement") {
    const st = data.statements[focus.index];
    if (!st) return null;
    if (item.net !== null && st.nets.includes(item.net)) return "hi";
    if (item.device !== null && st.devices.includes(item.device)) return "hi";
    if (item.entity !== null && st.entities.includes(item.entity)) return "hi";
    return null;
  }
  if (focus.kind === "set") {
    const nets = focus.nets || [];
    const devices = focus.devices || [];
    const hasLayerFilter = Array.isArray(focus.layers);
    const layerOk = !hasLayerFilter || focus.layers.includes(item.layer);

    if (
      item.device !== null &&
      item.device !== undefined &&
      devices.includes(item.device)
    ) {
      return "hi";
    }
    if (
      item.net !== null &&
      item.net !== undefined &&
      nets.includes(item.net) &&
      layerOk
    ) {
      return "hi";
    }
    if (
      nets.length === 0 &&
      devices.length === 0 &&
      hasLayerFilter &&
      focus.layers.length > 0 &&
      focus.layers.includes(item.layer)
    ) {
      return "hi";
    }

    if (
      item.device !== null &&
      item.device !== undefined &&
      devices.length > 0
    ) {
      const other = data.devices?.[item.device];
      if (other) {
        for (const di of devices) {
          const dev = data.devices?.[di];
          if (dev && dev.mate && dev.mate === other.name) return "mate";
        }
      }
    }
    if (
      item.net !== null &&
      item.net !== undefined &&
      nets.length > 0 &&
      layerOk
    ) {
      const other = data.nets?.[item.net];
      if (other) {
        for (const ni of nets) {
          const net = data.nets?.[ni];
          if (net && net.mate && net.mate === other.name) return "mate";
        }
      }
    }
    return null;
  }
  if (focus.kind === "selection") {
    const res = resolveSelectionFocus(focus, data);
    if (!res.active) return null;
    if (
      item.device !== null &&
      item.device !== undefined &&
      res.deviceIndices.includes(item.device)
    ) {
      return "hi";
    }
    if (
      item.net !== null &&
      item.net !== undefined &&
      res.netIndices.includes(item.net)
    ) {
      return "hi";
    }
    return null;
  }
  return "hi";
}

export function labelColorForRel(
  rel,
  hasFocus,
  baseColor,
  hiColor = FOCUS_WHITE,
) {
  if (rel === "hi") return hiColor;
  if (rel === "mate") return "#e0f2fe";
  if (rel === "nbr") return "#fde68a";
  if (rel === "unord") return "#7f8899";
  return hasFocus ? "rgba(198, 205, 216, 0.45)" : baseColor;
}

export function drawPillBadge(ctx, x, y, w, h, text, style, r) {
  const rad = 2.5 * r;
  ctx.beginPath();
  ctx.moveTo(x + rad, y);
  ctx.lineTo(x + w - rad, y);
  ctx.quadraticCurveTo(x + w, y, x + w, y + rad);
  ctx.lineTo(x + w, y + h - rad);
  ctx.quadraticCurveTo(x + w, y + h, x + w - rad, y + h);
  ctx.lineTo(x + rad, y + h);
  ctx.quadraticCurveTo(x, y + h, x, y + h - rad);
  ctx.lineTo(x, y + rad);
  ctx.quadraticCurveTo(x, y, x + rad, y);
  ctx.closePath();
  ctx.fillStyle = style.fill;
  ctx.fill();
  ctx.strokeStyle = style.stroke;
  ctx.lineWidth = 0.9 * r;
  ctx.stroke();
  ctx.fillStyle = style.text;
  ctx.font = `700 ${8 * r}px ${MONO}`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(text, x + w * 0.5, y + h * 0.5 + 0.4 * r);
}

export function badgeStyleFor(kind, rel, hiColor = FOCUS_WHITE) {
  const base = BADGE_STYLE[kind] || BADGE_STYLE.other;
  if (rel === "hi") {
    return { fill: base.fill, stroke: hiColor, text: hiColor };
  }
  if (rel === "mate") {
    return { fill: base.fill, stroke: "#93c5fd", text: "#e0f2fe" };
  }
  if (rel === "nbr") {
    return { fill: base.fill, stroke: "#fde68a", text: "#fef08a" };
  }
  return base;
}

// Draw a focus-styled leader line (solid in the focus's colour for focused,
// sky-blue dashed for symmetry mate, amber dashed for an order-only limit,
// faint slate dotted when idle).
export function strokeRailLeader(
  ctx,
  rel,
  hasFocus,
  r,
  idleAlpha,
  hiColor = FOCUS_WHITE,
) {
  if (rel === "hi") {
    ctx.strokeStyle = hiColor;
    ctx.lineWidth = 1.2 * r;
    ctx.setLineDash([]);
  } else if (rel === "mate") {
    ctx.strokeStyle = "#93c5fd";
    ctx.lineWidth = 1.1 * r;
    ctx.setLineDash([2 * r, 2 * r]);
  } else if (rel === "nbr") {
    ctx.strokeStyle = "#fde68a";
    ctx.lineWidth = 1.1 * r;
    ctx.setLineDash([2 * r, 2 * r]);
  } else {
    ctx.strokeStyle = `rgba(100, 116, 139, ${idleAlpha.toFixed(2)})`;
    ctx.lineWidth = 0.85 * r;
    ctx.setLineDash([1.5 * r, 2.5 * r]);
  }
}

// Draw top column header rail, left track margin, right row margin with
// polarity badges + gap annotations, and inter-frame gap badges.
// Headers track the cell's world extent (never clamping off-screen entries
// into view); when zoomed so the text margin scrolls past a canvas edge,
// only compact icons stay docked along that edge (with name pills and focus
// leader lines on hover/pin).

export function statementHasTarget(st) {
  return Boolean(
    st &&
    ((st.nets && st.nets.length > 0) ||
      (st.devices && st.devices.length > 0) ||
      (st.entities && st.entities.length > 0) ||
      (st.overlays && st.overlays.length > 0)),
  );
}
