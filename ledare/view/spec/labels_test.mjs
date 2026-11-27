// The labels' pass: a plot's labels clear of the curves and each other.
// Of js/labels.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  CURVES,
  FIGURES,
  crowded,
  f32,
  figureTab,
  labelBox,
  load,
  placedLimits,
  points,
  q16,
  specView,
  through,
  viewOf,
  withFigures,
} from "./testing.mjs";

test("labels avoid the highlighted curve and each other", async () => {
  const data = {
    ...FIGURES,
    results: { s: crowded(CURVES.results.s), x: crowded(CURVES.results.x) },
  };
  // A step's output, its overshoot just left of where it settles, and the
  // limit's band just right of it, as a settling time's figure draws them:
  // the label must find the room below the flat curve.
  const overshoot = (stage) => {
    const found = withFigures(stage, 1);
    const times = [];
    for (let t = 0; t <= 100; t++) times.push(t * 1e-9);
    const out = times.map((t) => {
      const ns = t * 1e9;
      return ns < 18 ? (1.9 * ns) / 18 : 1.5 + 0.4 * Math.exp(-(ns - 18) / 6);
    });
    found.fg = {
      ax: found.fg.ax.concat([f32(times)]),
      calls: { ...found.fg.calls },
    };
    for (let i = 0; i < 3; i++)
      found.fg.calls["response/" + i + "/gain"] = {
        e: "",
        sx: 0,
        cap: "gain is where the output settles.",
        f: [["gain", 0, "x"]],
        p: [
          {
            x: ["time since the step", "s", 0],
            y: ["output", "V", 0],
            c: [["output", 1, ...q16(out)]],
            m: [[37e-9, 1.5 + 0.4 * Math.exp(-19 / 6), "settled", "gain"]],
            r: [["y", 1.5, "where it ends"]],
          },
        ],
      };
    found.lines = found.lines.map((l) =>
      l.l === "gain"
        ? {
            ...l,
            fl: placedLimits(
              "gain",
              "gain",
              [null, null, null, null],
              [45e-9, 45e-9, 45e-9, null],
              0,
              "x",
            ),
          }
        : l,
    );
    return found;
  };
  const stepped = {
    ...FIGURES,
    results: { s: overshoot(CURVES.results.s), x: overshoot(CURVES.results.x) },
  };
  for (const [selector, given] of [
    ["response/gain@1", data],
    ["response/high@2", data],
    ["sweep/level@0", data],
    ["response/gain@1", stepped],
  ]) {
    const dom = await load(specView("a", selector, false, given));
    const root = viewOf(dom.window.document, "a");
    for (const svg of figureTab(root).querySelectorAll("svg.plot")) {
      const labels = Array.from(svg.querySelectorAll("text.halo"));
      assert.ok(labels.length > 0, selector);
      // Drawn after every curve, over them.
      const all = Array.from(svg.children);
      const lastCurve = Math.max(
        ...Array.from(svg.querySelectorAll("polyline")).map((c) =>
          all.indexOf(c),
        ),
      );
      for (const label of labels) assert.ok(all.indexOf(label) > lastCurve);
      const boxes = labels.map(labelBox);
      for (let i = 0; i < boxes.length; i++)
        for (let j = i + 1; j < boxes.length; j++) {
          const [a, b] = [boxes[i], boxes[j]];
          assert.ok(
            !(a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]),
            `${selector}: "${labels[i].textContent}" overlaps "${labels[j].textContent}"`,
          );
        }
      // Nor on a limit's hatched band.
      for (const band of svg.querySelectorAll("rect.zonef")) {
        const [x, y] = ["x", "y"].map((k) => Number(band.getAttribute(k)));
        const b = [
          x,
          y,
          x + Number(band.getAttribute("width")),
          y + Number(band.getAttribute("height")),
        ];
        labels.forEach((label, i) => {
          const a = boxes[i];
          assert.ok(
            !(a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]),
            `${selector}: "${label.textContent}" lies on a band`,
          );
        });
      }
      for (const main of svg.querySelectorAll("polyline.main")) {
        const run = points(main);
        labels.forEach((label, i) => {
          for (let k = 1; k < run.length; k++)
            assert.ok(
              !through(boxes[i], run[k - 1], run[k]),
              `${selector}: "${label.textContent}" lies on the curve`,
            );
        });
      }
    }
  }
  // The marker's label went elsewhere than its first place, above it to
  // its right, where the curve rises.
  const dom = await load(specView("a", "response/gain@1", false, data));
  const svg = figureTab(viewOf(dom.window.document, "a")).querySelector(
    "svg.plot",
  );
  const mark = svg.querySelector("circle.mk");
  const label = Array.from(svg.querySelectorAll("text.halo")).find((t) =>
    t.textContent.startsWith("gain "),
  );
  const above =
    Number(label.getAttribute("y")) < Number(mark.getAttribute("cy"));
  const right = label.getAttribute("text-anchor") === "start";
  assert.ok(!(above && right), "not where the curve rises");
});

// The pass's own parts, on numbers: a label's box, where it may stand, and
// which of those it takes.
const { candidates, placed, textBox } = await import("./js/labels.mjs");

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
