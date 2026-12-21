// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Exact nonrectangular polygon loop helpers, seam-free Canvas 2D path tracing,
// cavity-excluding point-in-region hit testing, and segment distance helpers
// shared by Interface view and placed child boundaries.

const EPS = 1e-6;

// Fallback colors per Ledare layer name when a standalone Interface scene has
// no `.lyp` palette entry for that layer.
const FALLBACK_LAYER_COLORS = {
  diff: { fill: "#22c55e", frame: "#4ade80" },
  tap: { fill: "#eab308", frame: "#fde047" },
  poly: { fill: "#ef4444", frame: "#f87171" },
  li: { fill: "#a855f7", frame: "#d8b4fe" },
  m1: { fill: "#3b82f6", frame: "#7cb2ff" },
  m2: { fill: "#ec4899", frame: "#f9a8d4" },
  m3: { fill: "#14b8a6", frame: "#5eead4" },
  m4: { fill: "#f59e0b", frame: "#fcd34d" },
  m5: { fill: "#8b5cf6", frame: "#c4b5fd" },
  m6: { fill: "#06b6d4", frame: "#67e8f9" },
  capm: { fill: "#10b981", frame: "#6ee7b7" },
};

// Converts either a serde pair ring (`[[x0, y0], [x1, y1], ...]`) or a flat
// coordinate ring (`[x0, y0, x1, y1, ...]`) into a flat numeric array.
export function normalizeRing(ring) {
  if (!Array.isArray(ring) || ring.length === 0) return [];
  if (Array.isArray(ring[0])) {
    if (ring.length < 3) return [];
    const flat = new Array(ring.length * 2);
    for (let i = 0; i < ring.length; i++) {
      const pt = ring[i];
      if (!Array.isArray(pt) || pt.length < 2) return [];
      flat[i * 2] = Number(pt[0]);
      flat[i * 2 + 1] = Number(pt[1]);
    }
    return flat;
  }
  if (ring.length < 6 || ring.length % 2 !== 0) return [];
  return ring.map(Number);
}

// Normalizes an array of rings into non-degenerate flat rings.
export function normalizeLoops(loops) {
  if (!Array.isArray(loops) || loops.length === 0) return [];
  const out = [];
  for (const ring of loops) {
    const flat = normalizeRing(ring);
    if (flat.length >= 6) out.push(flat);
  }
  return out;
}

// Computes the world-space bounding box `[x0, y0, x1, y1]` of normalized loops.
export function loopsWorldBounds(loops) {
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  let any = false;
  for (const ring of loops || []) {
    if (ring.length < 6) continue;
    for (let i = 0; i + 1 < ring.length; i += 2) {
      const x = ring[i];
      const y = ring[i + 1];
      if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
      if (x < x0) x0 = x;
      if (y < y0) y0 = y;
      if (x > x1) x1 = x;
      if (y > y1) y1 = y;
      any = true;
    }
  }
  return any ? [x0, y0, x1, y1] : null;
}

// Traces all rings (outer boundaries + interior holes) into one Canvas 2D path
// so filling with `"evenodd"` renders seam-free nonrectangular shapes and never
// fills cavities or notches.
export function traceInterfaceLoops(view, ctx, loops) {
  let drawn = false;
  const s = view.scale;
  const vx = view.x;
  const vy = view.y;
  ctx.beginPath();
  for (let i = 0; i < loops.length; i++) {
    const ring = loops[i];
    if (!ring || ring.length < 6) continue;
    ctx.moveTo(Math.round(ring[0] * s + vx), Math.round(vy - ring[1] * s));
    for (let k = 2; k + 1 < ring.length; k += 2) {
      ctx.lineTo(
        Math.round(ring[k] * s + vx),
        Math.round(vy - ring[k + 1] * s),
      );
    }
    ctx.closePath();
    drawn = true;
  }
  return drawn;
}

// Exact point-on-segment membership test (inclusive of endpoints).
export function pointOnSegment(px, py, x0, y0, x1, y1, eps = EPS) {
  const minX = Math.min(x0, x1) - eps;
  const maxX = Math.max(x0, x1) + eps;
  const minY = Math.min(y0, y1) - eps;
  const maxY = Math.max(y0, y1) + eps;
  if (px < minX || px > maxX || py < minY || py > maxY) return false;
  const dx = x1 - x0;
  const dy = y1 - y0;
  const lenSq = dx * dx + dy * dy;
  if (lenSq <= eps * eps) {
    return Math.hypot(px - x0, py - y0) <= eps;
  }
  const cross = Math.abs(dx * (py - y0) - dy * (px - x0));
  return cross <= eps * Math.sqrt(lenSq);
}

// Exact closed point-in-polygon hit test on orthogonal union loops using
// boundary membership plus even-odd parity. Points inside a hole or notch
// (such as the empty centre of a U-shaped site or a hollow frame) return false.
export function pointInLoops(loops, px, py) {
  if (!Array.isArray(loops) || loops.length === 0) return false;
  let inside = false;
  for (let r = 0; r < loops.length; r++) {
    const ring = loops[r];
    if (!ring || ring.length < 6) continue;
    const n = ring.length >> 1;
    for (let i = 0; i < n; i++) {
      const j = (i + 1) % n;
      const x0 = ring[i * 2];
      const y0 = ring[i * 2 + 1];
      const x1 = ring[j * 2];
      const y1 = ring[j * 2 + 1];
      if (pointOnSegment(px, py, x0, y0, x1, y1, EPS)) {
        return true;
      }
      if (y0 > py !== y1 > py) {
        const xCross = x0 + ((py - y0) * (x1 - x0)) / (y1 - y0);
        if (px < xCross) inside = !inside;
      }
    }
  }
  return inside;
}

// Exact point-in-canonical-slab-rectangles test (inclusive of edges).
export function pointInRects(rects, px, py, eps = EPS) {
  if (!Array.isArray(rects) || rects.length === 0) return false;
  for (let i = 0; i < rects.length; i++) {
    const r = rects[i];
    if (!Array.isArray(r) || r.length < 4) continue;
    const x0 = Math.min(r[0], r[2]) - eps;
    const y0 = Math.min(r[1], r[3]) - eps;
    const x1 = Math.max(r[0], r[2]) + eps;
    const y1 = Math.max(r[1], r[3]) + eps;
    if (px >= x0 && px <= x1 && py >= y0 && py <= y1) return true;
  }
  return false;
}

// Cavity-excluding hit test for a site with normalized loops and/or slab rects.
export function pointInSiteGeometry(loops, hitRects, px, py) {
  if (Array.isArray(loops) && loops.length > 0) {
    return pointInLoops(loops, px, py);
  }
  if (Array.isArray(hitRects) && hitRects.length > 0) {
    return pointInRects(hitRects, px, py);
  }
  return false;
}

// Euclidean distance from `(px, py)` to segment `(x0, y0)-(x1, y1)`.
export function distanceToSegment(px, py, x0, y0, x1, y1) {
  const dx = x1 - x0;
  const dy = y1 - y0;
  const lenSq = dx * dx + dy * dy;
  if (lenSq <= 1e-12) return Math.hypot(px - x0, py - y0);
  const t = Math.max(0, Math.min(1, ((px - x0) * dx + (py - y0) * dy) / lenSq));
  return Math.hypot(px - (x0 + t * dx), py - (y0 + t * dy));
}

// Merges overlapping or abutting 1D intervals `[lo, hi]` within tolerance `eps`.
function mergeIntervals(intervals, eps) {
  if (intervals.length === 0) return [];
  const sorted = intervals
    .filter((iv) => iv[1] - iv[0] > eps)
    .sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  if (sorted.length === 0) return [];
  const merged = [[sorted[0][0], sorted[0][1]]];
  for (let i = 1; i < sorted.length; i++) {
    const cur = sorted[i];
    const last = merged[merged.length - 1];
    if (cur[0] <= last[1] + eps) {
      if (cur[1] > last[1]) last[1] = cur[1];
    } else {
      merged.push([cur[0], cur[1]]);
    }
  }
  return merged;
}

// Computes exact merged 1D metal intervals `[lo, hi]` touching an outline side
// (`"left" | "right" | "bottom" | "top"`) from a site's exact canonical slab
// rectangles (`hitRects`) or orthogonal union polygon loops (`loops`). Never
// falls back to the site bounding box so nonrectangular cavities and notches
// are never bridged across empty gaps.
export function edgeTouchIntervals(outline, loops, hitRects, side, eps = 1e-3) {
  if (!Array.isArray(outline) || outline.length < 4) return [];
  const ox0 = Math.min(outline[0], outline[2]);
  const oy0 = Math.min(outline[1], outline[3]);
  const ox1 = Math.max(outline[0], outline[2]);
  const oy1 = Math.max(outline[1], outline[3]);

  const horiz = side === "bottom" || side === "top";
  if (!horiz && side !== "left" && side !== "right") return [];
  const edgeVal =
    side === "bottom"
      ? oy0
      : side === "top"
        ? oy1
        : side === "left"
          ? ox0
          : ox1;
  const clipLo = horiz ? ox0 : oy0;
  const clipHi = horiz ? ox1 : oy1;

  const raw = [];
  const pushClipped = (a, b) => {
    const lo = Math.max(clipLo, Math.min(a, b));
    const hi = Math.min(clipHi, Math.max(a, b));
    if (hi - lo > eps) raw.push([lo, hi]);
  };

  if (Array.isArray(hitRects) && hitRects.length > 0) {
    for (const r of hitRects) {
      if (!Array.isArray(r) || r.length < 4) continue;
      const rx0 = Math.min(r[0], r[2]);
      const ry0 = Math.min(r[1], r[3]);
      const rx1 = Math.max(r[0], r[2]);
      const ry1 = Math.max(r[1], r[3]);
      if (horiz) {
        if (ry0 <= edgeVal + eps && ry1 >= edgeVal - eps) {
          pushClipped(rx0, rx1);
        }
      } else if (rx0 <= edgeVal + eps && rx1 >= edgeVal - eps) {
        pushClipped(ry0, ry1);
      }
    }
    return mergeIntervals(raw, eps);
  }

  if (Array.isArray(loops) && loops.length > 0) {
    // 1. Collect polygon edges lying directly on the outline edge.
    for (const ring of loops) {
      if (!ring || ring.length < 6) continue;
      const n = ring.length >> 1;
      for (let i = 0; i < n; i++) {
        const j = (i + 1) % n;
        const x0 = ring[i * 2];
        const y0 = ring[i * 2 + 1];
        const x1 = ring[j * 2];
        const y1 = ring[j * 2 + 1];
        if (horiz) {
          if (Math.abs(y0 - edgeVal) <= eps && Math.abs(y1 - edgeVal) <= eps) {
            pushClipped(x0, x1);
          }
        } else if (
          Math.abs(x0 - edgeVal) <= eps &&
          Math.abs(x1 - edgeVal) <= eps
        ) {
          pushClipped(y0, y1);
        }
      }
    }
    if (raw.length > 0) return mergeIntervals(raw, eps);

    // 2. Fallback for polygons strictly crossing the outline edge: scanline
    //    even-odd intersection along `edgeVal`.
    const crossings = [];
    for (const ring of loops) {
      if (!ring || ring.length < 6) continue;
      const n = ring.length >> 1;
      for (let i = 0; i < n; i++) {
        const j = (i + 1) % n;
        const x0 = ring[i * 2];
        const y0 = ring[i * 2 + 1];
        const x1 = ring[j * 2];
        const y1 = ring[j * 2 + 1];
        if (horiz) {
          if (y0 > edgeVal !== y1 > edgeVal) {
            crossings.push(x0 + ((edgeVal - y0) * (x1 - x0)) / (y1 - y0));
          }
        } else if (x0 > edgeVal !== x1 > edgeVal) {
          crossings.push(y0 + ((edgeVal - x0) * (y1 - y0)) / (x1 - x0));
        }
      }
    }
    crossings.sort((a, b) => a - b);
    for (let i = 0; i + 1 < crossings.length; i += 2) {
      pushClipped(crossings[i], crossings[i + 1]);
    }
    return mergeIntervals(raw, eps);
  }

  return [];
}

// Whether a Ledare layer name is currently visible in `data.layers`.
// Empty/unspecified layers default to visible.
export function isLayerVisible(data, layerName) {
  if (!layerName) return true;
  return resolveSiteLayerStyle(data, layerName).visible;
}

// Resolves a Ledare layer name to its palette layer object and fallback colors.
export function resolveSiteLayerStyle(data, layerName) {
  const layers = data?.layers || [];
  const map = data?.layerIndices;
  let idx = -1;
  if (
    layerName &&
    map &&
    Array.isArray(map[layerName]) &&
    map[layerName].length > 0
  ) {
    idx = map[layerName][0];
  }
  if (idx < 0 && layerName) {
    idx = layers.findIndex((l) => l && l.name === layerName);
  }
  const layerObj = idx >= 0 && idx < layers.length ? layers[idx] : null;
  if (layerObj) {
    return {
      index: idx,
      layer: layerObj,
      visible: Boolean(layerObj.visible),
      fill: layerObj.fill || "#3b82f6",
      frame: layerObj.frame || layerObj.fill || "#93c5fd",
    };
  }
  const fb = FALLBACK_LAYER_COLORS[layerName] || {
    fill: "#38bdf8",
    frame: "#7dd3fc",
  };
  return {
    index: -1,
    layer: null,
    visible: true,
    fill: fb.fill,
    frame: fb.frame,
  };
}
