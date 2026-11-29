// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// An in-cell strip drawn from its plain-data description: every part of
// the description, its scale rule, its marks and forbidden bands, even
// mode with gaps, picking without redrawing, click events, in-place
// updates, and a sign-off-like row with hundreds of dots and an accepted
// bound. Of strip.mjs, in jsdom.
import assert from "node:assert/strict";
import test from "node:test";
import { JSDOM } from "jsdom";

import {
  EXIT_EVENT,
  HOST,
  PICK_EVENT,
  TIP_EVENT,
  descriptionOf,
  hasStops,
  isPickClick,
  isStrip,
  pickOf,
  resolve,
  setPick,
  strip,
  update,
} from "./strip.mjs";

const dom = new JSDOM("<!DOCTYPE html><html><body></body></html>");
globalThis.document = dom.window.document;

// Evaluate a CSS position expression at a concrete strip width in pixels,
// including jsdom's canonicalized calc() forms (e.g. "calc(25% + 8.5px)")
// and CSS min()/max() math expressions.
function across(expr, width) {
  const formula = expr
    .replace(/\bmax\(/g, "Math.max(")
    .replace(/\bmin\(/g, "Math.min(")
    .replace(/\bcalc\(/g, "(")
    .replace(/(-?[\d.eE+-]+)%/g, "($1 * W / 100)")
    .replace(/px/g, "");
  return new Function("W", "return " + formula)(width);
}
function markSpan(markEl, width) {
  return [
    across(markEl.style.left, width),
    width - across(markEl.style.right, width),
  ];
}
const close = (a, b) => Math.abs(a - b) < 1e-4;

// A description with every part on a scale.
const EVERY = {
  mode: "scale",
  tip: "shown on margin",
  limits: { low: 0.8, high: 1.0 },
  marks: [{ at: 1.05, tip: "accepted bound 1.05" }],
  dots: [
    {
      id: 0,
      value: 0.9,
      failing: false,
      worst: false,
      typical: true,
      tip: "nominal: 0.9",
    },
    {
      id: 1,
      value: 1.02,
      failing: true,
      worst: true,
      typical: false,
      tip: "worst: 1.02",
    },
    {
      id: 2,
      value: 0.85,
      failing: false,
      worst: false,
      typical: false,
      tip: "other: 0.85",
    },
  ],
  comparison: {
    kind: "range",
    low: 0.82,
    high: 0.96,
    tip: "baseline: 0.82 to 0.96",
    typical: { at: 0.89, tip: "baseline nominal: 0.89" },
  },
  estimate: {
    from: 0.98,
    to: 1.02,
    tip: "estimate 0.98; judged at 95% bound",
  },
};

test("a description is plain data: it is drawn the same after a trip through JSON", () => {
  const copy = JSON.parse(JSON.stringify(EVERY));
  assert.deepEqual(copy, EVERY);
  assert.equal(strip(copy).outerHTML, strip(EVERY).outerHTML);
});

test("every part of a scale description is drawn under the host class with its hover texts", () => {
  const host = strip(EVERY);
  assert.equal(HOST, "lv-strip");
  assert.equal(host.className, "lv-strip");
  assert.equal(host.getAttribute("data-tip"), "shown on margin");
  assert.ok(isStrip(host));
  assert.ok(!isStrip(host.firstElementChild));
  assert.equal(descriptionOf(host), EVERY);
  assert.equal(pickOf(host), null);
  assert.equal(host.querySelectorAll(".zone").length, 2);
  assert.equal(host.querySelectorAll(".lim").length, 2);
  assert.equal(host.querySelectorAll(".mark").length, 1);
  assert.equal(
    host.querySelector(".mark").getAttribute("data-tip"),
    "accepted bound 1.05",
  );
  assert.equal(
    host.querySelector(".rng.o").getAttribute("data-tip"),
    "baseline: 0.82 to 0.96",
  );
  assert.equal(
    host.querySelector(".otyp").getAttribute("data-tip"),
    "baseline nominal: 0.89",
  );
  assert.ok(host.querySelector(".rng.c"));
  assert.equal(
    host.querySelector(".est").getAttribute("data-tip"),
    "estimate 0.98; judged at 95% bound",
  );
  const dots = host.querySelectorAll(".dot");
  assert.equal(dots.length, 3);
  assert.ok(dots[0].classList.contains("typ1"));
  assert.ok(dots[0].classList.contains("pickable"));
  assert.ok(dots[1].classList.contains("out"));
  assert.ok(dots[1].classList.contains("w"));
  assert.equal(dots[1].getAttribute("data-tip"), "worst: 1.02");
  // No spec-view attributes leak into the widget's DOM.
  assert.equal(dots[0].hasAttribute("data-cond"), false);
});

test("a comparison single dot is drawn as an open dot", () => {
  const host = strip({
    limits: { high: 0.1 },
    dots: [{ id: 0, value: 0.08, worst: true, tip: "0.08" }],
    comparison: { kind: "dot", at: 0.075, tip: "before: 0.075" },
  });
  assert.equal(host.querySelectorAll(".odot").length, 1);
  assert.equal(
    host.querySelector(".odot").getAttribute("data-tip"),
    "before: 0.075",
  );
  assert.equal(host.querySelectorAll(".rng").length, 0);
});

test("resolve: one-sided and two-sided limits, bands beside each, widening on failing values and marks", () => {
  const span = (desc) => {
    const r = resolve(desc);
    return r ? [r.d0, r.d1, r.left, r.right] : null;
  };
  assert.deepEqual(
    span({ limits: { low: 1 }, dots: [{ value: 2 }, { value: 3 }] }),
    [1, 3, 14, 8],
  );
  assert.deepEqual(
    span({ limits: { low: 1, high: 5 }, dots: [{ value: 2 }, { value: 3 }] }),
    [1, 5, 14, 14],
  );
  assert.deepEqual(
    span({ limits: { high: 5 }, dots: [{ value: 2 }, { value: 3 }] }),
    [2, 5, 8, 14],
  );
  // Failing values widen their band to their true place.
  assert.deepEqual(
    span({ limits: { low: 1, high: 5 }, dots: [{ value: 0.5 }, { value: 3 }] }),
    [0.5, 5, 14, 14],
  );
  assert.deepEqual(
    span({ limits: { low: 1, high: 5 }, dots: [{ value: 2 }, { value: 6 }] }),
    [1, 6, 14, 14],
  );
  // Extra marks stay within the domain too.
  assert.deepEqual(
    span({
      limits: { high: 1 },
      marks: [{ at: 1.25 }],
      dots: [{ value: 0.2 }, { value: 0.8 }],
    }),
    [0.2, 1.25, 8, 14],
  );
  // Single slot keeps 0 in view when positive with no lower limit.
  assert.deepEqual(
    span({ limits: { high: 5 }, dots: [{ value: 3 }] }),
    [0, 5, 8, 14],
  );
  // With a lower limit, 0 is not forced in.
  assert.deepEqual(
    span({ limits: { low: 1 }, dots: [{ value: 3 }] }),
    [1, 3, 14, 8],
  );
  // Two slots (even with one null) do not force 0 in; a one-value domain
  // widens by a tenth each way (0.1 at 0).
  assert.deepEqual(span({ dots: [{ value: 3 }, null] }), [2.7, 3.3, 8, 8]);
  assert.deepEqual(span({ dots: [{ value: 0 }, null] }), [-0.1, 0.1, 8, 8]);
  // Comparison and estimate values share the scale.
  assert.deepEqual(
    span({
      limits: { low: 1 },
      dots: [{ value: 2 }, { value: 3 }],
      comparison: { kind: "range", low: 1.5, high: 4.5 },
    }),
    [1, 4.5, 14, 8],
  );
  assert.deepEqual(
    span({
      limits: { low: 1 },
      dots: [{ value: 2 }, { value: 3 }],
      estimate: { from: 2, to: 5 },
    }),
    [1, 5, 14, 8],
  );
  // Empty, all non-finite, or even mode: no scale.
  assert.equal(span({}), null);
  assert.equal(
    span({ limits: { low: 1 }, dots: [null, { value: NaN }] }),
    null,
  );
  assert.equal(span({ mode: "even", dots: [{ value: 1 }] }), null);
});

test("a forbidden side keeps its fixed 14 px band at any width, widened only past the limit", () => {
  const pass = strip({
    limits: { low: 30 },
    dots: [{ value: 31 }, { value: 34 }],
  });
  const zone = pass.querySelector(".zone");
  const lim = pass.querySelector(".lim");
  for (const width of [200, 1200]) {
    assert.ok(close(across(zone.style.width, width), 14), zone.style.width);
    assert.ok(close(across(lim.style.left, width), 14), lim.style.left);
    for (const dot of pass.querySelectorAll(".dot")) {
      const x = across(dot.style.left, width);
      assert.ok(x >= 14 - 1e-5 && x <= width - 8 + 1e-5);
    }
  }
  const fail = strip({
    limits: { low: 0.8, high: 1.0 },
    dots: [{ value: 0.9 }, { value: 1.05, failing: true }],
  });
  const [lowZone, highZone] = fail.querySelectorAll(".zone");
  const out = fail.querySelector(".dot.out");
  for (const width of [200, 1200]) {
    assert.ok(close(across(lowZone.style.width, width), 14));
    assert.ok(width - across(highZone.style.left, width) > 14);
    assert.ok(close(across(out.style.left, width), width - 14));
  }
});

test("even mode places dots evenly across the strip and leaves gaps for null entries", () => {
  const host = strip({
    mode: "even",
    dots: [
      { id: "a", tip: "a" },
      null,
      { id: "c", failing: true, tip: "c" },
      { id: "d", tip: "d" },
    ],
  });
  assert.ok(host.classList.contains("lv-strip"));
  assert.ok(host.classList.contains("even"));
  assert.equal(host.querySelectorAll(".zone, .lim, .mark, .rng").length, 0);
  const dots = host.querySelectorAll(".dot");
  assert.equal(dots.length, 3);
  assert.deepEqual(
    Array.from(dots, (d) => d.style.left),
    ["12.5%", "62.5%", "87.5%"],
  );
  assert.ok(dots[1].classList.contains("out"));
});

test("non-finite values are left out cleanly and draw identically before and after JSON", () => {
  const raw = {
    limits: { low: NaN, high: 10 },
    marks: [
      { at: Infinity, tip: "bad" },
      { at: 12, tip: "good" },
    ],
    dots: [
      { id: 0, value: 4 },
      { id: 1, value: NaN },
      null,
      { id: 2, value: 8 },
    ],
    comparison: { kind: "dot", at: Infinity },
    estimate: { from: NaN, to: 8 },
  };
  const copy = JSON.parse(JSON.stringify(raw));
  const a = strip(raw);
  const b = strip(copy);
  assert.equal(a.outerHTML, b.outerHTML);
  assert.equal(a.querySelectorAll(".dot").length, 2);
  assert.equal(a.querySelectorAll(".mark").length, 1);
  assert.equal(a.querySelectorAll(".odot, .est").length, 0);
});

test("setPick marks a dot by opaque id without redrawing, handles falsy ids and type distinction", () => {
  const host = strip(
    {
      dots: [
        { id: 0, value: 1 },
        { id: "0", value: 2 },
        { id: "", value: 3 },
        { id: "wire:M1.g", value: 4 },
      ],
    },
    0,
  );
  const dots = Array.from(host.querySelectorAll(".dot"));
  assert.equal(pickOf(host), 0);
  assert.ok(dots[0].classList.contains("pick"));
  assert.ok(!dots[1].classList.contains("pick"));
  // String "0" is distinct from numeric 0; no dot element is replaced.
  setPick(host, "0");
  assert.equal(pickOf(host), "0");
  assert.ok(!dots[0].classList.contains("pick"));
  assert.ok(dots[1].classList.contains("pick"));
  assert.deepEqual(Array.from(host.querySelectorAll(".dot")), dots);
  // Empty string is a valid opaque id.
  setPick(host, "");
  assert.equal(pickOf(host), "");
  assert.ok(dots[2].classList.contains("pick"));
  // Clearing the pick.
  setPick(host, null);
  assert.equal(pickOf(host), null);
  assert.equal(host.querySelectorAll(".dot.pick").length, 0);
  // Non-strip nodes are ignored safely.
  const plain = document.createElement("div");
  setPick(plain, 0);
  assert.equal(descriptionOf(plain), null);
  assert.equal(pickOf(plain), null);
});

test("clicking a pickable dot emits a bubbling, composed CustomEvent, tags the raw click for isPickClick, and lets the raw click keep propagating", () => {
  const outer = document.createElement("div");
  const table = document.createElement("div");
  const row = document.createElement("div");
  const host = strip({
    dots: [
      { id: 0, value: 1 },
      { id: "wire:vdd/m2", value: 2 },
      { value: 3 }, // not pickable (no id)
    ],
  });
  row.appendChild(host);
  table.appendChild(row);
  outer.appendChild(table);
  document.body.replaceChildren(outer);

  const picked = [];
  let rowToggles = 0;
  let outerClicks = 0;
  const pickFlags = [];
  table.addEventListener(PICK_EVENT, (event) => {
    assert.equal(event.bubbles, true);
    assert.equal(event.composed, true);
    assert.equal(event.target, host);
    picked.push(event.detail.id);
  });
  row.addEventListener("click", (event) => {
    pickFlags.push(isPickClick(event));
    if (isPickClick(event)) return;
    rowToggles++;
  });
  outer.addEventListener("click", () => {
    outerClicks++;
  });

  const dots = host.querySelectorAll(".dot");
  assert.ok(dots[0].classList.contains("pickable"));
  assert.ok(dots[1].classList.contains("pickable"));
  assert.ok(!dots[2].classList.contains("pickable"));

  const click = (target) =>
    target.dispatchEvent(
      new dom.window.MouseEvent("click", { bubbles: true, cancelable: true }),
    );
  click(dots[0]);
  click(dots[1]);
  assert.deepEqual(picked, [0, "wire:vdd/m2"]);
  assert.equal(rowToggles, 0, "view skips row click when isPickClick is true");
  assert.equal(outerClicks, 2, "raw click keeps propagating to page handlers");

  // Clicking an unpickable dot or the strip background is not a pick click.
  click(dots[2]);
  click(host);
  assert.deepEqual(picked, [0, "wire:vdd/m2"]);
  assert.equal(rowToggles, 2);
  assert.equal(outerClicks, 4);
  assert.deepEqual(pickFlags, [true, true, false, false]);
});

test("update redraws a strip in place, updates tip and mode, and preserves the set pick across missing and added dots", () => {
  const host = strip(EVERY, 1);
  assert.ok(host.querySelectorAll(".dot")[1].classList.contains("pick"));
  const next = {
    mode: "even",
    dots: [
      { id: 0, tip: "ok" },
      { id: 1, failing: true, tip: "fail" },
    ],
  };
  update(host, next);
  assert.equal(descriptionOf(host), next);
  assert.ok(host.classList.contains("even"));
  assert.equal(host.hasAttribute("data-tip"), false);
  assert.equal(pickOf(host), 1);
  assert.ok(host.querySelectorAll(".dot")[1].classList.contains("pick"));
  // Click still reports the updated dot's id.
  let heard = null;
  host.addEventListener(PICK_EVENT, (e) => {
    heard = e.detail.id;
  });
  host
    .querySelectorAll(".dot")[0]
    .dispatchEvent(new dom.window.MouseEvent("click", { bubbles: true }));
  assert.equal(heard, 0);
  // Updating to a description without the picked dot keeps `pickOf` as the
  // view's state, with no dot marked until a later update restores the dot.
  update(host, {
    mode: "scale",
    dots: [{ id: 0, value: 2 }],
  });
  assert.equal(pickOf(host), 1);
  assert.equal(host.querySelectorAll(".dot.pick").length, 0);
  update(host, {
    mode: "scale",
    dots: [
      { id: 0, value: 2 },
      { id: 1, value: 3 },
    ],
  });
  assert.equal(pickOf(host), 1);
  assert.ok(host.querySelectorAll(".dot")[1].classList.contains("pick"));
  // setPick for an id not yet drawn holds it, and a later update marks it.
  setPick(host, "late");
  assert.equal(pickOf(host), "late");
  assert.equal(host.querySelectorAll(".dot.pick").length, 0);
  update(host, {
    mode: "scale",
    dots: [
      { id: 0, value: 2 },
      { id: "late", value: 4 },
    ],
  });
  assert.equal(pickOf(host), "late");
  assert.ok(host.querySelectorAll(".dot")[1].classList.contains("pick"));
  // Updating a non-strip node is a no-op.
  const other = document.createElement("div");
  other.textContent = "mine";
  update(other, next);
  assert.equal(other.textContent, "mine");
});

test("only strings and finite numbers are accepted as dot ids; invalid picks clear pickOf while valid unmatched picks are held", () => {
  const host = strip(
    {
      dots: [
        { id: "ok", value: 1 },
        { id: { a: 1 }, value: 2 },
        { id: [1], value: 3 },
        { id: true, value: 4 },
        { id: NaN, value: 5 },
        { id: Infinity, value: 6 },
      ],
    },
    { a: 1 },
  );
  assert.equal(pickOf(host), null);
  const dots = host.querySelectorAll(".dot");
  assert.equal(dots.length, 6);
  assert.ok(dots[0].classList.contains("pickable"));
  for (let i = 1; i < dots.length; i++) {
    assert.ok(!dots[i].classList.contains("pickable"));
  }
  const picked = [];
  const flags = [];
  host.addEventListener(PICK_EVENT, (e) => picked.push(e.detail.id));
  host.addEventListener("click", (e) => flags.push(isPickClick(e)));
  for (const d of dots) {
    d.dispatchEvent(new dom.window.MouseEvent("click", { bubbles: true }));
  }
  assert.deepEqual(picked, ["ok"]);
  assert.deepEqual(flags, [true, false, false, false, false, false]);
  setPick(host, "ok");
  assert.equal(pickOf(host), "ok");
  // A valid id matching no drawn dot is held as state (no dot marked).
  setPick(host, "missing");
  assert.equal(pickOf(host), "missing");
  assert.equal(host.querySelectorAll(".dot.pick").length, 0);
  // Invalid ids clear pickOf to null.
  setPick(host, "ok");
  setPick(host, NaN);
  assert.equal(pickOf(host), null);
  setPick(host, "ok");
  setPick(host, { a: 1 });
  assert.equal(pickOf(host), null);
});

test("a non-extensible click event still emits PICK_EVENT without throwing and isPickClick returns false", () => {
  const host = strip({
    dots: [{ id: "frozen-ok", value: 1 }],
  });
  document.body.replaceChildren(host);
  const picked = [];
  let flag = null;
  host.addEventListener(PICK_EVENT, (e) => picked.push(e.detail.id));
  document.body.addEventListener(
    "click",
    (e) => {
      flag = isPickClick(e);
    },
    { once: true },
  );
  const ev = new dom.window.MouseEvent("click", {
    bubbles: true,
    cancelable: true,
  });
  Object.freeze(ev);
  host.querySelector(".dot").dispatchEvent(ev);
  assert.deepEqual(picked, ["frozen-ok"]);
  assert.equal(flag, false);
});

test("mutating a description in place after drawing does not skew dot clicks or setPick", () => {
  const desc = {
    dots: [
      { id: "orig-a", value: 1 },
      { id: "orig-b", value: 2 },
    ],
  };
  const host = strip(desc);
  // Caller mutates description in place without calling update().
  desc.dots[0].id = "mutated-a";
  desc.dots.reverse();
  const picked = [];
  host.addEventListener(PICK_EVENT, (e) => picked.push(e.detail.id));
  const dots = host.querySelectorAll(".dot");
  dots[0].dispatchEvent(new dom.window.MouseEvent("click", { bubbles: true }));
  dots[1].dispatchEvent(new dom.window.MouseEvent("click", { bubbles: true }));
  assert.deepEqual(picked, ["orig-a", "orig-b"]);
  setPick(host, "orig-b");
  assert.ok(dots[1].classList.contains("pick"));
  assert.ok(!dots[0].classList.contains("pick"));
});

test("two separate copies of the module interoperate on the same strip host", async () => {
  const copyA = await import("./strip.mjs?copy=a");
  const copyB = await import("./strip.mjs?copy=b");
  assert.notEqual(copyA.strip, copyB.strip);

  const host = copyA.strip(
    {
      dots: [
        { id: "first", value: 1 },
        { id: "second", value: 2 },
      ],
    },
    "first",
  );
  document.body.replaceChildren(host);
  assert.equal(copyB.pickOf(host), "first");

  // Copy B updates the strip created by copy A.
  copyB.update(host, {
    limits: { high: 1 },
    dots: [
      { id: "x", value: 0.4 },
      { id: "y", value: 0.9 },
      { id: "inf", beyond: "high", failing: true, worst: true },
    ],
  });
  // Previous pick ("first") is held by the host state with no dot marked.
  assert.equal(copyA.pickOf(host), "first");
  assert.equal(copyB.pickOf(host), "first");
  assert.equal(host.querySelectorAll(".dot.pick").length, 0);

  // Clicking the inner SVG shape of a beyond dot rebuilt by copy B fires
  // copy A's listener and resolves the id; both copies recognize isPickClick.
  const picked = [];
  let flagA = false;
  let flagB = false;
  host.addEventListener(copyA.PICK_EVENT, (e) => picked.push(e.detail.id));
  document.body.addEventListener(
    "click",
    (e) => {
      flagA = copyA.isPickClick(e);
      flagB = copyB.isPickClick(e);
    },
    { once: true },
  );
  const dots = host.querySelectorAll(".dot");
  dots[2]
    .querySelector("polygon.shape")
    .dispatchEvent(new dom.window.MouseEvent("click", { bubbles: true }));
  assert.deepEqual(picked, ["inf"]);
  assert.equal(flagA, true);
  assert.equal(flagB, true);

  // Copy A and copy B can both toggle pick in place without redrawing.
  copyA.setPick(host, "y");
  assert.equal(copyB.pickOf(host), "y");
  assert.ok(dots[1].classList.contains("pick"));
  assert.equal(host.querySelectorAll(".dot")[1], dots[1]);

  copyB.setPick(host, "inf");
  assert.equal(copyA.pickOf(host), "inf");
  assert.ok(!dots[1].classList.contains("pick"));
  assert.ok(dots[2].classList.contains("pick"));
  assert.equal(host.querySelectorAll(".dot")[2], dots[2]);
});

test("explicit domain gives rows a common x regardless of beyond dots or limits", () => {
  const plain = strip({
    domain: [0, 1.5],
    limits: { high: 1 },
    dots: [
      { id: 0, value: 0.5 },
      { id: 1, value: 1.5 },
    ],
  });
  const withBeyond = strip({
    domain: [0, 1.5],
    limits: { high: 1 },
    dots: [
      { id: 0, value: 0.5 },
      { id: 1, value: 40, failing: true },
    ],
  });
  const noLimit = strip({
    domain: [0, 1.5],
    dots: [{ id: 0, value: 0.5 }],
  });
  const empty = strip({
    domain: [0, 1.5],
    limits: { high: 1 },
    dots: [],
  });
  for (const w of [60, 180, 400]) {
    const xPlain = across(plain.querySelectorAll(".dot")[0].style.left, w);
    const xBeyond = across(
      withBeyond.querySelectorAll(".dot")[0].style.left,
      w,
    );
    const xNoLimit = across(noLimit.querySelectorAll(".dot")[0].style.left, w);
    assert.ok(close(xPlain, xBeyond), `${xPlain} vs ${xBeyond} at ${w}`);
    assert.ok(close(xPlain, xNoLimit), `${xPlain} vs ${xNoLimit} at ${w}`);
    const limPlain = across(plain.querySelector(".lim").style.left, w);
    const limBeyond = across(withBeyond.querySelector(".lim").style.left, w);
    const limEmpty = across(empty.querySelector(".lim").style.left, w);
    assert.ok(close(limPlain, limBeyond));
    assert.ok(close(limPlain, limEmpty));
  }
});

test("malformed domain values are treated as absent and fall back to the fitted scale", () => {
  const dots = [{ value: 0.2 }, { value: 0.8 }];
  const fitted = resolve({ limits: { high: 1 }, dots });
  for (const bad of [[2, 0], [0, Infinity], ["0", 1.5], { lo: 0, hi: 1.5 }]) {
    assert.deepEqual(
      resolve({ domain: bad, limits: { high: 1 }, dots }),
      fitted,
      `domain ${JSON.stringify(bad)} should fall back to fitted scale`,
    );
  }
});

test("explicit domain keeps 220 in-scale items spread out while marking an outlier at 40 past a break", () => {
  const dots = [];
  for (let i = 0; i < 220; i++) {
    const value = 0.1 + (0.8 * i) / 219;
    dots.push({
      id: "in:" + i,
      value,
      failing: false,
      worst: false,
      typical: false,
      tip: `item ${i}: ${value.toFixed(3)}×`,
    });
  }
  dots.push({
    id: "outlier",
    value: 40,
    failing: true,
    worst: true,
    typical: false,
    tip: "outlier: 40× limit",
  });
  const desc = {
    domain: [0, 1.5],
    limits: { high: 1 },
    marks: [{ at: 1.25, tip: "accepted bound: 1.25×" }],
    dots,
  };
  const copy = JSON.parse(JSON.stringify(desc));
  const host = strip(copy);
  assert.equal(host.outerHTML, strip(desc).outerHTML);

  const resolved = resolve(copy);
  assert.deepEqual(resolved, {
    d0: 0,
    d1: 1.5,
    low: null,
    high: 1,
    left: 26,
    right: 26,
  });

  // At 200 px, the 220 in-scale items span 0.1..0.9 across ~79 px (not 3.6 px).
  const drawn = host.querySelectorAll(".dot");
  assert.equal(drawn.length, 221);
  const firstX = across(drawn[0].style.left, 200);
  const lastInX = across(drawn[219].style.left, 200);
  assert.ok(lastInX - firstX > 75, `in-scale span ${lastInX - firstX}px`);

  // A visible axis break separates the scale (and hatched band) from the beyond bay.
  assert.equal(host.querySelectorAll(".bbreak.bbreak-hi").length, 1);
  assert.equal(host.querySelector(".zone").style.right, "19px");
  // Single beyond item renders no count badge (only count > 1 shows a number).
  assert.equal(host.querySelectorAll(".bcount").length, 0);

  // The outlier is drawn as a vector arrowhead beyond-high, keeps its
  // failing/worst classes, hover tip, clickability and pick mark.
  const out = drawn[220];
  assert.ok(out.classList.contains("beyond"));
  assert.ok(out.classList.contains("beyond-hi"));
  assert.ok(out.classList.contains("out"));
  assert.ok(out.classList.contains("w"));
  assert.ok(out.classList.contains("pickable"));
  assert.ok(out.querySelector("svg polygon.shape"));
  assert.ok(out.querySelector("svg polygon.ring"));
  assert.equal(out.getAttribute("data-tip"), "outlier: 40× limit");
  assert.ok(close(across(out.style.left, 200), 191.5));

  // The in-scale range bar spans only the in-scale dots (0.1..0.9), not the
  // outlier past the edge.
  const rng = host.querySelector(".rng.c");
  assert.ok(close(across(rng.style.left, 200), firstX));
  assert.ok(close(across(rng.style.width, 200), lastInX - firstX));

  // Clicking and picking the beyond dot work identically to any dot.
  let picked = null;
  host.addEventListener(PICK_EVENT, (e) => {
    picked = e.detail.id;
  });
  out.dispatchEvent(new dom.window.MouseEvent("click", { bubbles: true }));
  assert.equal(picked, "outlier");
  setPick(host, "outlier");
  assert.equal(pickOf(host), "outlier");
  assert.ok(out.classList.contains("pick"));
});

test("beyond-scale markers are placed with room for their box inside the host at widths from 60 px up", () => {
  // A check of placement alone: the marker's box and its hover scale are
  // strip.css's (13×12 centred at (left, 15px), scaled by 1.15 on hover),
  // restated here, so this cannot see a change of the stylesheet. No test
  // draws the states in a browser: they were checked there by hand.
  const halfWRest = 13 / 2;
  const halfWHover = (13 * 1.15) / 2;
  const halfHHover = (12 * 1.15) / 2;
  assert.ok(15 - halfHHover >= 0 && 15 + halfHHover <= 22);

  const cases = [
    {
      domain: [0, 1.5],
      dots: [
        { id: "lo", value: -5, typical: true },
        { id: "hi", value: 40, failing: true, worst: true },
      ],
    },
    {
      domain: [0, 1.5],
      limits: { low: 0.2, high: 1 },
      dots: [
        ...Array.from({ length: 6 }, (_, i) => ({
          id: "l" + i,
          value: -(i + 1),
          failing: true,
        })),
        { id: "m", value: 0.5 },
        ...Array.from({ length: 6 }, (_, i) => ({
          id: "h" + i,
          value: 2 + i,
          failing: true,
        })),
      ],
    },
  ];
  for (const desc of cases) {
    const host = strip(desc);
    const beyonds = host.querySelectorAll(".dot.beyond");
    for (const width of [60, 90, 140, 200, 1200]) {
      for (const b of beyonds) {
        const cx = across(b.style.left, width);
        assert.ok(
          cx - halfWRest >= 0 && cx + halfWRest <= width,
          `rest overflow at w=${width}: cx=${cx}`,
        );
        assert.ok(
          cx - halfWHover >= 0 && cx + halfWHover <= width,
          `hover overflow at w=${width}: cx=${cx}`,
        );
      }
    }
  }
});

test("infinite share via plain-data beyond side survives JSON, draws alone or beside data, and distinguishes one from many", () => {
  // Single infinite-share failure with no explicit domain and no finite values.
  const lone = {
    limits: { high: 1 },
    dots: [
      {
        id: "inf:0",
        beyond: "high",
        failing: true,
        worst: true,
        typical: true,
        tip: "M1: ∞× limit",
      },
    ],
  };
  const loneCopy = JSON.parse(JSON.stringify(lone));
  const loneHost = strip(loneCopy, "inf:0");
  assert.equal(loneHost.outerHTML, strip(lone, "inf:0").outerHTML);
  assert.deepEqual(resolve(loneCopy), {
    d0: 0,
    d1: 1,
    low: null,
    high: 1,
    left: 8,
    right: 26,
  });
  const loneDot = loneHost.querySelector(".dot");
  assert.ok(loneDot.classList.contains("beyond-hi"));
  assert.ok(loneDot.classList.contains("out"));
  assert.ok(loneDot.classList.contains("w"));
  assert.ok(loneDot.classList.contains("typ1"));
  assert.ok(loneDot.classList.contains("pick"));
  assert.equal(loneHost.querySelectorAll(".bbreak-hi").length, 1);
  assert.equal(loneHost.querySelectorAll(".bcount").length, 0);

  // Value: Infinity alongside `beyond: "high"` still draws the same after JSON.
  const withInf = {
    limits: { high: 1 },
    dots: [
      { id: "ok", value: 0.4 },
      { id: "inf", value: Infinity, beyond: "high", failing: true },
    ],
  };
  assert.equal(
    strip(withInf).outerHTML,
    strip(JSON.parse(JSON.stringify(withInf))).outerHTML,
  );

  // Multiple beyond dots on both edges fan apart and show counts distinct from one.
  const many = strip({
    domain: [0, 1],
    limits: { low: 0.1, high: 0.9 },
    dots: [
      { id: "lo0", value: -2, failing: true, tip: "lo0" },
      { id: "lo1", beyond: "low", failing: true, worst: true, tip: "lo1" },
      { id: "mid", value: 0.5, tip: "mid" },
      { id: "hi0", value: 2, failing: true, tip: "hi0" },
      { id: "hi1", value: 5, failing: true, tip: "hi1" },
      { id: "hi2", beyond: "high", failing: true, worst: true, tip: "hi2" },
    ],
  });
  assert.equal(many.querySelectorAll(".bbreak-lo").length, 1);
  assert.equal(many.querySelectorAll(".bbreak-hi").length, 1);
  assert.equal(many.querySelector(".bcount-lo").textContent, "2");
  assert.equal(many.querySelector(".bcount-hi").textContent, "3");
  const dots = many.querySelectorAll(".dot");
  // Low beyond dots fan toward the left edge, putting the last one outermost.
  assert.ok(
    across(dots[1].style.left, 200) < across(dots[0].style.left, 200),
    "last low beyond dot is outermost",
  );
  // High beyond dots fan toward the right edge, putting the last one outermost.
  assert.ok(
    across(dots[3].style.left, 200) < across(dots[4].style.left, 200) &&
      across(dots[4].style.left, 200) < across(dots[5].style.left, 200),
    "high beyond dots fan outward in stacking order",
  );
  // Every beyond dot is pickable and emits its own id on click.
  const clicked = [];
  many.addEventListener(PICK_EVENT, (e) => clicked.push(e.detail.id));
  for (const idx of [0, 1, 3, 4, 5]) {
    dots[idx].dispatchEvent(
      new dom.window.MouseEvent("click", { bubbles: true }),
    );
  }
  assert.deepEqual(clicked, ["lo0", "lo1", "hi0", "hi1", "hi2"]);
});

test("explicit domain with no dots still draws limits and marks; without domain and no data draws nothing", () => {
  // With domain and no dots: limit, hatched zone, and mark still draw.
  const emptyWithDomain = strip({
    domain: [0, 1.5],
    limits: { high: 1 },
    marks: [
      { at: 1.25, tip: "accepted: 1.25×" },
      { at: 2.0, tip: "outside domain" },
    ],
    dots: [],
  });
  assert.equal(emptyWithDomain.querySelectorAll(".dot").length, 0);
  assert.equal(emptyWithDomain.querySelectorAll(".zone").length, 1);
  assert.equal(emptyWithDomain.querySelectorAll(".lim").length, 1);
  assert.equal(emptyWithDomain.querySelectorAll(".mark").length, 1);
  assert.equal(
    emptyWithDomain.querySelector(".mark").getAttribute("data-tip"),
    "accepted: 1.25×",
  );

  // Limit whose forbidden side covers the whole domain hatches full width with no line.
  const allForbidden = strip({
    domain: [2, 5],
    limits: { high: 1 },
    dots: [],
  });
  assert.equal(allForbidden.querySelectorAll(".zone").length, 1);
  assert.equal(allForbidden.querySelectorAll(".lim").length, 0);
  assert.equal(allForbidden.querySelector(".zone").style.left, "0px");
  assert.equal(allForbidden.querySelector(".zone").style.right, "0px");

  // Limit whose safe side covers the whole domain draws neither zone nor line.
  const allSafe = strip({
    domain: [0, 0.5],
    limits: { high: 1 },
    dots: [],
  });
  assert.equal(allSafe.querySelectorAll(".zone, .lim").length, 0);

  // Without a domain and with no finite data or beyond dots: nothing drawn.
  const emptyNoDomain = strip({
    limits: { high: 1 },
    marks: [{ at: 1.25 }],
    dots: [],
  });
  assert.equal(emptyNoDomain.children.length, 0);
  assert.equal(resolve({ limits: { high: 1 }, dots: [] }), null);
});

test("500 dots (including beyond-scale outliers) draw accurately and pick without replacing nodes", () => {
  const dots = [];
  for (let i = 0; i < 495; i++) {
    const value = (1.1 * i) / 494;
    dots.push({
      id: i,
      value,
      failing: value > 1,
      worst: false,
      tip: `item ${i}`,
    });
  }
  for (let i = 495; i < 499; i++) {
    dots.push({ id: i, value: 2 + i, failing: true, tip: `outlier ${i}` });
  }
  dots.push({
    id: 499,
    beyond: "high",
    failing: true,
    worst: true,
    tip: "worst: ∞×",
  });
  const host = strip({
    domain: [0, 1.5],
    limits: { high: 1 },
    marks: [{ at: 1.25 }],
    dots,
  });
  const drawn = host.querySelectorAll(".dot");
  assert.equal(drawn.length, 500);
  assert.equal(host.querySelectorAll(".dot.beyond-hi").length, 5);
  assert.equal(host.querySelector(".bcount-hi").textContent, "5");
  // Stacking order follows dots array order: worst dot (put last) is last in DOM.
  assert.ok(drawn[499].classList.contains("w"));
  const target = drawn[499];
  setPick(host, 499);
  assert.equal(pickOf(host), 499);
  assert.ok(target.classList.contains("pick"));
  assert.equal(host.querySelectorAll(".dot")[499], target);
});

test("sign-off-like row: 221 items against limit 1 with accepted bound at 1.25 draws accurately", () => {
  // Mirrors a sign-off check such as Symmetry (221 items): each item at its
  // ratio to the figure, limit at 1 with forbidden side above, an accepted
  // bound mark at 1.25, several items over 1, and one worst marked.
  const count = 221;
  const dots = [];
  let worstIndex = -1;
  let worstValue = -Infinity;
  for (let i = 0; i < count; i++) {
    // Cluster most ratios between 0.05 and 0.95, with 14 items over 1.0 up
    // to 1.18 (within the 1.25 accepted bound).
    const value =
      i < 207 ? 0.05 + (0.9 * i) / 206 : 1.01 + (0.17 * (i - 207)) / 13;
    if (value > worstValue) {
      worstValue = value;
      worstIndex = i;
    }
    dots.push({
      id: "item:" + i,
      value,
      failing: value > 1,
      worst: false,
      typical: false,
      tip: `item ${i}: ${value.toFixed(3)}× limit`,
    });
  }
  dots[worstIndex].worst = true;
  const description = {
    limits: { high: 1 },
    marks: [{ at: 1.25, tip: "accepted bound: 1.25×" }],
    dots,
  };
  const copy = JSON.parse(JSON.stringify(description));
  const host = strip(copy);

  assert.equal(host.querySelectorAll(".dot").length, count);
  assert.equal(host.querySelectorAll(".dot.out").length, 14);
  assert.equal(host.querySelectorAll(".dot.w").length, 1);
  assert.equal(host.querySelectorAll(".zone").length, 1);
  assert.equal(host.querySelectorAll(".lim").length, 1);
  assert.equal(host.querySelectorAll(".mark").length, 1);
  assert.equal(host.querySelectorAll(".rng.c").length, 1);

  const resolved = resolve(copy);
  assert.ok(close(resolved.d0, 0.05));
  assert.equal(resolved.d1, 1.25);
  assert.equal(resolved.left, 8);
  assert.equal(resolved.right, 14);

  // At 240 px width, the limit at 1 stands inside the strip, failing dots
  // lie between the limit and the accepted bound mark at 1.25 (at 240 - 14).
  const width = 240;
  const limX = across(host.querySelector(".lim").style.left, width);
  const markX = across(host.querySelector(".mark-pin").style.left, width);
  const [markL, markR] = markSpan(host.querySelector(".mark"), width);
  const worstX = across(host.querySelector(".dot.w").style.left, width);
  assert.ok(close(markX, width - 14), "accepted mark pin at right band edge");
  assert.ok(
    close(markL, width - 18) && close(markR, width - 10),
    `accepted mark hover box centered on right band edge: [${markL}, ${markR}]`,
  );
  assert.ok(limX < worstX && worstX < markX, `${limX} < ${worstX} < ${markX}`);

  // Picking any of the 221 dots by opaque string id works without redrawing.
  const targetDot = host.querySelectorAll(".dot")[200];
  let heard = null;
  host.addEventListener(PICK_EVENT, (e) => {
    heard = e.detail.id;
  });
  targetDot.dispatchEvent(
    new dom.window.MouseEvent("click", { bubbles: true }),
  );
  assert.equal(heard, "item:200");

  setPick(host, "item:200");
  assert.equal(pickOf(host), "item:200");
  assert.equal(host.querySelector(".dot.pick"), targetDot);
  setPick(host, "item:" + worstIndex);
  assert.equal(host.querySelector(".dot.pick"), host.querySelector(".dot.w"));
  assert.equal(host.querySelectorAll(".dot")[200], targetDot);
});

test("a count of beyond-scale dots is three characters at most, over a break that leaves its line clear", () => {
  const beyond = (n) =>
    Array.from({ length: n }, (_, i) => ({ id: "b" + i, beyond: "high" }));
  const of = (n) =>
    strip({
      domain: [0, 1.5],
      limits: { high: 1 },
      dots: [{ id: "in", value: 0.5 }, ...beyond(n)],
    });
  const tops = (host) =>
    [...host.querySelectorAll(".bbreak-hi line")].map((line) =>
      Number(line.getAttribute("y2")),
    );
  // How far across each stroke of a break leans.
  const leans = (host) =>
    [...host.querySelectorAll(".bbreak-hi line")].map(
      (line) =>
        Number(line.getAttribute("x2")) - Number(line.getAttribute("x1")),
    );

  // One beyond: no count, and the break at its whole height.
  const one = of(1);
  assert.equal(one.querySelector(".bcount-hi"), null);
  assert.ok(!one.querySelector(".bbreak-hi").classList.contains("counted"));
  assert.deepEqual(tops(one), [3, 3]);
  const lean = leans(one);

  // Several: the count's line is the strip's top 10 px, and the break
  // starts below it, so that three digits, which reach over the break's
  // column, do not cross it.
  for (const [n, words] of [
    [2, "2"],
    [137, "137"],
    [999, "999"],
    [1000, "1k+"],
    [1500, "1k+"],
  ]) {
    const host = of(n);
    assert.equal(host.querySelector(".bcount-hi").textContent, words);
    assert.ok(host.querySelector(".bbreak-hi").classList.contains("counted"));
    assert.deepEqual(tops(host), [11, 11]);
    // The shorter break leans as far across as the whole one, so it is
    // the steeper slant, not two upright bars.
    assert.deepEqual(leans(host), lean);
    assert.equal(host.querySelectorAll(".dot.beyond-hi").length, n);
  }

  // The low edge alike.
  const low = strip({
    domain: [0, 1.5],
    dots: [
      { id: "in", value: 0.5 },
      ...Array.from({ length: 137 }, (_, i) => ({
        id: "l" + i,
        beyond: "low",
      })),
    ],
  });
  assert.equal(low.querySelector(".bcount-lo").textContent, "137");
  assert.deepEqual(
    [...low.querySelectorAll(".bbreak-lo line")].map((line) =>
      Number(line.getAttribute("y2")),
    ),
    [11, 11],
  );
});

test("close marks share hover space at their midpoint at every width (two marks, three marks, and scale edges)", () => {
  const xOf = (d0, d1, left, right, v, w) =>
    left + ((w - left - right) * (v - d0)) / (d1 - d0);
  // scaleOf rounds fractions to 5 decimals (<= 5e-6 of scale, < 0.006 px at 1200 px).
  const near = (a, b) => Math.abs(a - b) < 0.01;

  // Two close marks (mirroring strongarm's 1.03 and 1.06 on [0, 1.5]), passed
  // out of order so sorting is verified too.
  const two = strip({
    domain: [0, 1.5],
    limits: { high: 1 },
    marks: [
      { at: 1.06, tip: "bound 1.06" },
      { at: 1.03, tip: "bound 1.03" },
    ],
    dots: [{ id: "d", value: 1.045, tip: "dot 1.045" }],
  });
  const twoMarks = [...two.querySelectorAll(".mark")];
  const twoPins = [...two.querySelectorAll(".mark-pin")];
  assert.equal(twoMarks.length, 2);
  assert.equal(twoPins.length, 2);
  assert.deepEqual(
    twoMarks.map((m) => m.getAttribute("data-tip")),
    ["bound 1.03", "bound 1.06"],
  );
  // Every mark and pin sits before every dot in DOM order so dots stay on top.
  const children = [...two.children];
  const dotIdx = children.indexOf(two.querySelector(".dot"));
  for (const el of [...twoMarks, ...twoPins]) {
    assert.ok(children.indexOf(el) < dotIdx);
  }
  for (const w of [60, 140, 190, 400, 1200]) {
    const x0 = xOf(0, 1.5, 26, 26, 1.03, w);
    const x1 = xOf(0, 1.5, 26, 26, 1.06, w);
    const mid = (x0 + x1) / 2;
    assert.ok(near(across(twoPins[0].style.left, w), x0));
    assert.ok(near(across(twoPins[1].style.left, w), x1));
    const [l0, r0] = markSpan(twoMarks[0], w);
    const [l1, r1] = markSpan(twoMarks[1], w);
    assert.ok(0 <= l0 && l0 < x0 && x0 < r0);
    assert.ok(r0 <= l1 + 1e-4, `no overlap at w=${w}: ${r0} vs ${l1}`);
    assert.ok(l1 < x1 && x1 < r1 && r1 <= w);
    assert.ok(near(l0, Math.max(0, x0 - 4)));
    assert.ok(near(r1, Math.min(w, x1 + 4)));
    if (x1 - x0 < 8) {
      assert.ok(near(r0, mid), `r0 meets midpoint at w=${w}: ${r0} vs ${mid}`);
      assert.ok(near(l1, mid), `l1 meets midpoint at w=${w}: ${l1} vs ${mid}`);
      assert.ok(close(r0, l1), `exact boundary at w=${w}: ${r0} vs ${l1}`);
    } else {
      assert.ok(near(r0, x0 + 4));
      assert.ok(near(l1, x1 - 4));
    }
  }

  // Three close marks: the middle mark spans midpoint-to-midpoint when close
  // and expands to ±4 px when wide; a mixed close+far triple clamps only the
  // close side.
  const three = strip({
    domain: [0, 1.5],
    limits: { high: 1 },
    marks: [
      { at: 1.03, tip: "a" },
      { at: 1.06, tip: "b" },
      { at: 1.09, tip: "c" },
    ],
    dots: [],
  });
  const m3 = [...three.querySelectorAll(".mark")];
  assert.equal(m3.length, 3);
  for (const w of [60, 190, 400, 1200]) {
    const xs = [1.03, 1.06, 1.09].map((v) => xOf(0, 1.5, 26, 26, v, w));
    const spans = m3.map((m) => markSpan(m, w));
    for (let i = 0; i < 3; i++) {
      const [l, r] = spans[i];
      assert.ok(0 <= l && l < xs[i] && xs[i] < r && r <= w, `w=${w} i=${i}`);
      if (i > 0) {
        assert.ok(spans[i - 1][1] <= l + 1e-4, `non-overlapping at w=${w}`);
      }
    }
    if (xs[1] - xs[0] < 8) {
      assert.ok(near(spans[0][1], (xs[0] + xs[1]) / 2));
      assert.ok(near(spans[1][0], (xs[0] + xs[1]) / 2));
      assert.ok(close(spans[0][1], spans[1][0]));
      assert.ok(near(spans[1][1], (xs[1] + xs[2]) / 2));
      assert.ok(near(spans[2][0], (xs[1] + xs[2]) / 2));
      assert.ok(close(spans[1][1], spans[2][0]));
    } else {
      for (let i = 0; i < 3; i++) {
        assert.ok(near(spans[i][0], xs[i] - 4));
        assert.ok(near(spans[i][1], xs[i] + 4));
      }
    }
  }

  const mixed = strip({
    domain: [0, 1.5],
    marks: [
      { at: 1.03, tip: "a" },
      { at: 1.06, tip: "b" },
      { at: 1.4, tip: "c" },
    ],
    dots: [],
  });
  const mm = [...mixed.querySelectorAll(".mark")];
  const [ml0, mr0] = markSpan(mm[0], 190);
  const [ml1, mr1] = markSpan(mm[1], 190);
  const [ml2, mr2] = markSpan(mm[2], 190);
  const xm = [1.03, 1.06, 1.4].map((v) => xOf(0, 1.5, 26, 26, v, 190));
  assert.ok(near(ml0, xm[0] - 4));
  assert.ok(near(mr0, (xm[0] + xm[1]) / 2));
  assert.ok(close(mr0, ml1));
  assert.ok(near(mr1, xm[1] + 4), "far right side stays unclamped");
  assert.ok(near(ml2, xm[2] - 4) && near(mr2, xm[2] + 4));

  // Marks right at the scale's edges (both auto-fitted EDGE=8 and explicit
  // domain with close edge pairs) stay strictly inside [0, w] and split cleanly.
  const autoEdges = strip({
    dots: [{ value: 0 }, { value: 1 }],
    marks: [
      { at: 0, tip: "left edge" },
      { at: 1, tip: "right edge" },
    ],
  });
  const ae = [...autoEdges.querySelectorAll(".mark")];
  for (const w of [60, 190, 1200]) {
    const [l0, r0] = markSpan(ae[0], w);
    const [l1, r1] = markSpan(ae[1], w);
    assert.ok(close(l0, 4) && close(r0, 12), `left edge at w=${w}`);
    assert.ok(close(l1, w - 12) && close(r1, w - 4), `right edge at w=${w}`);
  }

  const closeEdges = strip({
    domain: [0, 1.5],
    marks: [
      { at: 0, tip: "lo0" },
      { at: 0.02, tip: "lo1" },
      { at: 1.48, tip: "hi0" },
      { at: 1.5, tip: "hi1" },
    ],
    dots: [],
  });
  const ce = [...closeEdges.querySelectorAll(".mark")];
  for (const w of [60, 190, 1200]) {
    const xs = [0, 0.02, 1.48, 1.5].map((v) => xOf(0, 1.5, 26, 26, v, w));
    const spans = ce.map((m) => markSpan(m, w));
    for (let i = 0; i < 4; i++) {
      assert.ok(spans[i][0] >= 0 && spans[i][1] <= w);
      assert.ok(spans[i][0] < xs[i] && xs[i] < spans[i][1]);
      if (i > 0) assert.ok(spans[i - 1][1] <= spans[i][0] + 1e-4);
    }
  }
});

test("coincident marks merge into one pin with distinct non-empty tips joined by '; '", () => {
  const host = strip({
    domain: [0, 1.5],
    limits: { high: 1 },
    marks: [
      { at: 1.25, tip: "M1: V_GB: at most 1.25" },
      { at: 1.25, tip: null },
      { at: 1.25, tip: "" },
      { at: 1.25, tip: "M2: V_GS: at most 1.25" },
      { at: 1.25, tip: "M1: V_GB: at most 1.25" },
      { at: -0, tip: "neg zero" },
      { at: 0, tip: "pos zero" },
      { at: 0.5, tip: null },
      { at: 0.5, tip: "" },
    ],
    dots: [],
  });
  const marks = [...host.querySelectorAll(".mark")];
  const pins = [...host.querySelectorAll(".mark-pin")];
  assert.equal(marks.length, 3);
  assert.equal(pins.length, 3);
  assert.equal(marks[0].getAttribute("data-tip"), "neg zero; pos zero");
  assert.equal(marks[1].hasAttribute("data-tip"), false);
  assert.equal(
    marks[2].getAttribute("data-tip"),
    "M1: V_GB: at most 1.25; M2: V_GS: at most 1.25",
  );
  // Draws identically after a round trip through JSON.
  const copy = JSON.parse(
    JSON.stringify({
      domain: [0, 1.5],
      limits: { high: 1 },
      marks: [
        { at: 1.25, tip: "M1: V_GB: at most 1.25" },
        { at: 1.25, tip: "M2: V_GS: at most 1.25" },
      ],
      dots: [],
    }),
  );
  assert.equal(
    strip(copy).querySelector(".mark").getAttribute("data-tip"),
    "M1: V_GB: at most 1.25; M2: V_GS: at most 1.25",
  );
});

test("a mark without a tip has no data-tip and no hover area, and bounds its tipped neighbors' at the midpoints", () => {
  const host = strip({
    domain: [0, 1.5],
    limits: { high: 1 },
    marks: [
      { at: 1.03, tip: "first" },
      { at: 1.04, tip: null },
      { at: 1.06, tip: "second" },
    ],
    dots: [],
  });
  const marks = [...host.querySelectorAll(".mark")];
  const pins = [...host.querySelectorAll(".mark-pin")];
  assert.equal(marks.length, 3);
  assert.equal(pins.length, 3);
  assert.equal(marks[0].getAttribute("data-tip"), "first");
  assert.equal(marks[1].hasAttribute("data-tip"), false);
  assert.equal(marks[2].getAttribute("data-tip"), "second");
  // The untipped mark at 1.04 has no hover area of its own, but neither
  // neighbour's reaches past the midpoint to its pin: pointing at it shows
  // the strip's tip, not a neighbour's.
  const w = 190;
  const at = (v) => 26 + ((w - 52) * v) / 1.5;
  const [l0, r0] = markSpan(marks[0], w);
  const [l2, r2] = markSpan(marks[2], w);
  const near = (a, b) => Math.abs(a - b) < 0.01;
  assert.ok(near(l0, at(1.03) - 4));
  assert.ok(near(r0, at(1.035)), `r0 stops halfway to the untipped pin: ${r0}`);
  assert.ok(
    near(l2, at(1.05)),
    `l2 starts halfway from the untipped pin: ${l2}`,
  );
  assert.ok(
    r0 < at(1.04) && at(1.04) < l2,
    "the untipped pin is in no hover area",
  );
  assert.ok(near(r2, at(1.06) + 4));
  assert.equal(marks[1].style.right, "");
});

test("a strip with no marks produces the exact same DOM as before", () => {
  const plain = strip({
    mode: "scale",
    tip: "shown on margin",
    limits: { low: 0.8, high: 1.0 },
    dots: [
      { id: 0, value: 0.9, typical: true, tip: "nom: 0.9" },
      { id: 1, value: 1.05, failing: true, worst: true, tip: "worst: 1.05" },
    ],
    comparison: {
      kind: "range",
      low: 0.82,
      high: 0.96,
      tip: "base: 0.82 to 0.96",
      typical: { at: 0.89, tip: "base nom: 0.89" },
    },
    estimate: { from: 0.98, to: 1.05, tip: "est" },
  });
  assert.equal(
    plain.outerHTML,
    '<div class="lv-strip" data-tip="shown on margin">' +
      '<div class="zone" style="left:0;width:14px"></div>' +
      '<div class="lim" style="left:14px"></div>' +
      '<div class="zone" style="left:calc(14px + (100% - 28px) * 0.8);right:0"></div>' +
      '<div class="lim" style="left:calc(14px + (100% - 28px) * 0.8)"></div>' +
      '<div class="rng o" style="left:calc(14px + (100% - 28px) * 0.08);width:calc(0px + (100% - 28px) * 0.56)" data-tip="base: 0.82 to 0.96"></div>' +
      '<div class="otyp" style="left:calc(14px + (100% - 28px) * 0.36)" data-tip="base nom: 0.89"></div>' +
      '<div class="rng c" style="left:calc(14px + (100% - 28px) * 0.4);width:calc(0px + (100% - 28px) * 0.6)"></div>' +
      '<div class="est" style="left:calc(14px + (100% - 28px) * 0.72);width:calc(0px + (100% - 28px) * 0.28)" data-tip="est"></div>' +
      '<div class="dot typ1 pickable" style="left:calc(14px + (100% - 28px) * 0.4)" data-tip="nom: 0.9"></div>' +
      '<div class="dot out w pickable" style="left:calc(14px + (100% - 28px) * 1)" data-tip="worst: 1.05"></div>' +
      "</div>",
  );
  // Explicit domain with empty marks array also emits no mark or pin nodes.
  const emptyMarks = strip({
    domain: [0, 1.5],
    limits: { high: 1 },
    marks: [],
    dots: [{ id: 0, value: 0.5 }],
  });
  assert.equal(emptyMarks.querySelectorAll(".mark, .mark-pin").length, 0);
  assert.equal(
    emptyMarks.outerHTML,
    strip({
      domain: [0, 1.5],
      limits: { high: 1 },
      dots: [{ id: 0, value: 0.5 }],
    }).outerHTML,
  );
});

test("keyboard mode adds one tab stop only when something is reachable, and off gives the exact old DOM", () => {
  const baseDesc = {
    mode: "scale",
    tip: "overall strip tip",
    domain: [0, 1.5],
    limits: { high: 1 },
    marks: [{ at: 1.2, tip: "accepted: 1.2" }],
    dots: [{ id: 0, value: 0.5, tip: "M1: 0.5" }],
  };
  const expectedOldDom =
    '<div class="lv-strip" data-tip="overall strip tip">' +
    '<div class="zone" style="left:calc(26px + (100% - 52px) * 0.66667);right:0"></div>' +
    '<div class="lim" style="left:calc(26px + (100% - 52px) * 0.66667)"></div>' +
    '<div class="mark" style="left:max(0px, 22px + (100% - 52px) * 0.8);right:max(0px, 22px + (100% - 52px) * 0.2)" data-tip="accepted: 1.2"></div>' +
    '<svg class="mark-pin" style="left:calc(26px + (100% - 52px) * 0.8)" viewBox="0 0 7 22" aria-hidden="true">' +
    '<line class="stem" x1="3.5" y1="2.2" x2="3.5" y2="22"></line>' +
    '<polygon class="head" points="2.1,0 4.9,0 3.5,3.4"></polygon>' +
    "</svg>" +
    '<div class="dot pickable" style="left:calc(26px + (100% - 52px) * 0.33333)" data-tip="M1: 0.5"></div>' +
    "</div>";
  const off = strip(baseDesc);
  const explicitOff = strip({ ...baseDesc, keyboard: false });
  assert.equal(off.outerHTML, expectedOldDom);
  assert.equal(explicitOff.outerHTML, expectedOldDom);
  assert.equal(off.hasAttribute("tabindex"), false);
  assert.equal(off.hasAttribute("role"), false);
  assert.equal(off.hasAttribute("aria-label"), false);

  // With keyboard: true, nothing pickable and no tipped mark -> NOT a tab stop.
  const unreachable = strip({
    domain: [0, 1.5],
    limits: { high: 1 },
    marks: [{ at: 1.2, tip: null }],
    dots: [{ id: null, value: 0.5, tip: null }],
    keyboard: true,
    label: "Empty",
  });
  assert.equal(unreachable.hasAttribute("tabindex"), false);
  assert.equal(unreachable.hasAttribute("role"), false);
  assert.equal(unreachable.hasAttribute("aria-label"), false);

  // A strip with only a tipped mark IS reachable (one tab stop).
  const markOnly = strip({
    domain: [0, 1.5],
    limits: { high: 1 },
    marks: [{ at: 1.2, tip: "accepted: 1.2" }],
    dots: [],
    keyboard: true,
    label: "Bounds",
  });
  assert.equal(markOnly.getAttribute("tabindex"), "0");
  assert.equal(markOnly.getAttribute("role"), "listbox");
  assert.equal(markOnly.getAttribute("aria-orientation"), "horizontal");
  assert.equal(markOnly.getAttribute("aria-label"), "Bounds strip (1 mark)");
  const markOpt = markOnly.querySelector('[role="option"]');
  assert.ok(markOpt && markOpt.classList.contains("mark"));
  assert.equal(markOpt.getAttribute("aria-label"), "accepted: 1.2");
  assert.equal(markOpt.getAttribute("aria-posinset"), "1");
  assert.equal(markOpt.getAttribute("aria-setsize"), "1");
  assert.equal(markOpt.getAttribute("aria-disabled"), "true");

  // A strip with dots and a tipped mark exposes listbox/option ARIA, sets
  // aria-posinset / aria-setsize from stop order (not DOM stacking order),
  // and uses desc.tip as aria-description.
  const on = strip({ ...baseDesc, keyboard: true, label: "Voltages" });
  assert.equal(on.getAttribute("tabindex"), "0");
  assert.equal(on.getAttribute("role"), "listbox");
  assert.equal(on.getAttribute("aria-orientation"), "horizontal");
  assert.equal(on.getAttribute("aria-label"), "Voltages strip (1 dot, 1 mark)");
  assert.equal(on.getAttribute("aria-description"), "overall strip tip");
  assert.equal(
    on.querySelectorAll("[tabindex]").length,
    0,
    "no inner tab stops",
  );
  const opts = [...on.querySelectorAll('[role="option"]')];
  assert.equal(opts.length, 2);
  // In DOM order the mark precedes the dot, while on the scale the dot (0.5)
  // is stop 1 and the mark (1.2) is stop 2.
  assert.ok(opts[0].classList.contains("mark"));
  assert.equal(opts[0].getAttribute("aria-posinset"), "2");
  assert.equal(opts[0].getAttribute("aria-setsize"), "2");
  assert.ok(opts[1].classList.contains("dot"));
  assert.equal(opts[1].getAttribute("aria-posinset"), "1");
  assert.equal(opts[1].getAttribute("aria-setsize"), "2");
  // Decorative children carry aria-hidden="true".
  assert.equal(on.querySelector(".zone").getAttribute("aria-hidden"), "true");
  assert.equal(on.querySelector(".lim").getAttribute("aria-hidden"), "true");
});

test("keyboard arrows walk dots and tipped marks in scale order, tie-break equal positions in array order, handle beyond-scale and close marks, and emit TIP_EVENT", () => {
  const host = strip({
    domain: [0, 10],
    limits: { high: 8 },
    marks: [
      { at: 8.5, tip: "mark A" },
      { at: 8.51, tip: "mark B" },
      { at: 9.0, tip: null },
      { at: 5.0, tip: "mark at tie" },
    ],
    dots: [
      { id: "hi-inf", beyond: "high", tip: "beyond +inf" },
      { id: "hi-12", value: 12, tip: "beyond 12" },
      { id: "tie-first", value: 5.0, tip: "dot 5 first" },
      { id: "lo-neg", value: -2, tip: "beyond -2" },
      { id: "lo-inf", beyond: "low", tip: "beyond -inf" },
      { id: "tie-second", value: 5.0, tip: "dot 5 second" },
      { id: null, value: 3.0, tip: "tipped unpickable" },
      { id: null, value: 4.0, tip: null },
    ],
    keyboard: true,
    label: "Mixed",
  });
  document.body.append(host);
  const tips = [];
  const pickDetails = [];
  let rowKeySeen = 0;
  const parent = document.createElement("div");
  parent.append(host);
  document.body.append(parent);
  parent.addEventListener(TIP_EVENT, (e) => tips.push(e.detail));
  parent.addEventListener(PICK_EVENT, (e) => pickDetails.push(e.detail));
  parent.addEventListener("keydown", () => {
    rowKeySeen++;
  });

  const press = (key) => {
    const ev = new dom.window.KeyboardEvent("keydown", {
      key,
      bubbles: true,
      cancelable: true,
    });
    host.dispatchEvent(ev);
    return ev;
  };
  const activeOption = () => {
    const id = host.getAttribute("aria-activedescendant");
    return id ? host.querySelector(`#${id}`) : null;
  };

  // Focus enters leftmost stop: explicit beyond-low (-Infinity).
  host.focus();
  const visited = [];
  const record = () => {
    const opt = activeOption();
    visited.push({
      label: opt.getAttribute("aria-label"),
      pos: opt.getAttribute("aria-posinset"),
      size: opt.getAttribute("aria-setsize"),
    });
  };
  record();
  for (let i = 0; i < 12; i++) {
    press("ArrowRight");
    const opt = activeOption();
    if (visited[visited.length - 1].label !== opt.getAttribute("aria-label")) {
      record();
    }
  }
  const expectedOrder = [
    "beyond -inf",
    "beyond -2",
    "tipped unpickable",
    "dot 5 first",
    "dot 5 second",
    "mark at tie",
    "mark A",
    "mark B",
    "beyond 12",
    "beyond +inf",
  ];
  assert.deepEqual(
    visited,
    expectedOrder.map((label, idx) => ({
      label,
      pos: String(idx + 1),
      size: String(expectedOrder.length),
    })),
  );
  assert.equal(rowKeySeen, 0, "arrow keys do not bubble to parent");

  // Home and End jump to the two ends; ArrowLeft moves backwards.
  press("Home");
  assert.equal(activeOption().getAttribute("aria-label"), "beyond -inf");
  press("End");
  assert.equal(activeOption().getAttribute("aria-label"), "beyond +inf");
  press("ArrowLeft");
  assert.equal(activeOption().getAttribute("aria-label"), "beyond 12");

  // Enter and Space on a pickable dot dispatch PICK_EVENT with the exact same
  // whole detail object as a pointer click (no extra fields).
  const hi12El = activeOption();
  hi12El.click();
  const clickDetail = pickDetails.pop();
  press("Enter");
  const enterDetail = pickDetails.pop();
  press(" ");
  const spaceDetail = pickDetails.pop();
  assert.deepEqual(clickDetail, { id: "hi-12" });
  assert.deepEqual(enterDetail, clickDetail);
  assert.deepEqual(spaceDetail, clickDetail);
  assert.deepEqual(Object.keys(enterDetail), Object.keys(clickDetail));
  assert.deepEqual(Object.keys(spaceDetail), Object.keys(clickDetail));

  // Move to a mark (mark B): Enter and Space do nothing and still stop
  // propagation.
  press("ArrowLeft");
  assert.equal(activeOption().getAttribute("aria-label"), "mark B");
  assert.ok(activeOption().classList.contains("mark"));
  assert.ok(activeOption().classList.contains("kbd"));
  const enterOnMark = press("Enter");
  const spaceOnMark = press(" ");
  assert.equal(enterOnMark.defaultPrevented, true);
  assert.equal(spaceOnMark.defaultPrevented, true);
  assert.deepEqual(pickDetails, [], "Enter/Space on mark pick nothing");

  // Move to unpickable tipped dot: Enter does nothing.
  press("Home");
  press("ArrowRight");
  press("ArrowRight");
  assert.equal(activeOption().getAttribute("aria-label"), "tipped unpickable");
  press("Enter");
  assert.deepEqual(pickDetails, [], "unpickable dot emits no pick");

  // First Escape exits inner state, clears tip and aria-activedescendant,
  // keeps focus on host, and stops propagation.
  const tipCountBeforeEsc = tips.length;
  const esc1 = press("Escape");
  assert.equal(esc1.defaultPrevented, true);
  assert.equal(host.getAttribute("aria-activedescendant"), null);
  assert.equal(host.classList.contains("kbd-active"), false);
  assert.equal(document.activeElement, host);
  assert.equal(tips.length, tipCountBeforeEsc + 1);
  assert.equal(tips[tips.length - 1].text, null);
  assert.equal(rowKeySeen, 0, "first Escape consumed by strip");

  // Enter while exited does nothing (and still does not bubble).
  press("Enter");
  assert.deepEqual(pickDetails, []);

  // Second Escape bubbles to parent so an enclosing view can close a row.
  const esc2 = press("Escape");
  assert.equal(esc2.defaultPrevented, false);
  assert.equal(rowKeySeen, 1, "second Escape bubbles out of strip");

  // With nothing picked, ArrowRight re-enters at the first stop.
  press("ArrowRight");
  assert.equal(activeOption().getAttribute("aria-label"), "beyond -inf");

  // With a dot picked, setPick syncs aria-selected, AND both re-entering
  // after Escape (ArrowRight / ArrowLeft) and re-focusing start on the
  // picked dot.
  setPick(host, "hi-12");
  const pickedOpts = [...host.querySelectorAll('[aria-selected="true"]')];
  assert.equal(pickedOpts.length, 1);
  assert.equal(pickedOpts[0].getAttribute("aria-label"), "beyond 12");

  press("Escape");
  assert.equal(host.getAttribute("aria-activedescendant"), null);
  press("ArrowRight");
  assert.equal(
    activeOption().getAttribute("aria-label"),
    "beyond 12",
    "ArrowRight after Escape re-enters at the picked dot",
  );
  press("Escape");
  press("ArrowLeft");
  assert.equal(
    activeOption().getAttribute("aria-label"),
    "beyond 12",
    "ArrowLeft after Escape re-enters at the picked dot",
  );

  // Blur clears inner state and hides the tip; focusing again starts on the
  // currently picked dot.
  host.blur();
  assert.equal(host.getAttribute("aria-activedescendant"), null);
  assert.equal(tips[tips.length - 1].text, null);
  host.focus();
  assert.equal(activeOption().getAttribute("aria-label"), "beyond 12");
  assert.equal(tips[tips.length - 1].text, "beyond 12");

  // Primary mousedown does NOT preventDefault (so pointer focus flows to the
  // enclosing container just as without keyboard mode), clears keyboard active
  // state, drops tabindex during mousedown, and restores it on mouseup.
  const md = new dom.window.MouseEvent("mousedown", {
    button: 0,
    bubbles: true,
    cancelable: true,
  });
  host.dispatchEvent(md);
  assert.equal(md.defaultPrevented, false);
  assert.equal(host.hasAttribute("tabindex"), false);
  assert.equal(host.getAttribute("aria-activedescendant"), null);
  dom.window.dispatchEvent(
    new dom.window.MouseEvent("mouseup", { button: 0, bubbles: true }),
  );
  assert.equal(host.getAttribute("tabindex"), "0");

  // A right or a middle press too: neither gives the strip the focus, as a
  // strip that a script may focus could otherwise take it from the pointer.
  for (const button of [1, 2]) {
    host.dispatchEvent(
      new dom.window.MouseEvent("mousedown", {
        button,
        bubbles: true,
        cancelable: true,
      }),
    );
    assert.equal(host.hasAttribute("tabindex"), false, `button ${button}`);
    assert.equal(host.getAttribute("aria-activedescendant"), null);
    dom.window.dispatchEvent(
      new dom.window.MouseEvent("mouseup", { button, bubbles: true }),
    );
    assert.equal(host.getAttribute("tabindex"), "0", `button ${button}`);
  }

  parent.remove();
});

test("keyboard navigation scrolls an off-screen strip back into view and hides the tip if the anchor stays out of view", () => {
  const host = strip({
    domain: [0, 10],
    dots: [
      { id: 0, value: 2, tip: "dot zero" },
      { id: 1, value: 8, tip: "dot one" },
    ],
    keyboard: true,
    label: "Scroll",
  });
  document.body.append(host);
  const tips = [];
  host.addEventListener(TIP_EVENT, (e) => tips.push(e.detail));

  let offscreen = true;
  let scrollCalls = [];
  host.getBoundingClientRect = () =>
    offscreen
      ? {
          left: 10,
          top: -300,
          right: 200,
          bottom: -278,
          width: 190,
          height: 22,
        }
      : { left: 10, top: 240, right: 200, bottom: 262, width: 190, height: 22 };
  for (const dot of host.querySelectorAll(".dot")) {
    dot.getBoundingClientRect = () =>
      offscreen
        ? { left: 50, top: -290, right: 58, bottom: -282, width: 8, height: 8 }
        : { left: 50, top: 250, right: 58, bottom: 258, width: 8, height: 8 };
  }
  host.scrollIntoView = (opts) => {
    scrollCalls.push(opts);
    offscreen = false;
  };

  // Focus while scrolled above viewport -> scrolls host into view, then emits
  // the in-viewport tip coordinates.
  host.focus();
  assert.equal(scrollCalls.length, 1);
  assert.deepEqual(scrollCalls[0], { block: "center", inline: "nearest" });
  assert.equal(tips[tips.length - 1].text, "dot zero");
  assert.equal(tips[tips.length - 1].y, 254);

  // Already in view -> next arrow does not call scrollIntoView again.
  host.dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "ArrowRight",
      bubbles: true,
    }),
  );
  assert.equal(scrollCalls.length, 1);
  assert.equal(tips[tips.length - 1].text, "dot one");

  // If the strip cannot be scrolled into view (anchor stays completely outside
  // the viewport), emit a null tip instead of clamping at the viewport edge.
  offscreen = true;
  host.scrollIntoView = () => {};
  host.dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "ArrowLeft",
      bubbles: true,
    }),
  );
  assert.equal(tips[tips.length - 1].text, null);

  host.remove();
});

test("keyboard mode works in even mode and updates cleanly when update() toggles keyboard or dots", () => {
  const host = strip({
    mode: "even",
    dots: [{ id: 0, tip: "first" }, null, { id: 2, tip: "third" }],
    keyboard: true,
    label: "Settled",
  });
  document.body.append(host);
  const picks = [];
  host.addEventListener(PICK_EVENT, (e) => picks.push(e.detail.id));

  host.focus();
  assert.equal(
    host
      .querySelector(`#${host.getAttribute("aria-activedescendant")}`)
      .getAttribute("aria-label"),
    "first",
  );
  host.dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "ArrowRight",
      bubbles: true,
    }),
  );
  host.dispatchEvent(
    new dom.window.KeyboardEvent("keydown", { key: "Enter", bubbles: true }),
  );
  assert.deepEqual(picks, [2]);

  // Turning keyboard off via update() removes tabindex and all ARIA attributes.
  update(host, {
    mode: "even",
    dots: [{ id: 0, tip: "first" }],
    keyboard: false,
  });
  assert.equal(hasStops(host), false);
  assert.equal(host.hasAttribute("tabindex"), false);
  assert.equal(host.hasAttribute("role"), false);
  assert.equal(host.hasAttribute("aria-activedescendant"), false);
  assert.equal(host.querySelector('[role="option"]'), null);
  host.remove();
});

test("tabStop: false makes the strip script-focusable only, hasStops reports reachability, EXIT_EVENT fires on Left-at-start and Escape, and Up/Down bubble", () => {
  const nonStrip = document.createElement("div");
  assert.equal(hasStops(nonStrip), false);

  const off = strip({
    domain: [0, 10],
    dots: [{ id: 0, value: 2, tip: "a" }],
    tabStop: false,
  });
  assert.equal(hasStops(off), false);
  assert.equal(off.hasAttribute("tabindex"), false);

  const emptyKbd = strip({
    domain: [0, 10],
    dots: [{ id: null, value: 2, tip: null }],
    keyboard: true,
    tabStop: false,
  });
  assert.equal(hasStops(emptyKbd), false);
  assert.equal(emptyKbd.hasAttribute("tabindex"), false);

  const parent = document.createElement("div");
  const disc = document.createElement("button");
  disc.type = "button";
  const host = strip({
    domain: [0, 10],
    dots: [
      { id: 0, value: 2, tip: "first" },
      { id: 1, value: 8, tip: "second" },
    ],
    keyboard: true,
    tabStop: false,
    label: "Embedded",
  });
  parent.append(disc, host);
  document.body.append(parent);

  assert.equal(hasStops(host), true);
  assert.equal(host.getAttribute("tabindex"), "-1");
  assert.equal(host.getAttribute("role"), "listbox");

  // Primary mousedown drops tabindex and restores "-1" (not "0") on mouseup.
  host.dispatchEvent(
    new dom.window.MouseEvent("mousedown", { button: 0, bubbles: true }),
  );
  assert.equal(host.hasAttribute("tabindex"), false);
  dom.window.dispatchEvent(
    new dom.window.MouseEvent("mouseup", { button: 0, bubbles: true }),
  );
  assert.equal(host.getAttribute("tabindex"), "-1");

  const exits = [];
  const bubbledKeys = [];
  const tips = [];
  parent.addEventListener(TIP_EVENT, (e) => tips.push(e.detail));
  parent.addEventListener("keydown", (e) => bubbledKeys.push(e.key));
  const onExit = (e) => {
    exits.push({
      reason: e.detail.reason,
      cancelable: e.cancelable,
      bubbles: e.bubbles,
      composed: e.composed,
    });
  };
  parent.addEventListener(EXIT_EVENT, onExit);

  const press = (key) =>
    host.dispatchEvent(
      new dom.window.KeyboardEvent("keydown", {
        key,
        bubbles: true,
        cancelable: true,
      }),
    );

  // Without an exit handler moving focus, ArrowLeft at stop 0 dispatches
  // EXIT_EVENT({ reason: "left" }) and keeps stop 0 active on host.
  host.focus();
  assert.equal(
    host
      .querySelector(`#${host.getAttribute("aria-activedescendant")}`)
      .getAttribute("aria-label"),
    "first",
  );
  press("ArrowLeft");
  assert.deepEqual(exits, [
    { reason: "left", cancelable: true, bubbles: true, composed: true },
  ]);
  assert.equal(document.activeElement, host);
  assert.equal(
    host
      .querySelector(`#${host.getAttribute("aria-activedescendant")}`)
      .getAttribute("aria-label"),
    "first",
  );

  // ArrowUp and ArrowDown are not intercepted and bubble to parent.
  press("ArrowDown");
  press("ArrowUp");
  assert.deepEqual(bubbledKeys, ["ArrowDown", "ArrowUp"]);

  // Escape dispatches EXIT_EVENT({ reason: "escape" }) after clearing active
  // state and tip.
  press("ArrowRight");
  assert.equal(
    host
      .querySelector(`#${host.getAttribute("aria-activedescendant")}`)
      .getAttribute("aria-label"),
    "second",
  );
  press("Escape");
  assert.equal(exits.length, 2);
  assert.equal(exits[1].reason, "escape");
  assert.equal(host.getAttribute("aria-activedescendant"), null);
  assert.equal(tips[tips.length - 1].text, null);

  // With an enclosing view handling EXIT_EVENT by focusing `disc`, both
  // ArrowLeft at stop 0 and Escape move focus back to `disc` and hide the tip.
  parent.addEventListener(EXIT_EVENT, (e) => {
    e.preventDefault();
    disc.focus();
  });
  host.blur();
  host.focus();
  assert.equal(tips[tips.length - 1].text, "first");
  press("ArrowLeft");
  assert.equal(document.activeElement, disc);
  assert.equal(host.getAttribute("aria-activedescendant"), null);
  assert.equal(tips[tips.length - 1].text, null);

  host.focus();
  press("ArrowRight");
  assert.equal(tips[tips.length - 1].text, "second");
  press("Escape");
  assert.equal(document.activeElement, disc);
  assert.equal(host.getAttribute("aria-activedescendant"), null);
  assert.equal(tips[tips.length - 1].text, null);

  parent.remove();
});
