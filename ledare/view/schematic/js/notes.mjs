// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// A host's annotations of the schematic view's drawing (html.rs,
// `Annotation`): each a tag of its text at a net, a part, a part's pin or a
// point, in the drawing's coordinates, so that it pans and zooms with it,
// clear of the drawing's own texts and of the other tags.

const SVG_NS = "http://www.w3.org/2000/svg";

// The drawing's type size, in its user units, of which a text's box is
// estimated where the browser measures none.
const TEXT_SIZE = 12;

// Draws a host's annotations, `notes`, over the drawing of the level
// shown (`view.level`, levels.mjs), in place of those that it drew before:
// each a tag of its `text`, of the classes `note` and its `class`, at its
// anchor, `net`, `part`, `part` and `pin`, or `point` ([x, y] in the
// drawing's user units), clear of the drawing's own texts and of each other
// (`place`, `tag`). Where `mark` is set, the net's or the part's elements are marked
// `is-note`. Each level keeps its own: they replace those that the level
// shown had, and the other levels keep theirs, which show again with them.
// A level without a layer of its own for tags shows none, but marks.
export function annotator(view) {
  const { sr, doc } = view;
  // The elements marked of each drawing.
  const marks = new WeakMap();
  // Each drawing's own texts, measured once.
  const texts = new WeakMap();
  return (notes) => {
    const shown = view.level || {
      svg: view.svg,
      index: view.index,
      data: view.data,
      notes: sr.querySelector("svg.notes"),
    };
    const { svg, index, data } = shown;
    const layer = shown.notes;
    const anchors = data.anchors || {};
    for (const el of marks.get(svg) || []) el.classList.remove("is-note");
    const marked = [];
    marks.set(svg, marked);
    if (layer) while (layer.firstChild) layer.removeChild(layer.firstChild);
    // What a tag keeps clear of: the drawing's own texts, its labels and
    // names, and the tags placed before it.
    if (!texts.has(svg)) texts.set(svg, textBoxes(svg));
    const own = texts.get(svg);
    // Each tag to draw, in the notes' order: its anchor, text, class and
    // its part's strokes.
    const tags = [];
    for (const note of notes || []) {
      let at;
      if (Array.isArray(note.point)) {
        at = note.point;
      } else {
        const key =
          note.pin !== undefined
            ? "pin:" + note.part + "." + note.pin
            : note.part !== undefined
              ? "part:" + note.part
              : "net:" + note.net;
        at = anchors[key] || null;
      }
      if (note.mark) {
        const els =
          note.pin === undefined && note.part !== undefined
            ? index.parts.get(note.part)
            : note.net !== undefined
              ? index.nets.get(note.net)
              : null;
        for (const el of els || []) {
          el.classList.add("is-note");
          marked.push(el);
        }
      }
      if (!layer || !at || !note.text) continue;
      // A part's leader ends on its symbol's drawn strokes.
      const drawn =
        note.pin === undefined && note.part !== undefined
          ? strokesOf(index.parts.get(note.part) || [])
          : [];
      tags.push({ at, text: String(note.text), cls: note.class, drawn });
    }
    // Each tag where the first place that overlaps least puts it, in the
    // notes' order; a part's tag whose place there leaves no room for its
    // leader is placed again, clear of the others' places, preferring room
    // (`place`), so that the move moves no tag that had its leader.
    const first = own.slice();
    const placed = tags.map((t) => {
      const found = place(t.at, t.text, first, t.drawn, false);
      first.push(found.box);
      return found;
    });
    const kept = own.concat(placed.filter((p) => p.room).map((p) => p.box));
    for (const [k, t] of tags.entries())
      if (!placed[k].room) {
        placed[k] = place(t.at, t.text, kept, t.drawn, true);
        kept.push(placed[k].box);
      }
    for (const [k, t] of tags.entries())
      layer.appendChild(tag(doc, t.text, t.cls, placed[k]));
    // A fit that counts the annotations is taken anew (zoom.mjs).
    if (view.zoom && typeof view.zoom.notesChanged === "function")
      view.zoom.notesChanged();
  };
}

// The drawing's own texts, each its box in the drawing's user units,
// [left, top, right, bottom]: as the browser measures it, else of its
// position, its anchor and its length at the drawing's type size, as no
// text of it is transformed.
export function textBoxes(svg) {
  const boxes = [];
  for (const t of svg.querySelectorAll("text")) {
    const text = t.textContent || "";
    if (!text.trim()) continue;
    let box = null;
    if (typeof t.getBBox === "function") {
      try {
        const b = t.getBBox();
        if (b.width > 0) box = [b.x, b.y, b.x + b.width, b.y + b.height];
      } catch {
        box = null;
      }
    }
    if (!box) {
      const x = Number(t.getAttribute("x")) || 0;
      const y = Number(t.getAttribute("y")) || 0;
      const anchor =
        (t.getAttribute("text-anchor") || "") +
        " " +
        (t.getAttribute("class") || "");
      const w = text.length * TEXT_SIZE * 0.6;
      const left = /end/.test(anchor)
        ? x - w
        : /middle/.test(anchor)
          ? x - w / 2
          : x;
      box = [left, y - TEXT_SIZE * 0.65, left + w, y + TEXT_SIZE * 0.35];
    }
    boxes.push(box);
  }
  return boxes;
}

const overlaps = (a, b) =>
  a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];

// How far short of a part's stroke its leader ends, in the drawing's user
// units.
export const LEADER_GAP = 2.5;

// The segments that a part's drawing strokes, [[x1, y1], [x2, y2]], of its
// elements `els`: its lines, polylines, polygons, rectangles, circles,
// ellipses and paths, curves and arcs as short chords, in the drawing's
// user units; not its texts, its hit areas or its pins' targets, which
// draw nothing.
export function strokesOf(els) {
  const segments = [];
  const num = (el, name) => Number(el.getAttribute(name)) || 0;
  const chain = (points, closed) => {
    for (let i = 1; i < points.length; i++)
      segments.push([points[i - 1], points[i]]);
    if (closed && points.length > 2)
      segments.push([points[points.length - 1], points[0]]);
  };
  const round = (cx, cy, rx, ry) => {
    const points = [];
    for (let k = 0; k < 24; k++) {
      const t = (2 * Math.PI * k) / 24;
      points.push([cx + rx * Math.cos(t), cy + ry * Math.sin(t)]);
    }
    chain(points, true);
  };
  for (const root of els) {
    const shapes = root.matches(
      "line, polyline, polygon, rect, circle, ellipse, path",
    )
      ? [root]
      : Array.from(
          root.querySelectorAll(
            "line, polyline, polygon, rect, circle, ellipse, path",
          ),
        );
    for (const el of shapes) {
      if (
        el.closest(".pin-target") ||
        /(^|\s)(part-hit|pin-hit|wire-hit)(\s|$)/.test(
          el.getAttribute("class") || "",
        )
      )
        continue;
      const name = el.localName;
      if (name === "line")
        segments.push([
          [num(el, "x1"), num(el, "y1")],
          [num(el, "x2"), num(el, "y2")],
        ]);
      else if (name === "polyline" || name === "polygon") {
        const values = (el.getAttribute("points") || "")
          .trim()
          .split(/[\s,]+/)
          .map(Number);
        const points = [];
        for (let i = 0; i + 1 < values.length; i += 2)
          points.push([values[i], values[i + 1]]);
        chain(points, name === "polygon");
      } else if (name === "rect") {
        const [x, y, w, h] = ["x", "y", "width", "height"].map((a) =>
          num(el, a),
        );
        chain(
          [
            [x, y],
            [x + w, y],
            [x + w, y + h],
            [x, y + h],
          ],
          true,
        );
      } else if (name === "circle")
        round(num(el, "cx"), num(el, "cy"), num(el, "r"), num(el, "r"));
      else if (name === "ellipse")
        round(num(el, "cx"), num(el, "cy"), num(el, "rx"), num(el, "ry"));
      else pathSegments(el.getAttribute("d") || "", segments);
    }
  }
  return segments;
}

// The segments of a path's data `d`, its curves and arcs as chords of a
// few degrees, appended to `segments`.
function pathSegments(d, segments) {
  const tokens = d.match(/[a-zA-Z]|-?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?/g) || [];
  let i = 0;
  let command = "";
  let at = [0, 0];
  let start = [0, 0];
  const next = () => Number(tokens[i++]);
  const more = () => i < tokens.length && !/[a-zA-Z]/.test(tokens[i]);
  const to = (p) => {
    segments.push([at, p]);
    at = p;
  };
  const curve = (points) => {
    // De Casteljau at 12 steps.
    for (let k = 1; k <= 12; k++) {
      let level = points;
      const t = k / 12;
      while (level.length > 1)
        level = level
          .slice(1)
          .map((p, j) => [
            level[j][0] + (p[0] - level[j][0]) * t,
            level[j][1] + (p[1] - level[j][1]) * t,
          ]);
      to(level[0]);
    }
  };
  while (i < tokens.length) {
    if (/[a-zA-Z]/.test(tokens[i])) command = tokens[i++];
    const rel = command === command.toLowerCase();
    const base = rel ? at : [0, 0];
    const point = () => {
      const x = next();
      const y = next();
      return [base[0] + x, base[1] + y];
    };
    switch (command.toUpperCase()) {
      case "M":
        at = point();
        start = at;
        command = rel ? "l" : "L";
        break;
      case "L":
        to(point());
        break;
      case "H":
        to([(rel ? at[0] : 0) + next(), at[1]]);
        break;
      case "V":
        to([at[0], (rel ? at[1] : 0) + next()]);
        break;
      case "C": {
        const a = point();
        const b = point();
        curve([at, a, b, point()]);
        break;
      }
      case "Q": {
        const a = point();
        curve([at, a, point()]);
        break;
      }
      case "A": {
        const rx = Math.abs(next());
        const ry = Math.abs(next());
        const phi = (next() * Math.PI) / 180;
        const large = next() !== 0;
        const sweep = next() !== 0;
        arc(at, point(), rx, ry, phi, large, sweep).forEach(to);
        break;
      }
      case "Z":
        to(start);
        break;
      default:
        // A command that it doesn't know: what is left of it skipped.
        while (more()) i++;
    }
    if (command.toUpperCase() === "Z") command = "";
  }
}

// The points of an SVG arc from `p0` to `p1` after `p0`, at about ten
// degrees, by its endpoint parameterization (SVG 1.1, F.6.5).
function arc(p0, p1, rx, ry, phi, large, sweep) {
  if (!rx || !ry) return [p1];
  const cos = Math.cos(phi);
  const sin = Math.sin(phi);
  const dx = (p0[0] - p1[0]) / 2;
  const dy = (p0[1] - p1[1]) / 2;
  const x1 = cos * dx + sin * dy;
  const y1 = -sin * dx + cos * dy;
  const lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
  if (lambda > 1) {
    rx *= Math.sqrt(lambda);
    ry *= Math.sqrt(lambda);
  }
  const num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
  const den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
  const k = (large === sweep ? -1 : 1) * Math.sqrt(Math.max(0, num / den));
  const cx1 = (k * rx * y1) / ry;
  const cy1 = (-k * ry * x1) / rx;
  const cx = cos * cx1 - sin * cy1 + (p0[0] + p1[0]) / 2;
  const cy = sin * cx1 + cos * cy1 + (p0[1] + p1[1]) / 2;
  const angle = (ux, uy, vx, vy) =>
    Math.atan2(ux * vy - uy * vx, ux * vx + uy * vy);
  const t0 = angle(1, 0, (x1 - cx1) / rx, (y1 - cy1) / ry);
  let dt = angle(
    (x1 - cx1) / rx,
    (y1 - cy1) / ry,
    (-x1 - cx1) / rx,
    (-y1 - cy1) / ry,
  );
  if (!sweep && dt > 0) dt -= 2 * Math.PI;
  if (sweep && dt < 0) dt += 2 * Math.PI;
  const steps = Math.max(2, Math.ceil(Math.abs(dt) / (Math.PI / 18)));
  const points = [];
  for (let s = 1; s <= steps; s++) {
    const t = t0 + (dt * s) / steps;
    const ex = rx * Math.cos(t);
    const ey = ry * Math.sin(t);
    points.push([cos * ex - sin * ey + cx, sin * ex + cos * ey + cy]);
  }
  points[points.length - 1] = p1;
  return points;
}

// The point of `segments` nearest `p`, or null where there are none.
export function nearestOn(segments, p) {
  let best = null;
  let bestDistance = Infinity;
  for (const [a, b] of segments) {
    const dx = b[0] - a[0];
    const dy = b[1] - a[1];
    const length = dx * dx + dy * dy;
    const t = length
      ? Math.max(
          0,
          Math.min(1, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length),
        )
      : 0;
    const q = [a[0] + t * dx, a[1] + t * dy];
    const d = Math.hypot(p[0] - q[0], p[1] - q[1]);
    if (d < bestDistance) {
      bestDistance = d;
      best = q;
    }
  }
  return best;
}

// Where a part's leader from `corner` ends: LEADER_GAP short of the point
// of `segments`, its strokes, nearest `corner`, on the line between them;
// or null where the corner is no further than LEADER_GAP from a stroke,
// which leaves no room for a leader that runs toward the part.
export function leaderEnd(segments, corner) {
  const touch = nearestOn(segments, corner);
  if (!touch) return null;
  const dx = corner[0] - touch[0];
  const dy = corner[1] - touch[1];
  const d = Math.hypot(dx, dy);
  if (d <= LEADER_GAP) return null;
  return [touch[0] + (dx / d) * LEADER_GAP, touch[1] + (dy / d) * LEADER_GAP];
}

// Where a tag of `text` for the point (x, y) stands: beside it on a
// diagonal, above first, nearer first, the first place that overlaps
// nothing of `taken`, else the one that overlaps least. Its leader runs
// from the tag's corner nearest the point to the point, or where the tag
// is a part's, `drawn` its strokes, to the point of them nearest that
// corner, LEADER_GAP short of it (`leaderEnd`). Where `roomy`, room for
// that leader breaks ties among the places that overlap least. The place's
// box, its corner, its leader's end, null where it has no room for one,
// and whether it has.
function place([x, y], text, taken, drawn, roomy) {
  const width = 10 + text.length * 6.6;
  const height = 16;
  let best = null;
  const done = () => best && best.score === 0 && (best.room || !roomy);
  for (let k = 0; k < 4 && !done(); k++)
    for (const [right, above] of [
      [true, true],
      [false, true],
      [true, false],
      [false, false],
    ]) {
      const tx = right ? x + 8 : x - 8 - width;
      const ty = above ? y - 24 - k * 20 : y + 8 + k * 20;
      const box = [tx, ty, tx + width, ty + height];
      const score = taken.filter((b) => overlaps(box, b)).length;
      const corner = [
        right ? tx + 4 : tx + width - 4,
        above ? ty + height : ty,
      ];
      const end = drawn.length ? leaderEnd(drawn, corner) : [x, y];
      const room = end !== null;
      if (
        !best ||
        score < best.score ||
        (roomy && score === best.score && room && !best.room)
      )
        best = { box, corner, end, room, score, width, height };
      if (done()) break;
    }
  return best;
}

// A tag of `text` of the class `note` and `cls` at its place, `placed`
// (`place`), with its leader where the place leaves room for one.
function tag(doc, text, cls, placed) {
  const make = (name, attrs) => {
    const node = doc.createElementNS(SVG_NS, name);
    for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
    return node;
  };
  const { box, corner, end, width, height } = placed;
  const [tx, ty] = box;
  const g = make("g", { class: cls ? "note " + cls : "note" });
  const r = (v) => Number(v.toFixed(2));
  if (end)
    g.appendChild(
      make("line", {
        x1: r(end[0]),
        y1: r(end[1]),
        x2: corner[0],
        y2: corner[1],
      }),
    );
  g.appendChild(make("rect", { x: tx, y: ty, width, height, rx: 4 }));
  const label = make("text", { x: tx + 5, y: ty + 12 });
  label.textContent = text;
  g.appendChild(label);
  return g;
}
