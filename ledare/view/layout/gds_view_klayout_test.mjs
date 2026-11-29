// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The view's klayout style held to KLayout's render (docs/proposals/done/
// layout_in_rust.md, step 0d): the script draws each comparison page on a
// canvas that draws pixels (@napi-rs/canvas), and its pixels are compared
// with the PNG that ledare/view/layout/render.py, KLayout's own view, wrote of
// the same file, at the same window and size (BUILD.bazel's klayout_*).
//
// The files are write_testdata.py's comparison(): rectangles on several
// layers with stipples, a transparent layer over others, frames 1, 2, 3 and
// 5 pixels wide, solid and in line styles, one of which starts with a gap,
// a turned rectangle, sharing a frame a pixel wide with a rectangle in one,
// and a label. The window puts the layout's origin on a whole period of
// every stipple from the image's bottom left, so that KLayout's stipples,
// anchored to the image, and the view's, anchored to the origin, fall
// alike. klayout_pan.gds, hollow, is also compared panned by a pixel and by
// a period of its line styles, as KLayout anchors their dashes to the
// screen.
import assert from "node:assert/strict";
import console from "node:console";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import process from "node:process";
import { test } from "node:test";
import { URL } from "node:url";

import { createCanvas, DOMMatrix, loadImage } from "@napi-rs/canvas";
import { JSDOM } from "jsdom";

// The view's canvas and KLayout's image, in device pixels, at 20 pixels a
// µm, the layout's origin at (16, 384).
const SIZE = 400;
const device = ([x, y]) => [16 + 20 * x, 384 - 20 * y];

// Where the two may differ, and how much (measured when this test was
// written, on KLayout 0.30.12 and @napi-rs/canvas 1.1.0):
// - a pixel differs where a channel differs by more than DISTANCE (measured:
//   by 1 at most outside the masks, beside a frame's line, which is a hair
//   over a pixel wide);
// - none may, outside the masks below: every straight edge on its pixels,
//   every stipple's bit, every dash and the transparent layer's colours are
//   KLayout's, pixel for pixel;
// - within BAND pixels of an edge that isn't straight, which the canvas
//   antialiases and KLayout doesn't, each edge's band apart, 14% to 25%
//   of the pixels differ (measured), which says little. Their
//   light, the sum of their channels, is the view's within LIGHT of
//   KLayout's, as antialiasing keeps it, and the light at each place along
//   the edge's major axis, a column or a row, within APART of the band's
//   light, which a dash out of place breaks; and the light's mean distance
//   from the edge's line within OFFSET pixels of KLayout's, which an edge
//   out of place breaks, as ink moved across the edge keeps its light and
//   its profile along it (measured: within 7%, 0.22 and 0.22 pixels on
//   every edge a pixel wide; 28%, 0.37 and 0.25 pixels on the look's steep
//   edges, two pixels wide and dotted, where KLayout leaves out some dots;
//   a turned frame left out moved the light 57% to 63%, dashes at the
//   view's former phase the profile 0.68 to 1.02, and an edge moved a pixel
//   sideways the mean 0.73 to 0.78 pixels, two pixels 1.33 to 1.61);
// - the label's glyphs, which each draws in its own font, KLayout in one of
//   its own and the canvas in one of the host's, which may have none, are
//   left out: the pixels of its box where KLayout's image or the view
//   differs from the view drawn without its labels. The label is compared
//   apart: the view draws its text once, in the colour that KLayout draws
//   the most of its glyphs in, its anchor ANCHOR from their box's middle,
//   to the pixel, as it was in every case.
const DISTANCE = 8;
const BAND = 3.5;
const LIGHT = 0.35;
const APART = 0.5;
const OFFSET = 0.5;
const ANCHOR = [1.5, 1.5];

// The comparison files' turned rectangle, (10, 12) to (16, 15) turned by 30°
// about its middle, in device pixels.
const TURNED = [
  [10, 12],
  [16, 12],
  [16, 15],
  [10, 15],
].map(([x, y]) => {
  const [cos, sin] = [Math.cos(Math.PI / 6), Math.sin(Math.PI / 6)];
  return device([
    13 + (x - 13) * cos - (y - 13.5) * sin,
    13.5 + (x - 13) * sin + (y - 13.5) * cos,
  ]);
});

// Each case's edges that aren't straight: the turned rectangle's, and, in
// the look's, where its transparent layer is crossed, the diagonals of
// (6, 4) to (12, 10).
const TURNED_EDGES = TURNED.map((point, k) => [point, TURNED[(k + 1) % 4]]);
const CROSSED = [
  [device([6, 4]), device([12, 10])],
  [device([12, 4]), device([6, 10])],
];
const CASES = {
  frames: TURNED_EDGES,
  gf180mcuD: TURNED_EDGES,
  look: [...TURNED_EDGES, ...CROSSED],
  pan: TURNED_EDGES,
  sky130A: TURNED_EDGES,
};

// The label "vdd" at (14, 17), anchored at its middle: a box that holds
// its text in KLayout's font and the canvas's, [left, top, right, bottom]
// in device pixels, where only its glyphs' pixels are left out.
const [LABEL_X, LABEL_Y] = device([14, 17]);
const LABEL = [LABEL_X - 24, LABEL_Y - 14, LABEL_X + 24, LABEL_Y + 14];

// The page `name`, its data changed by `change`, its script run, every
// canvas of it backed by one that draws pixels, the view panned left by
// `pan` pixels, and layer `hover` hovered in the layer list: the view's
// canvas, and the text that the script drew, each with its anchor and its
// colour.
async function draw(name, change = () => {}, pan = 0, hover = null) {
  const page = readFileSync(new URL(name, import.meta.url), "utf8");
  const open = '<script type="application/json">';
  const start = page.indexOf(open) + open.length;
  const end = page.indexOf("</script>", start);
  const data = JSON.parse(page.slice(start, end));
  change(data.mask);
  if (pan) {
    // Double the extent so zooming in 2x at the fitted bottom-left corner
    // lands on the same 20 px/µm scale and (16, 384) origin with room to pan
    // left within the design's bounds.
    const [x0, y0, x1, y1] = data.mask.extent;
    data.mask.extent = [x0, y0, x0 + 2 * (x1 - x0), y0 + 2 * (y1 - y0)];
  }
  const html = page.slice(0, start) + JSON.stringify(data) + page.slice(end);
  const backing = new Map();
  let texts = [];
  const backed = (element) => {
    if (!backing.has(element)) {
      const width = element.parentElement ? SIZE : element.width;
      const height = element.parentElement ? SIZE : element.height;
      backing.set(element, createCanvas(width, height));
    }
    return backing.get(element);
  };
  const dom = new JSDOM(html, {
    runScripts: "dangerously",
    pretendToBeVisual: true,
    beforeParse(window) {
      window.devicePixelRatio = 1;
      const canvas = window.HTMLCanvasElement.prototype;
      Object.defineProperty(canvas, "clientWidth", { get: () => SIZE });
      Object.defineProperty(canvas, "clientHeight", { get: () => SIZE });
      canvas.getContext = function () {
        const context = backed(this).getContext("2d");
        // The script's own canvases as the patterns' sources, and a
        // pattern's transform as Skia's matrix.
        return new Proxy(context, {
          get(target, property) {
            if (property === "createPattern") {
              return (source, repetition) => {
                const pattern = target.createPattern(
                  backed(source),
                  repetition,
                );
                return {
                  pattern,
                  setTransform: ({ a, b, c, d, e, f }) =>
                    pattern.setTransform(new DOMMatrix([a, b, c, d, e, f])),
                };
              };
            }
            if (property === "fillText") {
              return (text, x, y) => {
                texts.push({ text, x, y, colour: target.fillStyle });
                target.fillText(text, x, y);
              };
            }
            const value = target[property];
            return typeof value === "function" ? value.bind(target) : value;
          },
          set(target, property, value) {
            target[property] =
              property === "fillStyle" && value && value.pattern
                ? value.pattern
                : value;
            return true;
          },
        });
      };
    },
  });
  const { window } = dom;
  // Let Alpine's microtask startup mount `.chrome` before inspecting or
  // hovering `.panel label`.
  await new Promise((resolve) => window.setTimeout(resolve, 0));
  const host = window.document.querySelector(".layout-view");
  const sr = host.shadowRoot || host;
  const element = sr.querySelector("canvas");
  if (pan) {
    // Zoom in 2x at the fitted bottom-left corner (10, 390) to restore 20
    // px/µm, then drag left by `pan` pixels and draw on the next frame.
    element.dispatchEvent(
      new window.WheelEvent("wheel", {
        clientX: 10,
        clientY: 390,
        deltaY: -Math.log(2) / 0.005,
        ctrlKey: true,
        cancelable: true,
      }),
    );
    const mouse = (type, x, target) =>
      target.dispatchEvent(
        new window.MouseEvent(type, {
          clientX: x,
          clientY: 100,
          bubbles: true,
        }),
      );
    texts = [];
    mouse("mousedown", 200, element);
    mouse("mousemove", 200 - pan, window);
    mouse("mouseup", 200 - pan, window);
    await new Promise((resolve) => window.requestAnimationFrame(resolve));
  }
  if (hover !== null) {
    const labels = sr.querySelectorAll(".panel label");
    labels[hover].dispatchEvent(new window.MouseEvent("mouseenter"));
    await new Promise((resolve) => window.requestAnimationFrame(resolve));
  }
  const canvas = backed(element);
  window.close();
  return { canvas, texts };
}

// KLayout's render, as a canvas.
async function render(name) {
  const image = await loadImage(readFileSync(new URL(name, import.meta.url)));
  assert.deepEqual([image.width, image.height], [SIZE, SIZE]);
  const canvas = createCanvas(SIZE, SIZE);
  canvas.getContext("2d").drawImage(image, 0, 0);
  return canvas;
}

// Saved where Bazel keeps a test's outputs, to look at.
function save(canvas, name) {
  const directory = process.env.TEST_UNDECLARED_OUTPUTS_DIR;
  if (directory)
    writeFileSync(join(directory, name), canvas.toBuffer("image/png"));
}

const pixels = (canvas) =>
  canvas.getContext("2d").getImageData(0, 0, SIZE, SIZE).data;

// The largest difference of a channel of the pixel at `i` of two images.
const difference = (a, b, i) =>
  Math.max(
    Math.abs(a[i] - b[i]),
    Math.abs(a[i + 1] - b[i + 1]),
    Math.abs(a[i + 2] - b[i + 2]),
  );

// The distance from (x, y) to the segment from p to q.
function distance(x, y, [[x0, y0], [x1, y1]]) {
  const [dx, dy] = [x1 - x0, y1 - y0];
  const t = Math.max(
    0,
    Math.min(1, ((x - x0) * dx + (y - y0) * dy) / (dx * dx + dy * dy)),
  );
  return Math.hypot(x - x0 - t * dx, y - y0 - t * dy);
}

// What differs of the view, `ours`, and KLayout's image, `theirs`, the
// view panned left by `pan` pixels and KLayout's window right by as much;
// `bare` the view without its labels. A pixel is a glyph's where, in the
// label's box, KLayout's image differs from `bare`, KLayout's glyph, or the
// view differs from it, the view's; else in the band of the edge that isn't
// straight nearest it, within BAND of one; else elsewhere. The result: the
// pixels that differ elsewhere and their largest difference; each band's
// size, the pixels that differ in it, its light in each, how far their
// light's profiles along the edge are apart, and how far apart its mean
// distance from the edge's line is in each; and of the
// label, the colour that KLayout draws its glyphs in, the most of them,
// their box, and the text that the view drew in the label's box.
function compare({ canvas, texts }, bare, theirs, edges, pan = 0) {
  const a = pixels(canvas);
  const b = pixels(theirs);
  const c = pixels(bare);
  const moved = edges.map((edge) => edge.map(([x, y]) => [x - pan, y]));
  const box = [LABEL[0] - pan, LABEL[1], LABEL[2] - pan, LABEL[3]];
  const inBox = (x, y) =>
    x >= box[0] && x < box[2] && y >= box[1] && y < box[3];
  const result = {
    elsewhere: 0,
    largest: 0,
    bands: moved.map(() => ({
      size: 0,
      differ: 0,
      ours: 0,
      theirs: 0,
      profiles: [new Map(), new Map()],
      moments: [0, 0],
    })),
    labelColour: null,
    glyphs: [Infinity, Infinity, -Infinity, -Infinity],
    labels: texts.filter(({ x, y }) => inBox(x, y)),
  };
  const inks = new Map();
  for (let y = 0; y < SIZE; y++) {
    for (let x = 0; x < SIZE; x++) {
      const i = 4 * (y * SIZE + x);
      let nearest = -1;
      let least = BAND;
      moved.forEach((edge, k) => {
        const d = distance(x + 0.5, y + 0.5, edge);
        if (d <= least) [nearest, least] = [k, d];
      });
      const theirGlyph =
        nearest === -1 && inBox(x, y) && difference(b, c, i) > DISTANCE;
      const ourGlyph =
        nearest === -1 && inBox(x, y) && difference(a, c, i) > DISTANCE;
      if (theirGlyph || ourGlyph) {
        if (theirGlyph) {
          const colour = [b[i], b[i + 1], b[i + 2]]
            .map((channel) => channel.toString(16).padStart(2, "0"))
            .join("");
          inks.set(colour, (inks.get(colour) || 0) + 1);
          const glyphs = result.glyphs;
          [glyphs[0], glyphs[1]] = [
            Math.min(glyphs[0], x),
            Math.min(glyphs[1], y),
          ];
          [glyphs[2], glyphs[3]] = [
            Math.max(glyphs[2], x),
            Math.max(glyphs[3], y),
          ];
        }
        continue;
      }
      const different = difference(a, b, i);
      if (nearest === -1) {
        result.largest = Math.max(result.largest, different);
        if (different > DISTANCE) result.elsewhere++;
      } else {
        const band = result.bands[nearest];
        band.size++;
        if (different > DISTANCE) band.differ++;
        band.ours += a[i] + a[i + 1] + a[i + 2];
        band.theirs += b[i] + b[i + 1] + b[i + 2];
        // The light at each place along the edge's major axis, a column of
        // a shallow edge, a row of a steep one.
        const [[x0, y0], [x1, y1]] = moved[nearest];
        const place = Math.abs(y1 - y0) > Math.abs(x1 - x0) ? y : x;
        const [ourProfile, theirProfile] = band.profiles;
        ourProfile.set(
          place,
          (ourProfile.get(place) || 0) + a[i] + a[i + 1] + a[i + 2],
        );
        theirProfile.set(
          place,
          (theirProfile.get(place) || 0) + b[i] + b[i + 1] + b[i + 2],
        );
        // Where the light lies across the edge: each pixel's light times
        // its signed distance from the edge's line.
        const length = Math.hypot(x1 - x0, y1 - y0);
        const side =
          ((x + 0.5 - x0) * (y1 - y0) - (y + 0.5 - y0) * (x1 - x0)) / length;
        band.moments[0] += (a[i] + a[i + 1] + a[i + 2]) * side;
        band.moments[1] += (b[i] + b[i + 1] + b[i + 2]) * side;
      }
    }
  }
  const [most] = [...inks].sort(([, m], [, n]) => n - m);
  if (most) result.labelColour = `#${most[0]}`;
  // How far each band's profile along its edge is from KLayout's: the
  // light that differs, place by place, of KLayout's light in it.
  for (const band of result.bands) {
    const [ours, theirs] = band.profiles;
    let apart = 0;
    for (const place of new Set([...ours.keys(), ...theirs.keys()])) {
      apart += Math.abs((ours.get(place) || 0) - (theirs.get(place) || 0));
    }
    band.apart = apart / band.theirs;
    delete band.profiles;
    // How far the view's light lies across the edge from KLayout's: the
    // difference of their light-weighted mean distances from its line.
    band.offset = band.moments[0] / band.ours - band.moments[1] / band.theirs;
    delete band.moments;
  }
  return result;
}

// Whether the view is KLayout's, within the tolerance: each band's light
// within LIGHT of KLayout's; the label drawn once in its box as text
// "vdd", in KLayout's colour, its anchor ANCHOR from the middle of
// KLayout's glyphs, to the pixel.
function within(result) {
  const [left, top, right, bottom] = result.glyphs;
  const label = result.labels.length === 1 ? result.labels[0] : null;
  return (
    result.elsewhere === 0 &&
    result.bands.every(
      ({ ours, theirs, apart, offset }) =>
        theirs > 0 &&
        Math.abs(ours / theirs - 1) <= LIGHT &&
        apart <= APART &&
        Math.abs(offset) <= OFFSET,
    ) &&
    label !== null &&
    `${label.text} ${label.colour}` === `vdd ${result.labelColour}` &&
    Math.abs(label.x - (left + right + 1) / 2 - ANCHOR[0]) < 0.5 &&
    Math.abs(label.y - (top + bottom + 1) / 2 - ANCHOR[1]) < 0.5
  );
}

// A summary of a result, to read in the test's log.
function summary(result) {
  const { bands, labels, ...rest } = result;
  return JSON.stringify({
    ...rest,
    bands: bands.map(({ size, differ, ours, theirs, apart, offset }) => [
      size,
      differ,
      Number((ours / theirs - 1).toFixed(4)),
      Number(apart.toFixed(4)),
      Number(offset.toFixed(3)),
    ]),
    labels: labels.map(({ text, x, y, colour }) => [text, x, y, colour]),
  });
}

const theirs = {};
async function compared(name, change, pan = 0) {
  const image = pan ? `${name}_${pan}` : name;
  theirs[image] ??= await render(`klayout_${image}.png`);
  const ours = await draw(`klayout_${name}.html`, change, pan);
  const { canvas: bare } = await draw(
    `klayout_${name}.html`,
    (data) => {
      change?.(data);
      for (const structure of data.structures) structure[6] = [];
    },
    pan,
  );
  return [ours.canvas, compare(ours, bare, theirs[image], CASES[name], pan)];
}

for (const name of Object.keys(CASES)) {
  test(`the view of klayout_${name}.gds is KLayout's`, async () => {
    const [ours, result] = await compared(name);
    save(ours, `${name}_view.png`);
    save(theirs[name], `${name}_klayout.png`);
    console.log(name, summary(result));
    assert.ok(within(result), summary(result));
  });
}

// Dashes that KLayout anchors to the screen stay where they are as the view
// pans by a pixel, and are where they were after a period of each style.
for (const pan of [1, 20]) {
  test(`the view of klayout_pan.gds panned by ${pan} pixels is KLayout's`, async () => {
    const [ours, result] = await compared("pan", undefined, pan);
    save(ours, `pan_${pan}_view.png`);
    save(theirs[`pan_${pan}`], `pan_${pan}_klayout.png`);
    console.log(`pan ${pan}`, summary(result));
    assert.ok(within(result), summary(result));
  });
}

// The tolerance tells a wrong look from KLayout's: each of these changes to
// the look's data, a layer of compare.lyp's, fails it.
const LOOK_REGRESSIONS = {
  // A fill a little off its colour.
  "a wrong colour": (data) => {
    data.layers[0][3] = "#c06040";
  },
  // A layer drawn hollow.
  "a missing stipple": (data) => {
    data.layers[0][6] = -1;
  },
  // A stipple a pixel off KLayout's offset of each entry.
  "a stipple's wrong offset": (data) => {
    data.layers[2][13] += 1;
  },
  // The transparent layer drawn under the one that it overlaps.
  "layers in the wrong order": (data) => {
    [data.layers[0], data.layers[1]] = [data.layers[1], data.layers[0]];
  },
  // A frame solid, not in its line style.
  "a solid frame": (data) => {
    data.layers[0][8] = "";
  },
  // A frame a pixel wider.
  "a wider frame": (data) => {
    data.layers[2][7] += 1;
  },
  // The turned rectangle without a corner, its two edges there missing.
  "a turned shape's edges missing": (data) => {
    for (const shapes of data.structures[0][4]) {
      for (const polygon of shapes[2]) polygon.splice(-2);
    }
  },
  // The turned layer's frame left out, its fill kept.
  "a turned shape's frame missing": (data) => {
    data.layers[2][7] = 0;
  },
  // The label 5 pixels right, a quarter of a µm.
  "a label moved": (data) => {
    data.structures[0][6][0][1] += 250;
  },
  // A label in another colour.
  "a label in another colour": (data) => {
    data.layers[3][4] = "#ff8080";
  },
  // No label.
  "a missing label": (data) => {
    data.structures[0][6] = [];
  },
};

// The turned rectangle's first edge moved sideways by `pixels`, its two
// ends along the edge's normal, 50 database units a pixel.
const sideways = (pixels) => (data) => {
  for (const shapes of data.structures[0][4]) {
    for (const polygon of shapes[2]) {
      const [x0, y0, x1, y1] = polygon;
      const length = Math.hypot(x1 - x0, y1 - y0);
      const [u, v] = [
        (-(y1 - y0) / length) * 50 * pixels,
        ((x1 - x0) / length) * 50 * pixels,
      ];
      polygon.splice(0, 4, x0 + u, y0 + v, x1 + u, y1 + v);
    }
  }
};

for (const name of ["sky130A", "look"]) {
  for (const pixels of [-2, -1, 1, 2]) {
    test(`${name}'s turned edge moved ${pixels} pixels sideways fails the comparison`, async () => {
      const [, result] = await compared(name, sideways(pixels));
      console.log(`${name} sideways ${pixels}`, summary(result));
      assert.ok(!within(result), summary(result));
    });
  }
}

for (const [regression, change] of Object.entries(LOOK_REGRESSIONS)) {
  test(`${regression} fails the comparison`, async () => {
    const [, result] = await compared("look", change);
    console.log(regression, summary(result));
    assert.ok(!within(result), summary(result));
  });
}

test("hovering a transparent layer dims layers under it and ORs its full colour over them", async () => {
  // In klayout_look.gds (compare.lyp), layer 0 ("base", #c08040) and layer 1
  // ("over", transparent, #8040c0) overlap on (6, 4)..(8, 6) µm -> device
  // x in [136, 175], y in [264, 303]. Unhovered, full-coverage overlap pixels
  // OR to #c0c0c0. When hovering "over", "base" is first dimmed by HOVER_DIM
  // (0.48) over #000000 and then "over" is ORed at full brightness onto the
  // dimmed pixels.
  const baseRender = await draw("klayout_look.html");
  const hoverRender = await draw("klayout_look.html", () => {}, 0, 1);
  const a = pixels(baseRender.canvas);
  const b = pixels(hoverRender.canvas);
  const rgbAt = (data, x, y) => {
    const i = 4 * (y * SIZE + x);
    return [data[i], data[i + 1], data[i + 2]];
  };

  // Pin dimmed non-overlapping "base" pixels inside first (1, 1)..(8, 6) away
  // from "over": #c08040 dimmed by 0.48 over black -> [100, 67, 33].
  let dimmedBaseCount = 0;
  for (let y = 270; y < 350; y++) {
    for (let x = 40; x < 100; x++) {
      const unhovered = rgbAt(a, x, y);
      if (
        unhovered[0] === 0xc0 &&
        unhovered[1] === 0x80 &&
        unhovered[2] === 0x40
      ) {
        assert.deepEqual(
          rgbAt(b, x, y),
          [100, 67, 33],
          `dimmed base at (${x}, ${y})`,
        );
        dimmedBaseCount++;
      }
    }
  }
  assert.ok(dimmedBaseCount > 50, `dimmedBaseCount=${dimmedBaseCount}`);

  // Pin overlap pixels in (6, 4)..(8, 6): dimmed base [100, 67, 33] ORed with
  // full #8040c0 [128, 64, 192] -> [228, 67, 225].
  let overlapCount = 0;
  for (let y = 264; y <= 303; y++) {
    for (let x = 136; x <= 175; x++) {
      const unhovered = rgbAt(a, x, y);
      if (
        unhovered[0] === 0xc0 &&
        unhovered[1] === 0xc0 &&
        unhovered[2] === 0xc0
      ) {
        assert.deepEqual(
          rgbAt(b, x, y),
          [228, 67, 225],
          `hovered transparent overlap at (${x}, ${y})`,
        );
        overlapCount++;
      }
    }
  }
  assert.ok(overlapCount > 50, `overlapCount=${overlapCount}`);

  // Pin non-overlapping "over" pixels over black background in (6.5, 7)..(8.5, 9.5):
  // stays at full un-dimmed #8040c0.
  let overOnlyCount = 0;
  for (let y = 194; y <= 244; y++) {
    for (let x = 146; x <= 186; x++) {
      const unhovered = rgbAt(a, x, y);
      if (
        unhovered[0] === 0x80 &&
        unhovered[1] === 0x40 &&
        unhovered[2] === 0xc0
      ) {
        assert.deepEqual(
          rgbAt(b, x, y),
          [0x80, 0x40, 0xc0],
          `hovered over-only at (${x}, ${y})`,
        );
        overOnlyCount++;
      }
    }
  }
  assert.ok(overOnlyCount > 50, `overOnlyCount=${overOnlyCount}`);
});
