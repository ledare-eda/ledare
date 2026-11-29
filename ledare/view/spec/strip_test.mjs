// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The strips: each line's description for the shared widget
// (ledare/view/common/strip), its forbidden side's band, what redraws
// them, and a dot's click.
// Of js/strip.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  RESULTS,
  across,
  button,
  cells,
  chosen,
  click,
  load,
  pane,
  row,
  specView,
  unitView,
  viewOf,
} from "./testing.mjs";

test("a line's strip: its limit, a dot a condition, the other check's range", async () => {
  const dom = await load(specView("a", "", false));
  const root = viewOf(dom.window.document, "a");
  const gain = row(root, "response/gain").querySelector(".lv-strip");
  assert.equal(gain.querySelectorAll(".dot").length, 4);
  assert.equal(gain.querySelectorAll(".zone").length, 1);
  assert.ok(
    gain.querySelector(".rng.o").dataset.tip.startsWith("Before layout: "),
  );
  // No condition of response is the nominal one: no ring.
  assert.equal(gain.querySelectorAll(".dot.typ1, .otyp").length, 0);
  assert.equal(
    gain.querySelectorAll(".dot")[0].dataset.tip,
    "tt, −40 °C: 32.98 dB (margin +2.98)",
  );
  // A two-sided limit hatches both sides; its failing condition is out.
  const level = row(root, "sweep/level").querySelector(".lv-strip");
  assert.equal(level.querySelectorAll(".zone").length, 2);
  assert.equal(level.querySelectorAll(".dot.out").length, 1);
  // A limit by condition: drawn on the margin, which the hover says.
  const high = row(root, "response/high");
  assert.ok(high.querySelector(".lv-strip").dataset.tip.includes("margin"));
  assert.equal(cells(high)[1].textContent, "≥ 1.5 to 1.62");
  assert.equal(high.querySelector(".unit").textContent, "V");
  assert.equal(cells(high)[3].textContent, "✕ error");
  // A statistic's estimate stretches to its bound; one condition, the
  // other check's value a ring; the nominal condition of one isn't ringed.
  const spread = row(root, "mismatch/spread").querySelector(".lv-strip");
  assert.ok(spread.querySelector(".est"));
  assert.ok(spread.querySelector(".odot"));
  assert.equal(spread.querySelectorAll(".typ1").length, 0);
  // A functional check holds or not.
  const settled = row(root, "sweep/settled");
  assert.ok(settled.querySelector(".lv-strip.even"));
  assert.equal(cells(settled)[1].textContent, "holds true");
  assert.equal(cells(settled)[3].textContent, "false");
});

test("a strip's forbidden side is a band of fixed width, widened only as far as a failing value needs", async () => {
  const dom = await load(specView("a", "", false));
  const root = viewOf(dom.window.document, "a");
  const close = (a, b) => Math.abs(a - b) < 1e-6;
  // gain passes its lower limit: its band is 14 px wide at any width, its
  // limit at its edge, its values in the room beside it.
  const gain = row(root, "response/gain").querySelector(".lv-strip");
  const [zone] = gain.querySelectorAll(".zone");
  for (const width of [200, 1200]) {
    assert.ok(close(across(zone.style.width, width), 14), zone.style.width);
    assert.ok(close(across(gain.querySelector(".lim").style.left, width), 14));
    for (const dot of gain.querySelectorAll(".dot")) {
      const x = across(dot.style.left, width);
      assert.ok(x >= 14 && x <= width - 8, dot.style.left);
    }
  }
  // level's two-sided limit: a band at each edge; a value past the upper
  // limit widens that band as far as it needs, at its true place, the
  // strip's end.
  const level = row(root, "sweep/level").querySelector(".lv-strip");
  const [low, high] = level.querySelectorAll(".zone");
  const out = level.querySelector(".dot.out");
  for (const width of [200, 1200]) {
    assert.ok(close(across(low.style.width, width), 14));
    const band = width - across(high.style.left, width);
    assert.ok(band > 14, String(band));
    assert.ok(close(across(out.style.left, width), width - 14));
  }
  // A line drawn in margins: its band at the margin's 0, 14 px.
  const margins = row(root, "response/high").querySelector(".zone");
  assert.ok(close(across(margins.style.width, 900), 14));
});

test("a change of line, condition or tab redraws no strip; a sort or a stage redraws them, the chosen dot kept", async () => {
  const dom = await load(specView("a", "response/gain", false));
  const root = viewOf(dom.window.document, "a");
  // Mark every drawn dot; a strip redrawn anew replaces its dots.
  const mark = () => {
    for (const d of pane(root).querySelectorAll("td.stripcell .lv-strip .dot"))
      d.setAttribute("data-probe", "1");
  };
  const kept = () =>
    Array.from(
      pane(root).querySelectorAll("td.stripcell .lv-strip .dot"),
    ).filter((d) => d.hasAttribute("data-probe")).length;
  const all = pane(root).querySelectorAll("td.stripcell .lv-strip .dot").length;
  assert.ok(all >= 10, String(all));
  mark();
  await click(dom, cells(row(root, "sweep/level"))[0]);
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="1"]'));
  await click(dom, button(root, "tab", "how"));
  await click(dom, cells(row(root, "response/high"))[0]);
  assert.equal(kept(), all, "no strip drawn anew");
  // The chosen line's dot marked all the same.
  const picked = () =>
    Array.from(pane(root).querySelectorAll(".lv-strip .dot.pick")).map(
      (d) => d.closest("tr.row").dataset.line,
    );
  assert.deepEqual(picked(), ["response/high"]);
  // Another stage draws them anew, and keeps the chosen dot.
  await click(dom, button(root, "stage", "s"));
  assert.equal(kept(), 0);
  assert.deepEqual(picked(), ["response/high"]);
  await click(dom, button(root, "sort", "tight"));
  assert.deepEqual(picked(), ["response/high"]);
});

test("a strip's dot opens its line's detail at that condition, does not toggle the row, and lets the raw click keep propagating", async () => {
  const dom = await load(specView("a", "", false));
  const root = viewOf(dom.window.document, "a");
  let shadowClicks = 0;
  let pageClicks = 0;
  root.addEventListener("click", () => {
    shadowClicks++;
  });
  dom.window.document.addEventListener("click", () => {
    pageClicks++;
  });
  const dot = (line, i) =>
    row(root, line).querySelectorAll(".lv-strip .dot")[i];
  const first = dot("response/gain", 1);
  await click(dom, first);
  assert.equal(chosen(root), "response/gain");
  assert.equal(
    pane(root).querySelector(".rdetail .cgrid td.pick").dataset.cond,
    "1",
  );
  assert.ok(dot("response/gain", 1) === first, "the same dot");
  assert.ok(first.classList.contains("pick"));
  assert.equal(shadowClicks, 1, "raw click keeps bubbling out of the strip");
  // Clicking the same dot again with a composed click (as browsers dispatch)
  // keeps the row open (does not toggle it closed) and reaches document.
  first.dispatchEvent(
    new dom.window.MouseEvent("click", {
      bubbles: true,
      cancelable: true,
      composed: true,
    }),
  );
  await click(dom, dot("response/gain", 3));
  assert.equal(chosen(root), "response/gain", "still open");
  assert.equal(pageClicks, 1, "composed click reaches document listeners");
  assert.equal(shadowClicks, 3);
  assert.equal(
    pane(root).querySelector(".rdetail .cgrid td.pick").dataset.cond,
    "3",
  );
  // Another line's dot: that line, at that condition.
  await click(dom, dot("sweep/level", 2));
  assert.equal(chosen(root), "sweep/level");
  assert.equal(
    pane(root).querySelector(".rdetail .cgrid td.pick").dataset.cond,
    "2",
  );
});

// Plain-data strip descriptions built from spec-view rows (`stripDescription`).
unitView(RESULTS);
const { setR } = await import("./js/state.mjs");
setR({ stage: "x", sort: "spec", sel: null, cond: null });
const { model } = await import("./js/model.mjs");
const { stripDescription } = await import("./js/strip.mjs");
const { resolve: resolveStrip, strip: drawStrip } =
  await import("../common/strip/js/strip.mjs");

test("a line whose sampled estimate lies outside its values and limits stays inside the strip", () => {
  // Mirrors a line such as preamp's offset_3sigma / offset_mean where the
  // point estimate lies below the judged confidence bound and every
  // measured value and limit.
  const base = model().find((r) => r.key === "mismatch/spread");
  const rowWithLowEstimate = {
    ...base,
    lo: null,
    hi: 5,
    c: {
      ...base.c,
      worst: 0,
      cells: [
        {
          ...base.c.cells[0],
          v: 3.8,
          t: "3.8 mV",
          est: 2.1,
          estt: "2.1 mV",
          conf: 0.95,
          ok: true,
        },
        {
          ...base.c.cells[0],
          v: 4.2,
          t: "4.2 mV",
          est: undefined,
          ok: true,
        },
      ],
    },
    o: {
      ...base.o,
      worst: 0,
      cells: [
        { ...base.o.cells[0], v: 3.6, t: "3.6 mV", ok: true },
        { ...base.o.cells[0], v: 4.1, t: "4.1 mV", ok: true },
      ],
    },
  };
  const desc = stripDescription(rowWithLowEstimate);
  assert.deepEqual(JSON.parse(JSON.stringify(desc)), desc);
  assert.equal(desc.estimate.from, 2.1);
  assert.equal(desc.estimate.to, 3.8);
  const scale = resolveStrip(desc);
  assert.equal(scale.d0, 2.1);
  assert.equal(scale.d1, 5);
  const host = drawStrip(desc);
  const est = host.querySelector(".est");
  assert.ok(est);
  for (const width of [200, 1200]) {
    const left = across(est.style.left, width);
    const w = across(est.style.width, width);
    assert.ok(left >= 8 - 1e-5, `estimate starts inside strip: ${left}`);
    assert.ok(
      left + w <= width - 14 + 1e-5,
      `estimate ends inside strip: ${left + w}`,
    );
  }
});

test("stripDescription produces plain JSON descriptions for value, margin, holds, estimate and mixed rows", () => {
  const byKey = new Map(model().map((r) => [r.key, r]));

  const gain = stripDescription(byKey.get("response/gain"));
  assert.deepEqual(JSON.parse(JSON.stringify(gain)), gain);
  assert.equal(gain.mode, "scale");
  assert.deepEqual(gain.limits, { low: 30, high: null });
  assert.equal(gain.dots.length, 4);
  assert.equal(gain.dots[0].id, 0);
  assert.equal(gain.comparison.kind, "range");
  assert.equal(gain.estimate, null);

  const high = stripDescription(byKey.get("response/high"));
  assert.deepEqual(high.limits, { low: 0, high: null });
  assert.ok(high.tip.includes("margin"));
  // The fourth condition failed to simulate: kept as a null slot.
  assert.equal(high.dots[3], null);

  const spread = stripDescription(byKey.get("mismatch/spread"));
  assert.deepEqual(spread.limits, { low: null, high: 0.1 });
  assert.equal(spread.comparison.kind, "dot");
  assert.ok(spread.estimate && spread.estimate.from === 0.066);

  const settled = stripDescription(byKey.get("sweep/settled"));
  assert.equal(settled.mode, "even");
  assert.equal(settled.dots.length, 3);
  assert.equal(settled.dots[2].failing, true);

  // A line of mixed quantities gives an empty description.
  const mixed = stripDescription({
    ...byKey.get("response/gain"),
    c: { ...byKey.get("response/gain").c, mixed: "mixed units" },
  });
  assert.deepEqual(mixed, { mode: "scale", tip: null });
});
