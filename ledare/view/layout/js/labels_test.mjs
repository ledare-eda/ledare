// Fast pure-JS unit tests for label spacing, repulsion, and focus relations
// (no jsdom needed).

import assert from "node:assert/strict";
import test from "node:test";

import {
  activeFocus,
  entityRelation,
  focusColor,
  focusTone,
  netInFocus,
  repelLabels,
  spreadPositions,
} from "./labels.mjs";

test("spreadPositions enforces minimum gap within [lo, hi]", () => {
  const out = spreadPositions([50, 50, 50], 10, 0, 100);
  assert.equal(out.length, 3);
  assert.ok(out[1] - out[0] >= 10 - 1e-6, `gap 0-1: ${out}`);
  assert.ok(out[2] - out[1] >= 10 - 1e-6, `gap 1-2: ${out}`);
  assert.ok(out[0] >= 0 && out[2] <= 100);
});

test("repelLabels resolves overlapping label boxes cleanly inside canvas", () => {
  const items = [
    { ax: 100, ay: 100, w: 40, h: 16, priority: 5 },
    { ax: 102, ay: 101, w: 40, h: 16, priority: 5 },
    { ax: 104, ay: 102, w: 40, h: 16, priority: 5 },
  ];
  const placed = repelLabels(items, 400, 300, 1);
  assert.equal(placed.length, 3);
  for (let i = 0; i < placed.length; i++) {
    for (let j = i + 1; j < placed.length; j++) {
      const a = placed[i];
      const b = placed[j];
      const separated =
        Math.abs(a.x - b.x) >= (a.w + b.w) * 0.5 ||
        Math.abs(a.y - b.y) >= (a.h + b.h) * 0.5;
      assert.ok(separated, `overlap between ${i} and ${j}`);
    }
  }
});

test("activeFocus prefers hover over focusedLayer over pinned and entityRelation classifies peers", () => {
  assert.deepEqual(
    activeFocus({
      hover: { kind: "net", index: 1 },
      focusedLayer: 0,
      pinned: { kind: "net", index: 0 },
    }),
    { kind: "net", index: 1 },
  );
  assert.deepEqual(
    activeFocus({
      hover: null,
      focusedLayer: 2,
      pinned: { kind: "entity", index: 0 },
    }),
    { kind: "layer", index: 2 },
  );
  assert.deepEqual(
    activeFocus({
      hover: null,
      focusedLayer: null,
      pinned: { kind: "entity", index: 2 },
    }),
    { kind: "entity", index: 2 },
  );
  const data = {
    entities: [
      { mates: [1], nbrs: [2], unord: [3] },
      { mates: [], nbrs: [], unord: [] },
      { mates: [], nbrs: [], unord: [] },
      { mates: [], nbrs: [], unord: [] },
    ],
    statements: [],
  };
  const focus = { kind: "entity", index: 0 };
  assert.equal(entityRelation(0, focus, data), "hi");
  assert.equal(entityRelation(1, focus, data), "mate");
  assert.equal(entityRelation(2, focus, data), "nbr");
  assert.equal(entityRelation(3, focus, data), "unord");
});

test("a statement relates the entities on its nets and devices, as it marks their shapes", () => {
  const data = {
    statements: [{ nets: [3], devices: [7], entities: [0] }],
    entities: [
      { net: null, device: null },
      { net: 3, device: null },
      { net: null, device: 7 },
      { net: 4, device: 8 },
    ],
  };
  const focus = { kind: "statement", index: 0 };
  assert.deepEqual(
    [0, 1, 2, 3].map((i) => entityRelation(i, focus, data)),
    ["hi", "hi", "hi", null],
  );
  assert.equal(netInFocus(3, focus, data), true);
  assert.equal(netInFocus(4, focus, data), false);
  assert.equal(netInFocus(3, { kind: "net", index: 3 }, data), true);
  assert.equal(netInFocus(3, { kind: "device", index: 7 }, data), false);
});

test("the focus colour and tone: gold for a net, a device or a statement, white for a routing item", () => {
  for (const kind of ["net", "device", "statement"]) {
    assert.equal(focusColor({ kind, index: 0 }), "#facc15");
    assert.equal(focusTone({ kind, index: 0 }), "focusGold");
  }
  assert.equal(focusColor({ kind: "entity", index: 0 }), "#ffffff");
  assert.equal(focusTone({ kind: "entity", index: 0 }), "focusWhite");
});
