// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The labels' pass: each label of a plot where it collides least with the
// curves, the bands and the labels placed before it, on numbers.
// Of labels.mjs, in Node.
import assert from "node:assert/strict";
import test from "node:test";

import { candidates, placed, placedFitting, textBox } from "./labels.mjs";

// The pass's own parts, on numbers: a label's box, where it may stand, and
// which of those it takes.

test("a label's box is its characters' width by its line, anchored at its start, middle or end", () => {
  // Five characters of 6.2 px: 31 px wide, 12 px up from its baseline less 2,
  // 3 px below it.
  assert.deepEqual(textBox("12 mV", 100, 50, "start"), [100, 40, 131, 53]);
  assert.deepEqual(textBox("12 mV", 100, 50, "end"), [69, 40, 100, 53]);
  assert.deepEqual(textBox("12 mV", 100, 50, "middle"), [84.5, 40, 115.5, 53]);
  assert.deepEqual(textBox(42, 0, 12, "start"), [0, 2, 12.4, 15]);
});

const FRAME = [0, 0, 400, 200];

test("a marker's label stands beside it on its diagonals first, nearer rows first; a line's at its ends", () => {
  const left = candidates(
    { kind: "m", text: "x", x: 50, y: 100, prefer: {} },
    FRAME,
  );
  assert.equal(left.length, 4 * 5);
  assert.deepEqual(left.slice(0, 2), [
    [58, 92, "start"],
    [42, 92, "end"],
  ]);
  // Near the plot's right, the left diagonal first; below first where asked.
  const right = candidates(
    { kind: "m", text: "x", x: 300, y: 100, prefer: { below: true } },
    FRAME,
  );
  assert.deepEqual(right.slice(0, 2), [
    [292, 118, "end"],
    [308, 118, "start"],
  ]);
  const across = candidates(
    { kind: "h", text: "lim", at: 80, prefer: { right: true } },
    FRAME,
  );
  assert.deepEqual(across.slice(0, 3), [
    [396, 76, "end"],
    [396, 92, "end"],
    [5, 76, "start"],
  ]);
  assert.equal(across.length, 6);
  const up = candidates(
    { kind: "v", text: "f", at: 120, prefer: { left: true } },
    FRAME,
  );
  assert.deepEqual(up.slice(0, 2), [
    [116, 11, "end"],
    [124, 11, "start"],
  ]);
  assert.equal(up.length, 10);
});

test("the first place that crosses nothing is taken; else the least crossed, a frame's edge worst", () => {
  const options = [
    [10, 30, "start"],
    [10, 90, "start"],
    [10, 150, "start"],
  ];
  // A curve across the first, a label on the second: the third.
  const curve = [
    [
      [0, 25],
      [400, 25],
    ],
  ];
  const taken = [[0, 80, 100, 95]];
  assert.deepEqual(placed(options, "label", FRAME, curve, taken), [
    10,
    150,
    "start",
  ]);
  // Every place crossed: a curve (10) costs less than a label (100).
  const everywhere = [
    [
      [0, 25],
      [400, 25],
    ],
    [
      [0, 145],
      [400, 145],
    ],
  ];
  assert.deepEqual(
    placed(
      options.slice(0, 2).concat([[10, 150, "start"]]),
      "label",
      FRAME,
      everywhere,
      taken,
    ),
    [10, 30, "start"],
  );
  // Out of the frame is worse than any crossing.
  assert.deepEqual(
    placed(
      [
        [-50, 30, "start"],
        [10, 90, "start"],
      ],
      "label",
      FRAME,
      [],
      taken,
    ),
    [10, 90, "start"],
  );
  // No place at all: the frame's corner.
  assert.deepEqual(placed([], "label", FRAME, [], []), [5, 11, "start"]);
});

test("torn-edge notes prefer their own edge inside the frame and dodge taken boxes", () => {
  const bottom = candidates({ kind: "e", edge: "bottom", text: "note" }, FRAME);
  assert.deepEqual(bottom.slice(0, 3), [
    [7, 193, "start"],
    [393, 193, "end"],
    [200, 193, "middle"],
  ]);
  const top = candidates({ kind: "e", edge: "top", text: "note" }, FRAME);
  assert.deepEqual(top.slice(0, 3), [
    [7, 14, "start"],
    [393, 14, "end"],
    [200, 14, "middle"],
  ]);
  const right = candidates({ kind: "e", edge: "right", text: "note" }, FRAME);
  assert.deepEqual(right.slice(0, 2), [
    [393, 193, "end"],
    [393, 14, "end"],
  ]);
  const left = candidates({ kind: "e", edge: "left", text: "note" }, FRAME);
  assert.deepEqual(left.slice(0, 2), [
    [7, 14, "start"],
    [7, 193, "start"],
  ]);
  // A taken label at bottom-left moves the bottom note to bottom-right.
  const taken = [textBox("limit", 5, 193, "start")];
  assert.deepEqual(placed(bottom, "↓ continues to −930 mV", FRAME, [], taken), [
    393,
    193,
    "end",
  ]);
  // placedFitting rejects placements that overflow the frame or cover a taken box.
  const tooLong = "continues to 600 ns, " + "x".repeat(80) + " ≤ 500 ns →";
  assert.equal(placedFitting(right, tooLong, FRAME, [], []), null);
  const fullCover = [[0, 0, 400, 200]];
  assert.equal(placedFitting(right, "note", FRAME, [], fullCover), null);
  assert.deepEqual(
    placedFitting(bottom, "↓ continues to −930 mV", FRAME, [], taken),
    [393, 193, "end"],
  );
});
