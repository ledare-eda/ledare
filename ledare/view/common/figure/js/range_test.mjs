// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// A figure's zoom as arithmetic: windows of a domain, zoomed about a point,
// to a rectangle, within their limits, and as a scroller's position.
// Of range.mjs, in Node.
import assert from "node:assert/strict";
import test from "node:test";

import {
  DRAG_AXIS_BAND,
  DRAG_AXIS_EXIT_BAND,
  DRAG_AXIS_EXIT_MAX_SLOPE,
  DRAG_AXIS_EXIT_SLOPE,
  DRAG_AXIS_MAX_SLOPE,
  DRAG_AXIS_SLOPE,
  LEAST_SCROLL,
  MAX_OPEN_ZOOM,
  MAX_ZOOM,
  WHOLE,
  dragMode,
  enclosed,
  fractionOf,
  isWhole,
  leastWidth,
  rangeOfWindow,
  sameWindow,
  scrollOf,
  scrolls,
  valueAt,
  windowAtScroll,
  windowOf,
  zoomed,
} from "./range.mjs";

const near = (a, b, eps = 1e-9) =>
  assert.ok(Math.abs(a - b) <= eps * Math.max(1, Math.abs(b)), a + " ≠ " + b);
const nearAll = (a, b, eps) => {
  assert.equal(a.length, b.length, a + " ≠ " + b);
  a.forEach((v, i) => near(v, b[i], eps));
};

const LINEAR = { dom: [0, 10], log: false };
const LOG = { dom: [1, 1e6], log: true };
const TURNED = { dom: [5, -1], log: false };
const TURNED_LOG = { dom: [1000, 1], log: true };

test("a value's fraction of its domain, and back: linear, log in decades, an axis turned round", () => {
  near(fractionOf(LINEAR, 2.5), 0.25);
  near(fractionOf(LOG, 1000), 0.5);
  near(fractionOf(TURNED, 2), 0.5);
  near(fractionOf(TURNED_LOG, 10), 2 / 3);
  for (const axis of [LINEAR, LOG, TURNED, TURNED_LOG])
    for (const u of [0.1, 0.5, 0.9])
      near(fractionOf(axis, valueAt(axis, u)), u);
  // Its domain's own ends exactly.
  assert.equal(valueAt(LOG, 0), 1);
  assert.equal(valueAt(LOG, 1), 1e6);
});

test("a range's window, cut to the domain, and the range of a window; the whole domain is no range", () => {
  nearAll(windowOf(LINEAR, [2, 4]), [0.2, 0.4]);
  // Given the other way round, the same window.
  nearAll(windowOf(LINEAR, [4, 2]), [0.2, 0.4]);
  nearAll(windowOf(TURNED, [3.5, 0.5]), [0.25, 0.75]);
  nearAll(windowOf(LINEAR, [-5, 5]), [0, 0.5]);
  for (const none of [null, undefined, [NaN, 1], [20, 30], [3, 3]])
    assert.deepEqual(windowOf(LINEAR, none), WHOLE, String(none));
  assert.deepEqual(windowOf(LOG, [0, 10]), WHOLE);
  // A range in the domain's direction, of its window.
  nearAll(rangeOfWindow(TURNED, [0.25, 0.75]), [3.5, 0.5]);
  nearAll(rangeOfWindow(LOG, [0.5, 2 / 3]), [1000, 10000]);
  assert.equal(rangeOfWindow(LINEAR, WHOLE), null);
  assert.ok(isWhole(WHOLE) && !isWhole([0, 0.5]));
  // Within a rounding error of it, as equal and opposite steps leave it.
  assert.ok(isWhole([1e-14, 1 - 3e-15]));
  assert.ok(!isWhole([1e-6, 1]));
  assert.equal(rangeOfWindow(LINEAR, [0, 0.99999999999999997]), null);
});

test("zoomed about a point, the value under it stays there: linear, log and turned round", () => {
  for (const axis of [LINEAR, LOG, TURNED, TURNED_LOG]) {
    const window = [0.2, 0.6];
    const share = 0.3;
    const before = valueAt(axis, window[0] + share * 0.4);
    for (const factor of [2, 0.7, 5]) {
      const next = zoomed(window, factor, share);
      const width = next[1] - next[0];
      near(width, Math.min(1, 0.4 / factor));
      near(valueAt(axis, next[0] + share * width), before, 1e-9);
    }
  }
  // A pinch's point carried from where it was to where it is.
  const moved = zoomed([0, 1], 2, 0.5, 0.25);
  nearAll(moved, [0.375, 0.875]);
});

test("a zoom stays within the domain and no narrower than its least; out past the domain is the whole", () => {
  nearAll(zoomed([0.8, 1], 2, 1), [0.9, 1]);
  nearAll(zoomed([0, 0.2], 0.5, 0.9), [0, 0.4]);
  assert.deepEqual(zoomed([0.4, 0.6], 0.1, 0.5), WHOLE);
  near(zoomed(WHOLE, 1e9, 0.5)[1] - zoomed(WHOLE, 1e9, 0.5)[0], 1 / MAX_ZOOM);
  const least = zoomed(WHOLE, 1e9, 0.5, 0.5, 0.25);
  nearAll(least, [0.375, 0.625]);
  // No factor, no change.
  assert.deepEqual(zoomed([0.1, 0.2], 0, 0.5), [0.1, 0.2]);
  assert.deepEqual(zoomed([0.1, 0.2], NaN, 0.5), [0.1, 0.2]);
});

test("a rectangle's window: what it encloses of the window, either way dragged, no narrower than the least", () => {
  nearAll(enclosed([0.2, 0.6], 0.25, 0.75), [0.3, 0.5]);
  nearAll(enclosed([0.2, 0.6], 0.75, 0.25), [0.3, 0.5]);
  // Past the plot area, cut to it.
  nearAll(enclosed([0, 1], -0.5, 0.5), [0, 0.5]);
  // Too narrow: the least, about its middle.
  nearAll(enclosed([0, 1], 0.5, 0.5001, 0.1), [0.45005, 0.55005]);
  assert.deepEqual(enclosed([0, 1], 0, 1), WHOLE);
});

test("an axis's least window: of its most zoom, or of given ticks never fewer than two in view", () => {
  near(leastWidth(LINEAR), 1 / MAX_ZOOM);
  // Five corners at 0 to 4 on a domain of -0.5 to 4.5: any two of them.
  const corners = { dom: [-0.5, 4.5], log: false };
  const ticks = [0, 1, 2, 3, 4].map((v) => [v, "c" + v]);
  near(leastWidth(corners, ticks), 2 / 5);
  // Three temperatures: all of them.
  const temps = { dom: [-60, 145], log: false };
  near(
    leastWidth(temps, [
      [-40, "−40"],
      [27, "27"],
      [125, "125"],
    ]),
    165 / 205,
  );
  // Two, at 2 and 7 of 0 to 10: from the start to 7, from 2 to the end;
  // one or none: the most zoom.
  near(
    leastWidth(LINEAR, [
      [2, "a"],
      [7, "b"],
    ]),
    0.8,
  );
  near(leastWidth(LINEAR, [[2, "a"]]), 1 / MAX_ZOOM);
  near(leastWidth(LINEAR, []), 1 / MAX_ZOOM);
});

test("an axis is scrolled where its scroll range is two pixels and half a pixel's rounding or more; its zoom stands either way", () => {
  assert.equal(LEAST_SCROLL, 2);
  // 400 px: a window of 0.995 scrolls 2 px, one of 0.99 4 px.
  assert.equal(scrolls([0, 0.995], 400), false);
  assert.equal(scrolls([0, 0.99], 400), true);
  assert.equal(scrolls(WHOLE, 400), false);
  // Not laid out: no scroller.
  assert.equal(scrolls([0, 0.5], 0), false);
  // The same zoom, at 400 px a scroller, at 150 none.
  assert.equal(scrolls([0, 0.993], 400), true);
  assert.equal(scrolls([0, 0.993], 150), false);
});

test("a window as a scroller's position and back, across from the start and down from the end", () => {
  const window = [0.25, 0.5];
  const across = scrollOf(window, 400);
  assert.equal(across.size, 1600);
  assert.equal(across.at, 400);
  nearAll(windowAtScroll(across.at, 0.25, 400), window);
  // Down a y axis, whose top is its greatest value.
  const down = scrollOf(window, 200, true);
  assert.equal(down.size, 800);
  assert.equal(down.at, 400);
  nearAll(windowAtScroll(down.at, 0.25, 200, true), window);
  // At the ends of the range, the domain's.
  nearAll(windowAtScroll(0, 0.25, 400), [0, 0.25]);
  nearAll(windowAtScroll(1200, 0.25, 400), [0.75, 1]);
  nearAll(windowAtScroll(0, 0.25, 200, true), [0.75, 1]);
  // Past them, as a scroller never is, at them.
  nearAll(windowAtScroll(5000, 0.25, 400), [0.75, 1]);
});

test("two windows alike within a share of their widths", () => {
  assert.ok(sameWindow([0.1, 0.2], [0.1 + 1e-9, 0.2]));
  assert.ok(!sameWindow([0.1, 0.2], [0.11, 0.2]));
});

test("a window of an axis's least width shows two of its given ticks wherever it stands, zoomed or panned", () => {
  const cases = [
    [{ dom: [0, 10], log: false }, [2, 7]],
    [{ dom: [-0.5, 4.5], log: false }, [0, 1, 2, 3, 4]],
    [{ dom: [-60, 145], log: false }, [-40, 27, 125]],
    [{ dom: [1, 1e6], log: true }, [10, 1000, 1e5]],
    [{ dom: [10, 0], log: false }, [1, 4, 6, 9]],
  ];
  for (const [axis, values] of cases) {
    const ticks = values.map((v) => [v, String(v)]);
    const least = leastWidth(axis, ticks);
    const at = values.map((v) => fractionOf(axis, v));
    for (let k = 0; k <= 200; k++) {
      const start = ((1 - least) * k) / 200;
      const shown = at.filter(
        (u) => u >= start - 1e-9 && u <= start + least + 1e-9,
      );
      assert.ok(
        shown.length >= 2,
        JSON.stringify([axis.dom, values, start, least]),
      );
    }
    // A zoom about any point of it and a pan to either end alike.
    for (const p of [0, 0.3, 0.9, 1]) {
      const w = zoomed(WHOLE, 1e6, p, p, least);
      const shown = at.filter((u) => u >= w[0] - 1e-9 && u <= w[1] + 1e-9);
      assert.ok(shown.length >= 2, JSON.stringify([axis.dom, p, w]));
    }
  }
});

test("opening ranges cap at MAX_OPEN_ZOOM while reader zoom stays capped at MAX_ZOOM", () => {
  assert.equal(MAX_OPEN_ZOOM, 1024);
  near(leastWidth(LINEAR, null, MAX_OPEN_ZOOM), 1 / MAX_OPEN_ZOOM);
  // Given ticks still win over MAX_OPEN_ZOOM.
  near(
    leastWidth(
      LINEAR,
      [
        [0, "0"],
        [5, "5"],
        [10, "10"],
      ],
      MAX_OPEN_ZOOM,
    ),
    1,
  );
  // Zooming in from an already-opened window narrower than 1 / MAX_ZOOM stays
  // put rather than jumping outward; zooming out widens smoothly.
  const narrow = [0.495, 0.505];
  nearAll(zoomed(narrow, 2, 0.5, 0.5, 1 / MAX_ZOOM), narrow);
  nearAll(zoomed(narrow, 0.5, 0.5, 0.5, 1 / MAX_ZOOM), [0.49, 0.51]);
});

test("dragMode classifies horizontal, vertical and diagonal drags across short, medium and long regimes with hysteresis", () => {
  // Cardinal and 45° drags, in either sign.
  assert.equal(dragMode(80, 0), "x");
  assert.equal(dragMode(-80, 0), "x");
  assert.equal(dragMode(0, 80), "y");
  assert.equal(dragMode(0, -80), "y");
  assert.equal(dragMode(50, 50), "both");
  assert.equal(dragMode(-50, 50), "both");
  assert.equal(dragMode(4, 4), "both");

  // Short drags: capped by max slope so short diagonals never start one-axis.
  const shortEnter = 20 * DRAG_AXIS_MAX_SLOPE;
  const shortExit = 20 * DRAG_AXIS_EXIT_MAX_SLOPE;
  assert.equal(dragMode(20, shortEnter), "x");
  assert.equal(dragMode(20, shortEnter + 0.1), "both");
  assert.equal(dragMode(20, shortExit, "x"), "x");
  assert.equal(dragMode(20, shortExit + 0.1, "x"), "both");
  assert.equal(dragMode(shortEnter, 20), "y");
  assert.equal(dragMode(shortEnter + 0.1, 20), "both");

  // Medium drags: pixel band wins over slope.
  assert.equal(dragMode(80, DRAG_AXIS_BAND), "x");
  assert.equal(dragMode(80, DRAG_AXIS_BAND + 0.1), "both");
  assert.equal(dragMode(80, DRAG_AXIS_EXIT_BAND, "x"), "x");
  assert.equal(dragMode(80, DRAG_AXIS_EXIT_BAND + 0.1, "x"), "both");
  assert.equal(dragMode(DRAG_AXIS_BAND, 80), "y");
  assert.equal(dragMode(DRAG_AXIS_BAND + 0.1, 80), "both");
  assert.equal(dragMode(DRAG_AXIS_EXIT_BAND, 80, "y"), "y");
  assert.equal(dragMode(DRAG_AXIS_EXIT_BAND + 0.1, 80, "y"), "both");

  // Long drags: slope wins over pixel band.
  const longEnter = 250 * DRAG_AXIS_SLOPE;
  const longExit = 250 * DRAG_AXIS_EXIT_SLOPE;
  assert.ok(longEnter > DRAG_AXIS_BAND && longExit > DRAG_AXIS_EXIT_BAND);
  assert.equal(dragMode(250, longEnter), "x");
  assert.equal(dragMode(250, longEnter + 0.1), "both");
  assert.equal(dragMode(250, longExit, "x"), "x");
  assert.equal(dragMode(250, longExit + 0.1, "x"), "both");

  // Wandering inside the hysteresis deadband never flickers.
  let mode = dragMode(80, 0, null);
  assert.equal(mode, "x");
  for (const dy of [11, 12, 13, 15, 18, 16, 13, 18]) {
    mode = dragMode(80, dy, mode);
    assert.equal(mode, "x", "stay x at dy=" + dy);
  }
  mode = dragMode(80, 19, mode);
  assert.equal(mode, "both");
  for (const dy of [18, 16, 13, 15, 18, 13]) {
    mode = dragMode(80, dy, mode);
    assert.equal(mode, "both", "stay both at dy=" + dy);
  }
  mode = dragMode(80, 12, mode);
  assert.equal(mode, "x");
  for (const dy of [13, 14, 15]) {
    mode = dragMode(80, dy, mode);
    assert.equal(mode, "x", "stay x after re-enter at dy=" + dy);
  }

  // Zero or non-finite displacement holds current mode (or "both" when none);
  // crossing to the orthogonal axis switches.
  assert.equal(dragMode(0, 0, "x"), "x");
  assert.equal(dragMode(0, 0, null), "both");
  assert.equal(dragMode(Infinity, Infinity), "both");
  assert.equal(dragMode(Infinity, Infinity, "x"), "x");
  assert.equal(dragMode(Infinity, Infinity, "y"), "y");
  assert.equal(dragMode(-Infinity, 10), "both");
  assert.equal(dragMode(NaN, 10, "y"), "y");
  assert.equal(dragMode(10, NaN, "x"), "x");
  assert.equal(dragMode(NaN, NaN), "both");
  assert.equal(dragMode(0, 50, "x"), "y");
  assert.equal(dragMode(50, 0, "y"), "x");
});
