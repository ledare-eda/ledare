// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The ordered lists of a focused item, each one line along its direction with
// a tick at each of its items: which side of the items the line takes, what it
// draws, and what of it the tags keep clear of.

import { worldToDevice } from "./camera.mjs";
import { lerp } from "./constants.mjs";
import { entityRelation } from "./labels.mjs";

const AMBER = "#fde68a";
const WHITE = "#ffffff";

// Half of what an item takes on the screen, in CSS pixels, whose place is a
// point: a via's glyph, a pin's, and a little room.
const GLYPH = 7;

// How far from the items' places the line may stand, the best first: near
// enough that the ticks are short, or closer yet, or further out.
const OFFSETS = [19, 13, 26, 34];

// A list's ticks: of each place of each item, where it stands along the list,
// and what it takes across it, from `lo` to `hi`, in device pixels.
function ticksOf(view, ov) {
  const t = view.modeT;
  const r = view.ratio;
  const ticks = [];
  ov.things.forEach((thing, item) => {
    for (const [l, p] of thing.places) {
      const [xa, ya] = worldToDevice(
        view,
        lerp(l[0], p[0], t),
        lerp(l[1], p[1], t),
      );
      const [xb, yb] = worldToDevice(
        view,
        lerp(l[2], p[2], t),
        lerp(l[3], p[3], t),
      );
      const [along, a, b] = ov.across
        ? [(xa + xb) * 0.5, ya, yb]
        : [(ya + yb) * 0.5, xa, xb];
      const [lo, hi] = [Math.min(a, b), Math.max(a, b)];
      ticks.push({
        along,
        lo,
        hi,
        mine: ov.at.includes(item),
        // A track or a column, which reaches along the ticks.
        long: hi - lo > 2 * GLYPH * r,
        box: thing.contacts ? [xa, ya, xb, yb] : null,
      });
    }
  });
  return ticks;
}

// What a line at `at`, with its ticks, would hide, more the worse: the vias
// under it and under its ticks, the columns or tracks that it would run along
// and those that its ticks would cross, the lit ones above all, the names that
// stand docked at the canvas's edge, the other lists' lines, and where it leaves
// the canvas.
function hides(view, focus, ov, ticks, at, others) {
  const t = view.modeT;
  const r = view.ratio;
  const size = ov.across ? view.canvas.height : view.canvas.width;
  let sum = at < 6 * r || at > size - 6 * r ? 1000 : 0;
  const from = Math.min(...ticks.map((k) => k.along));
  const to = Math.max(...ticks.map((k) => k.along));
  // How many ticks cross what stands at `off`, from `a` to `b` along the list.
  const crossed = (off, a, b) =>
    ticks.filter((k) => {
      if (k.long || k.along < a || k.along > b) return false;
      const [lo, hi] = at > k.hi ? [k.hi, at] : [at, k.lo];
      return off > lo + 5 * r && off < hi - 2 * r;
    }).length;
  for (const other of others) {
    if (other.across === ov.across && Math.abs(other.at - at) < 9 * r) {
      sum += 200;
    }
  }
  for (const { x, y, w, h } of view.railTagBoxes || []) {
    const [along, off, half, wide] = ov.across
      ? [x, y, w * 0.5, h * 0.5]
      : [y, x, h * 0.5, w * 0.5];
    // The line, or a tick from its item to the line and past it.
    const under = ticks.some((k) => {
      if (Math.abs(k.along - along) > half + 2 * r) return false;
      const lo = Math.min(at - 10 * r, k.long ? at : k.hi);
      const hi = Math.max(at + 10 * r, k.long ? at : k.lo);
      return hi > off - wide && lo < off + wide;
    });
    const beside =
      Math.abs(off - at) < wide + 2 * r &&
      along + half > from &&
      along - half < to;
    if (under || beside) sum += 50;
  }
  for (const v of view.data.vias || []) {
    const [x, y] = worldToDevice(
      view,
      lerp(v.lx, v.px, t),
      lerp(v.ly, v.py, t),
    );
    const [along, off] = ov.across ? [x, y] : [y, x];
    if (along < from - GLYPH * r || along > to + GLYPH * r) continue;
    if (Math.abs(off - at) < GLYPH * r) sum += 10;
    sum += 6 * crossed(off, along - 5 * r, along + 5 * r);
  }
  // A track's or a column's place across the list and its ends along it.
  const lanes = ov.across ? view.data.trackHeaders : view.data.colHeaders;
  for (const lane of lanes || []) {
    const ent = view.data.entities[lane.entity];
    if (!ent || !ent.lBox || !ent.pBox) continue;
    const [xa, ya, xb, yb] = [0, 1, 2, 3].map((k) =>
      lerp(ent.lBox[k], ent.pBox[k], t),
    );
    const [x0, y0] = worldToDevice(view, xa, yb);
    const [x1, y1] = worldToDevice(view, xb, ya);
    const [off, a, b] = ov.across
      ? [(y0 + y1) * 0.5, x0, x1]
      : [(x0 + x1) * 0.5, y0, y1];
    if (b < from || a > to) continue;
    const rel = entityRelation(lane.entity, focus, view.data);
    const weight = rel === null || rel === "unord" ? 1 : 8;
    // A lit one is another line of the same colour, which this one stands off.
    const room = weight > 1 ? 12 : 5;
    if (Math.abs(off - at) < room * r) sum += 2 * weight;
    sum += 0.5 * weight * crossed(off, a, b);
  }
  return sum;
}

// Where the line of `ov` stands across its direction: beside the items, on the
// side and at the distance where it hides least, and of tracks or columns alone,
// where they all pass, if they do.
function lineAt(view, focus, ov, ticks, others) {
  const r = view.ratio;
  const points = ticks.filter((k) => !k.long);
  let places;
  if (points.length > 0) {
    const hi = Math.max(...points.map((k) => (k.lo + k.hi) * 0.5));
    const lo = Math.min(...points.map((k) => (k.lo + k.hi) * 0.5));
    places = OFFSETS.flatMap((d) => [hi + d * r, lo - d * r]);
  } else {
    const a = Math.max(...ticks.map((k) => k.lo));
    const b = Math.min(...ticks.map((k) => k.hi));
    const [lo, hi] = [Math.min(a, b), Math.max(a, b)];
    places = [0.5, 0.35, 0.65, 0.2, 0.8, 0.08, 0.92].map((u) =>
      lerp(lo, hi, u),
    );
  }
  let best = places[0];
  let least = Infinity;
  places.forEach((at, k) => {
    const sum = hides(view, focus, ov, ticks, at, others) + k;
    if (sum < least) [best, least] = [at, sum];
  });
  return best;
}

// Draws the ordered lists of `overlays`, and gives back what of them the tags
// keep clear of, as boxes by their middles: each line, its ticks and its items.
export function drawLists(view, focus, overlays) {
  const ctx = view.context;
  const r = view.ratio;
  const lines = [];
  for (const ov of overlays) {
    if (ov.k !== "list") continue;
    const ticks = ticksOf(view, ov);
    if (ticks.length < 2) continue;
    const at = lineAt(view, focus, ov, ticks, lines);
    lines.push({ across: ov.across, at, ticks });
  }
  const boxes = [];
  const strokes = [];
  const outlines = [];
  for (const { across, at, ticks } of lines) {
    // From `along0`, `off0` to `along1`, `off1`: along the list and across it.
    const stroke = (along0, off0, along1, off1, color, width) => {
      const [x0, y0, x1, y1] = across
        ? [along0, off0, along1, off1]
        : [off0, along0, off1, along1];
      strokes.push({ x0, y0, x1, y1, color, width });
      boxes.push({
        x: (x0 + x1) * 0.5,
        y: (y0 + y1) * 0.5,
        w: Math.abs(x1 - x0) + 4 * r,
        h: Math.abs(y1 - y0) + 4 * r,
      });
    };
    const alongs = ticks.map((k) => k.along);
    stroke(Math.min(...alongs), at, Math.max(...alongs), at, AMBER, 1.6);
    // The hovered item's tick last, over the others'.
    for (const k of [...ticks].sort((a, b) => a.mine - b.mine)) {
      const [color, width] = k.mine ? [WHITE, 2.6] : [AMBER, 1.6];
      const over = (k.mine ? 6 : 0) * r;
      if (at > k.lo && at < k.hi) {
        // The line crosses the track or column itself.
        const half = 4 * r + over;
        stroke(k.along, at - half, k.along, at + half, color, width);
      } else {
        const side = at >= k.hi ? 1 : -1;
        const edge = side > 0 ? k.hi : k.lo;
        const gap = k.long || k.box ? 3 * r : 11 * r;
        // Long enough to be seen, over the item's edge if it must.
        const room = Math.abs(at - edge);
        const from = edge + side * Math.min(gap, room * 0.5, room - 5 * r);
        stroke(k.along, from, k.along, at + side * over, color, width);
      }
      if (k.box) {
        const [xa, ya, xb, yb] = k.box;
        const box = {
          x: (xa + xb) * 0.5,
          y: (ya + yb) * 0.5,
          w: Math.max(Math.abs(xb - xa), 6 * r),
          h: Math.max(Math.abs(yb - ya), 6 * r),
        };
        outlines.push(box);
        boxes.push(box);
      } else if (!k.long) {
        const off = (k.lo + k.hi) * 0.5;
        const [x, y] = across ? [k.along, off] : [off, k.along];
        boxes.push({ x, y, w: 2 * GLYPH * r, h: 2 * GLYPH * r });
      }
    }
  }
  if (strokes.length === 0) return boxes;
  ctx.save();
  ctx.lineCap = "round";
  ctx.setLineDash([]);
  // Contacts have no outline of their own that lights.
  ctx.strokeStyle = AMBER;
  ctx.lineWidth = 1.4 * r;
  for (const { x, y, w, h } of outlines) {
    ctx.strokeRect(x - w * 0.5, y - h * 0.5, w, h);
  }
  // A dark edge under them all, so that they read over the wiring.
  for (const edge of [true, false]) {
    for (const s of strokes) {
      ctx.strokeStyle = edge ? "#000000" : s.color;
      ctx.lineWidth = (s.width + (edge ? 3 : 0)) * r;
      ctx.beginPath();
      ctx.moveTo(s.x0, s.y0);
      ctx.lineTo(s.x1, s.y1);
      ctx.stroke();
    }
  }
  ctx.restore();
  return boxes;
}
