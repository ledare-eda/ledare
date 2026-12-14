// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The page's compact data decoded: the saved curves (base64 float32 and
// quantized uint16 series on shared axes), the types' figures, the
// samples, and the operating points' snapshots joined to the block's
// devices and nets.

import { data, win } from "./context.mjs";
import { R } from "./state.mjs";

export const samplesOf = (row, pick) =>
  ((data.results[R.stage] || {}).smp || {})[row.key + "@" + pick];

// Of a line of groups of its test's conditions, its group `group`'s
// samples, those that the run computed the group's statistic from
// (results_html.rs, `Samples.group`).
export const groupSamplesOf = (row, group) =>
  ((data.results[R.stage] || {}).smp || {})[row.key + "@g" + group];

// Of a line of groups, whether any group has samples.
export const hasGroupSamples = (row) =>
  !!(row.c && row.c.groups) &&
  row.c.groups.some((_, i) => !!groupSamplesOf(row, i));

// Bytes of base64 text.
function bytesOf(text) {
  const raw = win.atob(text);
  const bytes = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
  return bytes;
}

// Little-endian IEEE-754 float64 values from base64 text.
function f64Of(text) {
  if (!text) return [];
  const bytes = bytesOf(text);
  const view = new DataView(bytes.buffer);
  const out = [];
  for (let i = 0; i + 8 <= bytes.length; i += 8)
    out.push(view.getFloat64(i, true));
  return out;
}

const membersCache = new WeakMap();
// Every member of a `worst(...)` statistic cell, decoded from `cell.em`
// (`[keys, f64ValuesB64, f64EstimatesB64]`): `[{key, value, estimate}]`, or
// null where the report kept no members.
export function everyMembers(cell) {
  if (!cell || !Array.isArray(cell.em)) return null;
  if (membersCache.has(cell.em)) return membersCache.get(cell.em);
  const [keys, valsB64, estsB64] = cell.em;
  if (!Array.isArray(keys) || !keys.length) return null;
  const vals = f64Of(valsB64);
  const ests = estsB64 ? f64Of(estsB64) : null;
  const out = keys.map((key, i) => ({
    key,
    value: vals[i],
    estimate: ests ? ests[i] : undefined,
  }));
  membersCache.set(cell.em, out);
  return out;
}

const memberSamplesCache = new WeakMap();
// A non-judged member's samples from `found.ms[key]`, decoded to
// `{values: number[], error: string, note: string}`, or null where not kept.
export function memberSampleData(found, key) {
  if (
    !found ||
    !found.ms ||
    !Object.prototype.hasOwnProperty.call(found.ms, key)
  )
    return null;
  const packed = found.ms[key];
  if (!Array.isArray(packed)) return null;
  if (memberSamplesCache.has(packed)) return memberSamplesCache.get(packed);
  let out;
  if (packed[0] === "e") {
    out = { values: [], error: String(packed[1] || ""), note: "" };
  } else if (packed[0] === "n") {
    out = { values: [], error: "", note: String(packed[1] || "") };
  } else if (packed[0] === "c") {
    const n = Number(packed[2]) || 0;
    out = {
      values: new Array(n).fill(packed[1] === null ? NaN : Number(packed[1])),
      error: "",
      note: "",
    };
  } else if (packed[0] === "d") {
    out = { values: f64Of(packed[1]), error: "", note: "" };
  } else {
    out = { values: [], error: "", note: "" };
  }
  memberSamplesCache.set(packed, out);
  return out;
}

const decoded = new WeakMap();
const QD_GAP = 131069;

// The numbers of a series, `["f",<float32>]`, `["q",<low>,<high>,<uint16>]`,
// `["qd",<low>,<high>,<zigzag-delta-leb128>]`, `["ql",<log10_low>,<log10_high>,<uint16>]`,
// `["qdl",<log10_low>,<log10_high>,<zigzag-delta-leb128>]` or `["c",<value>]`
// after its vector, unit and part, `n` of them: of uint16, 0 to 65534 between
// its ends (linear or `log10` for `"ql"`/`"qdl"`), and 65535 (or `QD_GAP` in
// `"qd"`/`"qdl"`) a gap, NaN, which a plot draws as one (curves.rs, `series`,
// `GAP`).
export function valuesOf(series, n) {
  if (decoded.has(series)) return decoded.get(series);
  const [, , , kind, a, b, c] = series;
  let out = [];
  if (kind === "c") {
    out = new Array(n).fill(a === null ? NaN : a);
  } else if (kind === "qd" || kind === "qdl") {
    const isLog = kind === "qdl";
    const bytes = bytesOf(c);
    const span = b - a;
    let i = 0;
    let prev = 0;
    let hasPrev = false;
    while (i < bytes.length) {
      let v = 0;
      let shift = 0;
      let byte;
      do {
        byte = bytes[i++];
        v |= (byte & 0x7f) << shift;
        shift += 7;
      } while ((byte & 0x80) !== 0 && i < bytes.length);
      if (v === QD_GAP) {
        out.push(NaN);
        hasPrev = false;
        continue;
      }
      let q;
      if (!hasPrev) {
        q = v;
        hasPrev = true;
      } else {
        const d = (v & 1) === 0 ? v >>> 1 : -((v + 1) >>> 1);
        q = prev + d;
      }
      prev = q;
      const s = q === 0 ? a : q === 65534 ? b : a + (span * q) / 65534;
      out.push(isLog ? Math.pow(10, s) : s);
    }
  } else if (kind === "f" || kind === "q" || kind === "ql") {
    const isLog = kind === "ql";
    const bytes = bytesOf(kind === "f" ? a : c);
    const view = new DataView(bytes.buffer);
    if (kind === "f")
      for (let i = 0; i + 4 <= bytes.length; i += 4)
        out.push(view.getFloat32(i, true));
    else
      for (let i = 0; i + 2 <= bytes.length; i += 2) {
        const q = view.getUint16(i, true);
        if (q === 65535) {
          out.push(NaN);
        } else {
          const s = q === 0 ? a : q === 65534 ? b : a + ((b - a) * q) / 65534;
          out.push(isLog ? Math.pow(10, s) : s);
        }
      }
  } else {
    throw new Error("Unsupported series encoding: " + kind);
  }
  decoded.set(series, out);
  return out;
}

const axes = new Map();
export function axisOf(stage, index) {
  const key = stage + index;
  if (!axes.has(key)) {
    const bytes = bytesOf(data.results[stage].cv.axes[index]);
    const view = new DataView(bytes.buffer);
    const out = [];
    for (let i = 0; i + 4 <= bytes.length; i += 4)
      out.push(view.getFloat32(i, true));
    axes.set(key, out);
  }
  return axes.get(key);
}

// The analyses that a call saved, of `stage`, or null where the page
// keeps none.
export function callCurves(stage, test, condition, measure) {
  const found = (data.results[stage] || {}).cv;
  return found ? found.calls[test + "/" + condition + "/" + measure] : null;
}

// The measures of a row's line that its curves are of: those that aren't
// a population's.
export const curveMeasures = (row) =>
  (row.spec ? row.spec.m : []).filter(
    (name) => row.measures[name] && !row.measures[name][1],
  );

// Whether saved vectors for `(test, condition, measure)` in `stage` were
// omitted on purpose because the call's type already draws a figure.
export function callOmitted(stage, test, condition, measure) {
  const om = ((data.results[stage] || {}).cv || {}).om;
  if (!om) return false;
  const list = om[test + "/" + measure];
  return Array.isArray(list) && list.includes(condition);
}

// Whether any condition of the row's line had its saved vectors omitted on
// purpose.
export function hasOmittedVectors(row) {
  if (!row.c) return false;
  for (const measure of curveMeasures(row))
    for (let i = 0; i < row.c.cells.length; i++) {
      if (callOmitted(R.stage, row.test, i, measure)) return true;
    }
  return false;
}

// Whether any condition of the row's line has a curve.
export function hasCurves(row) {
  return hasVectors(row) || hasFigure(row);
}

export function hasVectors(row) {
  if (!row.c) return false;
  for (const measure of curveMeasures(row))
    for (let i = 0; i < row.c.cells.length; i++) {
      const found = callCurves(R.stage, row.test, i, measure);
      if (found && found.a.length) return true;
    }
  return false;
}

function expandCurve(curve, cm) {
  if (!Array.isArray(curve) || typeof curve[0] !== "number" || !cm)
    return curve;
  const meta = cm[curve[0]];
  if (!meta) return curve;
  if (meta.length === 1) return [meta[0], ...curve.slice(1)];
  const last = curve[curve.length - 1];
  const hasExtras =
    Array.isArray(last) && last.length === 1 && typeof last[0] === "string";
  return hasExtras
    ? [meta[0], ...curve.slice(1, -1), meta[1], meta[2], last]
    : [meta[0], ...curve.slice(1), meta[1], meta[2]];
}

function expandMarker(mk, ms) {
  if (!Array.isArray(mk) || typeof mk[2] !== "number" || !ms) return mk;
  const spec = ms[mk[2]];
  if (!spec) return mk;
  const hasVal = mk.length > 3;
  const hasKey = spec.length > 3;
  if (!hasVal && !hasKey) return [mk[0], mk[1], spec[0], spec[1]];
  if (hasVal && !hasKey)
    return [mk[0], mk[1], spec[0], spec[1], mk[3], spec[2] || ""];
  if (!hasVal && hasKey)
    return [mk[0], mk[1], spec[0], spec[1], null, "", spec[3]];
  return [mk[0], mk[1], spec[0], spec[1], mk[3], spec[2] || "", spec[3]];
}

// The figure of a call, of `stage`, or null; an object of its error alone
// where its type gave none.
// A call's figure, its frame, which the calls of a type share, joined
// to it: its caption, its fields' places and each panel's axes, plus
// shared curve metadata (`cm`), marker specs (`ms`), and reference lists
// (`rf`) expanded back into each panel.
const framedFigures = new Map();
export function callFigure(stage, test, condition, measure) {
  const found = (data.results[stage] || {}).fg;
  const key = stage + "|" + test + "/" + condition + "/" + measure;
  if (!found) return null;
  if (framedFigures.has(key)) return framedFigures.get(key);
  const call = found.calls[test + "/" + condition + "/" + measure] || null;
  let figure = call;
  if (call && call.h !== undefined && found.h) {
    const frame = found.h[call.h];
    figure = {
      e: call.e,
      sx: frame.sx,
      cap: frame.cap,
      f: frame.f,
      ...(call.ox ? { ox: call.ox } : {}),
      p: call.p.map((panel, k) => ({
        ...panel,
        c: (panel.c || []).map((c) => expandCurve(c, found.cm)),
        m: (panel.m || []).map((mk) => expandMarker(mk, found.ms)),
        r:
          typeof panel.r === "number" && found.rf
            ? found.rf[panel.r]
            : panel.r || [],
        x: frame.a[k][0],
        y: frame.a[k][1],
      })),
    };
  }
  framedFigures.set(key, figure);
  return figure;
}

// Of a figure dropped by the budget, the axis `[label, unit, log]` that
// its placed field stood on at `(panel, side)`, from the shared `fg.dp`
// table; `undefined` where the page carries no dropped-places table,
// `null` where the dropped figure placed nothing at `(panel, side)`.
const droppedCache = new WeakMap();
export function droppedPlaceAxis(stage, test, condition, measure, panel, side) {
  const dp = ((data.results[stage] || {}).fg || {}).dp;
  if (!dp || !dp.p || !dp.c) return undefined;
  let byMeasure = droppedCache.get(dp);
  if (!byMeasure) {
    byMeasure = new Map();
    for (const [tm, groups] of Object.entries(dp.c)) {
      const byCond = new Map();
      for (const [idx, conds] of groups)
        for (const c of conds) byCond.set(c, dp.p[idx] || []);
      byMeasure.set(tm, byCond);
    }
    droppedCache.set(dp, byMeasure);
  }
  const byCond = byMeasure.get(test + "/" + measure);
  const places = byCond ? byCond.get(condition) : null;
  if (!places) return null;
  const hit = places.find(([p, s]) => p === panel && s === side);
  return hit ? hit[2] : null;
}

export function hasFigure(row) {
  if (!row.c) return false;
  for (const measure of curveMeasures(row))
    for (let i = 0; i < row.c.cells.length; i++) {
      const found = callFigure(R.stage, row.test, i, measure);
      if (found && found.p) return true;
    }
  return false;
}

function decodeAxis(entry) {
  if (typeof entry === "string") {
    const bytes = bytesOf(entry);
    const view = new DataView(bytes.buffer);
    const out = [];
    for (let i = 0; i + 4 <= bytes.length; i += 4)
      out.push(view.getFloat32(i, true));
    return out;
  }
  if (!Array.isArray(entry) || typeof entry[0] !== "string")
    throw new Error("Unsupported figure axis encoding");
  const tag = entry[0];
  if (tag === "c") {
    const [, val, count] = entry;
    return new Array(count).fill(val === null ? NaN : val);
  }
  if (tag === "q" || tag === "ql") {
    const [, lo, hi, text] = entry;
    const isLog = tag === "ql";
    const bytes = bytesOf(text);
    const view = new DataView(bytes.buffer);
    const span = hi - lo;
    const out = [];
    for (let i = 0; i + 2 <= bytes.length; i += 2) {
      const q = view.getUint16(i, true);
      if (q === 65535) {
        out.push(NaN);
      } else {
        const s = q === 0 ? lo : q === 65534 ? hi : lo + (span * q) / 65534;
        out.push(isLog ? Math.pow(10, s) : s);
      }
    }
    return out;
  }
  if (tag === "qs" || tag === "qsl") {
    const [, lo, hi, olo, ohi, start, count, text] = entry;
    const isLog = tag === "qsl";
    const bytes = bytesOf(text);
    const view = new DataView(bytes.buffer);
    const span = hi - lo;
    const ospan = ohi - olo;
    const end = start + count;
    const out = [];
    for (let i = 0, k = 0; i + 2 <= bytes.length; i += 2, k++) {
      const q = view.getUint16(i, true);
      if (q === 65535) {
        out.push(NaN);
      } else {
        const inOpen = k >= start && k < end;
        const a = inOpen ? olo : lo;
        const b = inOpen ? ohi : hi;
        const sp = inOpen ? ospan : span;
        const s = q === 0 ? a : q === 65534 ? b : a + (sp * q) / 65534;
        out.push(isLog ? Math.pow(10, s) : s);
      }
    }
    return out;
  }
  throw new Error("Unsupported figure axis encoding: " + tag);
}

const figureAxes = new Map();
function figureAxis(stage, index) {
  const key = stage + ":" + index;
  if (!figureAxes.has(key))
    figureAxes.set(key, decodeAxis(data.results[stage].fg.ax[index]));
  return figureAxes.get(key);
}

// Decodes packed little-endian (uint16 slot, float64 x, float64 y) extra
// points (18 bytes each) from base64 and merges them into `(x, y)` by grid
// position without comparing abscissae:
// - even `slot = 2 * k` (`0 <= k < x.length`) replaces grid point `k`;
// - odd `slot = 2 * k + 1` (`0 <= k < x.length - 1`) inserts strictly between
//   grid points `k` and `k + 1`, keeping the encoder's (sweep) order when
//   several extras share one gap.
// Works identically for ascending and descending sweeps and never mutates `x`
// or `y`. On a grid finer than float32 (equal float32 abscissae for distinct
// samples, or a positive log-axis value rounding to 0), non-pinned grid points
// keep their float32 values as on main (the shared grid's own limit, older
// than this change) while pinned samples stay exact and no sample is lost or
// reordered. Malformed records (non-finite coordinates, out-of-range slots, or
// a trailing partial record) are skipped.
function mergeExtras(x, y, encoded) {
  if (!encoded) return [x, y];
  const bytes = bytesOf(encoded);
  const view = new DataView(bytes.buffer);
  const n = x.length;
  const replace = new Map();
  const after = new Map();
  let count = 0;
  for (let off = 0; off + 18 <= bytes.length; off += 18) {
    const slot = view.getUint16(off, true);
    const ex = view.getFloat64(off + 2, true);
    const ey = view.getFloat64(off + 10, true);
    if (!Number.isFinite(ex) || !Number.isFinite(ey)) continue;
    const k = slot >> 1;
    if ((slot & 1) === 0) {
      if (k >= n) continue;
      if (!replace.has(k)) {
        replace.set(k, [ex, ey]);
        count++;
      }
    } else {
      if (k + 1 >= n) continue;
      let list = after.get(k);
      if (!list) {
        list = [];
        after.set(k, list);
      }
      list.push([ex, ey]);
      count++;
    }
  }
  if (!count) return [x, y];
  const mx = [];
  const my = [];
  for (let k = 0; k < n; k++) {
    const rep = replace.get(k);
    if (rep) {
      mx.push(rep[0]);
      my.push(rep[1]);
    } else {
      mx.push(x[k]);
      my.push(y[k]);
    }
    const ins = after.get(k);
    if (ins) {
      for (const [ex, ey] of ins) {
        mx.push(ex);
        my.push(ey);
      }
    }
  }
  return [mx, my];
}

// A figure's curve `[name, abscissa, values..., collection?, key?, [extras]?]`
// or discrete points `[name, abscissa, "p", values..., collection?, key?]` as
// `{name, kind, x, y}` (with `collection` and `key` where the curve belongs
// to a collection member, `collections` as well when it belongs to several,
// and any extra marker-pinned points placed by grid position).
export function figureCurve(stage, rawCurve) {
  const found = (data.results[stage] || {}).fg;
  const curve = expandCurve(rawCurve, found && found.cm);
  const baseX = figureAxis(stage, curve[1]);
  const points = curve[2] === "p";
  const start = points ? 3 : 2;
  const encoding = curve[start];
  const end =
    start +
    (encoding === "q" ||
    encoding === "qd" ||
    encoding === "ql" ||
    encoding === "qdl"
      ? 4
      : 2);
  const baseY = valuesOf(
    [null, null, null].concat(curve.slice(start, end)),
    baseX.length,
  );
  const singleCol =
    curve.length > end + 1 &&
    typeof curve[end] === "string" &&
    curve[end] !== "" &&
    typeof curve[end + 1] === "string";
  const multiCol =
    !singleCol &&
    curve.length > end + 1 &&
    Array.isArray(curve[end]) &&
    curve[end].length > 0 &&
    curve[end].every((c) => typeof c === "string" && c !== "") &&
    typeof curve[end + 1] === "string";
  const keyed = singleCol || multiCol;
  const after = keyed ? end + 2 : end;
  const extras =
    curve.length > after &&
    Array.isArray(curve[after]) &&
    typeof curve[after][0] === "string"
      ? curve[after][0]
      : null;
  const [x, y] = extras ? mergeExtras(baseX, baseY, extras) : [baseX, baseY];
  const base = { name: curve[0], kind: points ? "points" : "curve", x, y };
  if (singleCol)
    return { ...base, collection: curve[end], key: curve[end + 1] };
  if (multiCol)
    return {
      ...base,
      collection: curve[end][0],
      collections: curve[end],
      key: curve[end + 1],
    };
  return base;
}

// Whether the page keeps a curve or a figure of condition `i` of a row,
// of any of the measures that its line reads (ignoring empty saved-curve
// entries with no error, such as an operating-point-only measure).
export const keptAt = (row, i) =>
  curveMeasures(row).some((m) => {
    const f = callFigure(R.stage, row.test, i, m);
    if (f) return true;
    const c = callCurves(R.stage, row.test, i, m);
    return !!(c && (c.a.length || c.e));
  });

const BUDGET_LEAD =
  "Some conditions' curves and figures were left out to keep the page small. ";

// The check's curve trimming threshold where the check's data passed
// `curves::BUDGET`: `{ size, note, rule }` (`size` from `cv.bg`, or parsed
// from a budget `cv.note`), or null when the check stayed at or below the
// threshold (or `cv.note` is a pool-read error).
export function curveBudget(stage) {
  const cv = (data.results[stage] || {}).cv;
  if (!cv) return null;
  const note = typeof cv.note === "string" ? cv.note : "";
  const hasBg = typeof cv.bg === "string" && cv.bg.length > 0;
  const hasDr =
    !!cv.dr &&
    typeof cv.dr === "object" &&
    Object.values(cv.dr).some((list) => Array.isArray(list) && list.length);
  if (
    !hasBg &&
    !hasDr &&
    !note.startsWith(BUDGET_LEAD) &&
    !/\bbudget\b/i.test(note)
  )
    return null;
  const size = hasBg
    ? cv.bg
    : (note.match(/\b(\d+(?:\.\d+)?\s*[KMGT]?B)\b/i) || [])[1] || "";
  const rule = note.startsWith(BUDGET_LEAD)
    ? note.slice(BUDGET_LEAD.length)
    : note;
  return { size, note, rule };
}

// Short reason for a budget-trimmed call using the constant-derived size from
// `curveBudget`.
export function budgetReason(budget) {
  return budget && budget.size
    ? "left out because this check's data passes " + budget.size
    : "left out to keep the page small";
}

// Whether `(test, condition, measure)` in `stage` was trimmed because the
// check's data passed `curves::BUDGET`, resting solely on Rust's per-call list
// `cv.dr` (`"<test>/<measure>": [condition, ...]`) so failed simulations or
// calls missing for another reason are never blamed on the size threshold.
export function measureBudgetDropped(stage, test, condition, measure) {
  const dr = ((data.results[stage] || {}).cv || {}).dr;
  if (!dr) return false;
  const list = dr[test + "/" + measure];
  return Array.isArray(list) && list.includes(condition);
}

// Whether `row`'s call at condition `i` was trimmed because the check's data
// passed `curves::BUDGET`: at least one of its curve measures is in `cv.dr`
// and none of the others has saved curves or a drawn figure to show there (so
// an operating-point-only measure that never saves swept curves does not hide
// that a companion curve-bearing measure was trimmed).
export function callBudgetDropped(row, i) {
  const measures = curveMeasures(row);
  if (!measures.length) return false;
  return (
    measures.some((m) => measureBudgetDropped(R.stage, row.test, i, m)) &&
    !measures.some((m) => {
      const f = callFigure(R.stage, row.test, i, m);
      if (f && f.p) return true;
      const c = callCurves(R.stage, row.test, i, m);
      return !!(c && c.a.length);
    })
  );
}

// The test's measure of `row` whose measurement is `instance`, by which
// its calls are named; null where none of its measures is.
export function measureOf(row, instance) {
  return (
    (row.spec ? row.spec.m : []).find((name) =>
      (row.measures[name] || []).includes(instance),
    ) || null
  );
}

// Each call of `row`'s measures at the condition `pick` in `stage` that its
// check kept, in the test's order: its check's points, `op`, its measure,
// the index of its snapshot, `index`, the snapshot, `snap`, the one of its
// noise totals, `noise`, why it has none, `error`, its measurement, its
// fixture, the measurement's own condition, `at`, where it has one, and
// the condition that the call ran at, `ran`, in full as its request
// records it, its measurement's own where it sets one, whatever the line's
// condition; "" where the pool recorded no request of it.
export function pointsOf(row, pick, stage) {
  const op = stage && (data.results[stage] || {}).op;
  if (!op) return [];
  const found = [];
  for (const name of row.spec ? row.spec.m : []) {
    const c = op.c[row.test + "/" + pick + "/" + name];
    if (!c) continue;
    const instance = (row.measures[name] || [])[0];
    const measurement = data.measurements[instance] || {};
    found.push({
      op,
      measure: name,
      index: c[0],
      snap: c[0] >= 0 ? op.s[c[0]] : null,
      noise: c[1] >= 0 ? op.s[c[1]] : null,
      error: c[2],
      instance,
      fixture: measurement.fixture,
      at: measurement.at || "",
      ran: c[3] || "",
    });
  }
  return found;
}

// The operating point of `row`'s call of `measure` at the condition
// `pick` in `stage` (`pointsOf`), null where the check kept none of it;
// of no measure named, the first call whose snapshot is a solve's, else
// the first call, so that a failed solve's never hides a later one's.
export function pointOf(row, pick, stage, measure) {
  const all = pointsOf(row, pick, stage);
  if (measure !== undefined && measure !== null)
    return all.find((p) => p.measure === measure) || null;
  return all.find((p) => solved(p)) || all[0] || null;
}

// Whether `point` has values to show: a snapshot that is no failed
// solve's.
export const solved = (point) => !!(point && point.snap && point.snap.n);

// The name by which an operating point knows the block's net `net` on
// the fixture `fixture`: of a port, the fixture's net that it is on, "0"
// of its ground; else the net inside the DUT's instance, `xdut.tail`.
export function netKey(fixture, net) {
  const f = data.fixtures[fixture] || {};
  const lower = net.toLowerCase();
  for (const [outer, ports] of Object.entries(f.p || {}))
    if (ports.some((p) => p.toLowerCase() === lower))
      return outer === f.g ? "0" : outer.toLowerCase();
  return "x" + (f.d || "dut").toLowerCase() + "." + lower;
}

// The voltage that `point` has of the net `key`: 0 of the ground, null
// where it has none.
export function voltsAt(point, key) {
  if (key === "0") return 0;
  if (!solved(point)) return null;
  const i = point.op.k.indexOf(key);
  const v = i >= 0 ? point.snap.n[i] : null;
  return v === undefined ? null : v;
}

// The current that the voltage source `part` of the fixture delivers out
// of its positive terminal in `point`, the negated `i(v<part>)`.
export function deliveredBy(point, part) {
  if (!solved(point)) return null;
  const i = point.op.q.indexOf("v" + part.toLowerCase());
  const a = i >= 0 ? point.snap.i[i] : null;
  if (a === null || a === undefined) return null;
  // What a source carries below a picoampere is the solve's rounding.
  return Math.abs(a) < 1e-12 ? 0 : -a;
}

// A schematic device's operating point in `point`, or null where the
// listing has none of it.
export function deviceAt(point, part) {
  if (!solved(point)) return null;
  const i = point.op.p.indexOf(part);
  const d = i >= 0 ? point.snap.d[i] : null;
  if (!d) return null;
  const mos = d[0] === 1;
  return {
    mos,
    pieces: d[1],
    id: d[2],
    vgs: mos ? d[3] : null,
    vds: mos ? d[4] : null,
    vdsat: mos ? d[5] : null,
    vth: mos ? d[6] : null,
    gm: mos ? d[7] : null,
    gds: mos ? d[8] : null,
    spread: mos ? d[9] : null,
    margin: mos ? d[4] - d[5] : null,
  };
}

// Each schematic device's share of the output noise power of `point`'s
// noise totals, largest first, with the rest; null where it has none.
export function sharesOf(point) {
  const z = point && point.noise && point.noise.z;
  if (!z) return null;
  const [total, input, devices, rest] = z;
  return {
    total,
    input,
    rest,
    devices: devices.map(([i, power, thermal, flicker]) => ({
      part: point.op.p[i],
      power,
      thermal,
      flicker,
    })),
  };
}
