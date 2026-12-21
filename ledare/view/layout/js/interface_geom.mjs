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

const CUT_LAYER_NAME_RE =
  /^(contact|licon|mcon|capm_via|via\d*)(\b|\s|\(|\/|$)/i;

const ADJACENT_CUT_LAYERS = {
  diff: ["contact", "licon"],
  tap: ["contact", "licon"],
  poly: ["contact", "licon"],
  li: ["contact", "licon", "mcon"],
  m1: ["contact", "licon", "mcon", "via1"],
  m2: ["via1", "via2"],
  m3: ["via2", "via3"],
  m4: ["via3", "via4", "capm_via"],
  m5: ["via4", "via5"],
  m6: ["via5"],
  capm: ["capm_via"],
  cap2m: ["capm_via"],
};

// Classifies an axis-aligned `[x0, y0, x1, y1]` candidate into:
// - `"box"` when both spans are positive (`x0 < x1 && y0 < y1`),
// - `"vertical_seam"` for a legitimate 1D vertical mating seam (`x0 === x1 && y0 < y1`),
// - `"horizontal_seam"` for a legitimate 1D horizontal mating seam (`y0 === y1 && x0 < x1`),
// - `null` for inverted, non-finite, or zero-extent degenerate boxes.
export function classifyRectOrSeam(rect) {
  if (!Array.isArray(rect) || rect.length < 4) return null;
  const [x0, y0, x1, y1] = rect;
  if (
    !Number.isFinite(x0) ||
    !Number.isFinite(y0) ||
    !Number.isFinite(x1) ||
    !Number.isFinite(y1)
  ) {
    return null;
  }
  const dx = x1 - x0;
  const dy = y1 - y0;
  if (dx < 0 || dy < 0) return null;
  if (dx > 0 && dy > 0) return "box";
  if (dx === 0 && dy > 0) return "vertical_seam";
  if (dy === 0 && dx > 0) return "horizontal_seam";
  return null;
}

export function isValidRectOrSeam(rect) {
  return classifyRectOrSeam(rect) !== null;
}

export function isMatingSeamRect(rect) {
  const kind = classifyRectOrSeam(rect);
  return kind === "vertical_seam" || kind === "horizontal_seam";
}

// Closed axis-aligned box/segment touch-or-overlap test in world units.
export function rectsTouchOrOverlap(a, b, tol = EPS) {
  if (!Array.isArray(a) || a.length < 4 || !Array.isArray(b) || b.length < 4) {
    return false;
  }
  const ax0 = Math.min(a[0], a[2]);
  const ay0 = Math.min(a[1], a[3]);
  const ax1 = Math.max(a[0], a[2]);
  const ay1 = Math.max(a[1], a[3]);
  const bx0 = Math.min(b[0], b[2]);
  const by0 = Math.min(b[1], b[3]);
  const bx1 = Math.max(b[0], b[2]);
  const by1 = Math.max(b[1], b[3]);
  return (
    ax0 <= bx1 + tol && bx0 <= ax1 + tol && ay0 <= by1 + tol && by0 <= ay1 + tol
  );
}

// Shared Canvas 2D renderer for 2D attachment pads and 1D direct mating seams
// (vertical `x0 === x1, y0 < y1` or horizontal `y0 === y1, x0 < x1`). Returns
// the drawn device-pixel bounding box and segment endpoints for obstacles/hit
// targets, or `null` when `rect` is empty/invalid.
export function drawAttachmentRectOrSeam(view, ctx, rect, opts = {}) {
  const kind = classifyRectOrSeam(rect);
  if (!kind) return null;
  const r = view.ratio || 1;
  const strokeColor = opts.strokeColor || "#f8fafc";
  const fillColor = opts.fillColor || "rgba(248, 250, 252, 0.28)";
  const haloColor = opts.haloColor || "rgba(6, 7, 9, 0.9)";
  const selected = Boolean(opts.selected);
  const minSide = opts.minSide || 4;

  const sx0 = rect[0] * view.scale + view.x;
  const sy1 = view.y - rect[1] * view.scale;
  const sx1 = rect[2] * view.scale + view.x;
  const sy0 = view.y - rect[3] * view.scale;

  if (kind === "box") {
    const w = Math.max(minSide * r, sx1 - sx0);
    const h = Math.max(minSide * r, sy1 - sy0);
    ctx.save();
    ctx.fillStyle = fillColor;
    ctx.strokeStyle = strokeColor;
    ctx.lineWidth = (selected ? 2.0 : 1.4) * r;
    ctx.fillRect(sx0, sy0, w, h);
    ctx.strokeRect(sx0, sy0, w, h);
    ctx.restore();
    return { kind, x0: sx0, y0: sy0, x1: sx0 + w, y1: sy0 + h };
  }

  // 1D vertical or horizontal direct mating seam: draw a crisp contrast-haloed
  // seam stroke with perpendicular end-caps so the exact mating span stays
  // unmistakable at any zoom level.
  const minSpan = 6 * r;
  let ax = sx0;
  let ay = sy1;
  let bx = sx1;
  let by = sy0;
  if (kind === "vertical_seam") {
    const span = Math.abs(ay - by);
    if (span < minSpan) {
      const mid = (ay + by) * 0.5;
      ay = mid + minSpan * 0.5;
      by = mid - minSpan * 0.5;
    }
  } else {
    const span = Math.abs(bx - ax);
    if (span < minSpan) {
      const mid = (ax + bx) * 0.5;
      ax = mid - minSpan * 0.5;
      bx = mid + minSpan * 0.5;
    }
  }

  const cap = (selected ? 3.5 : 3.0) * r;
  const haloW = (selected ? 5.2 : 4.2) * r;
  const strokeW = (selected ? 2.8 : 2.2) * r;

  const traceSeam = () => {
    ctx.beginPath();
    ctx.moveTo(ax, ay);
    ctx.lineTo(bx, by);
    if (kind === "vertical_seam") {
      ctx.moveTo(ax - cap, ay);
      ctx.lineTo(ax + cap, ay);
      ctx.moveTo(bx - cap, by);
      ctx.lineTo(bx + cap, by);
    } else {
      ctx.moveTo(ax, ay - cap);
      ctx.lineTo(ax, ay + cap);
      ctx.moveTo(bx, by - cap);
      ctx.lineTo(bx, by + cap);
    }
  };

  ctx.save();
  ctx.lineCap = "round";
  ctx.setLineDash([]);
  ctx.strokeStyle = haloColor;
  ctx.lineWidth = haloW;
  traceSeam();
  ctx.stroke();

  ctx.strokeStyle = strokeColor;
  ctx.lineWidth = strokeW;
  traceSeam();
  ctx.stroke();
  ctx.restore();

  return {
    kind,
    ax,
    ay,
    bx,
    by,
    x0: Math.min(ax, bx) - cap,
    y0: Math.min(ay, by) - cap,
    x1: Math.max(ax, bx) + cap,
    y1: Math.max(ay, by) + cap,
  };
}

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

// Returns all palette layer indices matching Ledare `layerName` in `data.layers`.
export function layerIndicesForName(data, layerName) {
  if (!layerName) return [];
  const layers = data?.layers || [];
  const map = data?.layerIndices;
  if (map && Array.isArray(map[layerName]) && map[layerName].length > 0) {
    return map[layerName].filter((idx) => idx >= 0 && idx < layers.length);
  }
  const out = [];
  for (let i = 0; i < layers.length; i++) {
    if (layers[i] && layers[i].name === layerName) out.push(i);
  }
  return out;
}

export function isCutLayerName(name) {
  return Boolean(name && CUT_LAYER_NAME_RE.test(String(name).trim()));
}

function isCutLayerIndex(data, layerIdx) {
  const layer = data?.layers?.[layerIdx];
  if (!layer) return false;
  if (isCutLayerName(layer.name)) return true;
  const map = data?.layerIndices;
  if (map && typeof map === "object") {
    for (const [logicalName, indices] of Object.entries(map)) {
      if (
        isCutLayerName(logicalName) &&
        Array.isArray(indices) &&
        indices.includes(layerIdx)
      ) {
        return true;
      }
    }
  }
  return false;
}

// Whether a Ledare layer name is currently visible in `data.layers`.
// Empty/unspecified layers default to visible.
export function isLayerVisible(data, layerName) {
  if (!layerName) return true;
  return resolveSiteLayerStyle(data, layerName).visible;
}

// Whether a Ledare layer name (or unmapped overlay when `layerName` is empty)
// is currently visible in Mask mode (`data.mask.layers`). When every Mask layer
// is hidden, returns `false` for every overlay.
export function isMaskLayerVisible(data, layerName) {
  const maskLayers = data?.mask?.layers;
  if (!Array.isArray(maskLayers) || maskLayers.length === 0) {
    return isLayerVisible(data, layerName);
  }
  const anyMaskVisible = maskLayers.some((ml) => Boolean(ml?.visible));
  if (!anyMaskVisible) return false;
  if (!layerName) return true;

  const paletteIndices = layerIndicesForName(data, layerName);
  const keyMap = data?.maskKeyLayers;
  const matchedMaskIndices = new Set();

  for (const pIdx of paletteIndices) {
    const pLayer = data.layers[pIdx];
    if (!pLayer) continue;
    const gdsKey = `${pLayer.layer}/${pLayer.datatype}`;
    if (keyMap && Array.isArray(keyMap[gdsKey])) {
      for (const mlIdx of keyMap[gdsKey]) {
        if (mlIdx >= 0 && mlIdx < maskLayers.length) {
          matchedMaskIndices.add(mlIdx);
        }
      }
    } else {
      for (let i = 0; i < maskLayers.length; i++) {
        const ml = maskLayers[i];
        if (
          ml &&
          ml.layer === pLayer.layer &&
          ml.datatype === pLayer.datatype
        ) {
          matchedMaskIndices.add(i);
        }
      }
    }
  }

  if (matchedMaskIndices.size > 0) {
    for (const idx of matchedMaskIndices) {
      if (maskLayers[idx]?.visible) return true;
    }
    return false;
  }

  // Fallback for synthetic fixtures whose Mask layers match by name directly.
  const lower = String(layerName).toLowerCase();
  const namedMatches = [];
  for (let i = 0; i < maskLayers.length; i++) {
    const mlName = String(maskLayers[i]?.name || "").toLowerCase();
    if (
      mlName === lower ||
      mlName.startsWith(`${lower} `) ||
      mlName.startsWith(`${lower}(`) ||
      mlName.startsWith(`${lower}.`)
    ) {
      namedMatches.push(i);
    }
  }
  if (namedMatches.length > 0) {
    return namedMatches.some((idx) => Boolean(maskLayers[idx]?.visible));
  }

  // Unmapped layers follow `maskItemVisible`: stay visible only while at least
  // one Mask layer is visible.
  return anyMaskVisible;
}

function rectsMatchApprox(a, b, tol = 1.5) {
  if (!Array.isArray(a) || a.length < 4 || !Array.isArray(b) || b.length < 4) {
    return false;
  }
  const ax0 = Math.min(a[0], a[2]);
  const ay0 = Math.min(a[1], a[3]);
  const ax1 = Math.max(a[0], a[2]);
  const ay1 = Math.max(a[1], a[3]);
  const bx0 = Math.min(b[0], b[2]);
  const by0 = Math.min(b[1], b[3]);
  const bx1 = Math.max(b[0], b[2]);
  const by1 = Math.max(b[1], b[3]);
  return (
    Math.abs(ax0 - bx0) <= tol &&
    Math.abs(ay0 - by0) <= tol &&
    Math.abs(ax1 - bx1) <= tol &&
    Math.abs(ay1 - by1) <= tol
  );
}

function rectEnclosedIn(inner, outer, tol = 1.5) {
  const ix0 = Math.min(inner[0], inner[2]);
  const iy0 = Math.min(inner[1], inner[3]);
  const ix1 = Math.max(inner[0], inner[2]);
  const iy1 = Math.max(inner[1], inner[3]);
  const ox0 = Math.min(outer[0], outer[2]);
  const oy0 = Math.min(outer[1], outer[3]);
  const ox1 = Math.max(outer[0], outer[2]);
  const oy1 = Math.max(outer[1], outer[3]);
  return (
    ix0 >= ox0 - tol && iy0 >= oy0 - tol && ix1 <= ox1 + tol && iy1 <= oy1 + tol
  );
}

// The layer that the scene names for a single via cut of an attachment:
// `att.cutLayers[cutIndex]`, beside `att.cutRects`, or `att.cutLayer` for all
// of its cuts. None where the scene names neither.
function attachmentCutLayerName(att, cutIndex) {
  const named = Array.isArray(att?.cutLayers) ? att.cutLayers[cutIndex] : null;
  return named || att?.cutLayer || "";
}

// Guesses the palette layer index/indices of a single via cut of an
// attachment that names no layer for it:
// 1. Exact lowered cut shape lookup in `data.morph` / `data.pPolys`;
// 2. Present adjacent cut layers for `att.layer` (e.g. `m3` -> `via2`/`via3`).
function guessAttachmentCutLayerIndices(data, att, cutRect) {
  if (Array.isArray(cutRect) && cutRect.length >= 4) {
    const matched = [];
    for (const m of data?.morph || []) {
      if (!isCutLayerIndex(data, m.layer)) continue;
      if (rectsMatchApprox(m.p, cutRect)) {
        if (!matched.includes(m.layer)) matched.push(m.layer);
      }
    }
    if (matched.length > 0) return matched;

    for (const item of data?.pPolys || []) {
      if (!isCutLayerIndex(data, item.layer)) continue;
      for (const ring of item.loops || []) {
        const b = loopsWorldBounds([ring]);
        if (b && (rectsMatchApprox(b, cutRect) || rectEnclosedIn(cutRect, b))) {
          if (!matched.includes(item.layer)) matched.push(item.layer);
          break;
        }
      }
    }
    if (matched.length > 0) return matched;
  }

  const metal = String(att?.layer || "").toLowerCase();
  const candidates = ADJACENT_CUT_LAYERS[metal] || [];
  const present = [];
  for (const cname of candidates) {
    for (const idx of layerIndicesForName(data, cname)) {
      if (!present.includes(idx)) present.push(idx);
    }
  }
  return present;
}

// Whether an individual attachment via cut (`cutRect` at `cutIndex`) is visible
// under the active `data.layers` toggles. The layer that the scene names for
// the cut decides alone: a stacked via has cuts of other layers at the same
// place, which say nothing of this one. A cut with no named layer goes by
// the cut shapes at its place.
export function isAttachmentCutVisible(data, att, cutRect, cutIndex = 0) {
  const named = attachmentCutLayerName(att, cutIndex);
  if (named) return isLayerVisible(data, named);
  const indices = guessAttachmentCutLayerIndices(data, att, cutRect);
  if (indices.length > 0) {
    return indices.some((idx) => Boolean(data?.layers?.[idx]?.visible));
  }
  return isLayerVisible(data, att?.layer || "");
}

// Whether any via cut on `att` is visible (used for Logical cut-dot indicators).
export function anyAttachmentCutVisible(data, att) {
  const cuts = att?.cutRects || [];
  if (cuts.length > 0) {
    return cuts.some((cr, ci) => isAttachmentCutVisible(data, att, cr, ci));
  }
  return isAttachmentCutVisible(data, att, null, 0);
}

// The usual names of a stack's layers, bottom to top: the order of layers that
// the view's palette does not hold.
const FALLBACK_STACK_ORDER = [
  "diff",
  "tap",
  "poly",
  "li",
  "m1",
  "m2",
  "m3",
  "m4",
  "m5",
  "m6",
  "capm",
];

// A layer's place in the metal stack, bottom to top, by which metal is drawn
// so that a higher layer's lies over a lower's whatever the order in which
// its ports are declared. It is the layer's index in the view's layers, which
// are in the stack's order; a layer that the palette does not hold stands
// above them all, in the order of the usual names, an unknown name last.
export function layerStackRank(data, layerName) {
  const indices = layerIndicesForName(data, layerName);
  if (indices.length > 0) return indices[0];
  const base = (data?.layers || []).length;
  const at = FALLBACK_STACK_ORDER.indexOf(String(layerName || ""));
  return base + (at >= 0 ? at : FALLBACK_STACK_ORDER.length);
}

// `items` from the stack's bottom to its top, each on the layer that
// `layerOf` names, those of one layer in the order given.
export function inLayerStackOrder(data, items, layerOf) {
  return items
    .map((item, at) => ({
      item,
      at,
      rank: layerStackRank(data, layerOf(item)),
    }))
    .sort((a, b) => a.rank - b.rank || a.at - b.at)
    .map((entry) => entry.item);
}

// Resolves a Ledare layer name to its palette layer object and fallback colors.
export function resolveSiteLayerStyle(data, layerName) {
  const layers = data?.layers || [];
  const indices = layerIndicesForName(data, layerName);
  const idx = indices.length > 0 ? indices[0] : -1;
  const layerObj = idx >= 0 && idx < layers.length ? layers[idx] : null;
  if (layerObj) {
    return {
      index: idx,
      layer: layerObj,
      visible: indices.some((i) => Boolean(layers[i]?.visible)),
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
