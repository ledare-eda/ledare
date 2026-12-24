// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Fast pure-JS unit tests for label spacing, repulsion, and focus relations
// (no jsdom needed).

import assert from "node:assert/strict";
import test from "node:test";

import { drawLists } from "./draw_lists.mjs";
import {
  activeFocus,
  entityRelation,
  focusColor,
  focusTone,
  netInFocus,
  placeLineLabels,
  portFocusNets,
  portFocusPinBoxes,
  repelLabels,
  shapeRelation,
  spreadPositions,
  staggeredLines,
} from "./labels.mjs";

test("staggeredLines puts a text that would run into another on a line below", () => {
  assert.deepEqual(staggeredLines([], 5), []);
  assert.deepEqual(
    staggeredLines(
      [
        [0, 10],
        [15, 30],
        [40, 60],
      ],
      5,
    ),
    [0, 0, 0],
  );
  // By where they stand, whatever their order: the third fits after the first.
  assert.deepEqual(
    staggeredLines(
      [
        [18, 40],
        [0, 10],
        [12, 30],
        [20, 25],
      ],
      5,
    ),
    [0, 0, 1, 2],
  );
});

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

test("repelLabels keeps inline labels clear of reserved attachment marker obstacles", () => {
  const obstacle = { x0: 95, y0: 95, x1: 105, y1: 105 };
  for (const priority of [5, 10]) {
    const placed = repelLabels(
      [{ ax: 100, ay: 100, w: 60, h: 14, priority }],
      400,
      300,
      1,
      [obstacle],
    );
    assert.equal(placed.length, 1);
    const lbl = placed[0];
    const x0 = lbl.x - lbl.w * 0.5;
    const x1 = lbl.x + lbl.w * 0.5;
    const y0 = lbl.y - lbl.h * 0.5;
    const y1 = lbl.y + lbl.h * 0.5;
    const overlaps =
      x0 < obstacle.x1 &&
      x1 > obstacle.x0 &&
      y0 < obstacle.y1 &&
      y1 > obstacle.y0;
    assert.equal(
      overlaps,
      false,
      `label at priority ${priority} must not overlap attachment obstacle`,
    );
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
      { mates: [1], nbrs: [2], unord: [3], listed: [1, 4] },
      { mates: [], nbrs: [], unord: [] },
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
  // An item of its ordered lists, but a mirror mate, which stays one.
  assert.equal(entityRelation(4, focus, data), "listed");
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

test("the focus colour and tone: gold for a net, a device, a statement or a set, white for a routing item", () => {
  for (const kind of ["net", "device", "statement", "set"]) {
    assert.equal(focusColor({ kind, index: 0 }), "#facc15");
    assert.equal(focusTone({ kind, index: 0 }), "focusGold");
  }
  assert.equal(focusColor({ kind: "entity", index: 0 }), "#ffffff");
  assert.equal(focusTone({ kind: "entity", index: 0 }), "focusWhite");
});

test("set focus classifies nets, devices, mirror mates, and layer filters consistently", () => {
  const data = {
    devices: [
      { name: "M1", mate: "M2" },
      { name: "M2", mate: "M1" },
      { name: "M3", mate: "" },
    ],
    nets: [
      { name: "inp", mate: "inn" },
      { name: "inn", mate: "inp" },
      { name: "vdd", mate: "" },
    ],
    entities: [
      { net: 0, device: null, layer: 1 },
      { net: 0, device: null, layer: 2 },
      { net: null, device: 0, layer: 0 },
      { net: 2, device: null, layer: 1 },
    ],
  };

  // Net-only set highlights the net and marks its mirror mate in blue.
  const netSet = { kind: "set", nets: [0], devices: [], layers: null };
  assert.equal(
    shapeRelation({ layer: 1, net: 0, device: null }, netSet, data),
    "hi",
  );
  assert.equal(
    shapeRelation({ layer: 2, net: 0, device: null }, netSet, data),
    "hi",
  );
  assert.equal(
    shapeRelation({ layer: 1, net: 1, device: null }, netSet, data),
    "mate",
  );
  assert.equal(
    shapeRelation({ layer: 1, net: 2, device: null }, netSet, data),
    null,
  );
  assert.equal(netInFocus(0, netSet, data), true);
  assert.equal(netInFocus(1, netSet, data), false);

  // When both mirror mates are in the set, both get "hi" rather than "mate".
  const pairNetSet = { kind: "set", nets: [0, 1], devices: [], layers: null };
  assert.equal(
    shapeRelation({ layer: 1, net: 0, device: null }, pairNetSet, data),
    "hi",
  );
  assert.equal(
    shapeRelation({ layer: 1, net: 1, device: null }, pairNetSet, data),
    "hi",
  );

  // With a layer filter, only net shapes (and their mates) on that layer light up.
  const netOnM1 = { kind: "set", nets: [0], devices: [], layers: [1] };
  assert.equal(
    shapeRelation({ layer: 1, net: 0, device: null }, netOnM1, data),
    "hi",
  );
  assert.equal(
    shapeRelation({ layer: 2, net: 0, device: null }, netOnM1, data),
    null,
  );
  assert.equal(
    shapeRelation({ layer: 1, net: 1, device: null }, netOnM1, data),
    "mate",
  );
  assert.equal(
    shapeRelation({ layer: 2, net: 1, device: null }, netOnM1, data),
    null,
  );
  assert.equal(entityRelation(0, netOnM1, data), "hi");
  assert.equal(entityRelation(1, netOnM1, data), null);

  // Devices + nets + layer filter: device shapes light up on any layer while
  // nets remain filtered by the layer.
  const devAndNet = { kind: "set", nets: [0], devices: [0], layers: [1] };
  assert.equal(
    shapeRelation({ layer: 0, net: null, device: 0 }, devAndNet, data),
    "hi",
  );
  assert.equal(
    shapeRelation({ layer: 2, net: null, device: 1 }, devAndNet, data),
    "mate",
  );
  assert.equal(
    shapeRelation({ layer: 1, net: 0, device: null }, devAndNet, data),
    "hi",
  );
  assert.equal(
    shapeRelation({ layer: 2, net: 0, device: null }, devAndNet, data),
    null,
  );
  assert.equal(entityRelation(2, devAndNet, data), "hi");

  // Layer-only set highlights every shape on the resolved layer(s).
  const layerOnly = { kind: "set", nets: [], devices: [], layers: [1, 3] };
  assert.equal(
    shapeRelation({ layer: 1, net: 2, device: null }, layerOnly, data),
    "hi",
  );
  assert.equal(
    shapeRelation({ layer: 3, net: null, device: 2 }, layerOnly, data),
    "hi",
  );
  assert.equal(
    shapeRelation({ layer: 2, net: 0, device: null }, layerOnly, data),
    null,
  );

  // An empty layer filter with no nets or devices matches nothing.
  const emptyLayer = { kind: "set", nets: [], devices: [], layers: [] };
  assert.equal(
    shapeRelation({ layer: 1, net: 0, device: null }, emptyLayer, data),
    null,
  );
});

test("port and port-group focus collect member nets and split pin boxes without collapsing pins", () => {
  const data = {
    ports: [
      {
        name: "b0",
        group: "bits",
        net: 0,
        pins: [
          { layer: "m2", rect: [100, 0, 200, 100] },
          { layer: "m2", rect: [300, 0, 400, 100] },
        ],
      },
      {
        name: "b1",
        group: "bits",
        net: 1,
        pins: [{ layer: "m2", rect: [500, 0, 600, 100] }],
      },
      { name: "b2", group: "bits", net: 0, pins: [] },
    ],
    portGroups: [{ name: "bits", ports: [0, 1, 2] }],
    entities: [
      { net: 0, device: null },
      { net: 1, device: null },
      { net: 2, device: null },
    ],
  };

  const single = { kind: "port", index: 0 };
  assert.deepEqual(portFocusNets(single, data), [0]);
  assert.deepEqual(portFocusPinBoxes(single, data), [
    [100, 0, 200, 100],
    [300, 0, 400, 100],
  ]);
  assert.equal(netInFocus(0, single, data), true);
  assert.equal(netInFocus(1, single, data), false);
  assert.equal(shapeRelation({ net: 0, device: null }, single, data), "hi");
  assert.equal(shapeRelation({ net: 1, device: null }, single, data), null);
  assert.equal(entityRelation(0, single, data), "hi");
  assert.equal(entityRelation(1, single, data), null);

  const group = { kind: "port-group", index: 0 };
  assert.deepEqual(portFocusNets(group, data), [0, 1]);
  assert.deepEqual(portFocusPinBoxes(group, data), [
    [100, 0, 200, 100],
    [300, 0, 400, 100],
    [500, 0, 600, 100],
  ]);
  assert.equal(netInFocus(0, group, data), true);
  assert.equal(netInFocus(1, group, data), true);
  assert.equal(netInFocus(2, group, data), false);
  assert.equal(shapeRelation({ net: 1, device: null }, group, data), "hi");
  assert.equal(entityRelation(1, group, data), "hi");
  assert.equal(entityRelation(2, group, data), null);
});

test("placeLineLabels sets apart the labels of lines that end at one place, across their lines, inside the canvas", () => {
  const overlap = (a, b) =>
    Math.abs(a.x - b.x) < (a.w + b.w) * 0.5 &&
    Math.abs(a.y - b.y) < (a.h + b.h) * 0.5;
  const place = (items, w = 400, h = 300, r = 1) =>
    placeLineLabels(items, w, h, r).map((p, i) => ({ ...items[i], ...p }));
  const noOverlap = (placed) => {
    for (let i = 0; i < placed.length; i++) {
      for (let j = i + 1; j < placed.length; j++) {
        assert.equal(overlap(placed[i], placed[j]), false, `${i} on ${j}`);
      }
    }
  };

  // Two names for one horizontal line: the first keeps its place, the second
  // stands under it, moved up or down alone.
  const two = place([
    { x: 300, y: 150, w: 70, h: 14, axis: "y" },
    { x: 302, y: 150, w: 76, h: 14, axis: "y" },
  ]);
  assert.deepEqual(
    two.map((p) => [p.x, p.y, p.moved]),
    [
      [300, 150, false],
      [302, 168, true],
    ],
  );
  noOverlap(two);

  // A third goes to the other side, as near.
  const three = place([
    { x: 300, y: 150, w: 70, h: 14, axis: "y" },
    { x: 300, y: 150, w: 70, h: 14, axis: "y" },
    { x: 300, y: 150, w: 70, h: 14, axis: "y" },
  ]);
  assert.deepEqual(
    three.map((p) => p.y),
    [150, 168, 132],
  );
  noOverlap(three);

  // Two names for one vertical line are set apart left and right, by their
  // own widths.
  const upright = place([
    { x: 200, y: 20, w: 60, h: 14, axis: "x" },
    { x: 200, y: 20, w: 40, h: 14, axis: "x" },
  ]);
  assert.deepEqual(
    upright.map((p) => [p.x, p.y, p.moved]),
    [
      [200, 20, false],
      [254, 20, true],
    ],
  );
  noOverlap(upright);

  // Labels with room keep their places.
  const apart = place([
    { x: 300, y: 100, w: 70, h: 14, axis: "y" },
    { x: 300, y: 200, w: 70, h: 14, axis: "y" },
    { x: 100, y: 20, w: 40, h: 14, axis: "x" },
  ]);
  assert.equal(
    apart.some((p) => p.moved),
    false,
  );

  // A label past the canvas's edge is brought inside it, and one that
  // collides at the edge goes to the side that has room.
  const edge = place([
    { x: 390, y: 294, w: 70, h: 14, axis: "y" },
    { x: 390, y: 294, w: 70, h: 14, axis: "y" },
  ]);
  for (const p of edge) {
    assert.ok(p.x - p.w * 0.5 >= 2 && p.x + p.w * 0.5 <= 398, `x ${p.x}`);
    assert.ok(p.y - p.h * 0.5 >= 2 && p.y + p.h * 0.5 <= 298, `y ${p.y}`);
    assert.equal(p.moved, true);
  }
  assert.deepEqual(
    edge.map((p) => p.y),
    [291, 273],
  );
  noOverlap(edge);

  // The gap and the edge scale with the device pixel ratio.
  const dense = place(
    [
      { x: 600, y: 300, w: 140, h: 28, axis: "y" },
      { x: 600, y: 300, w: 140, h: 28, axis: "y" },
    ],
    800,
    600,
    2,
  );
  assert.deepEqual(
    dense.map((p) => p.y),
    [300, 336],
  );
});

test("a list's line stands on the side where it hides least", () => {
  // Two items one above the other in the middle of the canvas, and what else
  // stands there, in CSS pixels.
  const lineAt = ({ x = 200, vias = [], columns = [], docked = [] } = {}) => {
    const strokes = [];
    let from = null;
    const context = {
      save() {},
      restore() {},
      setLineDash() {},
      strokeRect() {},
      beginPath() {},
      moveTo(...at) {
        from = at;
      },
      lineTo(...to) {
        strokes.push([from, to]);
      },
      stroke() {},
    };
    const boxes = columns.map(([at, y0, y1]) => [at - 1, -y1, at + 1, -y0]);
    const view = {
      canvas: { width: 400, height: 300 },
      context,
      modeT: 0,
      ratio: 1,
      scale: 1,
      x: 0,
      y: 0,
      railTagBoxes: docked,
      data: {
        vias: vias.map(([vx, vy]) => ({ lx: vx, ly: -vy, px: vx, py: -vy })),
        colHeaders: boxes.map((_, entity) => ({ entity: entity + 1 })),
        trackHeaders: [],
        entities: [
          { mates: [], nbrs: [1], unord: [] },
          ...boxes.map((b) => ({ lBox: b, pBox: b })),
        ],
      },
    };
    const place = (y) => [
      [x, -y, x, -y],
      [x, -y, x, -y],
    ];
    const list = {
      k: "list",
      things: [{ places: [place(100)] }, { places: [place(200)] }],
      at: [0],
      across: false,
    };
    drawLists(view, { kind: "entity", index: 0 }, [list]);
    const line = strokes.find(([a, b]) => a[0] === b[0]);
    return line[0][0];
  };
  // Nothing in the way: on the right, at the first distance.
  assert.equal(lineAt(), 219);
  // Past a via there, past one that its ticks would cross, past a column that it
  // would run along, and more so past one that is lit, which it stands off
  // further.
  assert.equal(lineAt({ vias: [[219, 150]] }), 181);
  assert.equal(lineAt({ vias: [[211, 100]] }), 181);
  const dim = [320, 0, 300];
  assert.equal(lineAt({ columns: [dim, [219, 50, 250]] }), 181);
  assert.equal(lineAt({ columns: [[229, 50, 250]] }), 181);
  assert.equal(lineAt({ columns: [dim, [229, 50, 250]] }), 219);
  // Off a name that stands docked at the edge, and off the edge itself.
  const name = { x: 222, y: 200, w: 30, h: 14 };
  assert.equal(lineAt({ docked: [name] }), 181);
  assert.equal(lineAt({ docked: [{ ...name, y: 20 }] }), 219);
  assert.equal(lineAt({ x: 384 }), 365);
});
