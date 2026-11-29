// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The labels' pass: each label of a plot where it collides least with
// the curves, the bands and the labels placed before it.

// A label's character width and its line's height, in the plots' pixels,
// of their 10.5 px text, which a label's box is estimated by.
const CHAR_WIDTH = 6.2;
const TEXT_HEIGHT = 12;

// The box of `text` written at (x, y), its baseline, anchored `anchor`:
// [left, top, right, bottom].
export function textBox(text, x, y, anchor) {
  const w = String(text).length * CHAR_WIDTH;
  const left = anchor === "end" ? x - w : anchor === "middle" ? x - w / 2 : x;
  return [left, y - TEXT_HEIGHT + 2, left + w, y + 3];
}

const overlap = (a, b) =>
  a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];

// Whether the segment from p to q crosses the box, clipped as Liang and
// Barsky clip it.
function crosses(box, p, q) {
  let t0 = 0;
  let t1 = 1;
  const dx = q[0] - p[0];
  const dy = q[1] - p[1];
  for (const [d, e] of [
    [-dx, p[0] - box[0]],
    [dx, box[2] - p[0]],
    [-dy, p[1] - box[1]],
    [dy, box[3] - p[1]],
  ]) {
    if (d === 0) {
      if (e < 0) return false;
    } else {
      const t = e / d;
      if (d < 0) t0 = Math.max(t0, t);
      else t1 = Math.min(t1, t);
      if (t0 > t1) return false;
    }
  }
  return true;
}

// The positions that a label may take, its preferred first: of a
// marker, beside its point on each diagonal, then above and below it;
// of a line across the plot, at either end and its middle, on either
// side of it; of a line up the plot, near its top and its bottom, on
// either side of it; of a torn-edge note, along its edge inside the
// plot and clear of the tear.
export function candidates(l, frame) {
  const [x0, y0, x1, y1] = frame;
  const found = [];
  if (l.kind === "e") {
    const midX = (x0 + x1) / 2;
    const midY = Math.round((y0 + y1) / 2) + 4;
    if (l.edge === "bottom" || l.edge === "top") {
      const rows =
        l.edge === "bottom"
          ? [y1 - 7, y1 - 20, y1 - 33]
          : [y0 + 14, y0 + 27, y0 + 40];
      const anchors = [
        [x0 + 7, "start"],
        [x1 - 7, "end"],
        [midX, "middle"],
      ];
      for (const y of rows)
        for (const [x, anchor] of anchors) found.push([x, y, anchor]);
      return found;
    }
    const right = l.edge === "right";
    const x = right ? x1 - 7 : x0 + 7;
    const anchor = right ? "end" : "start";
    const rows = right
      ? [y1 - 7, y0 + 14, midY, y1 - 20, y0 + 27, y1 - 33, y0 + 40]
      : [y0 + 14, y1 - 7, midY, y0 + 27, y1 - 20, y0 + 40, y1 - 33];
    for (const y of rows) found.push([x, y, anchor]);
    return found;
  }
  if (l.kind === "m") {
    // Above it and below it, nearer first: on each diagonal, then
    // straddling it at a half, a quarter and three quarters of the
    // label's width, so that a label finds the room beside a curve
    // that its diagonals cross.
    const d = 8;
    const w = textBox(l.text, 0, 0, "start")[2];
    const rows = [l.y - d, l.y + d + 10, l.y - d - 14, l.y + d + 24];
    if (l.prefer.below) rows.splice(0, 2, rows[1], rows[0]);
    const right = l.x > x0 + (x1 - x0) * 0.62;
    for (const y of rows) {
      const diagonals = [
        [l.x + d, y, "start"],
        [l.x - d, y, "end"],
      ];
      if (right) diagonals.reverse();
      found.push(...diagonals);
      for (const f of [0.5, 0.25, 0.75]) found.push([l.x - w * f, y, "start"]);
    }
    return found;
  }
  if (l.kind === "h") {
    const ends = [
      [x0 + 5, "start"],
      [x1 - 4, "end"],
      [(x0 + x1) / 2, "middle"],
    ];
    if (l.prefer.right) ends.unshift(ends.splice(1, 1)[0]);
    const above = l.at - 4;
    const below = l.at + 12;
    const sides = l.prefer.below ? [below, above] : [above, below];
    for (const [x, anchor] of ends)
      for (const y of sides) found.push([x, y, anchor]);
    return found;
  }
  const rows = [y0 + 11, y0 + 24, y0 + 37, y1 - 6, y1 - 19];
  const sides = [
    [l.at + 4, "start"],
    [l.at - 4, "end"],
  ];
  if (l.prefer.left) sides.reverse();
  for (const y of rows)
    for (const [x, anchor] of sides) found.push([x, y, anchor]);
  return found;
}

// The first of `options` where `text` crosses no highlighted curve, no
// label placed before it and no edge of `frame`; else the one that does
// least.
export function placed(options, text, frame, curves, taken) {
  let best = null;
  for (const [x, y, anchor] of options) {
    const box = textBox(text, x, y, anchor);
    let score = 0;
    if (
      box[0] < frame[0] - 2 ||
      box[2] > frame[2] + 2 ||
      box[1] < frame[1] - 2 ||
      box[3] > frame[3] + 2
    )
      score += 1000;
    for (const other of taken) if (overlap(box, other)) score += 100;
    // A curve crossed counts once, however many of its segments, so that
    // a long flat one costs less than another label.
    for (const run of curves)
      for (let i = 1; i < run.length; i++)
        if (crosses(box, run[i - 1], run[i])) {
          score += 10;
          break;
        }
    if (score === 0) return [x, y, anchor];
    if (!best || score < best[0]) best = [score, x, y, anchor];
  }
  return best ? best.slice(1) : [frame[0] + 5, frame[1] + 11, "start"];
}

// Like `placed`, but requires `text` to stay inside `frame` and overlap no
// label placed before it (`taken`); picks the fitting option crossing the
// fewest highlighted curves, or null when none fits.
export function placedFitting(options, text, frame, curves, taken) {
  let best = null;
  for (const [x, y, anchor] of options) {
    const box = textBox(text, x, y, anchor);
    if (
      box[0] < frame[0] ||
      box[2] > frame[2] ||
      box[1] < frame[1] ||
      box[3] > frame[3]
    )
      continue;
    let hitsLabel = false;
    for (const other of taken) {
      if (overlap(box, other)) {
        hitsLabel = true;
        break;
      }
    }
    if (hitsLabel) continue;
    let score = 0;
    for (const run of curves)
      for (let i = 1; i < run.length; i++)
        if (crosses(box, run[i - 1], run[i])) {
          score += 10;
          break;
        }
    if (score === 0) return [x, y, anchor];
    if (!best || score < best[0]) best = [score, x, y, anchor];
  }
  return best ? best.slice(1) : null;
}
