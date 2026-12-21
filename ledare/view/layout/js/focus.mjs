// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Host-driven set focus (`root._layoutView.focus(spec)`).
//
// Contract:
// - `focus(null)` or `focus(undefined)` clears the current focus without
//   changing the active mode or camera and returns empty `{ shown, missing }`.
// - `focus(spec)` validates `spec` strictly BEFORE mutating any state (mode,
//   pin, hover, or camera), throwing a `TypeError` naming the offending key on
//   any unknown key, wrong type, non-finite number, box not of 4 finite
//   numbers, or point not of 2 finite numbers.
// - Allowed `spec` keys (every key optional; any combination may be given):
//   - `nets`: `string[]` — top-level net names in the scene. Child-cell nets
//     (e.g. `"XC/outp"`) are not addressable and go to `missing.nets`.
//   - `devices`: `string[]` — top-level device or instance names in the scene.
//     A placed block's device, by the path of its instances (`"X1/M3"`,
//     `"X1/X3/M3"`), resolves to the top-level instance `"X1"` (`"X1"` in
//     `shown.devices`, `"X1/M3"` in `missing.devices`); a text of no
//     reference's form (`"X1:M3"`, references.mjs) names no instance and goes
//     to `missing.devices` alone.
//   - `layer`: `string | null` — Ledare layer name (e.g. `"m1"`, `"diff"`,
//     `"poly"`, `"li"`, `"mcon"`). Resolves only conductor and device layers
//     carried in the scene's palette (`nwell`/`pwell`/`dnwell` are excluded
//     from net-highlight polygons and always land in `missing.layer`; on PDKs
//     such as gf180mcuD, `diff`/`tap` and `poly`/`resistor` share a palette
//     index). Rule: `layer` filters `nets` (when `nets` is non-empty), or
//     highlights the whole layer alone (when both `nets` and `devices` are
//     empty). Because device `maskPolys` only hold device bodies (`diff`/
//     `poly`, `capm`+bottom plate, or `resistor` — never contacts, vias, or
//     routing metals), `layer` does not filter `devices`: when `layer` is
//     given with `devices` and no `nets`, the devices stay shown in full and
//     `layer` is reported in `missing.layer`. Every non-empty `layer` lands in
//     either `shown.layer` or `missing.layer`.
//   - `boxes`: `[x0, y0, x1, y1][]` — top-cell coordinates in nm. Always
//     outlined on the canvas with a dark halo under gold even when polygons
//     also matched. A box partly inside the layout extent (plus margin) is
//     shown; one completely outside goes to `missing.boxes` and is excluded
//     from `shown.boxes` and `reveal`.
//   - `cellBoxes`: `{ cell: string, boxes: [x0, y0, x1, y1][] }` (or an array
//     of them) — coordinates in `cell`'s own nm frame, transformed to every
//     placement of `cell`. `cell: ""` or `data.topCell` matches the top cell
//     (identity). Otherwise matches top-level `data.instances` by `cell` name
//     first, then by instance `path`, then falls back to a bounded walk of
//     `data.mask.structures` (SREF/AREF hierarchy; capped at 1024 placements /
//     8192 visits, setting `shown.truncated = true` if cut). A transformed
//     box completely outside the layout extent (plus margin) goes to
//     `missing.boxes`, as its top-cell box, one for each placement that puts
//     it outside. A cell with no placement, or none of whose boxes lands in
//     the layout at any placement, is in `missing.cells`; a cell is in
//     `shown.cells` where at least one of its boxes is drawn, by any of the
//     entries that name it, and then not in `missing.cells`.
//   - `points`: `[x, y][]` — top-cell coordinates in nm, drawn directly on the
//     canvas as a gold square over a dark halo (no overlay DOM). Points
//     outside the layout extent (plus margin) go to `missing.points` and are
//     excluded from `shown.points` and `reveal`.
//   - `reveal`: `boolean` — pans and zooms with 1.5x padding and a 2 um
//     minimum window. When any `points`, `boxes`, or `cellBoxes` matched in
//     bounds, `reveal` frames those markers alone (keeping nets/devices lit as
//     context without widening the frame); otherwise it frames the matched set
//     shapes. Keeps corner markers inside the canvas and defers reveal across
//     hidden-to-visible tab transitions.
// - The layout extent's margin: 5% of the extent's larger span, at least
//   0.2 um and at most 1 um. A point or box that touches the extent grown by
//   it is inside.
// - Return value:
//   - `shown`: `{ nets, devices, layer, cells, boxes, points, truncated }`:
//     `nets`, `devices` and `cells` the names drawn, `layer` the name or null,
//     `boxes` and `points` counts of what is drawn.
//   - `missing`: `{ nets, devices, layer, cells, boxes, points }`: `boxes` and
//     `points` hold coordinates, every one in the top cell's frame in nm: a
//     `boxes` or `points` entry as it was given, a `cellBoxes` box as it was
//     transformed to the placement that puts it outside.
// - Mode & state:
//   - Non-null `focus(spec)` switches immediately to Mask when a mask exists
//     (or Proportional when only Logical/Proportional exist).
//   - If nothing matched, the previous focus is cleared (so the canvas does
//     not dim to nothing), staying in Mask and leaving the camera untouched.
//   - Calling `focus` never emits `ledare:select`. When anything but a host's
//     own `focus` call ends a host-set focus (Escape, Unpin, a click on a side
//     list's item, a net chip's jump, a tap on the canvas in Logical or
//     Proportional, a sibling view's `ledare:select` of a part or net, or a
//     call of `pin`), the view dispatches `ledare:focus` (`detail: null`,
//     `bubbles: true`, `composed: true`) on `root`, once. Ending it by Escape,
//     Unpin or an empty tap sends no null `ledare:select` to sibling views.

import { holderOf } from "../../common/js/references.mjs";
import { currentExtent, reveal } from "./camera.mjs";
import { resize, setMode, syncChrome } from "./chrome.mjs";
import { nonDegenerateBox } from "./decode.mjs";
import { draw } from "./draw_scene.mjs";
import { resolveSiteLayerStyle } from "./interface_geom.mjs";
import { shapeRelation } from "./labels.mjs";

const MAX_GDS_FALLBACK_PLACEMENTS = 1024;
const MAX_GDS_WALK_VISITS = 8192;

const ALLOWED_SPEC_KEYS = new Set([
  "nets",
  "devices",
  "layer",
  "boxes",
  "cellBoxes",
  "points",
  "reveal",
]);
const ALLOWED_CELL_BOX_KEYS = new Set(["cell", "boxes"]);

function emptyShown() {
  return {
    nets: [],
    devices: [],
    layer: null,
    cells: [],
    boxes: 0,
    points: 0,
    truncated: false,
  };
}

function emptyMissing() {
  return {
    nets: [],
    devices: [],
    layer: null,
    cells: [],
    boxes: [],
    points: [],
  };
}

function pushUnique(arr, value) {
  if (!arr.includes(value)) arr.push(value);
}

function isPlainObject(v) {
  return v !== null && typeof v === "object" && !Array.isArray(v);
}

function isFiniteNumber(v) {
  return typeof v === "number" && Number.isFinite(v);
}

function validateBoxList(boxes, keyName) {
  if (!Array.isArray(boxes)) {
    throw new TypeError(
      `focus: ${keyName} must be an array of [x0, y0, x1, y1] finite number tuples`,
    );
  }
  for (let i = 0; i < boxes.length; i++) {
    const b = boxes[i];
    if (
      !Array.isArray(b) ||
      b.length !== 4 ||
      !isFiniteNumber(b[0]) ||
      !isFiniteNumber(b[1]) ||
      !isFiniteNumber(b[2]) ||
      !isFiniteNumber(b[3])
    ) {
      throw new TypeError(
        `focus: ${keyName}[${i}] must be a [x0, y0, x1, y1] tuple of four finite numbers`,
      );
    }
  }
}

function validateStringArray(list, keyName) {
  if (!Array.isArray(list)) {
    throw new TypeError(`focus: ${keyName} must be an array of strings`);
  }
  for (let i = 0; i < list.length; i++) {
    if (typeof list[i] !== "string") {
      throw new TypeError(`focus: ${keyName}[${i}] must be a string`);
    }
  }
}

function validateSpec(spec) {
  if (!isPlainObject(spec)) {
    throw new TypeError("focus: spec must be a plain object or null");
  }
  for (const key of Object.keys(spec)) {
    if (!ALLOWED_SPEC_KEYS.has(key)) {
      throw new TypeError(`focus: unknown key "${key}"`);
    }
  }
  if (spec.nets !== undefined) validateStringArray(spec.nets, "nets");
  if (spec.devices !== undefined) validateStringArray(spec.devices, "devices");
  if (spec.layer !== undefined && spec.layer !== null) {
    if (typeof spec.layer !== "string") {
      throw new TypeError("focus: layer must be a string or null");
    }
  }
  if (spec.boxes !== undefined) validateBoxList(spec.boxes, "boxes");
  if (spec.cellBoxes !== undefined && spec.cellBoxes !== null) {
    const entries = Array.isArray(spec.cellBoxes)
      ? spec.cellBoxes
      : isPlainObject(spec.cellBoxes)
        ? [spec.cellBoxes]
        : null;
    if (!entries) {
      throw new TypeError(
        "focus: cellBoxes must be a {cell, boxes} object or an array of them",
      );
    }
    for (let i = 0; i < entries.length; i++) {
      const entry = entries[i];
      if (!isPlainObject(entry)) {
        throw new TypeError(
          `focus: cellBoxes[${i}] must be a {cell, boxes} object`,
        );
      }
      for (const k of Object.keys(entry)) {
        if (!ALLOWED_CELL_BOX_KEYS.has(k)) {
          throw new TypeError(`focus: unknown key "${k}" in cellBoxes`);
        }
      }
      if (typeof entry.cell !== "string") {
        throw new TypeError("focus: cellBoxes.cell must be a string");
      }
      validateBoxList(entry.boxes, "cellBoxes.boxes");
    }
  }
  if (spec.points !== undefined) {
    if (!Array.isArray(spec.points)) {
      throw new TypeError(
        "focus: points must be an array of [x, y] finite number pairs",
      );
    }
    for (let i = 0; i < spec.points.length; i++) {
      const pt = spec.points[i];
      if (
        !Array.isArray(pt) ||
        pt.length !== 2 ||
        !isFiniteNumber(pt[0]) ||
        !isFiniteNumber(pt[1])
      ) {
        throw new TypeError(
          `focus: points[${i}] must be an [x, y] pair of two finite numbers`,
        );
      }
    }
  }
  if (spec.reveal !== undefined && typeof spec.reveal !== "boolean") {
    throw new TypeError("focus: reveal must be a boolean");
  }
}

// Applies an exact integer-nm CellTransform (mirror X, CCW rotation, translate)
// matching `scene/mask/mod.rs`'s `CellTransform::point`.
export function transformPoint(inst, x, y) {
  const my = inst.mirror ? -y : y;
  const rot = ((inst.rotation % 360) + 360) % 360;
  let rx = x;
  let ry = my;
  if (rot === 90) {
    rx = -my;
    ry = x;
  } else if (rot === 180) {
    rx = -x;
    ry = -my;
  } else if (rot === 270) {
    rx = my;
    ry = -x;
  }
  return [rx + inst.x, ry + inst.y];
}

export function transformBox(inst, box) {
  const [ax, ay] = transformPoint(inst, box[0], box[1]);
  const [bx, by] = transformPoint(inst, box[2], box[3]);
  return [
    Math.min(ax, bx),
    Math.min(ay, by),
    Math.max(ax, bx),
    Math.max(ay, by),
  ];
}

function composeMatrix(outer, inner) {
  const [a, b, c, d, e, f] = outer;
  const [p, q, r, s, t, u] = inner;
  return [
    a * p + c * q,
    b * p + d * q,
    a * r + c * s,
    b * r + d * s,
    a * t + c * u + e,
    b * t + d * u + f,
  ];
}

function movedMatrix(matrix, x, y) {
  const [a, b, c, d, e, f] = matrix;
  return [a, b, c, d, a * x + c * y + e, b * x + d * y + f];
}

// Transforms a cell-local box (nm) by a GDS reference matrix whose translation
// is in GDS DBUs (`scaleToNm = mask.unit / data.unit`).
export function transformBoxMatrix(matrix, box, scaleToNm) {
  const [a, b, c, d, e, f] = matrix;
  const tx = e * scaleToNm;
  const ty = f * scaleToNm;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const [x, y] of [
    [box[0], box[1]],
    [box[2], box[1]],
    [box[0], box[3]],
    [box[2], box[3]],
  ]) {
    const ux = a * x + c * y + tx;
    const uy = b * x + d * y + ty;
    if (ux < minX) minX = ux;
    if (uy < minY) minY = uy;
    if (ux > maxX) maxX = ux;
    if (uy > maxY) maxY = uy;
  }
  return [minX, minY, maxX, maxY];
}

// Precomputes which GDS structures can reach any structure in `targets` so the
// hierarchy walk never descends into unrelated subtrees.
function reachableStructures(structures, targets) {
  const n = structures.length;
  const parents = Array.from({ length: n }, () => []);
  for (let i = 0; i < n; i++) {
    const st = structures[i];
    if (!st) continue;
    for (const ref of st.references || []) {
      if (ref.structure >= 0 && ref.structure < n) {
        parents[ref.structure].push(i);
      }
    }
  }
  const canReach = new Uint8Array(n);
  const queue = [];
  for (const idx of targets) {
    if (!canReach[idx]) {
      canReach[idx] = 1;
      queue.push(idx);
    }
  }
  while (queue.length > 0) {
    const cur = queue.pop();
    for (const parent of parents[cur]) {
      if (!canReach[parent]) {
        canReach[parent] = 1;
        queue.push(parent);
      }
    }
  }
  return canReach;
}

// Finds every placement transform of `cellName` in the top cell's frame.
// Checks topCell first, then top-level `data.instances` by cell name (then
// instance path), and finally falls back to a reachability-pruned, bounded
// walk of `data.mask.structures` from `data.mask.tops` (for nested cells,
// bare GDS files, and SREF/AREF hierarchies).
function findCellPlacements(data, cellName) {
  if (cellName === "" || (data.topCell && cellName === data.topCell)) {
    return {
      placements: [{ kind: "exact", x: 0, y: 0, rotation: 0, mirror: false }],
      truncated: false,
    };
  }
  const instances = data.instances || [];
  const byCell = instances.filter((inst) => inst.cell === cellName);
  if (byCell.length > 0) {
    return {
      placements: byCell.map((inst) => ({ kind: "exact", ...inst })),
      truncated: false,
    };
  }
  const slashPath = cellName.replace(/:/g, "/");
  const byPath = instances.filter(
    (inst) => inst.path === cellName || inst.path === slashPath,
  );
  if (byPath.length > 0) {
    return {
      placements: byPath.map((inst) => ({ kind: "exact", ...inst })),
      truncated: false,
    };
  }
  const mask = data.mask;
  if (!mask || !mask.structures || !mask.tops) {
    return { placements: [], truncated: false };
  }
  const targetIndices = [];
  for (let i = 0; i < mask.structures.length; i++) {
    if (mask.structures[i]?.name === cellName) targetIndices.push(i);
  }
  if (targetIndices.length === 0) {
    return { placements: [], truncated: false };
  }
  const canReach = reachableStructures(mask.structures, targetIndices);
  const scaleToNm = mask.unit / (data.unit || 1e-3);
  const found = [];
  let truncated = false;
  let visits = 0;
  const stack = mask.tops
    .filter((topIdx) => canReach[topIdx])
    .map((topIdx) => [topIdx, [1, 0, 0, 1, 0, 0]])
    .reverse();

  while (stack.length > 0) {
    if (found.length >= MAX_GDS_FALLBACK_PLACEMENTS) {
      truncated = true;
      break;
    }
    if (visits >= MAX_GDS_WALK_VISITS) {
      truncated = true;
      break;
    }
    visits += 1;
    const [idx, matrix] = stack.pop();
    const st = mask.structures[idx];
    if (!st) continue;
    if (st.name === cellName) {
      found.push({ kind: "matrix", matrix, scaleToNm });
      if (found.length >= MAX_GDS_FALLBACK_PLACEMENTS) {
        if (stack.length > 0) truncated = true;
        break;
      }
    }
    const refs = st.references || [];
    for (let r = refs.length - 1; r >= 0; r--) {
      const ref = refs[r];
      if (!canReach[ref.structure]) continue;
      if (!ref.lattice) {
        if (stack.length + visits >= MAX_GDS_WALK_VISITS * 2) {
          truncated = true;
          continue;
        }
        stack.push([ref.structure, composeMatrix(matrix, ref.matrix)]);
        continue;
      }
      const { columns, rows, column, row } = ref.lattice;
      const budget = MAX_GDS_FALLBACK_PLACEMENTS - found.length;
      if (columns * rows > budget) truncated = true;
      let pushed = 0;
      outer: for (let i = 0; i < columns; i++) {
        for (let j = 0; j < rows; j++) {
          if (
            pushed >= budget ||
            stack.length + visits >= MAX_GDS_WALK_VISITS * 2
          ) {
            truncated = true;
            break outer;
          }
          const ox = i * column[0] + j * row[0];
          const oy = i * column[1] + j * row[1];
          stack.push([
            ref.structure,
            composeMatrix(movedMatrix(matrix, ox, oy), ref.matrix),
          ]);
          pushed += 1;
        }
      }
    }
  }
  return { placements: found, truncated };
}

// Resolves a Ledare layer name (e.g. "m1", "poly") to palette indices in
// `data.layers`, using `data.layerIndices` when present or exact layer names
// on hand-crafted fixtures.
export function resolveLayerIndices(data, layerName) {
  if (typeof layerName !== "string" || layerName.length === 0) return [];
  const map = data.layerIndices;
  if (map && Array.isArray(map[layerName]) && map[layerName].length > 0) {
    return map[layerName].slice();
  }
  const fallback = [];
  (data.layers || []).forEach((layer, idx) => {
    if (layer && layer.name === layerName) fallback.push(idx);
  });
  return fallback;
}

function activeSourcePolys(view) {
  const data = view.data;
  if (view.mode === "mask") {
    if (data.maskPolys.length > 0 || data.hasMaskGeometry !== null) {
      return { sourcePolys: data.maskPolys, usePhysicalMask: true };
    }
    return { sourcePolys: data.pMerged, usePhysicalMask: false };
  }
  if (view.mode === "prop") {
    return { sourcePolys: data.pMerged, usePhysicalMask: false };
  }
  return { sourcePolys: data.lMerged, usePhysicalMask: false };
}

function extentMargin(view, ext) {
  const span = Math.max(ext[2] - ext[0], ext[3] - ext[1], 1);
  if (view.mode === "mask" || view.mode === "interface" || view.modeT >= 0.5) {
    const oneUm = 1 / (view.data.unit || 1e-3);
    return Math.min(oneUm, Math.max(0.2 * oneUm, span * 0.05));
  }
  return Math.min(10, Math.max(2, span * 0.05));
}

function pointInExtent(pt, ext, margin) {
  return (
    pt[0] >= ext[0] - margin &&
    pt[0] <= ext[2] + margin &&
    pt[1] >= ext[1] - margin &&
    pt[1] <= ext[3] + margin
  );
}

function boxIntersectsExtent(box, ext, margin) {
  return (
    box[2] >= ext[0] - margin &&
    box[0] <= ext[2] + margin &&
    box[3] >= ext[1] - margin &&
    box[1] <= ext[3] + margin
  );
}

function expandBox(acc, box) {
  const x0 = Math.min(box[0], box[2]);
  const y0 = Math.min(box[1], box[3]);
  const x1 = Math.max(box[0], box[2]);
  const y1 = Math.max(box[1], box[3]);
  if (
    !Number.isFinite(x0) ||
    !Number.isFinite(y0) ||
    !Number.isFinite(x1) ||
    !Number.isFinite(y1)
  ) {
    return acc;
  }
  if (!acc) return [x0, y0, x1, y1];
  return [
    Math.min(acc[0], x0),
    Math.min(acc[1], y0),
    Math.max(acc[2], x1),
    Math.max(acc[3], y1),
  ];
}

function expandLoops(acc, loops) {
  let out = acc;
  for (const ring of loops || []) {
    for (let k = 0; k + 1 < ring.length; k += 2) {
      const rx = ring[k];
      const ry = ring[k + 1];
      if (!Number.isFinite(rx) || !Number.isFinite(ry)) continue;
      if (!out) out = [rx, ry, rx, ry];
      else {
        if (rx < out[0]) out[0] = rx;
        if (ry < out[1]) out[1] = ry;
        if (rx > out[2]) out[2] = rx;
        if (ry > out[3]) out[3] = ry;
      }
    }
  }
  return out;
}

// Whether a host's focus on `spec` has something that Interface mode does not
// draw and another mode may: a net of the layout that is no port with a drawn
// site (an internal net), or a net or a layer alone on a layer where Interface
// draws no site. A name that the layout has no net or layer of is missing in
// every mode, and boxes and points are of the physical frame, which Interface
// draws in too.
function interfaceLacksSpec(data, iface, spec) {
  const layerRequested =
    typeof spec.layer === "string" && spec.layer.length > 0;
  const layers = layerRequested ? resolveLayerIndices(data, spec.layer) : null;
  if (layers !== null && layers.length === 0) return false;
  const ports = iface.ports || [];
  const draws = (port) =>
    (port.sites || []).some(
      (s) =>
        (s._loops || []).length > 0 &&
        (layers === null ||
          layers.includes(resolveSiteLayerStyle(data, s.layer).index)),
    );
  const nets = spec.nets || [];
  if (nets.length > 0) {
    return nets.some(
      (name) =>
        (data.nets || []).some((n) => n.name === name) &&
        !ports.some((p) => p.name === name && draws(p)),
    );
  }
  return layers !== null && !ports.some(draws);
}

// Applies a host focus specification to `view` and returns `{ shown, missing }`.
export function applyFocus(view, spec, options = {}) {
  const shown = emptyShown();
  const missing = emptyMissing();
  if (view.destroyed) return { shown, missing };

  if (spec === null || spec === undefined) {
    view.pendingReveal = null;
    view.hover = null;
    view.pinned = null;
    syncChrome(view);
    draw(view);
    return { shown, missing };
  }

  // Validate before changing mode, pin, hover, or camera.
  validateSpec(spec);

  view.pendingReveal = null;

  const preserveMode = Boolean(options && options.preserveMode);
  const iface = view.data.interface;
  const ifaceHasGeom = Boolean(
    iface && iface.hasGeometry && !iface.declarationOnly,
  );
  const specUsesNonInterfaceTarget = Boolean(
    (spec.devices && spec.devices.length > 0) ||
    (spec.cellBoxes !== undefined && spec.cellBoxes !== null),
  );
  // Interface keeps a focus that it draws. One with a device, a cell's boxes,
  // an internal net, or a net or a layer on which it draws no site goes to
  // Mask, as it does from Logical ("... an item chosen in a mode that does not
  // show it is shown in the nearest mode along the bar that does",
  // docs/internal/decisions/layout_library.md).
  const stayInInterface =
    view.mode === "interface" &&
    (preserveMode ||
      (ifaceHasGeom &&
        !specUsesNonInterfaceTarget &&
        !interfaceLacksSpec(view.data, iface, spec)));

  // Mask mode is where physical nm coordinates, finished cell shapes, and
  // child-block placements live; switch to Mask when available (or Proportional
  // if no GDS mask exists), unless Interface mode keeps the focus or an explicit
  // preserveMode request is active.
  if (!stayInInterface && !preserveMode) {
    if (view.data.mask && view.mode !== "mask") {
      setMode(view, "mask", true);
    } else if (!view.data.mask && view.data.hasProp && view.mode !== "prop") {
      setMode(view, "prop", true);
    }
  }

  const data = view.data;
  const isInterfaceMode = view.mode === "interface";
  const { sourcePolys, usePhysicalMask } = activeSourcePolys(view);
  const extent = currentExtent(view);
  const margin = extentMargin(view, extent);

  const focus = {
    kind: "set",
    nets: [],
    devices: [],
    layers: null,
    layerName: null,
    boxes: [],
    points: [],
    netNames: [],
    deviceNames: [],
    cellNames: [],
  };

  // 1. Optional Ledare layer filter.
  const layerRequested =
    typeof spec.layer === "string" && spec.layer.length > 0;
  const resolvedLayers = layerRequested
    ? resolveLayerIndices(data, spec.layer)
    : [];
  if (layerRequested) {
    focus.layers = resolvedLayers;
    focus.layerName = spec.layer;
  }

  // 2. Top-level devices and instances (with instance path fallback to top-level
  //    instance footprint, reporting the unaddressable inner path in `missing`).
  const topInstanceNames = new Set(
    (data.instances || [])
      .map((inst) => inst.path.split("/")[0])
      .filter(Boolean),
  );
  const deviceHasGeometry = (di) => {
    if (sourcePolys.some((p) => p.device === di)) return true;
    if (!usePhysicalMask) {
      const dev = data.devices[di];
      const box = view.mode === "logical" ? dev?.lBox : dev?.pBox;
      return nonDegenerateBox(box);
    }
    return false;
  };
  const requestedDevices = spec.devices || [];
  if (isInterfaceMode) {
    for (const rawName of requestedDevices) {
      pushUnique(missing.devices, rawName);
    }
  } else {
    for (const rawName of requestedDevices) {
      if (rawName.length === 0) {
        pushUnique(missing.devices, rawName);
        continue;
      }
      const exactIdx = data.devices.findIndex((d) => d.name === rawName);
      if (exactIdx >= 0) {
        if (deviceHasGeometry(exactIdx)) {
          pushUnique(focus.devices, exactIdx);
          pushUnique(focus.deviceNames, rawName);
          pushUnique(shown.devices, rawName);
        } else {
          pushUnique(missing.devices, rawName);
        }
        continue;
      }
      const topName = holderOf(rawName, "device");
      if (topName !== null) {
        const topIdx = data.devices.findIndex(
          (d) =>
            d.name === topName &&
            (d.kind === "CELL" || topInstanceNames.has(topName)),
        );
        if (topIdx >= 0 && deviceHasGeometry(topIdx)) {
          pushUnique(focus.devices, topIdx);
          pushUnique(focus.deviceNames, topName);
          pushUnique(shown.devices, topName);
          pushUnique(missing.devices, rawName);
          continue;
        }
      }
      pushUnique(missing.devices, rawName);
    }
  }

  // 3. Top-level nets (filtered by `layer` when `spec.layer` is specified).
  const requestedNets = spec.nets || [];
  let netMatchedLayer = false;
  if (isInterfaceMode) {
    const ifacePorts = iface?.ports || [];
    for (const rawName of requestedNets) {
      if (rawName.length === 0) {
        pushUnique(missing.nets, rawName);
        continue;
      }
      const port = ifacePorts.find((p) => p.name === rawName);
      if (!port) {
        pushUnique(missing.nets, rawName);
        continue;
      }
      const geomSites = (port.sites || []).filter(
        (s) => (s._loops || []).length > 0,
      );
      const ni = data.nets.findIndex((n) => n.name === rawName);
      if (layerRequested) {
        if (resolvedLayers.length === 0) {
          pushUnique(missing.nets, rawName);
          continue;
        }
        const hasOnLayer = geomSites.some((s) =>
          resolvedLayers.includes(resolveSiteLayerStyle(data, s.layer).index),
        );
        if (hasOnLayer) {
          if (ni >= 0) pushUnique(focus.nets, ni);
          pushUnique(focus.netNames, rawName);
          pushUnique(shown.nets, rawName);
          netMatchedLayer = true;
        } else {
          pushUnique(missing.nets, rawName);
        }
      } else if (geomSites.length > 0) {
        if (ni >= 0) pushUnique(focus.nets, ni);
        pushUnique(focus.netNames, rawName);
        pushUnique(shown.nets, rawName);
      } else {
        pushUnique(missing.nets, rawName);
      }
    }
  } else {
    for (const rawName of requestedNets) {
      if (rawName.length === 0) {
        pushUnique(missing.nets, rawName);
        continue;
      }
      const ni = data.nets.findIndex((n) => n.name === rawName);
      if (ni < 0) {
        pushUnique(missing.nets, rawName);
        continue;
      }
      if (layerRequested) {
        if (resolvedLayers.length === 0) {
          pushUnique(missing.nets, rawName);
          continue;
        }
        const hasOnLayer = sourcePolys.some(
          (p) => p.net === ni && resolvedLayers.includes(p.layer),
        );
        if (hasOnLayer) {
          pushUnique(focus.nets, ni);
          pushUnique(focus.netNames, rawName);
          pushUnique(shown.nets, rawName);
          netMatchedLayer = true;
        } else {
          pushUnique(missing.nets, rawName);
        }
      } else {
        const hasGeom =
          sourcePolys.some((p) => p.net === ni) ||
          data.entities.some(
            (e) =>
              e.net === ni &&
              nonDegenerateBox(view.mode === "logical" ? e.lBox : e.pBox),
          );
        if (hasGeom) {
          pushUnique(focus.nets, ni);
          pushUnique(focus.netNames, rawName);
          pushUnique(shown.nets, rawName);
        } else {
          pushUnique(missing.nets, rawName);
        }
      }
    }
  }

  // 4. Report `layer` consistently into either `shown.layer` or `missing.layer`.
  //    `layer` filters nets (or highlights the layer alone when no nets or
  //    devices are given); device `maskPolys` only hold body layers (diff/poly,
  //    capm+plate, resistor) rather than cuts/metals, so a layer given with
  //    devices alone does not filter them and goes to `missing.layer`.
  if (layerRequested) {
    if (resolvedLayers.length === 0) {
      missing.layer = spec.layer;
      focus.layerName = null;
    } else if (requestedNets.length > 0) {
      if (netMatchedLayer) {
        shown.layer = spec.layer;
      } else {
        missing.layer = spec.layer;
        focus.layerName = null;
      }
    } else if (requestedDevices.length === 0) {
      const hasAnyOnLayer = isInterfaceMode
        ? (iface?.ports || []).some((p) =>
            (p.sites || []).some(
              (s) =>
                (s._loops || []).length > 0 &&
                resolvedLayers.includes(
                  resolveSiteLayerStyle(data, s.layer).index,
                ),
            ),
          )
        : sourcePolys.some((p) => resolvedLayers.includes(p.layer));
      if (hasAnyOnLayer) {
        shown.layer = spec.layer;
      } else {
        missing.layer = spec.layer;
        focus.layerName = null;
      }
    } else {
      missing.layer = spec.layer;
      focus.layerName = null;
    }
  }

  // 5. Explicit top-cell boxes (nm); boxes completely outside the layout extent
  //    go to `missing.boxes`, while boxes at least partly inside are shown.
  for (const b of spec.boxes || []) {
    const norm = [
      Math.min(b[0], b[2]),
      Math.min(b[1], b[3]),
      Math.max(b[0], b[2]),
      Math.max(b[1], b[3]),
    ];
    if (boxIntersectsExtent(norm, extent, margin)) {
      focus.boxes.push(norm);
      shown.boxes += 1;
    } else {
      missing.boxes.push([b[0], b[1], b[2], b[3]]);
    }
  }

  // 6. Cell-local boxes mapped across every placement of each named cell.
  const cellBoxEntries = Array.isArray(spec.cellBoxes)
    ? spec.cellBoxes
    : spec.cellBoxes
      ? [spec.cellBoxes]
      : [];
  for (const entry of cellBoxEntries) {
    if (isInterfaceMode) {
      pushUnique(missing.cells, entry.cell);
      continue;
    }
    const { placements, truncated } = findCellPlacements(data, entry.cell);
    if (truncated) shown.truncated = true;
    if (placements.length === 0) {
      pushUnique(missing.cells, entry.cell);
      continue;
    }
    let added = 0;
    for (const pl of placements) {
      for (const b of entry.boxes) {
        const mapped =
          pl.kind === "exact"
            ? transformBox(pl, b)
            : transformBoxMatrix(pl.matrix, b, pl.scaleToNm);
        if (boxIntersectsExtent(mapped, extent, margin)) {
          focus.boxes.push(mapped);
          shown.boxes += 1;
          added += 1;
        } else {
          missing.boxes.push(mapped);
        }
      }
    }
    if (added > 0) {
      pushUnique(shown.cells, entry.cell);
      pushUnique(focus.cellNames, entry.cell);
    } else {
      // Placed, but none of its boxes lands in the layout: nothing of it is
      // drawn, so the host is told as for a cell that isn't placed.
      pushUnique(missing.cells, entry.cell);
    }
  }
  // A cell that several entries name is shown where any of them draws a box
  // of it, and missing only where none does: never both.
  missing.cells = missing.cells.filter((cell) => !shown.cells.includes(cell));

  // 7. Explicit top-cell points (nm); points outside the layout extent go to
  //    `missing.points` and are left out of `shown` and `reveal`.
  for (const pt of spec.points || []) {
    if (pointInExtent(pt, extent, margin)) {
      focus.points.push([pt[0], pt[1]]);
      shown.points += 1;
    } else {
      missing.points.push([pt[0], pt[1]]);
    }
  }

  const hasLayerOnlyHighlight =
    focus.nets.length === 0 &&
    focus.netNames.length === 0 &&
    focus.devices.length === 0 &&
    shown.layer !== null &&
    resolvedLayers.length > 0;
  const hasTargets =
    focus.nets.length > 0 ||
    focus.netNames.length > 0 ||
    focus.devices.length > 0 ||
    hasLayerOnlyHighlight ||
    focus.boxes.length > 0 ||
    focus.points.length > 0;

  if (!hasTargets) {
    view.hover = null;
    view.pinned = null;
    syncChrome(view);
    draw(view);
    return { shown, missing };
  }

  view.hover = null;
  view.pinned = focus;

  // 8. Optionally pan and zoom to bring the focus into view. When explicit
  //    markers (`boxes`, `cellBoxes`, or `points`) matched in bounds, frame
  //    those alone so nets/devices stay lit as context without zooming back
  //    out to the whole block; otherwise frame the matched set shapes.
  let revealBox = null;
  if (spec.reveal) {
    let markerBox = null;
    for (const b of focus.boxes) {
      markerBox = expandBox(markerBox, b);
    }
    for (const pt of focus.points) {
      markerBox = expandBox(markerBox, [pt[0], pt[1], pt[0], pt[1]]);
    }
    revealBox = markerBox;
    if (!revealBox) {
      if (isInterfaceMode && iface) {
        const netNameSet = new Set(focus.netNames || []);
        for (const p of iface.ports || []) {
          for (const s of p.sites || []) {
            if ((s._loops || []).length === 0) continue;
            const style = resolveSiteLayerStyle(data, s.layer);
            const matched =
              netNameSet.size > 0
                ? netNameSet.has(p.name) &&
                  (!Array.isArray(focus.layers) ||
                    focus.layers.includes(style.index))
                : hasLayerOnlyHighlight && focus.layers.includes(style.index);
            if (matched) {
              revealBox = expandLoops(revealBox, s._loops);
            }
          }
        }
      } else {
        let polyMatched = false;
        for (const item of sourcePolys) {
          if (shapeRelation(item, focus, data) === "hi") {
            revealBox = expandLoops(revealBox, item.loops);
            polyMatched = true;
          }
        }
        if (!polyMatched) {
          if (!usePhysicalMask) {
            for (const di of focus.devices) {
              const dev = data.devices[di];
              const b = view.mode === "logical" ? dev?.lBox : dev?.pBox;
              if (nonDegenerateBox(b)) revealBox = expandBox(revealBox, b);
            }
          }
          if (focus.nets.length > 0) {
            const netSet = new Set(focus.nets);
            for (const ent of data.entities) {
              const b = view.mode === "logical" ? ent.lBox : ent.pBox;
              if (
                ent.net !== null &&
                netSet.has(ent.net) &&
                nonDegenerateBox(b)
              ) {
                revealBox = expandBox(revealBox, b);
              }
            }
          }
        }
      }
    }
    if (revealBox) {
      if (view.canvas.clientWidth > 0 && view.canvas.clientHeight > 0) {
        resize(view);
        reveal(view, revealBox);
      } else {
        view.pendingReveal = revealBox;
      }
    }
  }

  syncChrome(view);
  draw(view);

  // When a host opted into `slimInspector`, flushing the new pinned inspector
  // DOM on the microtask may grow or shrink `.inspector` and therefore resize
  // the canvas; re-frame `revealBox` against the post-flush canvas dimensions
  // before the next paint so zoom/padding/corner insets match the final canvas.
  if (
    revealBox &&
    view.hostOptions &&
    view.hostOptions.slimInspector &&
    view.chrome &&
    typeof view.chrome.$nextTick === "function"
  ) {
    view.chrome.$nextTick(() => {
      if (view.destroyed || view.pinned !== focus) return;
      if (view.canvas.clientWidth <= 0 || view.canvas.clientHeight <= 0) return;
      const ratio = view.window.devicePixelRatio || 1;
      const w = Math.max(1, Math.round(view.canvas.clientWidth * ratio));
      const h = Math.max(1, Math.round(view.canvas.clientHeight * ratio));
      if (view.canvas.width !== w || view.canvas.height !== h) {
        resize(view);
        reveal(view, revealBox);
        draw(view);
      }
    });
  }

  return { shown, missing };
}
