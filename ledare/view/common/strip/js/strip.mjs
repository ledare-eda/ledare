// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// An in-cell horizontal strip drawn from its description, which is plain
// data: what JSON can hold, no function, element or closure, so that a
// view of any language can write one, and the widget alone decides how it
// looks: its scale, its limits' forbidden bands, its extra marks, its
// comparison series, its estimate stretch, its dots, its beyond-scale
// markers and its picked mark.
//
// The description:
//
//   {
//     mode: "scale" | "even", // "scale" (else): dots placed by value on a
//                             // linear scale; "even": dots placed evenly
//                             // across the strip, no scale, domain, limits,
//                             // marks, comparison or estimate (null entries
//                             // keep their slot)
//     tip: string | null,     // overall hover text on the strip (`data-tip`)
//     domain: [number, number] | null,
//                             // optional explicit scale span: must be a
//                             // two-element array `[lo, hi]` of finite
//                             // numbers with `lo <= hi`. Anything else
//                             // (null, reversed `[hi, lo]`, non-finite
//                             // bounds, strings, objects) is treated as
//                             // absent and falls back to the fitted scale;
//                             // ignored in "even" mode. When valid, the
//                             // scale is fixed to it rather than fitted to
//                             // the data, limits and marks still draw with
//                             // no dots, and dots outside it draw past an
//                             // axis break as beyond-scale arrowheads
//     limits: {               // optional bounds on the scale, each with its
//                             // forbidden side hatched beyond it
//       low: number | null,   // lower bound; values below it are forbidden
//       high: number | null,  // upper bound; values above it are forbidden
//     },
//     marks: [                // optional extra marks on the scale without a
//                             // forbidden side (e.g. an accepted bound);
//                             // coincident marks merge into one, and close
//                             // tipped marks share hover space at their
//                             // midpoints (see "Marks" below)
//       { at: number, tip: string | null },
//     ],
//     dots: [                 // the main series' dots, drawn in array order,
//                             // which is also their visual stacking order —
//                             // a view wanting its failing or worst dots on
//                             // top puts them last. A null entry (or a dot
//                             // in "scale" mode with neither `beyond` nor a
//                             // finite `value`) is left out, keeping its
//                             // slot in "even" mode and its count for the
//                             // single-slot 0-anchor rule
//       {
//         id: string | number | null,
//                             // opaque id (string or finite number) reported
//                             // on click (`PICK_EVENT`) and matched strictly
//                             // by `setPick`; anything else (null, undefined,
//                             // NaN, objects) makes the dot not pickable
//         value: number,      // position on the scale (ignored in "even",
//                             // and ignored where `beyond` is set)
//         beyond: "low" | "high" | null,
//                             // places the dot past that edge of the scale
//                             // instead of at `value` (plain-data spelling
//                             // for values JSON cannot carry, such as
//                             // ±Infinity); ignored in "even" mode
//         failing: boolean,   // drawn in the failing ink
//         worst: boolean,     // emphasized as the worst value
//         typical: boolean,   // ringed as the typical / nominal value
//         tip: string | null, // hover text on the dot (`data-tip`)
//       },
//     ],
//     comparison:             // optional second series drawn thin above the
//                             // main dots: a range bar with an optional
//                             // typical tick, or a single small open dot
//       {
//         kind: "range",
//         low: number,
//         high: number,
//         tip: string | null,
//         typical: { at: number, tip: string | null } | null,
//       }
//       | {
//         kind: "dot",
//         at: number,
//         tip: string | null,
//       }
//       | null,
//     estimate: {             // optional dashed stretch from an estimate to
//                             // the value it is judged at
//       from: number,
//       to: number,
//       tip: string | null,
//     } | null,
//     keyboard: boolean,      // optional (default false): when true and at
//                             // least one dot or mark is reachable, enables
//                             // listbox/option ARIA and inner keyboard
//                             // navigation over the strip's reachable items
//     tabStop: boolean,       // optional (default true when `keyboard` is
//                             // true; ignored when `!keyboard`): when true,
//                             // the host takes `tabindex="0"` (its own tab
//                             // stop); when false, it takes `tabindex="-1"`
//                             // so an enclosing view (such as a roving-row
//                             // table) can move focus into it by script
//     label: string | null,   // optional accessible name prefix when
//                             // `keyboard` is true (e.g. the row's label)
//   }
//
// Any numeric value that is not a finite number (null, NaN, Infinity) is
// left out (unless a dot names `beyond: "low" | "high"`), and any id that
// is not a string or finite number is ignored, so a description draws the
// same before and after a trip through JSON.
//
// Scale rule (`resolve`):
// - With a valid explicit `domain` (`[lo, hi]` of finite numbers, `lo <= hi`),
//   the scale spans it directly (widened by a tenth of its magnitude, or 0.1
//   at 0, each way where `lo === hi`), so limits and marks within it still
//   draw when there are no dots. Edge room is fixed at OUT (26 px) on both
//   sides independent of dots and limits, so rows in one column given the
//   same domain place any value at the same x whether or not they carry
//   beyond-scale items or limits. Dots below `lo` or above `hi`, and dots
//   with `beyond`, draw past a visible `//` axis break as outward-pointing
//   arrowheads; limits whose forbidden side covers the whole domain hatch
//   the strip without a line, limits whose safe side covers it are omitted,
//   out-of-domain marks and single points are omitted, and ranges and
//   estimates are clipped to the domain.
// - Without a valid `domain`, the scale spans every finite value of the
//   in-scale dots, comparison, estimate, limits and marks; a failing value,
//   mark or estimate past a limit widens that limit's band to its true place
//   so nothing draws outside the strip. Where there is no finite data value
//   and no `beyond` dot, nothing is drawn (`resolve` returns null). Where
//   only `beyond` dots are present, limits and marks (or `[0, 1]` if none)
//   set the scale. Where there is one slot (`dots.length === 1`), no lower
//   limit and every value is positive, 0 is kept in view. A one-value domain
//   is widened by a tenth of its magnitude (or 0.1 at 0) each way. Each edge
//   reserves OUT (26 px) if it carries any `beyond` dot, else BAND (14 px)
//   if it has an in-domain limit, else EDGE (8 px).
// - Beyond-scale markers: each edge with one or more beyond-scale dots ends
//   the scale (and any hatched band) at a `//` axis break and places
//   outward-pointing vector arrowheads in the clean bay beyond it (fanned
//   slightly when several share an edge, with their count shown above them
//   when more than one: the number up to 999, "1k+" from 1000, over a break
//   drawn in its lower half alone so that the count's line is clear of it).
//   Normal, typical, picked and hovered states of every beyond marker, and
//   the count, stay inside the host at any width from 60 px up. A strip with
//   a domain keeps little scale between its two edge rooms where it is
//   narrow (8 px of it at 60 px wide, 38 px at 90 px): its in-scale dots
//   merge there and one at the domain's edge touches the break; below 60 px
//   the widget promises nothing.
// - Marks: valid in-domain marks are sorted ascending by `at`, and any marks
//   at the exact same `at` (with `-0` normalized to `0`) merge into one mark
//   whose `data-tip` joins their distinct non-empty tips in input order with
//   `"; "` (or is omitted when none has a tip). Marks at different `at`
//   never merge, however close: two on one pixel draw as one pin whose
//   hover is split between their tips. Each drawn mark renders a thin solid
//   vertical stem topped with a narrow downward notch in the single mark
//   ink (`--lv-strip-mark`; the stem at about half of it, thinner than the
//   limit and neutral where the limit is red, so that the limit stays the
//   strongest line, and narrow enough that marks a few pixels apart stay
//   visibly distinct as two pins) at its exact scale position, beneath
//   `.dot` elements so dots on or beside a mark remain pickable and win
//   hover. Each mark with a tip owns a separate hover element (`.mark`)
//   spanning up to 4 px on each side of `at`, clipped to `[0, 100%]` and
//   bounded on each side by the exact midpoint to the adjacent mark, tipped
//   or not, in CSS `max()`, so that no mark's hover area reaches past the
//   midpoint to another's pin at any strip width; a mark's area is
//   therefore half the distance between its neighbours at most, and one
//   between two marks on its own pixel can't be hovered. Marks without a
//   tip have no `data-tip` and no hover area: the strip's own tip shows
//   over them.
//
// A strip's state is plain data on its host element (`host.ledareStrip`:
// `{description, pick, ids, stops, active, uid}`), with no module-private
// per-host table, so separate bundled copies of the widget on one page
// interoperate freely. `ids` snapshots each drawn dot's id at render time so
// clicks and `setPick` remain bound to what was drawn even if a caller
// mutates its description object later without calling `update`. A view
// changes a strip through `update` and sets its chosen id through `setPick`:
// `pick` is the view's state, held as given (for any valid string or
// finite-number id; cleared to null otherwise), and `.pick` (plus
// `aria-selected` when `keyboard` is enabled) is applied in place without
// redrawing to whichever drawn dot matches now or after a later `update`;
// `pickOf` returns what was set. A click on a pickable dot emits a bubbling,
// composed `CustomEvent` (`PICK_EVENT`, `detail: { id }`) from the host and
// marks the raw `click` event for `isPickClick(event)` without stopping its
// propagation, so a view can skip its row click without inspecting strip DOM
// while page-level click handlers still see the click. On a non-extensible
// click event (e.g. frozen), `PICK_EVENT` is still dispatched while
// `isPickClick(event)` returns false. Hover texts are `data-tip` attributes
// for the view's chrome.
//
// Keyboard access (`keyboard: true`):
// - Off by default (`!desc.keyboard` leaves the DOM identical to before).
// - When `keyboard` is true, reachable stops are drawn dots that are
//   pickable (`isId(dot.id)`) or carry a non-empty `tip` (in-scale, even,
//   or beyond-scale arrowheads) and merged in-domain marks with a non-empty
//   `tip`. If there are none, the host takes no `tabindex` or ARIA attributes
//   and is not focusable (`hasStops(host)` returns false).
// - When at least one stop is reachable (`hasStops(host)` returns true), the
//   host carries `tabindex="0"` when `desc.tabStop !== false` (the default,
//   so a standalone keyboard strip is reachable by Tab) or `tabindex="-1"`
//   when `desc.tabStop === false` (so an enclosing view whose rows already
//   own a roving tab stop can enter the strip by script without adding a tab
//   stop per row), together with `role="listbox"`,
//   `aria-orientation="horizontal"`, `aria-label` from `desc.label` and the
//   dot/mark counts, and `aria-description` from `desc.tip` when present.
//   Each stop carries a unique `id`, `role="option"`, `aria-label` (its tip
//   text, or id/kind fallback), `aria-posinset` (1-based) and `aria-setsize`
//   matching the left-to-right stop order rather than DOM stacking order,
//   `aria-selected` kept in sync with `pick`, and `aria-disabled="true"`
//   where it is not pickable (marks and unpickable dots); non-stop children
//   are marked `aria-hidden="true"`.
// - Stops are ordered left to right on the scale: in `"even"` mode by array
//   order; in `"scale"` mode as low-beyond dots (explicit `beyond: "low"`
//   before finite values `< d0`, ascending), then in-scale dots and tipped
//   marks ascending by position (dots before marks at an exact tie), then
//   high-beyond dots (finite values `> d1` ascending, then explicit
//   `beyond: "high"`), breaking equal positions in array order.
// - Focus stays on the host while the current stop is exposed through
//   `aria-activedescendant` and class `.kbd` (and `.kbd-active` on the
//   host). Receiving focus enters the picked dot if present, else the first
//   stop. `ArrowLeft`, `ArrowRight`, `Home` and `End` move across stops
//   (stopping propagation so enclosing row handlers do not also act);
//   pressing `ArrowLeft` while already on the first stop dispatches a
//   bubbling, composed, cancelable `EXIT_EVENT` (`detail: { reason: "left" }`)
//   so an enclosing view can return focus to its row (if unhandled, focus
//   stays on the host at the first stop). `ArrowUp` and `ArrowDown` are not
//   intercepted and bubble to any enclosing row handler (moving to the
//   previous or next row's disclosure, which blurs the strip). When
//   re-entering an exited strip on the host after `Escape`, `ArrowRight` and
//   `ArrowLeft` enter at the picked dot if present (matching focus), else
//   the first or last stop respectively. When a stop is activated by focus
//   or keyboard navigation while the strip is scrolled out of the viewport
//   (for instance after a keyboard pick scrolled down to an item), the strip
//   is scrolled back into view before computing the tip position; if the
//   stop's anchor is still completely outside the viewport, the tip is
//   hidden (`text: null`). `Enter` and `Space` stop propagation and, on a
//   pickable dot, dispatch `PICK_EVENT` with the same `detail: { id }` as a
//   click (on a mark, unpickable dot, or exited strip they do nothing).
//   `Escape` while a stop is active stops propagation, clears the active
//   stop and tip, and dispatches `EXIT_EVENT` (`detail: { reason: "escape" }`)
//   so an enclosing view can return focus to its row; if unhandled, focus
//   stays on the host in the exited state and a second `Escape` propagates
//   so the enclosing view can handle it. A `mousedown` of any button clears any
//   active keyboard state and temporarily removes `tabindex` without calling
//   `preventDefault()` (restoring it on `mouseup` or the next turn), so
//   pointer focus flows to the enclosing view container just as without
//   keyboard mode and pointer clicks keep their exact non-keyboard behavior.
// - On activation, movement, exit (`Escape`), or `blur`, the host dispatches
//   a bubbling, composed `CustomEvent` (`TIP_EVENT`,
//   `detail: { text, x, y, rect }`) so the host view can drive its own tip
//   layer without the widget knowing the view (`text: null` hides the tip;
//   `x, y` are the viewport center of the dot or of the mark's `.mark-pin`).

import { el } from "../../js/dom.mjs";

// The class of a strip's host, under which the strips' rules apply.
export const HOST = "lv-strip";

// The bubbling, composed CustomEvent dispatched from a strip's host when a
// pickable dot is clicked or activated by keyboard (`detail: { id }`).
export const PICK_EVENT = "ledare:strip-pick";

// The bubbling, composed CustomEvent dispatched from a strip's host when
// keyboard focus enters, moves across, or leaves a stop
// (`detail: { text, x, y, rect }`; `text: null` hides the tip).
export const TIP_EVENT = "ledare:strip-tip";

// The bubbling, composed, cancelable CustomEvent dispatched from a strip's
// host when keyboard navigation asks to exit back to an enclosing control
// (`detail: { reason: "left" | "escape" }`): on `ArrowLeft` at the first stop,
// or on `Escape` leaving an active stop.
export const EXIT_EVENT = "ledare:strip-exit";

// Shared across module copies via the global symbol registry so a host
// view bundled separately from a strip's creator still recognizes a pick
// click without looking inside the strip's DOM.
const PICK_CLICK = Symbol.for("ledare.strip.pick");

// Shared counter key on a host's document so option ids stay unique across
// separately bundled copies of the widget on one page.
const UID_SEQ = Symbol.for("ledare.strip.seq");

// The strips' edge room in pixels:
// - EDGE (8 px) for an auto-fitted edge with no limit and no beyond dots;
// - BAND (14 px) for an auto-fitted edge with an in-domain limit;
// - OUT (26 px) for both edges of an explicit-domain strip (fixed regardless
//   of dots so rows sharing a domain share one x) and for an auto-fitted
//   edge carrying explicit `beyond` dots.
// BREAK_AT (19 px from the edge) is where the `//` axis break sits and
// where a hatched band ends when beyond dots occupy that edge.
const BAND = 14;
const EDGE = 8;
const OUT = 26;
const BREAK_AT = 19;
// Half-width in pixels of a tipped mark's nominal hover area on each side
// of `at` (clamped at the strip's edges and split at the midpoint between
// adjacent tipped marks).
const MARK_HALF = 4;

const isValue = (v) => typeof v === "number" && Number.isFinite(v);
const isId = (id) =>
  typeof id === "string" || (typeof id === "number" && Number.isFinite(id));
const isDomain = (d) =>
  Array.isArray(d) &&
  d.length === 2 &&
  isValue(d[0]) &&
  isValue(d[1]) &&
  d[0] <= d[1];
const beyondSide = (dot) =>
  dot && (dot.beyond === "low" || dot.beyond === "high") ? dot.beyond : null;

// A host's plain-data state, `{description, pick, ids}`, by its element.
const stateOf = (node) => (node && node.ledareStrip) || null;

// Widen a zero-width span about its single value.
function widenIfPoint(d0, d1) {
  if (d1 !== d0) return [d0, d1];
  const a = Math.abs(d0) || 1;
  return [d0 - a * 0.1, d1 + a * 0.1];
}

// A strip's scale from `d0` to `d1`, `left` and `right` pixels kept at its
// edges: where a value stands (`at`), how wide a span is (`wide`), how wide
// the span from `px0` px from the left edge to a value is (`fromLeft`), and
// unwrapped math expressions from either edge shifted by `dx` px (`atExpr`,
// `fromRightExpr`) for CSS `max()`, each as CSS of the strip's width.
function scaleOf(d0, d1, left, right) {
  const spanPx = left + right;
  const fraction = (v) => (v - d0) / (d1 - d0);
  const kOf = (v) => Number(fraction(v).toFixed(5));
  const expr = (px, k) => {
    if (k === 0) return px + "px";
    return px + "px + (100% - " + spanPx + "px) * " + k;
  };
  const css = (px, f) => {
    const k = Number(f.toFixed(5));
    if (k === 0) return px + "px";
    return "calc(" + expr(px, k) + ")";
  };
  return {
    at: (v) => css(left, fraction(v)),
    wide: (a, b) => css(0, fraction(b) - fraction(a)),
    fromLeft: (px0, v) => css(left - px0, fraction(v)),
    atExpr: (v, dx = 0) => expr(left + dx, kOf(v)),
    fromRightExpr: (v, dx = 0) => {
      const kr = Number((1 - kOf(v)).toFixed(5));
      return expr(right + dx, kr);
    },
  };
}

// The scale of `description`: `{d0, d1, low, high, left, right}`, or null
// in "even" mode or where no valid `domain` is given and there is no finite
// data value or `beyond` dot to place.
export function resolve(description) {
  const desc = description || {};
  if (desc.mode === "even") return null;
  const limits = desc.limits || {};
  const low = isValue(limits.low) ? limits.low : null;
  const high = isValue(limits.high) ? limits.high : null;
  const dots = Array.isArray(desc.dots) ? desc.dots : [];

  if (isDomain(desc.domain)) {
    const [d0, d1] = widenIfPoint(desc.domain[0], desc.domain[1]);
    return {
      d0,
      d1,
      low,
      high,
      left: OUT,
      right: OUT,
    };
  }

  let d0 = Infinity;
  let d1 = -Infinity;
  let hasData = false;
  let hasBeyondLow = false;
  let hasBeyondHigh = false;
  const include = (v, isData) => {
    if (!isValue(v)) return;
    if (isData) hasData = true;
    if (v < d0) d0 = v;
    if (v > d1) d1 = v;
  };
  for (const d of dots) {
    if (!d) continue;
    const side = beyondSide(d);
    if (side === "low") hasBeyondLow = true;
    else if (side === "high") hasBeyondHigh = true;
    else include(d.value, true);
  }
  const comp = desc.comparison;
  if (comp && comp.kind === "range") {
    if (isValue(comp.low) && isValue(comp.high)) {
      include(comp.low, true);
      include(comp.high, true);
    }
    if (comp.typical) include(comp.typical.at, true);
  } else if (comp && comp.kind === "dot") {
    include(comp.at, true);
  }
  const est = desc.estimate;
  if (est && isValue(est.from) && isValue(est.to)) {
    include(est.from, true);
    include(est.to, true);
  }
  if (!hasData && !hasBeyondLow && !hasBeyondHigh) return null;
  include(low, false);
  include(high, false);
  for (const m of desc.marks || []) if (m) include(m.at, false);
  if (!Number.isFinite(d0)) {
    d0 = 0;
    d1 = 1;
  } else {
    if (dots.length === 1 && d0 > 0 && low === null) d0 = 0;
    [d0, d1] = widenIfPoint(d0, d1);
  }

  const lowIn = low !== null && low >= d0 && low <= d1;
  const highIn = high !== null && high >= d0 && high <= d1;
  return {
    d0,
    d1,
    low,
    high,
    left: hasBeyondLow ? OUT : lowIn ? BAND : EDGE,
    right: hasBeyondHigh ? OUT : highIn ? BAND : EDGE,
  };
}

// Dots of `description` that are drawn as `.dot` elements, in their DOM
// and visual stacking order: `{dot, side, slot}` where `side` is `"low"`,
// `"high"`, or null (in-scale / even).
function placedDots(description, resolved) {
  const desc = description || {};
  const dots = Array.isArray(desc.dots) ? desc.dots : [];
  const out = [];
  if (desc.mode === "even") {
    for (let i = 0; i < dots.length; i++)
      if (dots[i]) out.push({ dot: dots[i], side: null, slot: i });
    return out;
  }
  if (!resolved) return out;
  const { d0, d1 } = resolved;
  for (let i = 0; i < dots.length; i++) {
    const d = dots[i];
    if (!d) continue;
    const explicit = beyondSide(d);
    if (explicit) {
      out.push({ dot: d, side: explicit, slot: i });
    } else if (isValue(d.value)) {
      const side = d.value < d0 ? "low" : d.value > d1 ? "high" : null;
      out.push({ dot: d, side, slot: i });
    }
  }
  return out;
}

// Position of the `index`-th of `count` beyond-scale arrowheads inside the
// `OUT` bay past the `//` break, placing the last dot in stacking order
// outermost while keeping rest, typical, picked and hovered bounds strictly
// inside the host at any width from 60 px up.
function beyondPosition(side, index, count) {
  let offset;
  if (count <= 1) {
    offset = 8.5;
  } else {
    const span = Math.min((count - 1) * 1.5, 3);
    offset = Number((8 + span * (1 - index / (count - 1))).toFixed(2));
  }
  return side === "low" ? offset + "px" : "calc(100% - " + offset + "px)";
}

// The `//` axis break of an edge, which parts the scale's end from the bay
// of its beyond-scale markers. Beside a count, which may reach over the
// break's column, the break is the lower half alone, so that the count's
// line stays clear of it, leaning as far across as the whole one does, so
// that it still reads as slanted at 1x.
function makeBreak(side, counted) {
  const top = counted ? 11 : 3;
  const run = 1.7;
  return el(
    "svg:svg",
    {
      class:
        "bbreak bbreak-" +
        (side === "low" ? "lo" : "hi") +
        (counted ? " counted" : ""),
      viewBox: "0 0 5 22",
      "aria-hidden": "true",
    },
    el("svg:line", { x1: 0.8, y1: 19, x2: 0.8 + run, y2: top }),
    el("svg:line", { x1: 2.7, y1: 19, x2: 2.7 + run, y2: top }),
  );
}

// The words of a count of beyond-scale dots: the number up to 999, "1k+"
// from 1000, so that it is three characters at most and stays in its bay.
function countWords(count) {
  return count > 999 ? "1k+" : String(count);
}

// A vector arrowhead inside a beyond-scale `.dot` (`13×12` box centered on
// the strip's dot line; both `.shape` and its `.ring` selection halo stay
// strictly inside `0..13 × 0..12`).
function makeBeyondArrow(side) {
  const hi = side === "high";
  return el(
    "svg:svg",
    { viewBox: "0 0 13 12", "aria-hidden": "true" },
    el("svg:polygon", {
      class: "ring",
      points: hi
        ? "0.8,0.8 12.2,6 0.8,11.2 2.9,6"
        : "12.2,0.8 0.8,6 12.2,11.2 10.1,6",
    }),
    el("svg:polygon", {
      class: "shape",
      points: hi ? "2,2 11,6 2,10 4,6" : "11,2 2,6 11,10 9,6",
    }),
  );
}

// Normalize, filter to `[d0, d1]`, sort ascending by `at`, and merge marks
// at the exact same `at` (joining distinct non-empty tips in input order
// with `"; "`).
function prepareMarks(rawMarks, d0, d1) {
  const valid = [];
  for (const m of rawMarks || []) {
    if (!m || !isValue(m.at) || m.at < d0 || m.at > d1) continue;
    valid.push({
      at: m.at === 0 ? 0 : m.at,
      tip: m.tip ? String(m.tip) : null,
    });
  }
  valid.sort((a, b) => a.at - b.at);
  const merged = [];
  for (const m of valid) {
    const prev = merged.length > 0 ? merged[merged.length - 1] : null;
    if (prev && prev.at === m.at) {
      if (m.tip && !prev.tips.includes(m.tip)) prev.tips.push(m.tip);
    } else {
      merged.push({ at: m.at, tips: m.tip ? [m.tip] : [] });
    }
  }
  return merged.map((m) => ({
    at: m.at,
    tip: m.tips.length > 0 ? m.tips.join("; ") : null,
  }));
}

// Visual pin of a scale mark: thin solid vertical stem topped with a narrow
// downward notch, centered at `left` (`x(at)`).
function makeMarkPin(left) {
  return el(
    "svg:svg",
    {
      class: "mark-pin",
      style: "left:" + left,
      viewBox: "0 0 7 22",
      "aria-hidden": "true",
    },
    el("svg:line", { class: "stem", x1: 3.5, y1: 2.2, x2: 3.5, y2: 22 }),
    el("svg:polygon", { class: "head", points: "2.1,0 4.9,0 3.5,3.4" }),
  );
}

// A dot element (in-scale, even, or beyond-scale).
function makeDot(dot, left, side) {
  const pickable = isId(dot.id);
  return el(
    "div",
    {
      class:
        "dot" +
        (side ? " beyond beyond-" + (side === "low" ? "lo" : "hi") : "") +
        (dot.failing ? " out" : "") +
        (dot.worst ? " w" : "") +
        (dot.typical ? " typ1" : "") +
        (pickable ? " pickable" : ""),
      style: "left:" + left,
      "data-tip": dot.tip || null,
    },
    side ? makeBeyondArrow(side) : null,
  );
}

// Build the children, drawn dot-id snapshot, and keyboard-reachable stops
// of `description`.
function buildNodes(description) {
  const desc = description || {};
  const nodes = [];
  const dots = Array.isArray(desc.dots) ? desc.dots : [];
  if (desc.mode === "even") {
    const n = dots.length;
    const placed = placedDots(desc, null);
    const ids = [];
    const stops = [];
    for (const entry of placed) {
      const id = isId(entry.dot.id) ? entry.dot.id : null;
      ids.push(id);
      const dotEl = makeDot(
        entry.dot,
        (((entry.slot + 0.5) / n) * 100).toFixed(2) + "%",
        null,
      );
      nodes.push(dotEl);
      const tip = entry.dot.tip ? String(entry.dot.tip) : null;
      if (id !== null || tip !== null) {
        stops.push({
          kind: "dot",
          id,
          tip,
          el: dotEl,
          anchor: dotEl,
          bucket: 1,
          pos: entry.slot,
          kindOrder: 0,
          order: entry.slot,
        });
      }
    }
    return { nodes, ids, stops };
  }
  const resolved = resolve(desc);
  if (!resolved) return { nodes, ids: [], stops: [] };
  const { d0, d1, low, high, left, right } = resolved;
  const scale = scaleOf(d0, d1, left, right);
  const x = scale.at;
  const span = (a, b) => scale.wide(a, b);
  const inDomain = (v) => v >= d0 && v <= d1;

  const placed = placedDots(desc, resolved);
  let dotMin = Infinity;
  let dotMax = -Infinity;
  let inScaleCount = 0;
  let lowCount = 0;
  let highCount = 0;
  let lowFailing = false;
  let highFailing = false;
  for (const { dot, side } of placed) {
    if (side === "low") {
      lowCount++;
      if (dot.failing) lowFailing = true;
    } else if (side === "high") {
      highCount++;
      if (dot.failing) highFailing = true;
    } else {
      inScaleCount++;
      if (dot.value < dotMin) dotMin = dot.value;
      if (dot.value > dotMax) dotMax = dot.value;
    }
  }

  // Limits and hatched forbidden bands (clipped to `[d0, d1]`, stopping
  // cleanly at an active `//` axis break so the beyond bay stays clear).
  const fullZone = (low !== null && low > d1) || (high !== null && high < d0);
  if (fullZone) {
    nodes.push(
      el("div", {
        class: "zone",
        style:
          "left:" +
          (lowCount > 0 ? BREAK_AT + "px" : "0") +
          ";right:" +
          (highCount > 0 ? BREAK_AT + "px" : "0"),
      }),
    );
  } else {
    if (low !== null && inDomain(low))
      nodes.push(
        el("div", {
          class: "zone",
          style:
            lowCount > 0
              ? "left:" + BREAK_AT + "px;width:" + scale.fromLeft(BREAK_AT, low)
              : "left:0;width:" + x(low),
        }),
        el("div", { class: "lim", style: "left:" + x(low) }),
      );
    if (high !== null && inDomain(high))
      nodes.push(
        el("div", {
          class: "zone",
          style:
            "left:" +
            x(high) +
            ";right:" +
            (highCount > 0 ? BREAK_AT + "px" : "0"),
        }),
        el("div", { class: "lim", style: "left:" + x(high) }),
      );
  }

  const stops = [];
  const marks = prepareMarks(desc.marks, d0, d1);
  for (let i = 0; i < marks.length; i++) {
    const m = marks[i];
    const pinLeft = x(m.at);
    let style;
    if (m.tip !== null) {
      const prev = i > 0 ? marks[i - 1] : null;
      const next = i < marks.length - 1 ? marks[i + 1] : null;
      const leftTerms = ["0px", scale.atExpr(m.at, -MARK_HALF)];
      if (prev) leftTerms.push(scale.atExpr((prev.at + m.at) / 2, 0));
      const rightTerms = ["0px", scale.fromRightExpr(m.at, -MARK_HALF)];
      if (next) rightTerms.push(scale.fromRightExpr((m.at + next.at) / 2, 0));
      style =
        "left:max(" +
        leftTerms.join(", ") +
        ");right:max(" +
        rightTerms.join(", ") +
        ")";
    } else {
      style = "left:" + pinLeft;
    }
    const markEl = el("div", {
      class: "mark",
      style,
      "data-tip": m.tip,
    });
    const pinEl = makeMarkPin(pinLeft);
    nodes.push(markEl, pinEl);
    if (m.tip !== null) {
      stops.push({
        kind: "mark",
        id: null,
        tip: m.tip,
        el: markEl,
        anchor: pinEl,
        bucket: 1,
        pos: m.at,
        kindOrder: 1,
        order: i,
      });
    }
  }

  const comp = desc.comparison;
  if (comp && comp.kind === "range") {
    if (isValue(comp.low) && isValue(comp.high)) {
      const lo = Math.min(comp.low, comp.high);
      const hi = Math.max(comp.low, comp.high);
      if (hi >= d0 && lo <= d1) {
        const clo = Math.max(lo, d0);
        const chi = Math.min(hi, d1);
        nodes.push(
          el("div", {
            class: "rng o",
            style: "left:" + x(clo) + ";width:" + span(clo, chi),
            "data-tip": comp.tip || null,
          }),
        );
      }
    }
    if (comp.typical && isValue(comp.typical.at) && inDomain(comp.typical.at))
      nodes.push(
        el("div", {
          class: "otyp",
          style: "left:" + x(comp.typical.at),
          "data-tip": comp.typical.tip || null,
        }),
      );
  } else if (
    comp &&
    comp.kind === "dot" &&
    isValue(comp.at) &&
    inDomain(comp.at)
  ) {
    nodes.push(
      el("div", {
        class: "odot",
        style: "left:" + x(comp.at),
        "data-tip": comp.tip || null,
      }),
    );
  }

  if (inScaleCount > 1)
    nodes.push(
      el("div", {
        class: "rng c",
        style: "left:" + x(dotMin) + ";width:" + span(dotMin, dotMax),
      }),
    );

  const est = desc.estimate;
  if (est && isValue(est.from) && isValue(est.to)) {
    const a = Math.min(est.from, est.to);
    const b = Math.max(est.from, est.to);
    if (b >= d0 && a <= d1) {
      const ca = Math.max(a, d0);
      const cb = Math.min(b, d1);
      nodes.push(
        el("div", {
          class: "est",
          style: "left:" + x(ca) + ";width:" + span(ca, cb),
          "data-tip": est.tip || null,
        }),
      );
    }
  }

  if (lowCount > 0) {
    nodes.push(makeBreak("low", lowCount > 1));
    if (lowCount > 1)
      nodes.push(
        el(
          "div",
          { class: "bcount bcount-lo" + (lowFailing ? " out" : "") },
          countWords(lowCount),
        ),
      );
  }
  if (highCount > 0) {
    nodes.push(makeBreak("high", highCount > 1));
    if (highCount > 1)
      nodes.push(
        el(
          "div",
          { class: "bcount bcount-hi" + (highFailing ? " out" : "") },
          countWords(highCount),
        ),
      );
  }

  const ids = [];
  let lowIdx = 0;
  let highIdx = 0;
  for (const { dot, side, slot } of placed) {
    const id = isId(dot.id) ? dot.id : null;
    ids.push(id);
    let pos;
    if (side === "low") pos = beyondPosition("low", lowIdx++, lowCount);
    else if (side === "high")
      pos = beyondPosition("high", highIdx++, highCount);
    else pos = x(dot.value);
    const dotEl = makeDot(dot, pos, side);
    nodes.push(dotEl);
    const tip = dot.tip ? String(dot.tip) : null;
    if (id !== null || tip !== null) {
      const explicit = beyondSide(dot);
      let bucket = 1;
      let scalePos = dot.value;
      if (side === "low") {
        bucket = 0;
        scalePos = explicit === "low" ? -Infinity : dot.value;
      } else if (side === "high") {
        bucket = 2;
        scalePos = explicit === "high" ? Infinity : dot.value;
      }
      stops.push({
        kind: "dot",
        id,
        tip,
        el: dotEl,
        anchor: dotEl,
        bucket,
        pos: scalePos,
        kindOrder: 0,
        order: slot,
      });
    }
  }

  stops.sort((a, b) => {
    if (a.bucket !== b.bucket) return a.bucket - b.bucket;
    if (a.pos !== b.pos) return a.pos < b.pos ? -1 : 1;
    if (a.kindOrder !== b.kindOrder) return a.kindOrder - b.kindOrder;
    return a.order - b.order;
  });
  return { nodes, ids, stops };
}

// Drawn dot ids of `state`: the snapshot recorded at draw time, falling back
// to re-deriving from `state.description` only if absent.
function idsOf(state) {
  if (Array.isArray(state.ids)) return state.ids;
  const desc = state.description || {};
  return placedDots(desc, resolve(desc)).map((e) =>
    isId(e.dot.id) ? e.dot.id : null,
  );
}

// Allocate a document-unique prefix for `host`'s option ids once.
function ensureUid(host, state) {
  if (typeof state.uid === "string" && state.uid) return state.uid;
  const scope = (host && host.ownerDocument) || globalThis;
  const next = (Number(scope[UID_SEQ]) || 0) + 1;
  scope[UID_SEQ] = next;
  state.uid = "lv-strip-" + next;
  return state.uid;
}

// Whether `host` currently holds DOM focus in its own shadow or document root.
function isHostFocused(host) {
  if (!host) return false;
  const root =
    typeof host.getRootNode === "function" ? host.getRootNode() : null;
  const active =
    (root && root.activeElement) ||
    (host.ownerDocument && host.ownerDocument.activeElement);
  return active === host;
}

// Dispatch a bubbling, composed CustomEvent from `host`.
function dispatchStripEvent(host, name, detail, { cancelable = false } = {}) {
  const win = host.ownerDocument && host.ownerDocument.defaultView;
  const EventCtor = (win && win.CustomEvent) || globalThis.CustomEvent;
  host.dispatchEvent(
    new EventCtor(name, {
      bubbles: true,
      composed: true,
      cancelable,
      detail,
    }),
  );
}

// Layout viewport dimensions of `host`'s document, or `{ vw: 0, vh: 0 }` when
// unavailable.
function viewportSize(host) {
  const doc = host && host.ownerDocument;
  const win = doc && doc.defaultView;
  const docEl = doc && doc.documentElement;
  const vw = (docEl && docEl.clientWidth) || (win && win.innerWidth) || 0;
  const vh = (docEl && docEl.clientHeight) || (win && win.innerHeight) || 0;
  return { vw, vh };
}

// Scroll `host` back into the viewport synchronously when it is clipped or
// scrolled off-screen (e.g. after a keyboard pick scrolled far down an items
// table) so the focused stop and its tip are both visible on screen.
function ensureInView(host) {
  if (
    !host ||
    typeof host.getBoundingClientRect !== "function" ||
    typeof host.scrollIntoView !== "function"
  ) {
    return;
  }
  const { vh } = viewportSize(host);
  if (!(vh > 0)) return;
  const rect = host.getBoundingClientRect();
  if (!(rect.height > 0)) return;
  if (rect.bottom <= 0 || rect.top >= vh) {
    host.scrollIntoView({ block: "center", inline: "nearest" });
  } else if (rect.top < 0 || rect.bottom > vh) {
    host.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
}

// Emit `TIP_EVENT` for `stop` (or `text: null` to hide when absent, untipped,
// or still completely outside the viewport).
function emitTip(host, stop) {
  if (!stop || !stop.tip) {
    dispatchStripEvent(host, TIP_EVENT, {
      text: null,
      x: 0,
      y: 0,
      rect: null,
    });
    return;
  }
  const anchor = stop.anchor || stop.el;
  const raw =
    anchor && typeof anchor.getBoundingClientRect === "function"
      ? anchor.getBoundingClientRect()
      : null;
  const rect = raw
    ? {
        left: raw.left,
        top: raw.top,
        right: raw.right,
        bottom: raw.bottom,
        width: raw.width,
        height: raw.height,
      }
    : { left: 0, top: 0, right: 0, bottom: 0, width: 0, height: 0 };
  const { vw, vh } = viewportSize(host);
  if (
    raw &&
    vh > 0 &&
    vw > 0 &&
    (rect.height > 0 || rect.width > 0) &&
    (rect.bottom <= 0 || rect.top >= vh || rect.right <= 0 || rect.left >= vw)
  ) {
    dispatchStripEvent(host, TIP_EVENT, {
      text: null,
      x: 0,
      y: 0,
      rect: null,
    });
    return;
  }
  dispatchStripEvent(host, TIP_EVENT, {
    text: stop.tip,
    x: rect.left + rect.width / 2,
    y: rect.top + rect.height / 2,
    rect,
  });
}

// Accessible name of a keyboard-enabled strip host from `desc.label` and
// the counts of its reachable dots and marks.
function stripAriaLabel(desc, stops) {
  let dotCount = 0;
  let markCount = 0;
  for (const s of stops) {
    if (s.kind === "dot") dotCount++;
    else markCount++;
  }
  const parts = [];
  if (dotCount > 0) parts.push(dotCount === 1 ? "1 dot" : dotCount + " dots");
  if (markCount > 0)
    parts.push(markCount === 1 ? "1 mark" : markCount + " marks");
  const summary = parts.join(", ");
  const label = desc && typeof desc.label === "string" ? desc.label.trim() : "";
  const base = label ? label + " strip" : "Strip";
  return summary ? base + " (" + summary + ")" : base;
}

// Index of the picked dot among `state.stops`, or -1 when none is picked or
// no stop matches `state.pick`.
function pickedStopIndex(state) {
  const stops = Array.isArray(state.stops) ? state.stops : [];
  if (stops.length === 0 || !isId(state.pick)) return -1;
  for (let i = 0; i < stops.length; i++) {
    if (stops[i].kind === "dot" && stops[i].id === state.pick) return i;
  }
  return -1;
}

// Starting stop index when a keyboard-enabled strip gains focus or is
// re-entered: the picked dot if present among its stops, else the leftmost
// stop.
function initialActiveIndex(state) {
  const stops = Array.isArray(state.stops) ? state.stops : [];
  if (stops.length === 0) return -1;
  const picked = pickedStopIndex(state);
  return picked >= 0 ? picked : 0;
}

// Host `tabindex` value for `state`, or null when keyboard mode is off or
// nothing is reachable. Defaults to `"0"` (own tab stop) unless `tabStop` is
// explicitly `false` (`"-1"`, script-focusable only).
function tabIndexFor(state) {
  if (!state || !Array.isArray(state.stops) || state.stops.length === 0) {
    return null;
  }
  const desc = state.description || {};
  return desc.tabStop === false ? "-1" : "0";
}

// Clear the strip's active inner keyboard stop while keeping focus on `host`.
function clearActive(host, state, { emit = true } = {}) {
  const wasActive = typeof state.active === "number" && state.active >= 0;
  const stops = Array.isArray(state.stops) ? state.stops : [];
  for (const s of stops) {
    if (s && s.el) s.el.classList.remove("kbd");
  }
  state.active = -1;
  host.classList.remove("kbd-active");
  host.removeAttribute("aria-activedescendant");
  if (emit && wasActive) emitTip(host, null);
}

// Set the strip's active inner keyboard stop to `index` and notify the host
// view's tip layer.
function setActive(host, state, index, { emit = true, scroll = false } = {}) {
  const stops = Array.isArray(state.stops) ? state.stops : [];
  if (index < 0 || index >= stops.length) {
    clearActive(host, state, { emit });
    return;
  }
  for (let i = 0; i < stops.length; i++) {
    if (stops[i] && stops[i].el) {
      stops[i].el.classList.toggle("kbd", i === index);
    }
  }
  state.active = index;
  const stop = stops[index];
  host.classList.add("kbd-active");
  if (stop && stop.el && stop.el.id) {
    host.setAttribute("aria-activedescendant", stop.el.id);
  } else {
    host.removeAttribute("aria-activedescendant");
  }
  if (scroll) ensureInView(host);
  if (emit) emitTip(host, stop);
}

// Mark every drawn dot on `host` whose id strictly equals `id`, clearing
// any earlier `.pick` in place without mutating `state.pick`. Keeps
// `aria-selected` in sync where `keyboard` mode placed `role="option"`.
function applyPick(host, id, ids) {
  for (const node of host.querySelectorAll(".dot.pick")) {
    node.classList.remove("pick");
    if (node.getAttribute("role") === "option") {
      node.setAttribute("aria-selected", "false");
    }
  }
  if (!isId(id)) return;
  const dotNodes = host.querySelectorAll(".dot");
  const count = Math.min(dotNodes.length, ids.length);
  for (let i = 0; i < count; i++) {
    if (ids[i] === id) {
      dotNodes[i].classList.add("pick");
      if (dotNodes[i].getAttribute("role") === "option") {
        dotNodes[i].setAttribute("aria-selected", "true");
      }
    }
  }
}

// Render `state` into `host`, updating its attributes, children, drawn-id
// snapshot, keyboard stops, and picked mark (preserving `state.pick` even if
// no drawn dot currently matches it).
function draw(host, state) {
  const desc = state.description || {};
  const prevActive = typeof state.active === "number" ? state.active : -1;
  const focused = isHostFocused(host);
  host.className = HOST + (desc.mode === "even" ? " even" : "");
  if (desc.tip) host.setAttribute("data-tip", desc.tip);
  else host.removeAttribute("data-tip");
  const { nodes, ids, stops } = buildNodes(desc);
  state.ids = ids;
  const keyboard = Boolean(desc.keyboard) && stops.length > 0;
  state.stops = keyboard ? stops : [];
  state.active = -1;
  if (keyboard) {
    const uid = ensureUid(host, state);
    const stopEls = new Set(stops.map((s) => s.el));
    for (const node of nodes) {
      if (!stopEls.has(node) && node && !node.hasAttribute("aria-hidden")) {
        node.setAttribute("aria-hidden", "true");
      }
    }
    for (let i = 0; i < stops.length; i++) {
      const s = stops[i];
      s.el.id = uid + "-" + i;
      s.el.setAttribute("role", "option");
      s.el.setAttribute(
        "aria-label",
        s.tip || (isId(s.id) ? String(s.id) : s.kind),
      );
      s.el.setAttribute("aria-posinset", String(i + 1));
      s.el.setAttribute("aria-setsize", String(stops.length));
      s.el.setAttribute("aria-selected", "false");
      if (s.kind !== "dot" || !isId(s.id)) {
        s.el.setAttribute("aria-disabled", "true");
      }
    }
    const ti = tabIndexFor(state);
    if (ti !== null) host.setAttribute("tabindex", ti);
    else host.removeAttribute("tabindex");
    host.setAttribute("role", "listbox");
    host.setAttribute("aria-orientation", "horizontal");
    host.setAttribute("aria-label", stripAriaLabel(desc, stops));
    if (desc.tip) host.setAttribute("aria-description", String(desc.tip));
    else host.removeAttribute("aria-description");
    host.removeAttribute("aria-activedescendant");
  } else {
    host.removeAttribute("tabindex");
    host.removeAttribute("role");
    host.removeAttribute("aria-orientation");
    host.removeAttribute("aria-label");
    host.removeAttribute("aria-description");
    host.removeAttribute("aria-activedescendant");
  }
  host.replaceChildren(...nodes);
  applyPick(host, state.pick, ids);
  if (keyboard && focused && prevActive >= 0) {
    setActive(host, state, Math.min(prevActive, stops.length - 1), {
      emit: true,
    });
  } else if (prevActive >= 0) {
    emitTip(host, null);
  }
}

// `description` drawn into a host of its own, `div.lv-strip`, with optional
// initially picked dot id `pick`.
export function strip(description, pick = null) {
  const state = {
    description: description || {},
    pick: isId(pick) ? pick : null,
    ids: [],
    stops: [],
    active: -1,
    uid: null,
  };
  const host = el("div", { class: HOST });
  host.ledareStrip = state;
  draw(host, state);
  host.addEventListener("mousedown", () => {
    // Every button: a right or a middle press would give the focus to a
    // strip that is focusable by script (`tabindex="-1"`) as a left one does.
    const current = stateOf(host);
    if (!current || !current.stops || current.stops.length === 0) return;
    if (current.active >= 0) clearActive(host, current, { emit: true });
    if (isHostFocused(host) && typeof host.blur === "function") host.blur();
    // Temporarily drop `tabindex` without preventing default so the browser's
    // native pointer-focus step walks past the strip to the enclosing view
    // container (keeping `:focus-visible` and pointer clicks identical to a
    // non-keyboard strip), then restore it before `click` on `mouseup`.
    host.removeAttribute("tabindex");
    const doc = host.ownerDocument;
    const win = doc && doc.defaultView;
    const target = win || doc;
    let done = false;
    let timer = null;
    const restore = () => {
      if (done) return;
      done = true;
      if (timer !== null) {
        const clear = (win && win.clearTimeout) || globalThis.clearTimeout;
        if (typeof clear === "function") clear(timer);
        timer = null;
      }
      if (target && typeof target.removeEventListener === "function") {
        target.removeEventListener("mouseup", restore, true);
        target.removeEventListener("pointerup", restore, true);
      }
      const latest = stateOf(host);
      const ti = tabIndexFor(latest);
      if (ti !== null) host.setAttribute("tabindex", ti);
      else host.removeAttribute("tabindex");
    };
    if (target && typeof target.addEventListener === "function") {
      target.addEventListener("mouseup", restore, true);
      target.addEventListener("pointerup", restore, true);
    }
    const sched = (win && win.setTimeout) || globalThis.setTimeout;
    if (typeof sched === "function") {
      timer = sched(restore, 0);
    }
  });
  host.addEventListener("focus", () => {
    const current = stateOf(host);
    if (!current || !current.stops || current.stops.length === 0) return;
    if (current.active >= 0 && current.active < current.stops.length) {
      setActive(host, current, current.active, { emit: true, scroll: true });
    } else {
      setActive(host, current, initialActiveIndex(current), {
        emit: true,
        scroll: true,
      });
    }
  });
  host.addEventListener("blur", () => {
    const current = stateOf(host);
    if (!current) return;
    clearActive(host, current, { emit: true });
  });
  host.addEventListener("keydown", (event) => {
    const current = stateOf(host);
    if (!current || !current.stops || current.stops.length === 0) return;
    const stops = current.stops;
    const key = event.key;
    if (
      (key === "ArrowLeft" ||
        key === "ArrowRight" ||
        key === "Home" ||
        key === "End") &&
      !event.altKey &&
      !event.ctrlKey &&
      !event.metaKey
    ) {
      event.preventDefault();
      event.stopPropagation();
      if (key === "ArrowLeft" && current.active === 0) {
        dispatchStripEvent(
          host,
          EXIT_EVENT,
          { reason: "left" },
          { cancelable: true },
        );
        return;
      }
      let next;
      if (key === "Home") {
        next = 0;
      } else if (key === "End") {
        next = stops.length - 1;
      } else if (current.active < 0) {
        const picked = pickedStopIndex(current);
        next =
          picked >= 0 ? picked : key === "ArrowRight" ? 0 : stops.length - 1;
      } else {
        const delta = key === "ArrowRight" ? 1 : -1;
        next = Math.max(0, Math.min(stops.length - 1, current.active + delta));
      }
      setActive(host, current, next, { emit: true, scroll: true });
      return;
    }
    if (
      (key === "Enter" || key === " ") &&
      !event.altKey &&
      !event.ctrlKey &&
      !event.metaKey
    ) {
      event.preventDefault();
      event.stopPropagation();
      if (current.active < 0 || current.active >= stops.length) return;
      const stop = stops[current.active];
      if (stop.kind === "dot" && isId(stop.id)) {
        dispatchStripEvent(host, PICK_EVENT, { id: stop.id });
      }
      return;
    }
    if (key === "Escape") {
      if (current.active >= 0) {
        event.preventDefault();
        event.stopPropagation();
        clearActive(host, current, { emit: true });
        dispatchStripEvent(
          host,
          EXIT_EVENT,
          { reason: "escape" },
          { cancelable: true },
        );
      }
    }
  });
  host.addEventListener("click", (event) => {
    const dot =
      event.target && event.target.closest
        ? event.target.closest(".dot")
        : null;
    if (!dot || !host.contains(dot)) return;
    const current = stateOf(host);
    if (!current) return;
    const dotNodes = host.querySelectorAll(".dot");
    let idx = -1;
    for (let i = 0; i < dotNodes.length; i++) {
      if (dotNodes[i] === dot) {
        idx = i;
        break;
      }
    }
    if (idx < 0) return;
    const id = idsOf(current)[idx];
    if (!isId(id)) return;
    try {
      if (Object.isExtensible(event)) event[PICK_CLICK] = true;
    } catch {
      // Non-extensible click event: still emit PICK_EVENT; isPickClick returns false.
    }
    dispatchStripEvent(host, PICK_EVENT, { id });
  });
  return host;
}

// Whether `node` is a strip's host.
export const isStrip = (node) => !!stateOf(node);

// Whether `node` is a keyboard-enabled strip with at least one reachable stop.
export const hasStops = (node) => {
  const state = stateOf(node);
  return Boolean(state && Array.isArray(state.stops) && state.stops.length > 0);
};

// Whether `event`, a DOM click event, was a click on a pickable strip dot.
// A host view can check this in its own click handler to avoid toggling a
// row without inspecting the strip's DOM, while letting the click keep
// propagating to the rest of the page. Returns false on non-extensible
// events that could not be tagged.
export const isPickClick = (event) => !!(event && event[PICK_CLICK]);

// The strip `host` drawn of `description` in place, preserving the host's
// set pick id and marking whichever drawn dot matches it. Of a node that is
// no strip's host, nothing.
export function update(host, description) {
  const state = stateOf(host);
  if (!state) return;
  state.description = description || {};
  draw(host, state);
}

// Hold `id` (any string or finite number, else null) as the host's picked
// id and mark whichever drawn dot strictly matches it without redrawing the
// strip; if no drawn dot matches yet, the id is still kept so a later
// `update` that adds the dot marks it. Of a node that is no strip's host,
// nothing.
export function setPick(host, id) {
  const state = stateOf(host);
  if (!state) return;
  state.pick = isId(id) ? id : null;
  applyPick(host, state.pick, idsOf(state));
}

// The description that `host`, a strip's, was last drawn of.
export const descriptionOf = (host) => {
  const state = stateOf(host);
  return state ? state.description : null;
};

// The opaque id currently set as picked on `host` (string or finite
// number), or null.
export const pickOf = (host) => {
  const state = stateOf(host);
  return state ? state.pick : null;
};
