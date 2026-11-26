// Tests of the unified layout viewer in Mask-only GDS mode (`gds_view`) under
// Node with no browser: pages that `gds_view` wrote, loaded in a document of
// jsdom's, whose script runs as a browser runs it, through its own entry point,
// and draws on a canvas whose 2D context records the calls made on it.
//
// square.html shows testdata/square.gds: a 10 µm square on layer 1/0, from
// (0, 0) to (10, 10), a 2 µm square on layer 2/0 from (2, 2) to (4, 4), and a
// label "pin" on layer 3/0 at (5, 5). two_views.html holds two fragments,
// "first" of testdata/hierarchy.gds and "second" of square.gds.
// square_lyp.html shows square.gds as testdata/square.lyp says: 1/0 "outer"
// in its two-dot stipple, four pixels by two, and a dashed frame; 2/0
// "inner" hidden, crossed, transparent, its frame two pixels wide; 3/0
// "pins" hollow; the first two in the group "squares".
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
// and each property set, with its value. A pattern that it makes holds its
// source's size, which the canvas would repeat, and records the transforms
// set on it. Its pixels, which getImageData reads, are each of one colour:
// #c08040 on a canvas in the page, `apart` on one apart, such as the one
// that a transparent layer draws on.
function recordingContext(canvas, apart) {
  const calls = [];
  const colour = canvas.parentElement ? [0xc0, 0x80, 0x40, 0xff] : apart;
  const state = {
    canvas,
    getImageData: (x, y, width, height) => {
      calls.push(["getImageData", x, y, width, height]);
      const data = new Uint8ClampedArray(width * height * 4);
      for (let k = 0; k < data.length; k += 4) data.set(colour, k);
      return { data, width, height };
    },
    createPattern: (source, repetition) => {
      const transforms = [];
      const pattern = {
        width: source.width,
        height: source.height,
        repetition,
        setTransform: (matrix) => transforms.push({ ...matrix }),
      };
      Object.defineProperty(pattern, "transforms", { value: transforms });
      calls.push(["createPattern", pattern]);
      return pattern;
    },
  };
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

// Waits for Alpine's microtask queue (startup and reactive DOM updates).
function tick(window) {
  return new Promise((resolve) => window.setTimeout(resolve, 0));
}

// The page `name`, loaded with its scripts run, every canvas's 2D context a
// recording one, at the screen's pixel density given.
// With `densities`, the window's media queries are recorded there, each
// query's listeners, which a test calls as a change of the screen's pixel
// density would. A canvas apart from the page reads as `apart`.
async function load(
  name,
  ratio = 1,
  densities = null,
  apart = [0x80, 0x40, 0xc0, 0xff],
  change = null,
) {
  let html = readFileSync(new URL(name, import.meta.url), "utf8");
  if (change) {
    const open = '<script type="application/json">';
    const start = html.indexOf(open) + open.length;
    const end = html.indexOf("</script>", start);
    const data = JSON.parse(html.slice(start, end));
    change(data.mask);
    html = html.slice(0, start) + JSON.stringify(data) + html.slice(end);
  }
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
          recordings.set(this, recordingContext(this, apart));
        }
        return recordings.get(this).context;
      };
    },
  });
  await tick(dom.window);
  const views = [...dom.window.document.querySelectorAll(".layout-view")].map(
    (root) => {
      const sr = root.shadowRoot || root;
      const canvas = sr.querySelector("canvas");
      return {
        root,
        sr,
        canvas,
        recording: recordings.get(canvas),
        readout: sr.querySelector(".readout"),
      };
    },
  );
  return { window: dom.window, views, recordings };
}

// The recording of the canvas that a transparent layer of `view` draws on
// apart, of the view's size and in no page.
function scratchRecording(recordings, view) {
  for (const [canvas, recording] of recordings) {
    if (
      canvas !== view.canvas &&
      !canvas.parentElement &&
      canvas.width === view.canvas.width
    ) {
      return recording;
    }
  }
  return null;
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

// A frame a pixel wide, as the script strokes it: a hair wider.
const HAIR = 1 + 1 / 1024;

function lineWidths(calls) {
  return calls.filter(([name]) => name === "lineWidth=").map(([, w]) => w);
}

// Waits for the view's next frame, where it redraws.
function frame(window) {
  return new Promise((resolve) => window.requestAnimationFrame(resolve));
}

// The layers' colours, as the layers' list swatches show them, by name.
function colours(view) {
  const colours = {};
  for (const label of view.sr.querySelectorAll(".panel label")) {
    const pattern = label.querySelector(".swatch .pattern");
    const filled = pattern.querySelector('[fill]:not([fill="none"])');
    const stroked = pattern.querySelector("[stroke]");
    colours[label.textContent] =
      (filled && filled.getAttribute("fill")) ||
      (stroked && stroked.getAttribute("stroke"));
  }
  return colours;
}

// A fit of square.gds, 10 µm, on a 400 by 300 canvas with a margin of 10
// pixels: 28 pixels a µm, the square from x 60 to 340 and y 10 to 290,
// each edge a row up, as KLayout draws it, and on its line's middle, for a
// frame a pixel wide.
test("draws each shown layer's shapes in the layers' order where the fit puts them", async () => {
  const { views } = await load("square.html");
  const [view] = views;
  assert.equal(view.canvas.width, 400);
  assert.equal(view.canvas.height, 300);
  const drawn = layersDrawn(view.recording.calls);
  assert.deepEqual(
    drawn.map(({ rectangles }) => rectangles),
    [[[60.5, 9.5, 280, 280]], [[116.5, 177.5, 56, 56]]],
  );
  const listed = colours(view);
  assert.deepEqual(Object.keys(listed), ["1/0", "2/0", "3/0"]);
  assert.deepEqual(
    drawn.map(({ colour }) => colour),
    [listed["1/0"], listed["2/0"]],
  );
  assert.deepEqual(labelsDrawn(view.recording.calls), [
    { text: "pin", x: 200.5, y: 149.5 },
  ]);
  // A pixel, and a hair more, so that the canvas draws its corners whole.
  assert.deepEqual(lineWidths(view.recording.calls), [HAIR, HAIR]);
});

test("draws nothing of a hidden layer", async () => {
  const { window, views } = await load("square.html");
  const [view] = views;
  const box = view.sr.querySelectorAll(".panel input")[1];
  box.checked = false;
  box.dispatchEvent(new window.Event("change"));
  const from = view.recording.calls.length;
  await frame(window);
  const drawn = layersDrawn(since(view.recording, from));
  assert.deepEqual(
    drawn.map(({ rectangles }) => rectangles),
    [[[60.5, 9.5, 280, 280]]],
  );
});

test("draws at the screen's pixel density, outlines a pixel wide", async () => {
  const { views } = await load("square.html", 2);
  const [view] = views;
  assert.equal(view.canvas.width, 800);
  assert.equal(view.canvas.height, 600);
  // 56 device pixels a µm, the margin 20, the square 560 wide; a CSS
  // pixel's outline is two device pixels.
  assert.deepEqual(layersDrawn(view.recording.calls)[0].rectangles, [
    [121, 20, 560, 560],
  ]);
  assert.deepEqual(lineWidths(view.recording.calls), [2, 2]);
});

test("zooms at the pointer, which stays on the layout's point under it", async () => {
  const { window, views } = await load("square.html");
  const [view] = views;
  const move = (x, y) =>
    view.canvas.dispatchEvent(
      new window.MouseEvent("mousemove", { clientX: x, clientY: y }),
    );
  move(130, 220);
  // 70 pixels right of x 0 and 70 above y 0, at 28 a µm.
  assert.equal(view.readout.textContent, "2.500, 2.500 µm");

  const from = view.recording.calls.length;
  view.canvas.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 130,
      clientY: 220,
      deltaY: -Math.log(2) / 0.005,
      ctrlKey: true,
      cancelable: true,
    }),
  );
  await frame(window);
  move(130, 220);
  assert.equal(view.readout.textContent, "2.500, 2.500 µm");
  // Twice the scale: the inner square, 2 µm from (2, 2), now 112 pixels
  // wide, from 0.5 µm left of the pointer, and outlines still a pixel.
  const calls = since(view.recording, from);
  assert.deepEqual(layersDrawn(calls)[1].rectangles, [
    [102.5, 135.5, 112, 112],
  ]);
  assert.deepEqual(lineWidths(calls), [HAIR, HAIR]);
});

test("native scroll overlay is inert at fit, overflows only axes larger than the viewport, and never hijacks plain wheel", async () => {
  const { window, views } = await load("square.html");
  const [view] = views;
  const scroller = view.sr.querySelector(".scroller");
  const spacer = view.sr.querySelector(".spacer");

  // While fitted, the spacer is collapsed (0x0) and plain wheel is unconsumed.
  assert.equal(spacer.style.width, "0px");
  assert.equal(spacer.style.height, "0px");
  const passThrough = new window.WheelEvent("wheel", {
    deltaX: 10,
    deltaY: 40,
    cancelable: true,
  });
  scroller.dispatchEvent(passThrough);
  assert.equal(passThrough.defaultPrevented, false);

  // One + click (1.35x) overflows vertically (378 > 280) while still fitting
  // horizontally (378 <= 380): only vertical scroll range opens up.
  view.sr.querySelector(".zoom-in").click();
  await frame(window);
  assert.equal(spacer.style.width, "1px");
  assert.equal(spacer.style.height, "398px");

  // A second + click (1.8225x) overflows both axes; plain wheel still stays
  // unconsumed so the browser's native scroll engine handles inertia and
  // scroll chaining, while scroll events pan the canvas.
  view.sr.querySelector(".zoom-in").click();
  await frame(window);
  assert.ok(parseFloat(spacer.style.width) > WIDTH);
  assert.ok(parseFloat(spacer.style.height) > HEIGHT);
  const plainWheel = new window.WheelEvent("wheel", {
    deltaX: 20,
    deltaY: -15,
    cancelable: true,
  });
  scroller.dispatchEvent(plainWheel);
  assert.equal(plainWheel.defaultPrevented, false);

  const before = layersDrawn(view.recording.calls).at(-2).rectangles[0];
  const from = view.recording.calls.length;
  scroller.scrollLeft += 20;
  scroller.scrollTop -= 15;
  scroller.dispatchEvent(new window.Event("scroll"));
  await frame(window);
  const after = layersDrawn(since(view.recording, from))[0].rectangles[0];
  assert.equal(Math.round(after[0] - before[0]), -20);
  assert.equal(Math.round(after[1] - before[1]), 15);
  assert.equal(after[2], before[2]);

  // Zoom out twice returns cleanly to Fit, collapses the spacer, and disables
  // zoom-out again.
  view.sr.querySelector(".zoom-out").click();
  await frame(window);
  const outFrom = view.recording.calls.length;
  view.sr.querySelector(".zoom-out").click();
  await frame(window);
  assert.deepEqual(layersDrawn(since(view.recording, outFrom))[0].rectangles, [
    [60.5, 9.5, 280, 280],
  ]);
  assert.equal(spacer.style.width, "0px");
  assert.equal(spacer.style.height, "0px");
  assert.equal(view.sr.querySelector(".zoom-out").disabled, true);
});

test("cannot zoom out past fit via pinch or zoom-out button", async () => {
  const { window, views } = await load("square.html");
  const [view] = views;
  const zoomOut = view.sr.querySelector(".zoom-out");
  assert.equal(zoomOut.disabled, true);

  // Pinching out at Fit does not shrink the layout.
  const atFitFrom = view.recording.calls.length;
  view.canvas.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 200,
      clientY: 150,
      deltaY: 400,
      ctrlKey: true,
      cancelable: true,
    }),
  );
  await frame(window);
  assert.equal(since(view.recording, atFitFrom).length, 0);

  // Zoom in off-center, then pinch out far past fit: clamps at exact fit and
  // re-enables host page scroll pass-through.
  view.canvas.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 300,
      clientY: 80,
      deltaY: -Math.log(3) / 0.005,
      ctrlKey: true,
      cancelable: true,
    }),
  );
  await frame(window);
  assert.equal(zoomOut.disabled, false);

  const from = view.recording.calls.length;
  view.canvas.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 300,
      clientY: 80,
      deltaY: 1000,
      ctrlKey: true,
      cancelable: true,
    }),
  );
  await frame(window);
  assert.deepEqual(layersDrawn(since(view.recording, from))[0].rectangles, [
    [60.5, 9.5, 280, 280],
  ]);
  assert.equal(zoomOut.disabled, true);
  const passThrough = new window.WheelEvent("wheel", {
    deltaY: 40,
    cancelable: true,
  });
  view.canvas.dispatchEvent(passThrough);
  assert.equal(passThrough.defaultPrevented, false);
});

test("pans by dragging when zoomed in, and a fit shows the whole layout again", async () => {
  const { window, views } = await load("square.html");
  const [view] = views;
  const mouse = (type, x, y, target = view.canvas) =>
    target.dispatchEvent(
      new window.MouseEvent(type, { clientX: x, clientY: y, bubbles: true }),
    );
  // While fitted, dragging does not push the layout outside its bounds.
  let from = view.recording.calls.length;
  mouse("mousedown", 100, 100);
  mouse("mousemove", 150, 80, window);
  mouse("mouseup", 150, 80, window);
  await frame(window);
  assert.equal(since(view.recording, from).length, 0);

  // Zoom in 2x at the centre (560x560 layout at [-80, -130]), then drag.
  view.canvas.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 200,
      clientY: 150,
      deltaY: -Math.log(2) / 0.005,
      ctrlKey: true,
      cancelable: true,
    }),
  );
  await frame(window);
  from = view.recording.calls.length;
  mouse("mousedown", 100, 100);
  mouse("mousemove", 150, 80, window);
  mouse("mouseup", 150, 80, window);
  await frame(window);
  assert.deepEqual(layersDrawn(since(view.recording, from))[0].rectangles, [
    [-29.5, -150.5, 560, 560],
  ]);

  view.sr.querySelector(".fit").click();
  from = view.recording.calls.length;
  await frame(window);
  assert.deepEqual(layersDrawn(since(view.recording, from))[0].rectangles, [
    [60.5, 9.5, 280, 280],
  ]);
});

test("scrolling and dragging stay strictly within the design's margins and keep scroll state synced", async () => {
  const { window, views } = await load("square.html");
  const [view] = views;
  const scroller = view.sr.querySelector(".scroller");
  const spacer = view.sr.querySelector(".spacer");

  // Zoom in 2x at the centre (400x300 canvas, 560x560 layout, 10px margin):
  // scroll ranges are 180px horizontally and 280px vertically, centred at (90, 140).
  view.canvas.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 200,
      clientY: 150,
      deltaY: -Math.log(2) / 0.005,
      ctrlKey: true,
      cancelable: true,
    }),
  );
  await frame(window);
  assert.equal(spacer.style.width, "580px");
  assert.equal(spacer.style.height, "580px");
  assert.equal(scroller.scrollLeft, 90);
  assert.equal(scroller.scrollTop, 140);

  // Scroll to the bottom-right limit (180, 280): right edge at 390, bottom at 290.
  let from = view.recording.calls.length;
  scroller.scrollLeft = 180;
  scroller.scrollTop = 280;
  scroller.dispatchEvent(new window.Event("scroll"));
  await frame(window);
  assert.deepEqual(layersDrawn(since(view.recording, from))[0].rectangles, [
    [-169.5, -270.5, 560, 560],
  ]);

  // Rubber-band overscroll past the limit stays clamped without redrawing.
  from = view.recording.calls.length;
  scroller.scrollLeft = 220;
  scroller.scrollTop = 320;
  scroller.dispatchEvent(new window.Event("scroll"));
  await frame(window);
  assert.equal(since(view.recording, from).length, 0);

  // Scroll to the top-left limit (0, 0): left edge at 10, top at 10.
  from = view.recording.calls.length;
  scroller.scrollLeft = 0;
  scroller.scrollTop = 0;
  scroller.dispatchEvent(new window.Event("scroll"));
  await frame(window);
  assert.deepEqual(layersDrawn(since(view.recording, from))[0].rectangles, [
    [10.5, 9.5, 560, 560],
  ]);

  // Dragging moves within bounds and updates scroller.scrollLeft/scrollTop.
  const mouse = (type, x, y, target = scroller) =>
    target.dispatchEvent(
      new window.MouseEvent(type, { clientX: x, clientY: y, bubbles: true }),
    );
  from = view.recording.calls.length;
  mouse("mousedown", 100, 100);
  mouse("mousemove", 500, 500, window);
  mouse("mouseup", 500, 500, window);
  await frame(window);
  assert.equal(since(view.recording, from).length, 0);

  from = view.recording.calls.length;
  mouse("mousedown", 200, 200);
  mouse("mousemove", 160, 170, window);
  mouse("mouseup", 160, 170, window);
  await frame(window);
  assert.deepEqual(layersDrawn(since(view.recording, from))[0].rectangles, [
    [-29.5, -20.5, 560, 560],
  ]);
  assert.equal(scroller.scrollLeft, 40);
  assert.equal(scroller.scrollTop, 30);
});

test("two views in one page each draw their own and answer to their own", async () => {
  const { window, views } = await load("two_views.html");
  assert.deepEqual(
    views.map((view) => view.root.id),
    ["first", "second"],
  );
  const [first, second] = views;
  assert.notEqual(first.recording, second.recording);
  // hierarchy.gds's five layers, and square.gds's three, each its own list.
  assert.equal(first.sr.querySelectorAll(".panel li").length, 5);
  assert.equal(second.sr.querySelectorAll(".panel li").length, 3);
  // The array places the leaf six times and the others twice: eight of its
  // rectangles, with the top's own on layer 2/0.
  const firstDrawn = layersDrawn(first.recording.calls);
  assert.equal(firstDrawn[0].rectangles.length, 8);
  assert.deepEqual(layersDrawn(second.recording.calls)[0].rectangles, [
    [60.5, 9.5, 280, 280],
  ]);

  // The leaf placed as it is, at (0, 1 µm): hierarchy.gds's extent, 22 by
  // 17 µm, fits 16.47 pixels a µm, its origin at (35.3, 273.5).
  assert.ok(
    firstDrawn[0].rectangles.some((r) => r.join() === "35.5,248.5,17,8"),
    `${firstDrawn[0].rectangles.join(" | ")}`,
  );

  // A zoom by two at (140, 80) on the second, off its centre.
  const firstCalls = first.recording.calls.length;
  const from = second.recording.calls.length;
  second.canvas.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 140,
      clientY: 80,
      deltaY: -Math.log(2) / 0.005,
      ctrlKey: true,
    }),
  );
  second.canvas.dispatchEvent(
    new window.MouseEvent("mousemove", { clientX: 140, clientY: 80 }),
  );
  await frame(window);
  assert.equal(first.recording.calls.length, firstCalls);
  assert.equal(first.readout.textContent, "22.00 × 17.00 µm");
  // The square's corner, 80 pixels left of the pointer and 210 below it,
  // is now twice as far.
  assert.deepEqual(layersDrawn(since(second.recording, from))[0].rectangles, [
    [-19.5, -60.5, 560, 560],
  ]);
  assert.equal(second.readout.textContent, "2.857, 7.500 µm");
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
test("shapes of one layer that overlap fill where they overlap, whichever way they wind", async () => {
  const { views } = await load("transforms.html");
  const path = layerPath(views[0].recording.calls, 1);
  // The 4 µm square, and the triangle inside it, counterclockwise in the
  // layout, which the screen's flipped y turns the other way.
  assert.deepEqual(
    path.filter(([n]) => n === "rect").map(([, ...r]) => r),
    [[79.5, 214.5, 74, 75]],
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

test("draws a reflected, magnified, turned array's members where they go", async () => {
  const { views } = await load("transforms.html");
  // The unit, 1 by 0.5 µm, reflected, twice its size and turned a quarter,
  // at (10, 10) µm: 1 µm across and 2 up, each 2 µm right and 3 µm up of
  // the last.
  const rectangles = layersDrawn(views[0].recording.calls)[0].rectangles;
  assert.deepEqual(
    rectangles.map((r) => r.join()).sort(),
    [
      [265.5, 9.5, 19, 37],
      [265.5, 65.5, 19, 37],
      [303.5, 9.5, 18, 37],
      [303.5, 65.5, 18, 37],
    ]
      .map((r) => r.join())
      .sort(),
  );
});

test("the readout reads the layout under the pointer as it drags", async () => {
  const { window, views } = await load("square.html");
  const [view] = views;
  // Zoom in 2x at the centre so dragging pans within the design's bounds.
  view.canvas.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 200,
      clientY: 150,
      deltaY: -Math.log(2) / 0.005,
      ctrlKey: true,
    }),
  );
  await frame(window);
  const mouse = (type, x, y) =>
    view.canvas.dispatchEvent(
      new window.MouseEvent(type, { clientX: x, clientY: y, bubbles: true }),
    );
  mouse("mousedown", 130, 220);
  mouse("mousemove", 150, 230);
  // The layout moved with the pointer: the same point is under it.
  assert.equal(view.readout.textContent, "3.750, 3.750 µm");
  mouse("mouseup", 150, 230);
});

test("a change of the screen's pixel density sizes the canvas again", async () => {
  const densities = [];
  const { window, views } = await load("square.html", 1, densities);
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
    [121, 20, 560, 560],
  ]);
});

test("draws through a chain of 6,500 placements", async () => {
  const { views } = await load("deep.html");
  assert.deepEqual(
    layersDrawn(views[0].recording.calls)[0].rectangles.length,
    1,
  );
});

test("draws an array of 56 million members, at a fit and zoomed in, in few calls", async () => {
  const { window, views } = await load("array.html");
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
        deltaY: -280,
        ctrlKey: true,
      }),
    );
    await frame(window);
  }
  const from = view.recording.calls.length;
  view.canvas.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 61,
      clientY: 289,
      deltaY: -1,
      ctrlKey: true,
    }),
  );
  await frame(window);
  const shown = layersDrawn(since(view.recording, from))[0].rectangles;
  assert.ok(shown.length > 500 && shown.length < 2000, `${shown.length}`);
  // Each on the canvas, or within its frame's reach of it, its width, a
  // pixel, and a pixel.
  for (const [left, top, width, height] of shown) {
    assert.ok(
      left + width >= -2 && left <= 402 && top + height >= -2 && top <= 302,
      `${[left, top, width, height]}`,
    );
  }
});

test("a member whose stroke reaches the canvas's edge is drawn", async () => {
  const { window, views } = await load("transforms.html");
  const [view] = views;
  // A zoom at (300, 85) that puts the first column's right edge, at 284,
  // a quarter pixel left of the canvas: its frame, snapped, paints the
  // first column of pixels.
  const from = view.recording.calls.length;
  view.canvas.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 300,
      clientY: 85,
      deltaY: -Math.log(300.25 / 16) / 0.005,
      ctrlKey: true,
    }),
  );
  await frame(window);
  const rectangles = layersDrawn(since(view.recording, from))[0].rectangles;
  assert.ok(
    rectangles.some(([left, , width]) => left + width === 0.5),
    rectangles.map((r) => r.join()).join(" | "),
  );
});

test("an array of labels alone draws each label", async () => {
  const { views } = await load("labels.html");
  // Nine placements of a structure whose box is a point at every zoom.
  assert.deepEqual(
    labelsDrawn(views[0].recording.calls).map(({ text }) => text),
    Array(9).fill("p"),
  );
});

// The fills' styles, in their order.
function fillStyles(calls) {
  return calls.filter(([name]) => name === "fillStyle=").map(([, v]) => v);
}

test("fills a layer by its .lyp stipple, the same on screen at every zoom", async () => {
  const { window, views } = await load("square_lyp.html");
  const [view] = views;
  const patterns = view.recording.calls.filter(([n]) => n === "createPattern");
  assert.deepEqual(
    patterns.map(([, { width, height, repetition }]) => ({
      width,
      height,
      repetition,
    })),
    [
      { width: 4, height: 2, repetition: "repeat" },
      { width: 8, height: 8, repetition: "repeat" },
    ],
  );
  const [[, pattern]] = patterns;
  assert.ok(fillStyles(view.recording.calls).includes(pattern));
  // The outer square's dashed frame, "**.." a pixel wide; and the second
  // entry's dotted one, "*." two pixels wide, each dot and gap as wide as
  // the frame, as KLayout draws it: each a rectangle of the line's width,
  // two pixels long at most, a whole period of four pixels from the
  // canvas's left along a row, so that a dash starts at a multiple of four
  // or is cut short by the frame's corner.
  for (const width of [1, 2]) {
    const runs = view.recording.calls
      .filter(([n, , , w, h]) => n === "fillRect" && h === width && w <= 2)
      .map(([, x, , w]) => [x, w]);
    assert.ok(runs.length > 100, `${width}: ${runs.length}`);
    for (const [x, w] of runs) {
      assert.ok((x % 4) + w <= 2, `${width}: ${x}, ${w}`);
    }
  }

  const from = view.recording.calls.length;
  view.canvas.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 200,
      clientY: 150,
      deltaY: -160,
      ctrlKey: true,
    }),
  );
  await frame(window);
  const calls = since(view.recording, from);
  // The same pattern, made once, so the same size on the screen.
  assert.equal(calls.filter(([n]) => n === "createPattern").length, 0);
  assert.ok(fillStyles(calls).includes(pattern));
  // While the square grew.
  const [before] = layersDrawn(view.recording.calls.slice(0, from))[0]
    .rectangles;
  const [after] = layersDrawn(calls)[0].rectangles;
  assert.ok(after[2] > before[2] * 2, `${after} from ${before}`);
});

test("a dashed frame zoomed in draws the dashes that the canvas shows alone", async () => {
  const { window, views } = await load("square_lyp.html");
  const [view] = views;
  // A zoom by about 1,100 at the square's corner, (60, 290): its edges
  // 300,000 pixels long, 75,000 dashes each, but the canvas's own, a
  // hundred at most a row, as many a column.
  view.canvas.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 60,
      clientY: 290,
      deltaY: -1400,
      ctrlKey: true,
    }),
  );
  const from = view.recording.calls.length;
  await frame(window);
  const runs = since(view.recording, from).filter(
    ([n, , , w, h]) => n === "fillRect" && (w <= 2 || h <= 2),
  );
  assert.ok(runs.length > 50 && runs.length < 500, `${runs.length}`);
});

test("a stipple's bit is a CSS pixel at the screen's pixel density", async () => {
  const { views } = await load("square_lyp.html", 2);
  const [[, pattern]] = views[0].recording.calls.filter(
    ([n]) => n === "createPattern",
  );
  // A bit to a pixel of its source, scaled to the density.
  assert.deepEqual([pattern.width, pattern.height], [4, 2]);
  const { a, d } = pattern.transforms.at(-1);
  assert.deepEqual([a, d], [2, 2]);
});

test("a stipple keeps its size at a fractional pixel density", async () => {
  const { views } = await load("square_lyp.html", 1.25);
  const [[, pattern]] = views[0].recording.calls.filter(
    ([n]) => n === "createPattern",
  );
  // Four CSS pixels a period, five device pixels, its phase at the origin,
  // which the fit puts at (75, 362.5), and down a CSS pixel for "outer"'s
  // place in the .lyp, after its group's: 0 and 364.25 modulo 2.5.
  assert.deepEqual(pattern.transforms.at(-1), {
    a: 1.25,
    b: 0,
    c: 0,
    d: 1.25,
    e: 0,
    f: 1.75,
  });
});

test("a layer that the .lyp hides isn't drawn until it is shown, and ORs with what is under it", async () => {
  const { window, views, recordings } = await load("square_lyp.html");
  const [view] = views;
  // 1/0 twice: "outer", its frame a pixel wide, and "outer again", two.
  const drawn = layersDrawn(view.recording.calls);
  assert.deepEqual(
    drawn.map(({ rectangles }) => rectangles),
    [[[60, 9, 281, 281]], [[60, 9, 281, 281]]],
  );
  const boxes = view.sr.querySelectorAll(".panel input");
  assert.deepEqual(
    [...boxes].map((box) => box.checked),
    [true, false, true, true],
  );
  boxes[1].checked = true;
  boxes[1].dispatchEvent(new window.Event("change"));
  const from = view.recording.calls.length;
  await frame(window);
  // Transparent: drawn apart, its frame two pixels wide, on its line's
  // middle, a pixel past its edges, (116, 177) to (172, 233), crossed corner
  // to corner.
  const scratch = scratchRecording(recordings, view);
  const calls = scratch.calls;
  assert.deepEqual(layersDrawn(calls).at(-1).rectangles, [[117, 178, 56, 56]]);
  assert.ok(lineWidthsOf(calls).includes(2));
  assert.deepEqual(
    calls.filter(([n]) => n === "moveTo" || n === "lineTo").slice(-4),
    [
      ["moveTo", 117, 178],
      ["lineTo", 173, 234],
      ["moveTo", 173, 178],
      ["lineTo", 117, 234],
    ],
  );
  // Then ORed into the view, each channel: #8040c0 over #c08040 is #c0c0c0,
  // as KLayout draws it; within what it drew alone, its square, (116, 177)
  // to (173, 234), widened by its frame's reach, 3.
  const box = [113, 174, 63, 63];
  assert.deepEqual(
    calls
      .filter(([n]) => n === "clearRect")
      .at(-1)
      .slice(1),
    box,
  );
  assert.deepEqual(
    calls
      .filter(([n]) => n === "getImageData")
      .at(-1)
      .slice(1),
    box,
  );
  const viewCalls = since(view.recording, from);
  assert.deepEqual(
    viewCalls.filter(([n]) => n === "getImageData").map(([, ...b]) => b),
    [box],
  );
  const [, image, x, y] = viewCalls.find(([n]) => n === "putImageData");
  assert.deepEqual([x, y], [113, 174]);
  assert.equal(image.data.length, 63 * 63 * 4);
  assert.deepEqual([...image.data.slice(0, 4)], [0xc0, 0xc0, 0xc0, 0xff]);
  assert.ok(
    !since(view.recording, from).some(
      ([n, v]) => n === "globalCompositeOperation=" && v === "multiply",
    ),
  );
});

test("a turned rectangle of a crossed layer is crossed through its corners", async () => {
  const { window, views, recordings } = await load("turned_lyp.html");
  const [view] = views;
  // turned.gds's one layer, 2/0, "inner", hidden, crossed, transparent.
  const [box] = view.sr.querySelectorAll(".panel input");
  box.checked = true;
  box.dispatchEvent(new window.Event("change"));
  await frame(window);
  const calls = scratchRecording(recordings, view).calls;
  const path = calls.slice(calls.findLastIndex(([n]) => n === "beginPath"));
  // The rectangle, turned, as a polygon of four corners; then its two
  // diagonals, each between opposite corners.
  const moves = path.filter(([n]) => n === "moveTo").map(([, ...p]) => p);
  const lines = path.filter(([n]) => n === "lineTo").map(([, ...p]) => p);
  assert.equal(moves.length, 3);
  assert.equal(lines.length, 5);
  const corners = [moves[0], ...lines.slice(0, 3)];
  const key = ([x, y]) => `${x},${y}`;
  const diagonals = [
    [moves[1], lines[3]],
    [moves[2], lines[4]],
  ];
  for (const [from, to] of diagonals) {
    assert.ok(
      corners.some((c) => key(c) === key(from)),
      key(from),
    );
    assert.ok(
      corners.some((c) => key(c) === key(to)),
      key(to),
    );
    assert.notEqual(key(from), key(to));
  }
});

function lineWidthsOf(calls) {
  return calls.filter(([n]) => n === "lineWidth=").map(([, w]) => w);
}

test("the list shows the .lyp's names under its groups", async () => {
  const { views } = await load("square_lyp.html");
  const items = [...views[0].sr.querySelectorAll(".panel li")].map((item) => [
    item.className,
    item.textContent,
  ]);
  assert.deepEqual(items, [
    ["layer-group", "squares"],
    ["layer-member", "outer"],
    ["layer-member", "inner"],
    ["", "pins 3/0"],
    ["", "outer again"],
  ]);
  // The label of the hollow layer, in its frame colour.
  assert.deepEqual(labelsDrawn(views[0].recording.calls), [
    { text: "pin", x: 200.5, y: 149.5 },
  ]);
});

test("layer swatches render stipple, xfill, frame and hidden state, and sidebar collapses to compact bar on narrow views", async () => {
  const { window, views } = await load("square_lyp.html");
  const [view] = views;
  const labels = [...view.sr.querySelectorAll(".panel label")];
  // outer (visible, stipple + dashed frame), inner (hidden, crossed + 2px frame),
  // pins (visible, hollow), outer again (visible, stipple + dotted frame).
  assert.deepEqual(
    labels.map((label) => label.classList.contains("hidden")),
    [false, true, false, false],
  );
  // outer has a stipple path and a dashed frame rect (width 1 -> "2 2").
  const outerSvg = labels[0].querySelector(".swatch svg");
  assert.ok(outerSvg.querySelector(".pattern path"));
  const outerFrame = outerSvg.querySelector(".pattern rect[stroke-dasharray]");
  assert.equal(outerFrame.getAttribute("stroke-width"), "1");
  assert.equal(outerFrame.getAttribute("stroke-dasharray"), "2 2");
  // inner has xfill diagonals matching the displayed 2px frame width; toggling
  // it clears the hidden class.
  const innerSvg = labels[1].querySelector(".swatch svg");
  const innerLines = [...innerSvg.querySelectorAll(".pattern line")];
  assert.equal(innerLines.length, 2);
  for (const line of innerLines) {
    assert.equal(line.getAttribute("stroke-width"), "2");
    assert.equal(line.getAttribute("stroke-dasharray"), null);
  }
  const innerBox = labels[1].querySelector("input");
  innerBox.checked = true;
  innerBox.dispatchEvent(new window.Event("change"));
  await tick(window);
  assert.equal(labels[1].classList.contains("hidden"), false);
  // pins is hollow (no stipple path, frame only).
  const pinsSvg = labels[2].querySelector(".swatch svg");
  assert.equal(pinsSvg.querySelector(".pattern path"), null);
  assert.ok(pinsSvg.querySelector(".pattern rect[fill='none']"));
  // outer again has width 2 and dash "*." -> scaled by width 2 to "2 2".
  const outerAgainFrame = labels[3].querySelector(
    ".swatch svg .pattern rect[stroke-dasharray]",
  );
  assert.equal(outerAgainFrame.getAttribute("stroke-width"), "2");
  assert.equal(outerAgainFrame.getAttribute("stroke-dasharray"), "2 2");
  // Swatch elements carry no redundant inline background/border styles.
  assert.equal(labels[0].querySelector(".swatch").style.background, "");
  assert.equal(labels[0].querySelector(".swatch").style.borderColor, "");

  // Responsive sidebar: compact horizontal bar below 860px with instant
  // hover swatch tooltip, expanded right sidebar at 860px and above.
  const tip = view.sr.querySelector(".swatch-tip");
  let width = 728;
  Object.defineProperty(view.root, "clientWidth", {
    get: () => width,
    configurable: true,
  });
  window.dispatchEvent(new window.Event("resize"));
  await frame(window);
  assert.equal(view.root.classList.contains("compact"), true);
  labels[0].dispatchEvent(new window.MouseEvent("mouseenter"));
  await tick(window);
  assert.equal(tip.classList.contains("visible"), true);
  assert.equal(tip.textContent, "outer");
  labels[0].dispatchEvent(new window.MouseEvent("mouseleave"));
  await tick(window);
  assert.equal(tip.classList.contains("visible"), false);

  width = 1000;
  window.dispatchEvent(new window.Event("resize"));
  await frame(window);
  assert.equal(view.root.classList.contains("compact"), false);
});

test("swatch xfill uses the frame width and dash style, and omits diagonals when width is 0", async () => {
  const { views } = await load(
    "square_lyp.html",
    1,
    null,
    undefined,
    (data) => {
      // Layer 0: xfill with width 2 and "*." dash -> diagonals dashed "2 2".
      data.layers[0][7] = 2;
      data.layers[0][8] = "*.";
      data.layers[0][10] = 1;
      // Layer 1: xfill with width 0 -> no frame rect and no xfill diagonals.
      data.layers[1][7] = 0;
      data.layers[1][10] = 1;
    },
  );
  const [view] = views;
  const labels = [...view.sr.querySelectorAll(".panel label")];

  const dashedXfill = labels[0].querySelector(".swatch svg .pattern");
  const lines = [...dashedXfill.querySelectorAll("line")];
  assert.equal(lines.length, 2);
  for (const line of lines) {
    assert.equal(line.getAttribute("stroke-width"), "2");
    assert.equal(line.getAttribute("stroke-dasharray"), "2 2");
  }
  const frameRect = dashedXfill.querySelector('rect[fill="none"]');
  assert.equal(frameRect.getAttribute("stroke-width"), "2");
  assert.equal(frameRect.getAttribute("stroke-dasharray"), "2 2");

  const zeroWidth = labels[1].querySelector(".swatch svg .pattern");
  assert.equal(zeroWidth.querySelectorAll("line").length, 0);
  assert.equal(zeroWidth.querySelector('rect[fill="none"]'), null);
});

test("hovering a visible layer dims the rest gently and draws it on top, while hovering a hidden layer does not dim", async () => {
  const { window, views } = await load("square.html");
  const [view] = views;
  const labels = [...view.sr.querySelectorAll(".panel label")];

  // Hover layer 0 (1/0, outer 10 µm square): layer 1 (2/0) draws first, then
  // the gentle dimming veil, then layer 0 draws on top at full brightness.
  let from = view.recording.calls.length;
  labels[0].dispatchEvent(new window.MouseEvent("mouseenter"));
  await frame(window);
  let calls = since(view.recording, from);
  const veil = calls.findIndex(
    ([name, value]) => name === "globalAlpha=" && value === 0.48,
  );
  assert.ok(veil > 0, "dimming veil drawn over non-hovered layers");
  const beforeVeil = layersDrawn(calls.slice(0, veil));
  const afterVeil = layersDrawn(calls.slice(veil));
  assert.deepEqual(
    beforeVeil.map(({ rectangles }) => rectangles),
    [[[116.5, 177.5, 56, 56]]],
  );
  assert.deepEqual(
    afterVeil.map(({ rectangles }) => rectangles),
    [[[60.5, 9.5, 280, 280]]],
  );

  // Hover layer 2 (3/0, label "pin"): shapes dim before veil, label draws on top.
  from = view.recording.calls.length;
  labels[0].dispatchEvent(new window.MouseEvent("mouseleave"));
  labels[2].dispatchEvent(new window.MouseEvent("mouseenter"));
  await frame(window);
  calls = since(view.recording, from);
  const labelVeil = calls.findIndex(
    ([name, value]) => name === "globalAlpha=" && value === 0.48,
  );
  assert.ok(labelVeil > 0);
  assert.equal(labelsDrawn(calls.slice(0, labelVeil)).length, 0);
  assert.deepEqual(labelsDrawn(calls.slice(labelVeil)), [
    { text: "pin", x: 200.5, y: 149.5 },
  ]);

  // Leaving restores normal order with no dimming veil.
  from = view.recording.calls.length;
  labels[2].dispatchEvent(new window.MouseEvent("mouseleave"));
  await frame(window);
  calls = since(view.recording, from);
  assert.equal(
    calls.some(([name, value]) => name === "globalAlpha=" && value === 0.48),
    false,
  );
  assert.deepEqual(
    layersDrawn(calls).map(({ rectangles }) => rectangles),
    [[[60.5, 9.5, 280, 280]], [[116.5, 177.5, 56, 56]]],
  );

  // Hovering a hidden layer applies no dimming veil.
  const box = labels[1].querySelector("input");
  box.checked = false;
  box.dispatchEvent(new window.Event("change"));
  await frame(window);
  from = view.recording.calls.length;
  labels[1].dispatchEvent(new window.MouseEvent("mouseenter"));
  await frame(window);
  calls = since(view.recording, from);
  assert.equal(
    calls.some(([name, value]) => name === "globalAlpha=" && value === 0.48),
    false,
  );

  // Mouse clicking a layer swatch prevents focus so focus rings/tooltips don't
  // stick when moving onto the diagram, while keyboard Tab focus survives
  // pointer entry onto the diagram so Space still toggles the layer.
  const firstBox = labels[0].querySelector("input");
  const mousedown = new window.MouseEvent("mousedown", {
    bubbles: true,
    cancelable: true,
  });
  labels[0].dispatchEvent(mousedown);
  assert.equal(mousedown.defaultPrevented, true);

  firstBox.focus();
  assert.equal(view.sr.activeElement, firstBox);
  labels[0].dispatchEvent(new window.MouseEvent("mouseenter"));
  labels[0].dispatchEvent(
    new window.MouseEvent("click", { detail: 1, bubbles: true }),
  );
  assert.notEqual(view.sr.activeElement, firstBox);
  from = view.recording.calls.length;
  view.sr
    .querySelector(".scroller")
    .dispatchEvent(new window.MouseEvent("mouseenter"));
  await frame(window);
  assert.equal(
    since(view.recording, from).some(
      ([name, value]) => name === "globalAlpha=" && value === 0.48,
    ),
    false,
  );

  // Keyboard focus stays intact when the pointer hovers another swatch and
  // then moves onto the diagram: mouse hover clears back to keyboard focus
  // without blurring the focused checkbox. Re-enable layer 0 (which the mouse
  // click above toggled off) so its keyboard focus highlight draws on canvas.
  firstBox.checked = true;
  firstBox.dispatchEvent(new window.Event("change"));
  await frame(window);
  firstBox.focus();
  await frame(window);
  assert.equal(view.sr.activeElement, firstBox);
  from = view.recording.calls.length;
  labels[2].dispatchEvent(new window.MouseEvent("mouseenter"));
  await frame(window);
  calls = since(view.recording, from);
  const hoverVeil = calls.findIndex(
    ([name, value]) => name === "globalAlpha=" && value === 0.48,
  );
  assert.ok(hoverVeil > 0);
  assert.deepEqual(labelsDrawn(calls.slice(hoverVeil)), [
    { text: "pin", x: 200.5, y: 149.5 },
  ]);
  from = view.recording.calls.length;
  view.sr
    .querySelector(".scroller")
    .dispatchEvent(new window.MouseEvent("mouseenter"));
  await frame(window);
  assert.equal(view.sr.activeElement, firstBox);
  calls = since(view.recording, from);
  const focusVeil = calls.findIndex(
    ([name, value]) => name === "globalAlpha=" && value === 0.48,
  );
  assert.ok(
    focusVeil > 0,
    "keyboard focus highlight restores on diagram entry",
  );
  assert.deepEqual(
    layersDrawn(calls.slice(focusVeil)).map(({ rectangles }) => rectangles),
    [[[60.5, 9.5, 280, 280]]],
  );
  // Focused checkbox still toggles normally (e.g., via Space), and blurring
  // clears keyboard highlight cleanly.
  firstBox.checked = false;
  firstBox.dispatchEvent(new window.Event("change"));
  await tick(window);
  assert.equal(labels[0].classList.contains("hidden"), true);
  from = view.recording.calls.length;
  firstBox.blur();
  await frame(window);
  assert.equal(
    since(view.recording, from).some(
      ([name, value]) => name === "globalAlpha=" && value === 0.48,
    ),
    false,
  );

  // Visible :focus-visible indicator is styled for both wide and compact widths.
  const styleText = view.sr.querySelector("style").textContent;
  assert.match(
    styleText,
    /input:focus-visible\s*\+\s*\.swatch\s*\{\s*outline:/,
  );
  assert.match(styleText, /\.layer-row:has\(:focus-visible\)\s*\{\s*outline:/);
});

test("a stipple moves with the shapes as the view pans, and keeps its size as it zooms", async () => {
  const { window, views } = await load("square_lyp.html");
  const [view] = views;
  const scroller = view.sr.querySelector(".scroller");
  const [[, pattern]] = view.recording.calls.filter(
    ([n]) => n === "createPattern",
  );
  // The fit puts the origin at (60, 290): the four-by-two pattern's phase
  // there is (0, 0), and a pixel down for "outer"'s place in the .lyp,
  // after its group's: (0, 1).
  const phase = () => {
    const { e, f } = pattern.transforms.at(-1);
    return [e, f];
  };
  const initialPhase = phase();
  assert.deepEqual(initialPhase, [0, 1]);

  // A zoom: the stipple phase stays still instead of swimming as the origin
  // moves, and the period on the screen stays.
  const from = view.recording.calls.length;
  view.canvas.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 200,
      clientY: 150,
      deltaY: -Math.log(2) / 0.005,
      ctrlKey: true,
    }),
  );
  await frame(window);
  const calls = since(view.recording, from);
  assert.equal(calls.filter(([n]) => n === "createPattern").length, 0);
  assert.ok(fillStyles(calls).includes(pattern));
  assert.deepEqual([pattern.width, pattern.height], [4, 2]);
  assert.deepEqual(phase(), [0, 1]);

  // A pan by (5, 3), no multiple of the period, moves the phase by as much,
  // modulo the period.
  const mouse = (type, x, y, target = view.canvas) =>
    target.dispatchEvent(
      new window.MouseEvent(type, { clientX: x, clientY: y, bubbles: true }),
    );
  mouse("mousedown", 100, 100);
  mouse("mousemove", 105, 103, window);
  mouse("mouseup", 105, 103, window);
  await frame(window);
  assert.deepEqual(phase(), [1, 0]);

  // Dragging into the pan limit leaves the stipple phase locked to the shapes.
  mouse("mousedown", 100, 100);
  mouse("mousemove", 1000, 1000, window);
  mouse("mouseup", 1000, 1000, window);
  await frame(window);
  const atWall = phase();
  mouse("mousedown", 100, 100);
  mouse("mousemove", 153, 155, window);
  mouse("mouseup", 153, 155, window);
  await frame(window);
  assert.deepEqual(phase(), atWall);

  // Scrolling shifts the phase, and zooming back down to the fit floor resets
  // the stipple phase identically to initial Fit.
  scroller.scrollLeft = 5;
  scroller.scrollTop = 3;
  scroller.dispatchEvent(new window.Event("scroll"));
  await frame(window);
  assert.notDeepEqual(phase(), initialPhase);

  view.canvas.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 200,
      clientY: 150,
      deltaY: 1000,
      ctrlKey: true,
      cancelable: true,
    }),
  );
  await frame(window);
  assert.deepEqual(phase(), initialPhase);
});

test("two-finger touch pinch keeps the midpoint anchored near fitted bounds", async () => {
  const { window, views } = await load("square.html");
  const [view] = views;
  const scroller = view.sr.querySelector(".scroller");
  const touch = (type, points) => {
    const event = new window.Event(type, { bubbles: true, cancelable: true });
    event.touches = points.map(([clientX, clientY]) => ({ clientX, clientY }));
    scroller.dispatchEvent(event);
    return event;
  };

  // Starting at Fit (scale 28, origin at (60, 290)), midpoint (200, 150) is
  // (5.000, 5.000) µm. Move midpoint by (+20, -20) to (220, 130) while
  // doubling finger separation: one combined transform anchors (5, 5) µm at
  // (220, 130) even though translation alone would clamp to 0 at Fit.
  const from = view.recording.calls.length;
  touch("touchstart", [
    [150, 150],
    [250, 150],
  ]);
  touch("touchmove", [
    [120, 130],
    [320, 130],
  ]);
  touch("touchend", []);
  await frame(window);
  assert.deepEqual(layersDrawn(since(view.recording, from))[0].rectangles, [
    [-59.5, -150.5, 560, 560],
  ]);
  scroller.dispatchEvent(
    new window.MouseEvent("mousemove", { clientX: 220, clientY: 130 }),
  );
  assert.equal(view.readout.textContent, "5.000, 5.000 µm");

  // Near the left edge of Fit: start at midpoint (120, 150) (x = 60/28 = 2.143 µm),
  // move right by +10 to (130, 150) while doubling separation -> nx = 130 - 60*2 = 10
  // (right on the left margin), keeping x = 2.143 µm anchored under (130, 150).
  view.sr.querySelector(".fit").click();
  await frame(window);
  touch("touchstart", [
    [80, 150],
    [160, 150],
  ]);
  touch("touchmove", [
    [50, 150],
    [210, 150],
  ]);
  touch("touchend", []);
  await frame(window);
  scroller.dispatchEvent(
    new window.MouseEvent("mousemove", { clientX: 130, clientY: 150 }),
  );
  assert.equal(view.readout.textContent, "2.143, 5.000 µm");
});

test("coordinate readout refreshes on scroll, zoom and fit without another mousemove", async () => {
  const { window, views } = await load("square.html");
  const [view] = views;
  const scroller = view.sr.querySelector(".scroller");

  // Zoom in 2x at centre (56 px/µm, scroll range 180x280, centred at (90, 140)).
  scroller.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 200,
      clientY: 150,
      deltaY: -Math.log(2) / 0.005,
      ctrlKey: true,
      cancelable: true,
    }),
  );
  await frame(window);
  scroller.dispatchEvent(
    new window.MouseEvent("mousemove", { clientX: 200, clientY: 150 }),
  );
  assert.equal(view.readout.textContent, "5.000, 5.000 µm");

  // Native scroll updates the readout immediately with no second mousemove.
  scroller.scrollLeft += 56;
  scroller.scrollTop -= 28;
  scroller.dispatchEvent(new window.Event("scroll"));
  assert.equal(view.readout.textContent, "6.000, 5.500 µm");

  // Clicking Fit refreshes the readout for the remembered pointer position.
  view.sr.querySelector(".fit").click();
  assert.equal(view.readout.textContent, "5.000, 5.000 µm");

  // Leaving the diagram restores idle dimensions readout and forgets the pointer position.
  scroller.dispatchEvent(new window.MouseEvent("mouseleave"));
  assert.equal(view.readout.textContent, "10.00 × 10.00 µm");
  view.sr.querySelector(".zoom-in").click();
  assert.equal(view.readout.textContent, "10.00 × 10.00 µm");
});

test("scroll overlay allows two-axis overscroll chaining and forces LTR scrolling in RTL hosts", async () => {
  const { window, views } = await load("square.html");
  const [view] = views;
  window.document.documentElement.dir = "rtl";
  const scroller = view.sr.querySelector(".scroller");
  const styleText = view.sr.querySelector("style").textContent;
  const scrollerRule = styleText.match(
    /\.frame\s*>\s*\.scroller\s*\{[^}]+\}/,
  )[0];
  assert.match(scrollerRule, /overscroll-behavior:\s*auto/);
  assert.ok(!scrollerRule.includes("contain"), scrollerRule);
  assert.match(scrollerRule, /direction:\s*ltr/);
  assert.equal(window.getComputedStyle(scroller).direction, "ltr");

  // Zoom in 2x: scrollLeft stays non-negative in [0, 180].
  scroller.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 200,
      clientY: 150,
      deltaY: -Math.log(2) / 0.005,
      ctrlKey: true,
      cancelable: true,
    }),
  );
  await frame(window);
  assert.equal(scroller.scrollLeft, 90);
});

test("zooming in caps at a finite scale, disables +, keeps coordinates finite, and recovers to fit", async () => {
  const { window, views } = await load("square.html");
  const [view] = views;
  const zoomOut = view.sr.querySelector(".zoom-out");
  const fitButton = view.sr.querySelector(".fit");
  const zoomIn = view.sr.querySelector(".zoom-in");
  const scroller = view.sr.querySelector(".scroller");
  const spacer = view.sr.querySelector(".spacer");

  assert.equal(zoomOut.disabled, true);
  assert.equal(fitButton.disabled, true);
  assert.equal(zoomIn.disabled, false);

  // Extreme wheel zoom-in (exp(5000) === Infinity) clamps cleanly to maxScale.
  scroller.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 200,
      clientY: 150,
      deltaY: -1e6,
      ctrlKey: true,
      cancelable: true,
    }),
  );
  await frame(window);
  assert.equal(zoomIn.disabled, true);
  assert.equal(zoomOut.disabled, false);
  assert.equal(fitButton.disabled, false);
  const spacerW = parseFloat(spacer.style.width);
  const spacerH = parseFloat(spacer.style.height);
  assert.ok(Number.isFinite(spacerW) && spacerW - WIDTH <= 1_000_000);
  assert.ok(Number.isFinite(spacerH) && spacerH - HEIGHT <= 1_000_000);

  // Coordinates remain finite at max zoom, and zooming further is a no-op.
  scroller.dispatchEvent(
    new window.MouseEvent("mousemove", { clientX: 200, clientY: 150 }),
  );
  assert.match(view.readout.textContent, /^-?\d+\.\d{3}, -?\d+\.\d{3} µm$/);
  const atCapFrom = view.recording.calls.length;
  scroller.dispatchEvent(
    new window.WheelEvent("wheel", {
      clientX: 200,
      clientY: 150,
      deltaY: -200,
      ctrlKey: true,
      cancelable: true,
    }),
  );
  await frame(window);
  assert.equal(since(view.recording, atCapFrom).length, 0);

  // Zooming out one step re-enables +, and Fit recovers cleanly to initial fit.
  zoomOut.click();
  await frame(window);
  assert.equal(zoomIn.disabled, false);

  const fitFrom = view.recording.calls.length;
  fitButton.click();
  await frame(window);
  assert.deepEqual(layersDrawn(since(view.recording, fitFrom))[0].rectangles, [
    [60.5, 9.5, 280, 280],
  ]);
  assert.equal(zoomOut.disabled, true);
  assert.equal(fitButton.disabled, true);
  assert.equal(zoomIn.disabled, false);
});

test("a transparent layer's partly covered pixel takes the OR in part", async () => {
  // What the layer draws apart covers each pixel by half.
  const { window, views } = await load(
    "square_lyp.html",
    1,
    null,
    [0x80, 0x40, 0xc0, 0x80],
  );
  const [view] = views;
  const boxes = view.sr.querySelectorAll(".panel input");
  boxes[1].checked = true;
  boxes[1].dispatchEvent(new window.Event("change"));
  const from = view.recording.calls.length;
  await frame(window);
  const [, image] = since(view.recording, from).find(
    ([n]) => n === "putImageData",
  );
  // #c08040 under, #8040c0 over at half: red c0 | 80 is c0 already; green
  // 80 and half of c0 - 80, a0; blue 40 and half of c0 - 40, 80.
  assert.deepEqual([...image.data.slice(0, 4)], [0xc0, 0xa0, 0x80, 0xff]);
});

test("bare GDS compact CSS keeps the tab bar hidden", async () => {
  const { window, views } = await load("square.html");
  const [view] = views;
  // Trigger compact width (< 860px) on a bare GDS view (`no-tabs`).
  Object.defineProperty(view.root, "clientWidth", {
    value: 600,
    configurable: true,
  });
  window.dispatchEvent(new window.Event("resize"));
  assert.equal(view.root.classList.contains("no-tabs"), true);
  assert.equal(view.root.classList.contains("compact"), true);
  const tabs = view.sr.querySelector(".tabs");
  assert.equal(window.getComputedStyle(tabs).display, "none");
});

test("pressing 0 in one embedded fragment does not reset the other fragment", async () => {
  const { window, views } = await load("two_views.html");
  const [first, second] = views;
  const firstFit = first.sr.querySelector(".fit");
  const secondFit = second.sr.querySelector(".fit");
  first.sr.querySelector(".zoom-in").click();
  second.sr.querySelector(".zoom-in").click();
  await frame(window);
  assert.equal(firstFit.disabled, false);
  assert.equal(secondFit.disabled, false);

  const btn = first.sr.querySelector(".zoom-in");
  btn.focus();
  btn.dispatchEvent(
    new window.KeyboardEvent("keydown", {
      key: "0",
      bubbles: true,
      composed: true,
    }),
  );
  await frame(window);
  assert.equal(firstFit.disabled, true, "first viewer resets to fit");
  assert.equal(secondFit.disabled, false, "second viewer remains zoomed");
});
