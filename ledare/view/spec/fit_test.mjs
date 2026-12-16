// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Text that fits: the claim's and the readout's shorter forms.
// Of js/fit.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  click,
  levelGain,
  load,
  pane,
  row,
  specView,
  tick,
  unitView,
  viewOf,
} from "./testing.mjs";

test("an unmeasurable detail is fitted once visible and when its width changes independently of the window", async () => {
  const dom = await load(specView("a", "", false), "", { observers: true });
  const root = viewOf(dom.window.document, "a");
  const detail = pane(root).querySelector(".rdetail");
  const claim = detail.querySelector(".claim");
  const readout = detail.querySelector(".readout");
  const full = detail.querySelector(".full");
  let width = 0;
  Object.defineProperty(detail, "clientWidth", { get: () => width });
  for (const el of [claim, readout]) {
    Object.defineProperty(el, "clientWidth", { get: () => width });
    Object.defineProperty(el, "scrollWidth", {
      get: () => (width ? el.textContent.length * 7 : 0),
    });
  }
  await click(dom, row(root, "response/gain").querySelector(".disc"));
  assert.equal(full.style.display, "none");
  const fit = async (room) => {
    width = room;
    for (const observer of dom.window.resizeObservers)
      if (observer.targets.includes(detail)) observer.cb([]);
    await tick(dom);
  };
  await fit(200);
  assert.notEqual(claim.textContent, claim.title);
  assert.notEqual(full.style.display, "none");
  assert.equal(full.querySelector("code").textContent, claim.title);
  assert.ok(!readout.textContent.includes("before layout"));
  await fit(1000);
  assert.equal(claim.textContent, claim.title);
  assert.equal(full.style.display, "none");
  assert.ok(readout.textContent.includes("before layout"));
});

test("a claim too long for its line keeps its comparison and value at its end; the readout drops its relative figure, then the other check's value, never cutting a number", async () => {
  // gain as a level, whose margin in dB the readout writes with the
  // percentage that its unit says.
  const dom = await load(specView("a", "response/gain@1", false, levelGain()));
  const w = dom.window;
  // Widths as a browser would measure them: 7 px a character.
  const room = { claim: 1000, readout: 1000 };
  const kind = (e) =>
    e.classList.contains("claim")
      ? "claim"
      : e.classList.contains("readout")
        ? "readout"
        : null;
  Object.defineProperty(w.HTMLElement.prototype, "clientWidth", {
    configurable: true,
    get() {
      return kind(this) ? room[kind(this)] : 0;
    },
  });
  Object.defineProperty(w.HTMLElement.prototype, "scrollWidth", {
    configurable: true,
    get() {
      return kind(this) ? this.textContent.length * 7 : 0;
    },
  });
  const root = viewOf(w.document, "a");
  const claim = () => pane(root).querySelector(".rdetail code.claim");
  const readout = () => pane(root).querySelector(".rdetail .readout");
  const fit = async (c, r) => {
    room.claim = c;
    room.readout = r;
    w.dispatchEvent(new w.Event("resize"));
    await tick(dom);
  };
  const whole = "gain.gain at least r().min_gain = 30 dB";
  const wholeUnderMore = () =>
    pane(root).querySelector(".rdetail .dmore .full");
  await fit(1000, 1000);
  assert.equal(claim().textContent, whole);
  assert.equal(claim().title, whole);
  // Whole on its line: not said again under "more".
  assert.equal(wholeUnderMore().style.display, "none");
  const full = readout().textContent;
  assert.match(full, /\(≈ \+[\d.]+%\)/);
  assert.match(full, / · before layout /);
  // Short of room: the limit's expression goes first, then the value's
  // middle; the comparison and the value stay.
  await fit(200, 1000);
  assert.equal(claim().textContent, "gain.gain at least … = 30 dB");
  await fit(160, 1000);
  assert.ok(
    claim().textContent.endsWith(" at least … = 30 dB"),
    claim().textContent,
  );
  assert.ok(claim().textContent.includes("…"));
  assert.equal(claim().title, whole);
  // And under "more", whole.
  assert.notEqual(wholeUnderMore().style.display, "none");
  assert.equal(wholeUnderMore().querySelector("code").textContent, whole);
  // The readout: without its relative figure, then without the other
  // check's value; each a whole form.
  await fit(1000, (full.length - 4) * 7);
  assert.ok(!readout().textContent.includes("(≈"));
  assert.ok(readout().textContent.includes("before layout"));
  await fit(1000, (full.length - 30) * 7);
  assert.ok(!readout().textContent.includes("before layout"));
  // Ending on its whole margin, as the fixture writes it.
  assert.ok(/ \+0\.07$/.test(readout().textContent), readout().textContent);
});

// The forms themselves, on texts: the claim's, then the readout's.
unitView();
const { claimForms, readoutForms } = await import("./js/fit.mjs");

test("a claim's forms: whole, its limit's expression left out, then its expression shortened in the middle", () => {
  const forms = claimForms(
    "3 * sigma(offsets.offset) at most r().max_offset = 10.8 mV",
  );
  assert.equal(forms.length, 11);
  assert.equal(
    forms[0],
    "3 * sigma(offsets.offset) at most r().max_offset = 10.8 mV",
  );
  assert.equal(forms[1], "3 * sigma(offsets.offset) at most … = 10.8 mV");
  assert.equal(forms[2], "3 * sigma(of…ets.offset) at most … = 10.8 mV");
  // The shortest keeps 7 of its characters, 4 before the ellipsis.
  assert.equal(forms[10], "3 * …et) at most … = 10.8 mV");
  for (let i = 1; i < forms.length; i++) {
    assert.ok(forms[i].length < forms[i - 1].length, forms[i]);
    assert.ok(forms[i].endsWith(" at most … = 10.8 mV"), forms[i]);
  }
  // Nothing to leave out of a short claim, or of one without a comparison.
  assert.deepEqual(claimForms("ok holds"), ["ok holds"]);
  assert.deepEqual(claimForms("gain = 30 dB"), ["gain = 30 dB"]);
});

test("a readout's forms drop its relative figure, then the other check's value, then the condition's words", () => {
  const r = {
    cond: "tt, 27 °C",
    short: "tt",
    value: "30 dB",
    margin: "+3 dB",
    frac: "+10%",
    other: "before layout 31 dB",
    bad: true,
  };
  const text = (form) =>
    form
      .filter(Boolean)
      .map((e) => e.textContent)
      .join("");
  assert.deepEqual(readoutForms(r).map(text), [
    "tt, 27 °C 30 dB +3 dB (+10%) · before layout 31 dB",
    "tt, 27 °C 30 dB +3 dB · before layout 31 dB",
    "tt, 27 °C 30 dB +3 dB",
    "tt 30 dB +3 dB",
    "30 dB +3 dB",
  ]);
  // A failing value and margin in the failure's class, never cut.
  const [, value, margin] = readoutForms(r)[0];
  assert.equal(value.className, "bad");
  assert.equal(margin.className, "bad");
});
