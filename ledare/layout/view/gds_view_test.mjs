// Tests of the GDS view's script, gds_view.js, under Node with no browser:
// pages that gds_view wrote, loaded in a document of jsdom's, whose script
// runs as a browser runs it, through its own entry point, and draws on a
// canvas whose 2D context records the calls made on it.
//
// square.html shows testdata/square.gds: a 10 µm square on layer 1/0, from
// (0, 0) to (10, 10), a 2 µm square on layer 2/0 from (2, 2) to (4, 4), and a
// label "pin" on layer 3/0 at (5, 5). two_views.html holds two fragments,
// "first" of testdata/hierarchy.gds and "second" of square.gds.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { URL } from "node:url";

import { JSDOM } from "jsdom";

// The size of every canvas's box in CSS pixels, which jsdom, laying out
// nothing, can't give.
const WIDTH = 400;
const HEIGHT = 300;

// A 2D context that records each method called on it, with its arguments,
// and each property set, with its value.
function recordingContext(canvas) {
  const calls = [];
  const state = { canvas };
  const context = new Proxy(state, {
    get: (target, name) =>
      name in target
        ? target[name]
        : (...args) => {
            calls.push([name, ...args]);
          },
    set: (target, name, value) => {
      target[name] = value;
      calls.push([name + "=", value]);
      return true;
    },
  });
  return { context, calls };
}

// The page `name`, loaded with its scripts run, every canvas's 2D context a
// recording one, at the screen's pixel density given.
// With `densities`, the window's media queries are recorded there, each
// query's listeners, which a test calls as a change of the screen's pixel
// density would.
function load(name, ratio = 1, densities = null) {
  const html = readFileSync(new URL(name, import.meta.url), "utf8");
  const recordings = new Map();
  const dom = new JSDOM(html, {
    runScripts: "dangerously",
    // Frames, which the view redraws in.
    pretendToBeVisual: true,
    beforeParse(window) {
      window.devicePixelRatio = ratio;
      if (densities) {
        window.matchMedia = (query) => {
          const listeners = new Set();
          densities.push({ query, listeners });
          return {
            addEventListener: (type, listener) => listeners.add(listener),
            removeEventListener: (type, listener) => listeners.delete(listener),
          };
        };
      }
      const canvas = window.HTMLCanvasElement.prototype;
      Object.defineProperty(canvas, "clientWidth", { get: () => WIDTH });
      Object.defineProperty(canvas, "clientHeight", { get: () => HEIGHT });
      canvas.getContext = function (kind) {
        assert.equal(kind, "2d");
        if (!recordings.has(this)) {
          recordings.set(this, recordingContext(this));
        }
        return recordings.get(this).context;
      };
    },
  });
  const views = [...dom.window.document.querySelectorAll(".gds-view")].map(
    (root) => {
      const canvas = root.querySelector("canvas");
      return {
        root,
        canvas,
        recording: recordings.get(canvas),
        readout: root.querySelector(".readout"),
      };
    },
  );
  return { window: dom.window, views };
}

// The calls recorded since `from`, and which index the next starts at.
function since(recording, from) {
  return recording.calls.slice(from);
}

// The drawing that the calls make, layer by layer: for each fill, its
// colour and the rectangles that its path holds, in device pixels.
function layersDrawn(calls) {
  const layers = [];
  let rectangles = [];
  let colour = null;
  for (const [name, ...args] of calls) {
    if (name === "beginPath") rectangles = [];
    if (name === "rect") rectangles.push(args);
    if (name === "fillStyle=") colour = args[0];
    if (name === "fill") layers.push({ colour, rectangles });
  }
  return layers;
}

function labelsDrawn(calls) {
  return calls
    .filter(([name]) => name === "fillText")
    .map(([, text, x, y]) => ({ text, x, y }));
}

function lineWidths(calls) {
  return calls.filter(([name]) => name === "lineWidth=").map(([, w]) => w);
}

// Waits for the view's next frame, where it redraws.
function frame(window) {
  return new Promise((resolve) => window.requestAnimationFrame(resolve));
}

// The layers' colours, as the layers' list shows them, by name.
function colours(view) {
  const colours = {};
  for (const label of view.root.querySelectorAll(".layers label")) {
    colours[label.textContent] =
      label.querySelector(".swatch").style.background;
  }
  return colours;
}

function rgb(hex) {
  const [r, g, b] = [1, 3, 5].map((k) => parseInt(hex.slice(k, k + 2), 16));
  return `rgb(${r}, ${g}, ${b})`;
}

// A fit of square.gds, 10 µm, on a 400 by 300 canvas with a margin of 10
// pixels: 28 pixels a µm, the square from x 60 to 340 and y 10 to 290, its
// edges on pixels' middles for outlines a pixel wide.
test("draws each shown layer's shapes in the layers' order where the fit puts them", () => {
  const { views } = load("square.html");
  const [view] = views;
  assert.equal(view.canvas.width, 400);
  assert.equal(view.canvas.height, 300);
  const drawn = layersDrawn(view.recording.calls);
  assert.deepEqual(
    drawn.map(({ rectangles }) => rectangles),
    [[[60.5, 10.5, 280, 280]], [[116.5, 178.5, 56, 56]]],
  );
  const listed = colours(view);
  assert.deepEqual(Object.keys(listed), ["1/0", "2/0", "3/0"]);
  assert.deepEqual(
    drawn.map(({ colour }) => rgb(colour)),
    [listed["1/0"], listed["2/0"]],
  );
  assert.deepEqual(labelsDrawn(view.recording.calls), [
    { text: "pin", x: 200.5, y: 150.5 },
  ]);
  assert.deepEqual(lineWidths(view.recording.calls), [1, 1]);
});

test("draws nothing of a hidden layer", async () => {
  const { window, views } = load("square.html");
  const [view] = views;
  const box = view.root.querySelectorAll(".layers input")[1];
  box.checked = false;
  box.dispatchEvent(new window.Event("change"));
  const from = view.recording.calls.length;
  await frame(window);
  const drawn = layersDrawn(since(view.recording, from));
  assert.deepEqual(
    drawn.map(({ rectangles }) => rectangles),
    [[[60.5, 10.5, 280, 280]]],
  );
});

test("draws at the screen's pixel density, outlines a pixel wide", () => {
  const { views } = load("square.html", 2);
  const [view] = views;
  assert.equal(view.canvas.width, 800);
  assert.equal(view.canvas.height, 600);
  // 56 device pixels a µm, the margin 20, the square 560 wide; a CSS
  // pixel's outline is two device pixels, its edges on pixels' edges.
  assert.deepEqual(layersDrawn(view.recording.calls)[0].rectangles, [
    [120, 20, 560, 560],
  ]);
  assert.deepEqual(lineWidths(view.recording.calls), [2, 2]);
});

test("zooms at the pointer, which stays on the layout's point under it", async () => {
  const { window, views } = load("square.html");
  const [view] = views;
  const move = (x, y) =>
    view.canvas.dispatchEvent(
      new window.MouseEvent("mousemove", { clientX: x, clientY: y }),
    );
  move(130, 220);
  // 70 pixels right of x 0 and 70 above y 0, at 28 a µm.
  assert.equal(view.readout.textContent, "x 2.500 µm, y 2.500 µm");

  const from = view.recording.calls.length;
  view.canvas.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 130,
      clientY: 220,
      deltaY: -100 * Math.log(2) * 5,
      cancelable: true,
    }),
  );
  await frame(window);
  move(130, 220);
  assert.equal(view.readout.textContent, "x 2.500 µm, y 2.500 µm");
  // Twice the scale: the inner square, 2 µm from (2, 2), now 112 pixels
  // wide, from 0.5 µm left of the pointer, and outlines still a pixel.
  const calls = since(view.recording, from);
  assert.deepEqual(layersDrawn(calls)[1].rectangles, [
    [102.5, 136.5, 112, 112],
  ]);
  assert.deepEqual(lineWidths(calls), [1, 1]);
});

test("pans by dragging, and a fit shows the whole layout again", async () => {
  const { window, views } = load("square.html");
  const [view] = views;
  const mouse = (type, x, y, target = view.canvas) =>
    target.dispatchEvent(
      new window.MouseEvent(type, { clientX: x, clientY: y, bubbles: true }),
    );
  mouse("mousedown", 100, 100);
  mouse("mousemove", 150, 80, window);
  mouse("mouseup", 150, 80, window);
  let from = view.recording.calls.length;
  await frame(window);
  assert.deepEqual(layersDrawn(since(view.recording, from))[0].rectangles, [
    [110.5, -9.5, 280, 280],
  ]);

  view.root.querySelector(".fit").click();
  from = view.recording.calls.length;
  await frame(window);
  assert.deepEqual(layersDrawn(since(view.recording, from))[0].rectangles, [
    [60.5, 10.5, 280, 280],
  ]);
});

test("two views in one page each draw their own and answer to their own", async () => {
  const { window, views } = load("two_views.html");
  assert.deepEqual(
    views.map((view) => view.root.id),
    ["first", "second"],
  );
  const [first, second] = views;
  assert.notEqual(first.recording, second.recording);
  // hierarchy.gds's five layers, and square.gds's three, each its own list.
  assert.equal(first.root.querySelectorAll(".layers li").length, 5);
  assert.equal(second.root.querySelectorAll(".layers li").length, 3);
  // The array places the leaf six times and the others twice: eight of its
  // rectangles, with the top's own on layer 2/0.
  const firstDrawn = layersDrawn(first.recording.calls);
  assert.equal(firstDrawn[0].rectangles.length, 8);
  assert.deepEqual(layersDrawn(second.recording.calls)[0].rectangles, [
    [60.5, 10.5, 280, 280],
  ]);

  // The leaf placed as it is, at (0, 1 µm): hierarchy.gds's extent, 22 by
  // 17 µm, fits 16.47 pixels a µm, its origin at (35.3, 273.5).
  assert.ok(
    firstDrawn[0].rectangles.some((r) => r.join() === "35.5,249.5,17,8"),
    `${firstDrawn[0].rectangles.join(" | ")}`,
  );

  // A zoom by two at (100, 80) on the second, off its centre.
  const firstCalls = first.recording.calls.length;
  const from = second.recording.calls.length;
  second.canvas.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 100,
      clientY: 80,
      deltaY: -Math.log(2) / 0.002,
    }),
  );
  second.canvas.dispatchEvent(
    new window.MouseEvent("mousemove", { clientX: 100, clientY: 80 }),
  );
  await frame(window);
  assert.equal(first.recording.calls.length, firstCalls);
  assert.equal(first.readout.textContent, "");
  // The square's corner, 40 pixels left of the pointer and 210 below it,
  // is now twice as far.
  assert.deepEqual(layersDrawn(since(second.recording, from))[0].rectangles, [
    [20.5, -59.5, 560, 560],
  ]);
  assert.equal(second.readout.textContent, "x 1.429 µm, y 7.500 µm");
  assert.equal(window.ledareGdsView, undefined);
});

// The winding number of the path that `calls` build, as the nonzero rule
// counts it, at the point (x, y): each rect() and each moveTo, lineTo and
// closePath subpath a polygon.
function windingAt(calls, x, y) {
  const polygons = [];
  let current = null;
  for (const [name, ...args] of calls) {
    if (name === "rect") {
      const [left, top, width, height] = args;
      polygons.push([
        [left, top],
        [left + width, top],
        [left + width, top + height],
        [left, top + height],
      ]);
    } else if (name === "moveTo") {
      current = [args];
      polygons.push(current);
    } else if (name === "lineTo") {
      current.push(args);
    }
  }
  let winding = 0;
  for (const polygon of polygons) {
    for (let k = 0; k < polygon.length; k++) {
      const [x0, y0] = polygon[k];
      const [x1, y1] = polygon[(k + 1) % polygon.length];
      const side = (x1 - x0) * (y - y0) - (x - x0) * (y1 - y0);
      if (y0 <= y && y1 > y && side > 0) winding += 1;
      if (y0 > y && y1 <= y && side < 0) winding -= 1;
    }
  }
  return winding;
}

// The calls that build the path of the layer filled `index`-th.
function layerPath(calls, index) {
  let start = 0;
  let filled = -1;
  for (let k = 0; k < calls.length; k++) {
    if (calls[k][0] === "beginPath") start = k;
    if (calls[k][0] === "fill" && ++filled === index)
      return calls.slice(start, k);
  }
  return [];
}

// transforms.html shows testdata/transforms.gds, 13 by 15 µm, fitted at
// 18.67 pixels a µm, its origin at (78.7, 290).
test("shapes of one layer that overlap fill where they overlap, whichever way they wind", () => {
  const { views } = load("transforms.html");
  const path = layerPath(views[0].recording.calls, 1);
  // The 4 µm square, and the triangle inside it, counterclockwise in the
  // layout, which the screen's flipped y turns the other way.
  assert.deepEqual(
    path.filter(([n]) => n === "rect").map(([, ...r]) => r),
    [[79.5, 215.5, 74, 75]],
  );
  // Every pixel centre inside the triangle is filled, inside both shapes.
  for (const [x, y] of [
    [116.5, 259.5],
    [105.5, 268.5],
    [127.5, 268.5],
    [116.5, 240.5],
  ]) {
    assert.notEqual(windingAt(path, x, y), 0, `(${x}, ${y})`);
  }
  // And one outside it, inside the square alone.
  assert.notEqual(windingAt(path, 85.5, 220.5), 0);
});

test("draws a reflected, magnified, turned array's members where they go", () => {
  const { views } = load("transforms.html");
  // The unit, 1 by 0.5 µm, reflected, twice its size and turned a quarter,
  // at (10, 10) µm: 1 µm across and 2 up, each 2 µm right and 3 µm up of
  // the last.
  const rectangles = layersDrawn(views[0].recording.calls)[0].rectangles;
  assert.deepEqual(
    rectangles.map((r) => r.join()).sort(),
    [
      [265.5, 10.5, 19, 37],
      [265.5, 66.5, 19, 37],
      [303.5, 10.5, 18, 37],
      [303.5, 66.5, 18, 37],
    ]
      .map((r) => r.join())
      .sort(),
  );
});

test("the readout reads the layout under the pointer as it drags", () => {
  const { window, views } = load("square.html");
  const [view] = views;
  const mouse = (type, x, y) =>
    view.canvas.dispatchEvent(
      new window.MouseEvent(type, { clientX: x, clientY: y, bubbles: true }),
    );
  mouse("mousedown", 130, 220);
  mouse("mousemove", 150, 230);
  // The layout moved with the pointer: the same point is under it.
  assert.equal(view.readout.textContent, "x 2.500 µm, y 2.500 µm");
  mouse("mouseup", 150, 230);
});

test("a change of the screen's pixel density sizes the canvas again", async () => {
  const densities = [];
  const { window, views } = load("square.html", 1, densities);
  assert.equal(views[0].canvas.width, 400);
  assert.equal(densities.length, 1);
  assert.equal(densities[0].query, "(resolution: 1dppx)");
  window.devicePixelRatio = 2;
  for (const listener of [...densities[0].listeners]) listener();
  assert.equal(views[0].canvas.width, 800);
  assert.equal(views[0].canvas.height, 600);
  // It watches the new density.
  assert.equal(densities.at(-1).query, "(resolution: 2dppx)");
  await frame(window);
  assert.deepEqual(layersDrawn(views[0].recording.calls).at(-2).rectangles, [
    [120, 20, 560, 560],
  ]);
});

test("draws through a chain of 6,500 placements", () => {
  const { views } = load("deep.html");
  assert.deepEqual(
    layersDrawn(views[0].recording.calls)[0].rectangles.length,
    1,
  );
});

test("draws an array of 56 million members, at a fit and zoomed in, in few calls", async () => {
  const { window, views } = load("array.html");
  const [view] = views;
  // Too small to tell apart at the fit: the whole array as one box.
  assert.equal(layersDrawn(view.recording.calls)[0].rectangles.length, 1);
  // Zoomed in by about 270 at the array's corner, at (60, 290): members 5
  // pixels across, 10 apart, and only those that the canvas shows.
  for (let k = 0; k < 4; k++) {
    view.canvas.dispatchEvent(
      new window.WheelEvent("wheel", {
        clientX: 61,
        clientY: 289,
        deltaY: -700,
      }),
    );
    await frame(window);
  }
  const from = view.recording.calls.length;
  view.canvas.dispatchEvent(
    new window.WheelEvent("wheel", { clientX: 61, clientY: 289, deltaY: -1 }),
  );
  await frame(window);
  const shown = layersDrawn(since(view.recording, from))[0].rectangles;
  assert.ok(shown.length > 500 && shown.length < 2000, `${shown.length}`);
  for (const [left, top, width, height] of shown) {
    assert.ok(
      left + width >= 0 && left <= 400 && top + height >= 0 && top <= 300,
    );
  }
});

test("a member whose stroke reaches the canvas's edge is drawn", async () => {
  const { window, views } = load("transforms.html");
  const [view] = views;
  // A zoom at (300, 85) that puts the first column's right edge, at 284,
  // a quarter pixel left of the canvas: its frame, snapped, paints the
  // first column of pixels.
  const from = view.recording.calls.length;
  view.canvas.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 300,
      clientY: 85,
      deltaY: -Math.log(300.25 / 16) / 0.002,
    }),
  );
  await frame(window);
  const rectangles = layersDrawn(since(view.recording, from))[0].rectangles;
  assert.ok(
    rectangles.some(([left, , width]) => left + width === 0.5),
    rectangles.map((r) => r.join()).join(" | "),
  );
});

test("an array of labels alone draws each label", () => {
  const { views } = load("labels.html");
  // Nine placements of a structure whose box is a point at every zoom.
  assert.deepEqual(
    labelsDrawn(views[0].recording.calls).map(({ text }) => text),
    Array(9).fill("p"),
  );
});
