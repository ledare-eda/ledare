// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Fast pure-JS unit tests for orthogonal rectangle unioning (no jsdom needed).

import assert from "node:assert/strict";
import test from "node:test";

import { diffSpans, mergeSpans, unionRects } from "./union.mjs";

function signedArea(ring) {
  let sum = 0;
  for (let i = 0; i < ring.length; i += 2) {
    const x0 = ring[i];
    const y0 = ring[i + 1];
    const ni = (i + 2) % ring.length;
    sum += x0 * ring[ni + 1] - ring[ni] * y0;
  }
  return sum / 2;
}

test("mergeSpans coalesces overlapping and touching intervals", () => {
  const spans = [
    [10, 20],
    [0, 5],
    [5, 10],
    [25, 30],
    [26, 28],
  ];
  mergeSpans(spans);
  assert.deepEqual(spans, [
    [0, 20],
    [25, 30],
  ]);
});

test("diffSpans computes exact set difference of sorted intervals", () => {
  assert.deepEqual(
    diffSpans(
      [
        [0, 20],
        [30, 40],
      ],
      [
        [5, 10],
        [15, 35],
      ],
    ),
    [
      [0, 5],
      [10, 15],
      [35, 40],
    ],
  );
});

test("unionRects merges abutting rectangles into one loop with zero interior seams", () => {
  const loops = unionRects(
    [
      [0, 0, 10, 5],
      [10, 0, 20, 5],
    ],
    1,
  );
  assert.equal(loops.length, 1);
  assert.equal(loops[0].length, 8); // 4 (x, y) vertices
  assert.equal(signedArea(loops[0]), 100);
});

test("unionRects preserves interior holes with opposite winding", () => {
  const loops = unionRects(
    [
      [0, 0, 30, 10],
      [0, 20, 30, 30],
      [0, 10, 10, 20],
      [20, 10, 30, 20],
    ],
    1,
  );
  assert.equal(loops.length, 2);
  const areas = loops.map(signedArea).sort((a, b) => a - b);
  assert.deepEqual(areas, [-100, 900]);
});

test("unionRects separates corner-touching checkerboard squares", () => {
  const loops = unionRects(
    [
      [0, 0, 10, 10],
      [10, 10, 20, 20],
    ],
    1,
  );
  assert.equal(loops.length, 2);
  for (const ring of loops) {
    assert.equal(ring.length, 8);
    assert.equal(signedArea(ring), 100);
  }
});

test("unionRects separates pinch-corner outer boundary and interior hole", () => {
  const loops = unionRects(
    [
      [0, 0, 10, 30],
      [10, 0, 20, 10],
      [10, 20, 20, 30],
      [20, 0, 30, 20],
    ],
    1,
  );
  assert.equal(loops.length, 2);
  const areas = loops.map(signedArea).sort((a, b) => a - b);
  assert.deepEqual(areas, [-100, 800]);
  for (const ring of loops) {
    const verts = new Set();
    for (let i = 0; i < ring.length; i += 2) {
      verts.add(`${ring[i]},${ring[i + 1]}`);
    }
    assert.equal(verts.size, ring.length / 2, "loop must not revisit a vertex");
  }
});
