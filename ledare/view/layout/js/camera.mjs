// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The modes' frames and scenes, viewport camera, fit metrics, the morph between
// the Logical frame and the physical one, scroller synchronization, and
// zoom/pinch/pan transforms.

import {
  COL_COS,
  MAX_SCROLL,
  MAX_ZOOM_MULT,
  MONO,
  lerp,
} from "./constants.mjs";
import { spreadPositions } from "./labels.mjs";

// The view's modes, in the order of their buttons and of their keys.
export const MODE_ORDER = ["logical", "prop", "mask", "interface"];

// What a switch of mode needs to know of each mode: the frame its scene
// stands in, and how the scene is drawn. A `"routing"` scene is drawn at any
// `modeT` between the Logical frame (0) and the physical one (1). A
// `"snapshot"` scene is drawn at rest alone, at `modeT = 1`.
const MODE_SPEC = {
  logical: { frame: "logical", renderer: "routing" },
  prop: { frame: "physical", renderer: "routing" },
  mask: { frame: "physical", renderer: "snapshot" },
  interface: { frame: "physical", renderer: "snapshot" },
};

// Whether the view has the data that `mode` draws.
export function modeAvailable(view, mode) {
  const d = view.data;
  if (mode === "logical") return Boolean(d.hasLogical);
  if (mode === "prop") return Boolean(d.hasProp);
  if (mode === "mask") return Boolean(d.mask);
  if (mode === "interface") return Boolean(d.hasInterface);
  return false;
}

// Whether Interface mode shares the physical nanometre frame, extent and
// margins of Proportional and Mask: it does wherever the view has either of
// them, so that switching among the three keeps the scale and the position.
// An Interface-only view frames its interface alone.
export function interfaceSharesPhysicalFrame(view) {
  const d = view.data;
  return Boolean(d.hasProp || d.mask);
}

// The frame that `mode`'s scene stands in: `"logical"`, `"physical"`, or
// `"own"` for an Interface that frames itself alone, which no other mode's
// camera carries into.
export function modeFrame(view, mode) {
  if (mode === "interface" && !interfaceSharesPhysicalFrame(view)) return "own";
  return MODE_SPEC[mode].frame;
}

// The `modeT` at which `mode` rests.
export function modeRestT(mode) {
  return MODE_SPEC[mode].frame === "logical" ? 0 : 1;
}

export function isSnapshotMode(mode) {
  return MODE_SPEC[mode].renderer === "snapshot";
}

// Whether the view is drawing its mode's own snapshot scene: Mask or
// Interface at rest. A morph to or from Logical draws the routing scene
// between its ends, whichever mode it leaves or arrives in.
export function showsSnapshotScene(view) {
  return isSnapshotMode(view.mode) && !view.animating;
}

export function showsInterfaceScene(view) {
  return view.mode === "interface" && showsSnapshotScene(view);
}

export function showsMaskScene(view) {
  return view.mode === "mask" && showsSnapshotScene(view);
}

// The routing scene stands at the morph's Logical end, or at its physical
// end: geometry given in one frame alone is drawn only at that frame's end,
// as the frames between hold neither's coordinates.
export function atLogicalEnd(view) {
  return view.modeT <= 1e-9;
}

export function atPhysicalEnd(view) {
  return view.modeT >= 1 - 1e-9;
}

export function marginBox(view) {
  const r = view.ratio;
  const d = view.data;
  if (view.mode === "interface" && !interfaceSharesPhysicalFrame(view)) {
    const m = 28 * r;
    return { left: m, right: m, top: m, bottom: m };
  }
  if (!d.hasLogical && !d.hasProp) {
    // Room for an interface's outward marks and badges; a bare mask has none.
    const m = (d.hasInterface ? 28 : 10) * r;
    return { left: m, right: m, top: m, bottom: m };
  }
  const cw = view.canvas.width / r;
  const ch = view.canvas.height / r;
  const hasCols = d.colHeaders.length > 0;
  const hasLeftTracks = d.trackHeaders.some((tr) => tr.margin);
  const hasRightRows = d.rowHeaders.length > 0;
  const hasFrameCaps = d.frames.length > 1;
  const topCss = hasCols
    ? d.colHeaders.length <= 5
      ? 46
      : Math.min(112, Math.max(86, ch * 0.23))
    : 18;
  const leftCss = hasLeftTracks
    ? cw < 520
      ? Math.max(46, Math.min(78, cw * 0.17))
      : Math.min(132, Math.max(80, cw * 0.16))
    : 18;
  const rightCss = hasRightRows
    ? cw < 520
      ? Math.max(52, Math.min(82, cw * 0.19))
      : Math.min(118, Math.max(82, cw * 0.15))
    : 18;
  const bottomCss = hasFrameCaps ? 30 : 18;
  return {
    left: leftCss * r,
    right: rightCss * r,
    top: topCss * r,
    bottom: bottomCss * r,
  };
}

// World-relative spread X positions and horizontal label extent for the top
// column header strip. Independent of `view.x` and `view.y` so `panBounds`
// and `drawRails` agree cleanly with no feedback or jumps.
export function columnLayout(view) {
  const d = view.data;
  if (showsSnapshotScene(view) || d.colHeaders.length === 0) {
    return null;
  }
  const t = view.modeT;
  const r = view.ratio;
  const angled = d.colHeaders.length > 5;
  const cb = currentCellBox(view);
  const cellLeftRel = cb[0] * view.scale;
  const cellRightRel = cb[2] * view.scale;
  const rawRelXs = d.colHeaders.map((c) => lerp(c.lx, c.px, t) * view.scale);
  const ctx = view.context;
  ctx.save();
  ctx.font = `500 ${9.5 * r}px ${MONO}`;
  const textWs = new Array(d.colHeaders.length);
  let maxHorizW = 48 * r;
  for (let i = 0; i < d.colHeaders.length; i++) {
    const c = d.colHeaders[i];
    const txt = c.pin ? `${c.name} · pin` : c.name;
    const tw = ctx.measureText(txt).width;
    textWs[i] = tw;
    if (!angled) {
      maxHorizW = Math.max(maxHorizW, tw + 18 * r);
    }
  }
  ctx.restore();
  const minPitch = angled ? 15 * r : maxHorizW;
  let lo = cellLeftRel - 6 * r;
  let hi = cellRightRel + 6 * r;
  const need = (d.colHeaders.length - 1) * minPitch;
  if (need > hi - lo) {
    const mid = (lo + hi) * 0.5;
    lo = mid - need * 0.5;
    hi = mid + need * 0.5;
  }
  const spreadRelXs = spreadPositions(rawRelXs, minPitch, lo, hi);
  let minHeaderRel = Infinity;
  let maxHeaderRel = -Infinity;
  for (let i = 0; i < d.colHeaders.length; i++) {
    const sx = spreadRelXs[i];
    const tw = textWs[i];
    const leftEdge = angled ? sx - 8 * r : sx - tw * 0.5 - 6 * r;
    const rightEdge = angled
      ? sx + tw * COL_COS + 10 * r
      : sx + tw * 0.5 + 6 * r;
    if (leftEdge < minHeaderRel) minHeaderRel = leftEdge;
    if (rightEdge > maxHeaderRel) maxHeaderRel = rightEdge;
  }
  return {
    angled,
    rawRelXs,
    spreadRelXs,
    textWs,
    minHeaderRel,
    maxHeaderRel,
  };
}

// The interface's own bounds `[x0, y0, x1, y1]` in nanometres: its outline,
// sites and landmarks. None where it draws no geometry.
function interfaceBounds(view) {
  const iface = view.data.interface;
  if (!iface || iface.declarationOnly || !iface.hasGeometry) return null;
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  const includeRect = (b) => {
    if (!Array.isArray(b) || b.length < 4) return;
    const rx0 = Math.min(b[0], b[2]);
    const ry0 = Math.min(b[1], b[3]);
    const rx1 = Math.max(b[0], b[2]);
    const ry1 = Math.max(b[1], b[3]);
    if (
      !Number.isFinite(rx0) ||
      !Number.isFinite(ry0) ||
      !Number.isFinite(rx1) ||
      !Number.isFinite(ry1)
    ) {
      return;
    }
    if (rx0 < x0) x0 = rx0;
    if (ry0 < y0) y0 = ry0;
    if (rx1 > x1) x1 = rx1;
    if (ry1 > y1) y1 = ry1;
  };
  if (iface.outline) includeRect(iface.outline);
  for (const p of iface.ports || []) {
    for (const s of p.sites || []) {
      if (s.bounds) includeRect(s.bounds);
    }
  }
  for (const lm of iface.landmarks || []) {
    if (lm.line) includeRect(lm.line);
  }
  if (!Number.isFinite(x0) || !Number.isFinite(y0)) return null;
  return [x0, y0, x1, y1];
}

// Shared physical world extent `[x0, y0, x1, y1]` for Proportional, Mask and
// Interface modes so all three share the exact same Fit scale, position, and
// zoom bounds. It holds the interface's geometry too, which lies inside the
// cell in the ordinary case and then changes nothing.
export function physicalExtent(view) {
  const p = view.data.pExtent;
  let ext = p;
  if (view.data.mask) {
    const m = view.data.mask;
    const s = m.unit / view.data.unit;
    const e = m.extent || [0, 0, 0, 0];
    ext = view.data.hasProp
      ? [
          Math.min(p[0], e[0] * s),
          Math.min(p[1], e[1] * s),
          Math.max(p[2], e[2] * s),
          Math.max(p[3], e[3] * s),
        ]
      : [e[0] * s, e[1] * s, e[2] * s, e[3] * s];
  }
  if (!interfaceSharesPhysicalFrame(view)) return ext;
  const b = interfaceBounds(view);
  if (!b) return ext;
  return [
    Math.min(ext[0], b[0]),
    Math.min(ext[1], b[1]),
    Math.max(ext[2], b[2]),
    Math.max(ext[3], b[3]),
  ];
}

// World extent `[x0, y0, x1, y1]` of an Interface-only view (outline + sites +
// landmarks + abutting edges, padded for outward continuation arrows & badges).
export function interfaceExtent(view) {
  const b = interfaceBounds(view);
  if (!b) return [-100, -100, 100, 100];
  const padX = Math.max((b[2] - b[0]) * 0.1, 160);
  const padY = Math.max((b[3] - b[1]) * 0.1, 160);
  return [b[0] - padX, b[1] - padY, b[2] + padX, b[3] + padY];
}

// Current scene extent `[x0, y0, x1, y1]` in active world coordinates.
export function currentExtent(view) {
  if (view.mode === "interface" && !interfaceSharesPhysicalFrame(view)) {
    return interfaceExtent(view);
  }
  const P = physicalExtent(view);
  const L = view.data.lExtent;
  const t = view.modeT;
  if (t <= 0) return L;
  if (t >= 1) return P;
  return [
    lerp(L[0], P[0], t),
    lerp(L[1], P[1], t),
    lerp(L[2], P[2], t),
    lerp(L[3], P[3], t),
  ];
}

export function currentCellBox(view) {
  if (showsInterfaceScene(view)) {
    return view.data.interface?.outline || [-100, -100, 100, 100];
  }
  const L = view.data.cellL;
  const P = view.data.cellP;
  const t = view.modeT;
  if (t <= 0) return L;
  if (t >= 1) return P;
  return [
    lerp(L[0], P[0], t),
    lerp(L[1], P[1], t),
    lerp(L[2], P[2], t),
    lerp(L[3], P[3], t),
  ];
}

export function fitMetrics(view) {
  const { canvas } = view;
  const m = marginBox(view);
  const [x0, y0, x1, y1] = currentExtent(view);
  const w = Math.max(x1 - x0, 1);
  const h = Math.max(y1 - y0, 1);
  const availW = Math.max(24, canvas.width - m.left - m.right);
  const availH = Math.max(24, canvas.height - m.top - m.bottom);
  const scale = Math.max(Math.min(availW / w, availH / h), Number.MIN_VALUE);
  return {
    scale,
    x: m.left + availW / 2 - ((x0 + x1) / 2) * scale,
    y: m.top + availH / 2 + ((y0 + y1) / 2) * scale,
  };
}

// Ratio `fitScale(Logical) / fitScale(Proportional)` used to reparameterize
// `modeT` so screen-space visual progress `w ∈ [0, 1]` eases symmetrically in
// both Logical -> Proportional and Proportional -> Logical directions despite
// the large coordinate scale ratio between logical units and nanometers.
export function morphScaleRatio(view) {
  const m = marginBox(view);
  const availW = Math.max(24, view.canvas.width - m.left - m.right);
  const availH = Math.max(24, view.canvas.height - m.top - m.bottom);
  const L = view.data.lExtent;
  const P = physicalExtent(view);
  const sL = Math.min(
    availW / Math.max(L[2] - L[0], 1),
    availH / Math.max(L[3] - L[1], 1),
  );
  const sP = Math.min(
    availW / Math.max(P[2] - P[0], 1),
    availH / Math.max(P[3] - P[1], 1),
  );
  if (!(sL > 0 && sP > 0)) return 1;
  return Math.max(1e-3, sL / sP);
}

export function modeTFromVisual(view, w) {
  if (w <= 0) return 0;
  if (w >= 1) return 1;
  const ratio = morphScaleRatio(view);
  return w / (ratio * (1 - w) + w);
}

export function visualFromModeT(view, t) {
  if (t <= 0) return 0;
  if (t >= 1) return 1;
  const ratio = morphScaleRatio(view);
  return (ratio * t) / (1 - t + ratio * t);
}

// The scale that the physical frame zooms to at most: a hundred device
// pixels to a database unit. Mask, Proportional and Interface stand in that
// frame and share the limit, so a switch among them keeps the zoom.
export function maxPhysicalScale(view) {
  const mask = view.data.mask;
  const scaleToWorld = mask ? mask.unit / view.data.unit : 1;
  return (100 * view.ratio) / Math.max(scaleToWorld, Number.MIN_VALUE);
}

export function maxScaleFor(view) {
  const { canvas } = view;
  const m = marginBox(view);
  const [x0, y0, x1, y1] = currentExtent(view);
  const spanX = Math.max(x1 - x0, 1);
  const spanY = Math.max(y1 - y0, 1);
  const boxW = Math.max(24, canvas.width - m.left - m.right);
  const boxH = Math.max(24, canvas.height - m.top - m.bottom);
  const scrollRoom = (MAX_SCROLL - 1) * view.ratio;
  const byScroll = Math.min(
    (boxW + scrollRoom) / spanX,
    (boxH + scrollRoom) / spanY,
  );
  // The Logical frame, and an Interface that frames itself alone, zoom to a
  // multiple of their fit. A morph passes from one frame's limit to the
  // other's by its `modeT`, so that neither end clamps the zoom at a step.
  const byMult = view.fitScale * MAX_ZOOM_MULT;
  let limit = byMult;
  if (modeFrame(view, view.mode) !== "own") {
    const physical = maxPhysicalScale(view);
    const t = showsSnapshotScene(view) ? 1 : view.modeT;
    if (t >= 1) limit = physical;
    else if (t > 0) limit = byMult * (physical / byMult) ** t;
  }
  return Math.max(view.fitScale, Math.min(limit, byScroll));
}

export function panBounds(view) {
  const { canvas } = view;
  const m = marginBox(view);
  const [x0, y0, x1, y1] = currentExtent(view);
  const w = (x1 - x0) * view.scale;
  const h = (y1 - y0) * view.scale;
  const boxW = Math.max(24, canvas.width - m.left - m.right);
  const boxH = Math.max(24, canvas.height - m.top - m.bottom);
  let minX;
  let maxX;
  if (w <= boxW + 1e-6) {
    minX = maxX = m.left + boxW / 2 - ((x0 + x1) / 2) * view.scale;
  } else {
    minX = canvas.width - m.right - x1 * view.scale;
    maxX = m.left - x0 * view.scale;
  }
  let minY;
  let maxY;
  if (h <= boxH + 1e-6) {
    minY = maxY = m.top + boxH / 2 + ((y0 + y1) / 2) * view.scale;
  } else {
    minY = canvas.height - m.bottom + y0 * view.scale;
    maxY = m.top + y1 * view.scale;
  }
  const colLay = columnLayout(view);
  if (colLay) {
    const pad = 8 * view.ratio;
    if (maxX + colLay.minHeaderRel < pad) {
      maxX = pad - colLay.minHeaderRel;
    }
    if (minX + colLay.maxHeaderRel > canvas.width - pad) {
      minX = canvas.width - pad - colLay.maxHeaderRel;
    }
  }
  // While carrying camera coordinates across a zoomed Proportional <-> Mask
  // toggle, expand panBounds just enough to hold the carried origin so the
  // diagram never jumps vertically or horizontally at margins.
  if (view.carryBounds && !view.fitted) {
    const cb = view.carryBounds;
    if (cb.minX < minX) minX = cb.minX;
    if (cb.maxX > maxX) maxX = cb.maxX;
    if (cb.minY < minY) minY = cb.minY;
    if (cb.maxY > maxY) maxY = cb.maxY;
  }
  return {
    minX,
    maxX,
    rangeX: maxX - minX,
    minY,
    maxY,
    rangeY: maxY - minY,
  };
}

export function relaxCarryBounds(view) {
  if (!view.carryBounds) return;
  const saved = view.carryBounds;
  view.carryBounds = null;
  const native = panBounds(view);
  const next = {
    minX: Math.min(native.minX, Math.max(saved.minX, view.x)),
    maxX: Math.max(native.maxX, Math.min(saved.maxX, view.x)),
    minY: Math.min(native.minY, Math.max(saved.minY, view.y)),
    maxY: Math.max(native.maxY, Math.min(saved.maxY, view.y)),
  };
  if (
    next.minX >= native.minX - 0.5 &&
    next.maxX <= native.maxX + 0.5 &&
    next.minY >= native.minY - 0.5 &&
    next.maxY <= native.maxY + 0.5
  ) {
    view.carryBounds = null;
  } else {
    view.carryBounds = next;
  }
}

export function clamp(view, x, y) {
  const b = panBounds(view);
  return [
    Math.min(b.maxX, Math.max(b.minX, x)),
    Math.min(b.maxY, Math.max(b.minY, y)),
  ];
}

export function canPan(view) {
  const b = panBounds(view);
  return b.rangeX > 0 || b.rangeY > 0;
}

export function syncControls(view) {
  const declOnly = Boolean(
    view.mode === "interface" &&
    view.data.interface &&
    (view.data.interface.declarationOnly || !view.data.interface.hasGeometry),
  );
  const maxS = maxScaleFor(view);
  const atFit = declOnly || view.fitted || view.scale <= view.fitScale * 1.001;
  const atMax = declOnly || view.scale >= maxS / 1.001;
  const active = view.sr ? view.sr.activeElement : null;
  const focusedZoom =
    active &&
    (active === view.zoomOut ||
      active === view.fitBtn ||
      active === view.zoomIn)
      ? active
      : null;
  if (view.zoomOut) view.zoomOut.disabled = atFit;
  if (view.fitBtn) view.fitBtn.disabled = atFit;
  if (view.zoomIn) view.zoomIn.disabled = atMax;
  // When Fit (`0`) or a zoom button disables the control that currently holds
  // focus, move focus to an enabled sibling (or `.shell`) instead of dropping
  // it to `document.body`.
  if (focusedZoom && focusedZoom.disabled) {
    const fallback =
      (view.zoomIn && !view.zoomIn.disabled && view.zoomIn) ||
      (view.zoomOut && !view.zoomOut.disabled && view.zoomOut) ||
      (view.fitBtn && !view.fitBtn.disabled && view.fitBtn) ||
      view.shell;
    if (fallback && typeof fallback.focus === "function") {
      try {
        fallback.focus({ preventScroll: true });
      } catch {
        fallback.focus();
      }
    }
  }
  if (view.legend) {
    // Preserve legend layout height across mode switches so toggling
    // Proportional <-> Mask never resizes the canvas or shifts the diagram.
    view.legend.style.visibility = view.mode === "mask" ? "hidden" : "";
    view.legend.setAttribute(
      "aria-hidden",
      view.mode === "mask" ? "true" : "false",
    );
  }
  if (!view.dragging) {
    const cursor = view.hoverHit ? "pointer" : canPan(view) ? "" : "default";
    if (view.scroller) view.scroller.style.cursor = cursor;
    view.canvas.style.cursor = cursor;
  }
}

export function syncScroller(view) {
  const { scroller, spacer, canvas } = view;
  if (!scroller || !spacer) return;
  const b = panBounds(view);
  const viewW = canvas.width / view.ratio;
  const viewH = canvas.height / view.ratio;
  const targetMaxX =
    b.rangeX > 0 ? Math.min(MAX_SCROLL, Math.ceil(b.rangeX / view.ratio)) : 0;
  const targetMaxY =
    b.rangeY > 0 ? Math.min(MAX_SCROLL, Math.ceil(b.rangeY / view.ratio)) : 0;
  if (targetMaxX === 0 && targetMaxY === 0) {
    spacer.style.width = "0px";
    spacer.style.height = "0px";
  } else {
    spacer.style.width = `${targetMaxX > 0 ? viewW + targetMaxX : 1}px`;
    spacer.style.height = `${targetMaxY > 0 ? viewH + targetMaxY : 1}px`;
  }
  const maxScrollX =
    targetMaxX > 0
      ? scroller.scrollWidth > scroller.clientWidth
        ? scroller.scrollWidth - scroller.clientWidth
        : targetMaxX
      : 0;
  const maxScrollY =
    targetMaxY > 0
      ? scroller.scrollHeight > scroller.clientHeight
        ? scroller.scrollHeight - scroller.clientHeight
        : targetMaxY
      : 0;
  view.scrollMaxX = maxScrollX;
  view.scrollMaxY = maxScrollY;
  scroller.scrollLeft =
    maxScrollX > 0 ? ((b.maxX - view.x) / b.rangeX) * maxScrollX : 0;
  scroller.scrollTop =
    maxScrollY > 0 ? ((b.maxY - view.y) / b.rangeY) * maxScrollY : 0;
  view.syncedLeft = scroller.scrollLeft;
  view.syncedTop = scroller.scrollTop;
}

export function viewportAnchor(view) {
  const m = marginBox(view);
  const availW = Math.max(24, view.canvas.width - m.left - m.right);
  const availH = Math.max(24, view.canvas.height - m.top - m.bottom);
  return [m.left + availW * 0.5, m.top + availH * 0.5];
}

export function captureCamera(view) {
  if (view.fitted) {
    return { fitted: true };
  }
  const fitted = fitMetrics(view);
  const ext = currentExtent(view);
  const w = Math.max(ext[2] - ext[0], 1);
  const h = Math.max(ext[3] - ext[1], 1);
  const [cx, cy] = viewportAnchor(view);
  const [wx, wy] = deviceToWorld(view, cx, cy);
  return {
    fitted: false,
    zoomRatio: Math.max(1, view.scale / fitted.scale),
    u: (wx - ext[0]) / w,
    v: (wy - ext[1]) / h,
  };
}

export function syncAnimCam(view) {
  if (view.animating) {
    view.animCam = captureCamera(view);
  }
}

export function applyFit(view) {
  if (view.destroyed) return false;
  view.carryBounds = null;
  view.pendingReveal = null;
  const fitted = fitMetrics(view);
  const changed =
    !view.fitted ||
    view.scale !== fitted.scale ||
    view.x !== fitted.x ||
    view.y !== fitted.y ||
    view.stippleX !== fitted.x ||
    view.stippleY !== fitted.y;
  view.scale = fitted.scale;
  view.fitScale = fitted.scale;
  view.x = fitted.x;
  view.y = fitted.y;
  view.stippleX = fitted.x;
  view.stippleY = fitted.y;
  view.fitted = true;
  syncAnimCam(view);
  syncScroller(view);
  syncControls(view);
  refreshReadout(view);
  return changed;
}

// The camera that `cam` gives at the view's current `modeT`: the fit, or
// `cam`'s zoom about its normalized centre, clamped to the pan bounds. Sets
// `view.scale` and `view.fitScale` to reach the bounds, as its callers do.
function resolveCamera(view, cam) {
  const fitted = fitMetrics(view);
  if (!cam || cam.fitted || cam.zoomRatio <= 1.001) {
    return { fitted: true, scale: fitted.scale, x: fitted.x, y: fitted.y };
  }
  view.fitScale = fitted.scale;
  const scale = Math.min(
    maxScaleFor(view),
    Math.max(fitted.scale, fitted.scale * cam.zoomRatio),
  );
  view.scale = scale;
  view.fitted = false;
  const ext = currentExtent(view);
  const w = Math.max(ext[2] - ext[0], 1);
  const h = Math.max(ext[3] - ext[1], 1);
  const [cx, cy] = viewportAnchor(view);
  const wx = ext[0] + cam.u * w;
  const wy = ext[1] + cam.v * h;
  const [x, y] = clamp(view, cx - wx * scale, cy + wy * scale);
  return { fitted: false, scale, x, y };
}

export function applyCamera(view, cam) {
  if (!cam || cam.fitted || cam.zoomRatio <= 1.001) {
    return applyFit(view);
  }
  view.carryBounds = null;
  view.pendingReveal = null;
  const next = resolveCamera(view, cam);
  view.scale = next.scale;
  view.fitted = false;
  view.x = next.x;
  view.y = next.y;
  syncScroller(view);
  syncControls(view);
  refreshReadout(view);
  return true;
}

// The camera `{ scale, x, y }` that `applyCamera(view, cam)` gives at
// `modeT = t`, leaving the view as it was: where a morph starts or ends.
export function cameraAt(view, cam, t) {
  const saved = {
    modeT: view.modeT,
    scale: view.scale,
    fitScale: view.fitScale,
    fitted: view.fitted,
    carryBounds: view.carryBounds,
  };
  view.modeT = t;
  view.carryBounds = null;
  try {
    const next = resolveCamera(view, cam);
    return { scale: next.scale, x: next.x, y: next.y };
  } finally {
    view.modeT = saved.modeT;
    view.scale = saved.scale;
    view.fitScale = saved.fitScale;
    view.fitted = saved.fitted;
    view.carryBounds = saved.carryBounds;
  }
}

// Runs `fn` with the view's camera and morph position set to `state`
// (`{ modeT, scale, x, y }`), then puts them back: for laying a scene out as
// it stands at a morph's end without drawing it.
export function withCamera(view, state, fn) {
  const saved = {
    modeT: view.modeT,
    scale: view.scale,
    x: view.x,
    y: view.y,
  };
  view.modeT = state.modeT;
  view.scale = state.scale;
  view.x = state.x;
  view.y = state.y;
  try {
    return fn();
  } finally {
    view.modeT = saved.modeT;
    view.scale = saved.scale;
    view.x = saved.x;
    view.y = saved.y;
  }
}

export function zoom(view, factor, px, py) {
  if (!(factor > 0)) return false;
  view.carryBounds = null;
  view.pendingReveal = null;
  const maxS = maxScaleFor(view);
  const raw = view.scale * factor;
  let target = Number.isFinite(raw)
    ? Math.min(maxS, Math.max(view.fitScale, raw))
    : maxS;
  if (factor < 1 && target <= view.fitScale * 1.001) {
    return applyFit(view);
  }
  if (factor > 1 && target >= maxS / 1.001) {
    target = maxS;
  }
  const actual = target / view.scale;
  if (Math.abs(actual - 1) <= 1e-9) return false;
  const nx = px - (px - view.x) * actual;
  const ny = py - (py - view.y) * actual;
  view.scale = target;
  view.fitted = false;
  [view.x, view.y] = clamp(view, nx, ny);
  syncAnimCam(view);
  syncScroller(view);
  syncControls(view);
  refreshReadout(view);
  return true;
}

export function pinchTransform(view, factor, prevX, prevY, curX, curY) {
  if (!(factor > 0)) return false;
  view.carryBounds = null;
  view.pendingReveal = null;
  const maxS = maxScaleFor(view);
  const raw = view.scale * factor;
  let target = Number.isFinite(raw)
    ? Math.min(maxS, Math.max(view.fitScale, raw))
    : maxS;
  if (factor < 1 && target <= view.fitScale * 1.001) {
    return applyFit(view);
  }
  if (factor > 1 && target >= maxS / 1.001) {
    target = maxS;
  }
  const actual = target / view.scale;
  const zoomOnlyX = prevX - (prevX - view.x) * actual;
  const zoomOnlyY = prevY - (prevY - view.y) * actual;
  const nx = curX - (prevX - view.x) * actual;
  const ny = curY - (prevY - view.y) * actual;
  const prevScale = view.scale;
  const prevViewX = view.x;
  const prevViewY = view.y;
  view.scale = target;
  const [cx, cy] = clamp(view, nx, ny);
  if (
    Math.abs(actual - 1) <= 1e-9 &&
    Math.abs(cx - prevViewX) <= 1e-6 &&
    Math.abs(cy - prevViewY) <= 1e-6
  ) {
    view.scale = prevScale;
    return false;
  }
  const [zx, zy] =
    curX === prevX && curY === prevY
      ? [cx, cy]
      : clamp(view, zoomOnlyX, zoomOnlyY);
  view.x = cx;
  view.y = cy;
  view.stippleX += cx - zx;
  view.stippleY += cy - zy;
  view.fitted = false;
  syncAnimCam(view);
  syncScroller(view);
  syncControls(view);
  refreshReadout(view);
  return true;
}

// Pans and zooms the viewport to show `box` (`[x0, y0, x1, y1]` in current
// world coordinates) with breathing room around it and a minimum extent so a
// single point or tiny cut never zooms past its surrounding context.
export function reveal(view, box) {
  if (view.destroyed || !Array.isArray(box) || box.length < 4) return false;
  const bx0 = Math.min(box[0], box[2]);
  const by0 = Math.min(box[1], box[3]);
  const bx1 = Math.max(box[0], box[2]);
  const by1 = Math.max(box[1], box[3]);
  if (
    !Number.isFinite(bx0) ||
    !Number.isFinite(by0) ||
    !Number.isFinite(bx1) ||
    !Number.isFinite(by1)
  ) {
    return false;
  }
  view.carryBounds = null;
  view.pendingReveal = null;
  const fitted = fitMetrics(view);
  view.fitScale = fitted.scale;
  const m = marginBox(view);
  const availW = Math.max(24, view.canvas.width - m.left - m.right);
  const availH = Math.max(24, view.canvas.height - m.top - m.bottom);
  // Minimum 2 µm window (2000 nm in physical modes) before padding so a point
  // or single cut still shows surrounding devices and routing.
  const minSpan =
    view.mode === "mask" || view.mode === "interface" || view.modeT >= 0.5
      ? 2 / (view.data.unit || 1e-3)
      : 24;
  const padFactor = 1.5;
  const spanW = Math.max(bx1 - bx0, minSpan) * padFactor;
  const spanH = Math.max(by1 - by0, minSpan) * padFactor;
  const desiredScale = Math.min(availW / spanW, availH / spanH);
  if (!Number.isFinite(desiredScale) || desiredScale <= fitted.scale * 1.001) {
    return applyFit(view);
  }
  const maxS = maxScaleFor(view);
  const scale = Math.min(maxS, Math.max(fitted.scale, desiredScale));
  const cxWorld = (bx0 + bx1) * 0.5;
  const cyWorld = (by0 + by1) * 0.5;
  const [ax, ay] = viewportAnchor(view);
  const prevFitted = view.fitted;
  const prevScale = view.scale;
  const prevX = view.x;
  const prevY = view.y;
  view.scale = scale;
  view.fitted = false;
  const desiredX = ax - cxWorld * scale;
  const desiredY = ay + cyWorld * scale;
  const native = panBounds(view);
  let nx = Math.min(native.maxX, Math.max(native.minX, desiredX));
  let ny = Math.min(native.maxY, Math.max(native.minY, desiredY));

  // Keep a revealed box or point marker (including its dark halo) fully inside
  // the canvas even when the target sits at or just outside a layout corner.
  const pad = Math.min(
    20 * view.ratio,
    view.canvas.width * 0.25,
    view.canvas.height * 0.25,
  );
  const leftPx = bx0 * scale + nx;
  const rightPx = bx1 * scale + nx;
  if (leftPx < pad && rightPx <= view.canvas.width - pad) {
    nx = Math.min(desiredX, nx + (pad - leftPx));
  } else if (rightPx > view.canvas.width - pad && leftPx >= pad) {
    nx = Math.max(desiredX, nx - (rightPx - (view.canvas.width - pad)));
  }
  const topPx = ny - by1 * scale;
  const botPx = ny - by0 * scale;
  if (topPx < pad && botPx <= view.canvas.height - pad) {
    ny = Math.min(desiredY, ny + (pad - topPx));
  } else if (botPx > view.canvas.height - pad && topPx >= pad) {
    ny = Math.max(desiredY, ny - (botPx - (view.canvas.height - pad)));
  }
  if (
    nx < native.minX - 0.5 ||
    nx > native.maxX + 0.5 ||
    ny < native.minY - 0.5 ||
    ny > native.maxY + 0.5
  ) {
    view.carryBounds = {
      minX: Math.min(native.minX, nx),
      maxX: Math.max(native.maxX, nx),
      minY: Math.min(native.minY, ny),
      maxY: Math.max(native.maxY, ny),
    };
  }
  view.x = nx;
  view.y = ny;
  syncAnimCam(view);
  syncScroller(view);
  syncControls(view);
  refreshReadout(view);
  return (
    prevFitted !== view.fitted ||
    Math.abs(view.scale - prevScale) > 1e-9 ||
    Math.abs(view.x - prevX) > 1e-6 ||
    Math.abs(view.y - prevY) > 1e-6
  );
}

// Brings an off-screen world target (`box` and/or `anchor`) into the current
// viewport. Does nothing when the target anchor is already comfortably inside
// the viewport; pans at the current zoom when the target fits at the current
// scale, and falls back to `reveal` when zooming out is needed.
export function panOrReveal(view, box, anchor = null) {
  if (view.destroyed) return false;
  const hasBox = Array.isArray(box) && box.length >= 4;
  const hasAnchor =
    Array.isArray(anchor) &&
    anchor.length >= 2 &&
    Number.isFinite(anchor[0]) &&
    Number.isFinite(anchor[1]);
  if (!hasBox && !hasAnchor) return false;

  const bx0 = hasBox ? Math.min(box[0], box[2]) : anchor[0];
  const by0 = hasBox ? Math.min(box[1], box[3]) : anchor[1];
  const bx1 = hasBox ? Math.max(box[0], box[2]) : anchor[0];
  const by1 = hasBox ? Math.max(box[1], box[3]) : anchor[1];
  if (
    !Number.isFinite(bx0) ||
    !Number.isFinite(by0) ||
    !Number.isFinite(bx1) ||
    !Number.isFinite(by1)
  ) {
    return false;
  }
  const ptX = hasAnchor ? anchor[0] : (bx0 + bx1) * 0.5;
  const ptY = hasAnchor ? anchor[1] : (by0 + by1) * 0.5;

  const pad = Math.min(
    20 * view.ratio,
    view.canvas.width * 0.2,
    view.canvas.height * 0.2,
  );
  const [apx, apy] = worldToDevice(view, ptX, ptY);
  if (
    apx >= pad &&
    apx <= view.canvas.width - pad &&
    apy >= pad &&
    apy <= view.canvas.height - pad
  ) {
    return false;
  }

  const m = marginBox(view);
  const availW = Math.max(24, view.canvas.width - m.left - m.right);
  const availH = Math.max(24, view.canvas.height - m.top - m.bottom);
  const fitsCurrentScale =
    !view.fitted &&
    (bx1 - bx0) * view.scale <= availW * 0.85 &&
    (by1 - by0) * view.scale <= availH * 0.85;

  if (!fitsCurrentScale) {
    return reveal(view, [bx0, by0, bx1, by1]);
  }

  view.carryBounds = null;
  view.pendingReveal = null;
  const [ax, ay] = viewportAnchor(view);
  const desiredX = ax - ptX * view.scale;
  const desiredY = ay + ptY * view.scale;
  const native = panBounds(view);
  let nx = Math.min(native.maxX, Math.max(native.minX, desiredX));
  let ny = Math.min(native.maxY, Math.max(native.minY, desiredY));

  const ptLeftPx = ptX * view.scale + nx;
  if (ptLeftPx < pad) {
    nx = Math.min(desiredX, nx + (pad - ptLeftPx));
  } else if (ptLeftPx > view.canvas.width - pad) {
    nx = Math.max(desiredX, nx - (ptLeftPx - (view.canvas.width - pad)));
  }
  const ptTopPx = ny - ptY * view.scale;
  if (ptTopPx < pad) {
    ny = Math.min(desiredY, ny + (pad - ptTopPx));
  } else if (ptTopPx > view.canvas.height - pad) {
    ny = Math.max(desiredY, ny - (ptTopPx - (view.canvas.height - pad)));
  }

  if (
    nx < native.minX - 0.5 ||
    nx > native.maxX + 0.5 ||
    ny < native.minY - 0.5 ||
    ny > native.maxY + 0.5
  ) {
    view.carryBounds = {
      minX: Math.min(native.minX, nx),
      maxX: Math.max(native.maxX, nx),
      minY: Math.min(native.minY, ny),
      maxY: Math.max(native.maxY, ny),
    };
  }
  const dx = nx - view.x;
  const dy = ny - view.y;
  if (Math.abs(dx) <= 1e-6 && Math.abs(dy) <= 1e-6) return false;
  view.x = nx;
  view.y = ny;
  view.stippleX += dx;
  view.stippleY += dy;
  syncAnimCam(view);
  syncScroller(view);
  syncControls(view);
  refreshReadout(view);
  return true;
}

export function translate(view, dx, dy) {
  view.pendingReveal = null;
  const [nx, ny] = clamp(view, view.x + dx, view.y + dy);
  const actualX = nx - view.x;
  const actualY = ny - view.y;
  if (Math.abs(actualX) <= 1e-6 && Math.abs(actualY) <= 1e-6) return false;
  view.x = nx;
  view.y = ny;
  view.stippleX += actualX;
  view.stippleY += actualY;
  relaxCarryBounds(view);
  syncAnimCam(view);
  syncScroller(view);
  refreshReadout(view);
  return true;
}

export function worldToDevice(view, wx, wy) {
  return [wx * view.scale + view.x, view.y - wy * view.scale];
}

export function deviceToWorld(view, px, py) {
  return [(px - view.x) / view.scale, (view.y - py) / view.scale];
}

export function refreshReadout(view) {
  if (!view.readout) return;
  const visT = visualFromModeT(view, view.modeT);
  if (view.mode === "interface") {
    const iface = view.data.interface;
    const declOnly = !iface || iface.declarationOnly || !iface.hasGeometry;
    if (!view.lastPointer) {
      if (!view.data.hasLogical && !view.data.hasProp && !view.data.mask) {
        if (declOnly) {
          view.readout.textContent = "declaration-only";
          return;
        }
        const o = iface.outline;
        if (o) {
          const u = view.data.unit;
          view.readout.textContent = `${((o[2] - o[0]) * u).toFixed(2)} × ${((o[3] - o[1]) * u).toFixed(2)} µm`;
          return;
        }
      }
      view.readout.textContent = "";
      return;
    }
    if (declOnly) {
      view.readout.textContent = "";
      return;
    }
    const box = view.canvas.getBoundingClientRect();
    const px = (view.lastPointer.clientX - box.left) * view.ratio;
    const py = (view.lastPointer.clientY - box.top) * view.ratio;
    const [wx, wy] = deviceToWorld(view, px, py);
    const u = view.data.unit;
    view.readout.textContent = `${(wx * u).toFixed(3)}, ${(wy * u).toFixed(3)} µm`;
    return;
  }
  if (!view.lastPointer) {
    if (!view.data.hasLogical && !view.data.hasProp) {
      const [x0, y0, x1, y1] = physicalExtent(view);
      const u = view.data.unit;
      view.readout.textContent = `${((x1 - x0) * u).toFixed(2)} × ${((y1 - y0) * u).toFixed(2)} µm`;
      return;
    }
    // Nothing while the pointer is off the drawing: the mode's buttons say
    // which mode it is, and the title stands alone at the bar's end, as the
    // schematic view's does.
    view.readout.textContent = "";
    return;
  }
  const box = view.canvas.getBoundingClientRect();
  const px = (view.lastPointer.clientX - box.left) * view.ratio;
  const py = (view.lastPointer.clientY - box.top) * view.ratio;
  const [wx, wy] = deviceToWorld(view, px, py);
  if (view.mode === "mask" || visT >= 0.5) {
    const u = view.data.unit;
    view.readout.textContent = `${(wx * u).toFixed(3)}, ${(wy * u).toFixed(3)} µm`;
  } else {
    view.readout.textContent = `${wx.toFixed(0)}, ${wy.toFixed(0)}`;
  }
}

// Deterministic priority-ordered 2D screen-space label placement so dense
// diagrams never show overlapping labels at any zoom level.
