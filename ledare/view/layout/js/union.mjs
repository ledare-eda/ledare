// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Exact orthogonal rectangle unioning for seamless mid-morph metal rendering.

import { lerp } from "./constants.mjs";
import { worldToDevice } from "./camera.mjs";

export const MORPH_UNION_SCALE = 10;

export function mergeSpans(spans) {
  if (spans.length === 0) return spans;
  spans.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  let write = 0;
  for (let read = 1; read < spans.length; read++) {
    if (spans[read][0] <= spans[write][1]) {
      if (spans[read][1] > spans[write][1]) {
        spans[write][1] = spans[read][1];
      }
    } else {
      write += 1;
      spans[write] = spans[read];
    }
  }
  spans.length = write + 1;
  return spans;
}

export function diffSpans(a, b) {
  const out = [];
  let j = 0;
  for (let i = 0; i < a.length; i++) {
    let lo = a[i][0];
    const hi = a[i][1];
    while (j < b.length && b[j][1] <= lo) j += 1;
    let k = j;
    while (k < b.length && b[k][0] < hi) {
      if (b[k][0] > lo) out.push([lo, b[k][0]]);
      if (b[k][1] > lo) lo = b[k][1];
      if (lo >= hi) break;
      k += 1;
    }
    if (lo < hi) out.push([lo, hi]);
  }
  return out;
}

export function pickTurn(currX, currY, inDx, inDy, candidates) {
  if (candidates.length === 1) return 0;
  const rightX = inDy;
  const rightY = -inDx;
  const leftX = -inDy;
  const leftY = inDx;
  let bestIdx = 0;
  let bestScore = 4;
  for (let i = 0; i < candidates.length; i++) {
    const dx = Math.sign(candidates[i][0] - currX);
    const dy = Math.sign(candidates[i][1] - currY);
    const score =
      dx === rightX && dy === rightY
        ? 0
        : dx === inDx && dy === inDy
          ? 1
          : dx === leftX && dy === leftY
            ? 2
            : 3;
    if (score < bestScore) {
      bestScore = score;
      bestIdx = i;
    }
  }
  return bestIdx;
}

export function simplifyLoop(ring) {
  if (ring.length < 3) return ring;
  let cur = ring;
  let changed = true;
  while (changed && cur.length >= 3) {
    changed = false;
    const next = [];
    const n = cur.length;
    for (let i = 0; i < n; i++) {
      const prev = cur[(i + n - 1) % n];
      const pt = cur[i];
      const after = cur[(i + 1) % n];
      const collinear =
        (prev[0] === pt[0] && pt[0] === after[0]) ||
        (prev[1] === pt[1] && pt[1] === after[1]);
      const dup = prev[0] === pt[0] && prev[1] === pt[1];
      if (!collinear && !dup) {
        next.push(pt);
      } else {
        changed = true;
      }
    }
    cur = next;
  }
  return cur;
}

// Exact orthogonal rectangle union in quantized integer coordinates (port of
// `union.rs`) so morph frames `0 < t < 1` have zero interior metal seams.
export function unionRects(rects, invScale) {
  if (rects.length === 0) return [];
  if (rects.length === 1) {
    const [x0, y0, x1, y1] = rects[0];
    return [
      [
        x0 * invScale,
        y0 * invScale,
        x1 * invScale,
        y0 * invScale,
        x1 * invScale,
        y1 * invScale,
        x0 * invScale,
        y1 * invScale,
      ],
    ];
  }
  const rawYs = new Array(rects.length * 2);
  for (let i = 0; i < rects.length; i++) {
    rawYs[i * 2] = rects[i][1];
    rawYs[i * 2 + 1] = rects[i][3];
  }
  rawYs.sort((a, b) => a - b);
  const ys = [rawYs[0]];
  for (let i = 1; i < rawYs.length; i++) {
    if (rawYs[i] !== rawYs[i - 1]) ys.push(rawYs[i]);
  }

  const horizontal = [];
  const verticalByX = new Map();
  const pushVert = (x, seg) => {
    let arr = verticalByX.get(x);
    if (!arr) {
      arr = [];
      verticalByX.set(x, arr);
    }
    arr.push(seg);
  };

  let prev = [];
  for (let slab = 0; slab < ys.length; slab++) {
    const y = ys[slab];
    let cur = [];
    if (slab + 1 < ys.length) {
      const yNext = ys[slab + 1];
      for (let i = 0; i < rects.length; i++) {
        const r = rects[i];
        if (r[1] <= y && r[3] >= yNext) cur.push([r[0], r[2]]);
      }
      cur = mergeSpans(cur);
      for (let i = 0; i < cur.length; i++) {
        const [x0, x1] = cur[i];
        pushVert(x1, [y, yNext, 1]);
        pushVert(x0, [y, yNext, 0]);
      }
    }
    for (const [a, b] of diffSpans(cur, prev)) {
      horizontal.push([a, y, b, y]);
    }
    for (const [a, b] of diffSpans(prev, cur)) {
      horizontal.push([b, y, a, y]);
    }
    prev = cur;
  }

  const adj = new Map();
  const startCoords = new Map();
  const addEdge = (sx, sy, ex, ey) => {
    const k = `${sx},${sy}`;
    let list = adj.get(k);
    if (!list) {
      list = [];
      adj.set(k, list);
      startCoords.set(k, [sx, sy]);
    }
    list.push([ex, ey]);
  };
  for (const [sx, sy, ex, ey] of horizontal) {
    addEdge(sx, sy, ex, ey);
  }
  for (const [x, segs] of verticalByX) {
    segs.sort((a, b) => a[2] - b[2] || a[0] - b[0]);
    let idx = 0;
    while (idx < segs.length) {
      const y0 = segs[idx][0];
      let y1 = segs[idx][1];
      const up = segs[idx][2];
      idx += 1;
      while (idx < segs.length && segs[idx][2] === up && segs[idx][0] === y1) {
        y1 = segs[idx][1];
        idx += 1;
      }
      if (up) {
        addEdge(x, y0, x, y1);
      } else {
        addEdge(x, y1, x, y0);
      }
    }
  }

  const loops = [];
  for (const [startKey, startPt] of startCoords) {
    const startList = adj.get(startKey);
    while (startList && startList.length > 0) {
      let curr = startList.shift();
      let prevPt = startPt;
      const stack = [startPt];
      const inStack = new Map([[startKey, 0]]);
      while (true) {
        const currKey = `${curr[0]},${curr[1]}`;
        const idx = inStack.get(currKey);
        if (idx !== undefined) {
          const clean = simplifyLoop(stack.slice(idx));
          for (let i = idx + 1; i < stack.length; i++) {
            inStack.delete(`${stack[i][0]},${stack[i][1]}`);
          }
          stack.length = idx + 1;
          if (clean.length >= 4) {
            const flat = new Array(clean.length * 2);
            for (let i = 0; i < clean.length; i++) {
              flat[i * 2] = clean[i][0] * invScale;
              flat[i * 2 + 1] = clean[i][1] * invScale;
            }
            loops.push(flat);
          }
          if (idx === 0) break;
          prevPt = stack[idx - 1];
        } else {
          inStack.set(currKey, stack.length);
          stack.push(curr);
        }
        const inDx = Math.sign(curr[0] - prevPt[0]);
        const inDy = Math.sign(curr[1] - prevPt[1]);
        const candidates = adj.get(currKey);
        if (!candidates || candidates.length === 0) break;
        const pick = pickTurn(curr[0], curr[1], inDx, inDy, candidates);
        const next = candidates.splice(pick, 1)[0];
        prevPt = curr;
        curr = next;
      }
    }
  }
  return loops;
}

export function collectShapeLoops(view, layerIndex, predicate, merged) {
  const t = view.modeT;
  const out = [];
  if (t <= 1e-9 || t >= 1 - 1e-9) {
    const polys =
      t <= 1e-9
        ? merged
          ? view.data.lMerged
          : view.data.lPolys
        : merged
          ? view.data.pMerged
          : view.data.pPolys;
    for (const poly of polys) {
      if (poly.layer !== layerIndex || !predicate(poly)) continue;
      for (const ring of poly.loops) {
        if (ring.length >= 6) out.push(ring);
      }
    }
    return out;
  }

  const list = view.data.morphByLayer[layerIndex];
  if (!list || list.length === 0) return out;
  const buckets = new Map();
  for (let i = 0; i < list.length; i++) {
    const m = list[i];
    if (!predicate(m)) continue;
    const x0 = lerp(m.l[0], m.p[0], t);
    const y0 = lerp(m.l[1], m.p[1], t);
    const x1 = lerp(m.l[2], m.p[2], t);
    const y1 = lerp(m.l[3], m.p[3], t);
    if (x1 <= x0 || y1 <= y0) continue;
    const qx0 = Math.round(x0 * MORPH_UNION_SCALE);
    const qy0 = Math.round(y0 * MORPH_UNION_SCALE);
    let qx1 = Math.round(x1 * MORPH_UNION_SCALE);
    let qy1 = Math.round(y1 * MORPH_UNION_SCALE);
    if (qx1 <= qx0) qx1 = qx0 + 1;
    if (qy1 <= qy0) qy1 = qy0 + 1;
    const entityKey = !merged || m.device !== null ? m.entity : null;
    const key = `${m.group ?? ""}|${m.net ?? ""}|${m.device ?? ""}|${entityKey ?? ""}`;
    let arr = buckets.get(key);
    if (!arr) {
      arr = [];
      buckets.set(key, arr);
    }
    arr.push([qx0, qy0, qx1, qy1]);
  }
  const inv = 1 / MORPH_UNION_SCALE;
  for (const rects of buckets.values()) {
    for (const ring of unionRects(rects, inv)) {
      out.push(ring);
    }
  }
  return out;
}

export function loopsBounds(view, loops) {
  let drawn = false;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (let i = 0; i < loops.length; i++) {
    const ring = loops[i];
    if (ring.length < 6) continue;
    for (let k = 0; k < ring.length; k += 2) {
      const [sx, sy] = worldToDevice(view, ring[k], ring[k + 1]);
      if (sx < minX) minX = sx;
      if (sy < minY) minY = sy;
      if (sx > maxX) maxX = sx;
      if (sy > maxY) maxY = sy;
    }
    drawn = true;
  }
  return { drawn, minX, minY, maxX, maxY };
}

export function traceShapeLoops(view, ctx, loops) {
  let drawn = false;
  ctx.beginPath();
  for (let i = 0; i < loops.length; i++) {
    const ring = loops[i];
    if (ring.length < 6) continue;
    const [sx, sy] = worldToDevice(view, ring[0], ring[1]);
    ctx.moveTo(Math.round(sx), Math.round(sy));
    for (let k = 2; k < ring.length; k += 2) {
      const [px, py] = worldToDevice(view, ring[k], ring[k + 1]);
      ctx.lineTo(Math.round(px), Math.round(py));
    }
    ctx.closePath();
    drawn = true;
  }
  return drawn;
}

export function useMergedShapes(focus, data) {
  if (!focus) return true;
  if (
    focus.kind === "layer" ||
    focus.kind === "net" ||
    focus.kind === "port" ||
    focus.kind === "port-group" ||
    focus.kind === "device" ||
    focus.kind === "set" ||
    focus.kind === "selection"
  ) {
    return true;
  }
  if (focus.kind === "statement") {
    const st = data.statements[focus.index];
    return Boolean(st && (!st.entities || st.entities.length === 0));
  }
  return false;
}
