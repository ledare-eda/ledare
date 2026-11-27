// The strips: a line's conditions on its scale, the forbidden side's band,
// what redraws them, a dot's click.
// Of js/strip.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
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
  const gain = row(root, "response/gain").querySelector(".strip");
  assert.equal(gain.querySelectorAll(".dot").length, 4);
  assert.equal(gain.querySelectorAll(".zone").length, 1);
  assert.ok(
    gain.querySelector(".rng.o").dataset.tip.startsWith("Before layout: "),
  );
  // No condition of response is the nominal one: no ring.
  assert.equal(gain.querySelectorAll(".dot.typ1, .otyp").length, 0);
  assert.equal(
    gain.querySelector('.dot[data-cond="0"]').dataset.tip,
    "tt, −40 °C: 32.98 dB (margin +2.98)",
  );
  // A two-sided limit hatches both sides; its failing condition is out.
  const level = row(root, "sweep/level").querySelector(".strip");
  assert.equal(level.querySelectorAll(".zone").length, 2);
  assert.equal(level.querySelectorAll(".dot.out").length, 1);
  // A limit by condition: drawn on the margin, which the hover says.
  const high = row(root, "response/high");
  assert.ok(high.querySelector(".strip").dataset.tip.includes("margin"));
  assert.equal(cells(high)[1].textContent, "≥ 1.5 to 1.62");
  assert.equal(high.querySelector(".unit").textContent, "V");
  assert.equal(cells(high)[3].textContent, "✕ error");
  // A statistic's estimate stretches to its bound; one condition, the
  // other check's value a ring; the nominal condition of one isn't ringed.
  const spread = row(root, "mismatch/spread").querySelector(".strip");
  assert.ok(spread.querySelector(".est"));
  assert.ok(spread.querySelector(".odot"));
  assert.equal(spread.querySelectorAll(".typ1").length, 0);
  // A functional check holds or not.
  const settled = row(root, "sweep/settled");
  assert.ok(settled.querySelector(".strip.holds"));
  assert.equal(cells(settled)[1].textContent, "holds true");
  assert.equal(cells(settled)[3].textContent, "false");
});

test("a strip's forbidden side is a band of fixed width, widened only as far as a failing value needs", async () => {
  const dom = await load(specView("a", "", false));
  const root = viewOf(dom.window.document, "a");
  const close = (a, b) => Math.abs(a - b) < 1e-6;
  // gain passes its lower limit: its band is 14 px wide at any width, its
  // limit at its edge, its values in the room beside it.
  const gain = row(root, "response/gain").querySelector(".strip");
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
  const level = row(root, "sweep/level").querySelector(".strip");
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
  // A mark that a strip drawn anew loses, as filling it in sets its
  // element's attributes to the drawing's.
  const mark = () => {
    for (const s of pane(root).querySelectorAll("td.stripcell > *"))
      s.setAttribute("data-probe", "1");
  };
  const kept = () =>
    Array.from(pane(root).querySelectorAll("td.stripcell > *")).filter((s) =>
      s.hasAttribute("data-probe"),
    ).length;
  const all = pane(root).querySelectorAll("td.stripcell > *").length;
  assert.ok(all >= 5, String(all));
  mark();
  await click(dom, cells(row(root, "sweep/level"))[0]);
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="1"]'));
  await click(dom, button(root, "tab", "how"));
  await click(dom, cells(row(root, "response/high"))[0]);
  assert.equal(kept(), all, "no strip drawn anew");
  // The chosen line's dot marked all the same.
  const picked = () =>
    Array.from(pane(root).querySelectorAll(".strip .dot.pick")).map(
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

test("a strip's dot opens its line's detail at that condition, or changes the open line's", async () => {
  const dom = await load(specView("a", "", false));
  const root = viewOf(dom.window.document, "a");
  const dot = (line, i) =>
    row(root, line).querySelector(`.strip .dot[data-cond="${i}"]`);
  const first = dot("response/gain", 1);
  await click(dom, first);
  assert.equal(chosen(root), "response/gain");
  assert.equal(
    pane(root).querySelector(".rdetail .cgrid td.pick").dataset.cond,
    "1",
  );
  assert.ok(dot("response/gain", 1) === first, "the same dot");
  assert.ok(first.classList.contains("pick"));
  await click(dom, dot("response/gain", 3));
  assert.equal(chosen(root), "response/gain", "still open");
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

// A strip's domain on numbers (`stripScale`).
unitView();
const { stripScale } = await import("./js/strip.mjs");
const value = (lo, hi) => ({ mode: "value", lo, hi });
const span = (row, values, n = values.length) => {
  const { d0, d1, left, right } = stripScale(row, values, n);
  return [d0, d1, left, right];
};

test("a strip's domain: one-sided and two-sided limits, a band beside each and a dot's room else", () => {
  // At least 1: the limit at the left with its band, the room for a dot at the right.
  assert.deepEqual(span(value(1, null), [2, 3]), [1, 3, 14, 8]);
  // Between 1 and 5: both bands, the limits the ends.
  assert.deepEqual(span(value(1, 5), [2, 3]), [1, 5, 14, 14]);
  // At most 5: the band at the right.
  assert.deepEqual(span(value(null, 5), [2, 3]), [2, 5, 8, 14]);
});

test("a failing value widens its band to its true place; a limit by condition is its margin's 0", () => {
  assert.deepEqual(span(value(1, 5), [0.5, 3]), [0.5, 5, 14, 14]);
  assert.deepEqual(span(value(1, 5), [2, 6]), [1, 6, 14, 14]);
  // Of margins, the bound is 0 at the left and nothing at the right.
  assert.deepEqual(span({ mode: "margin" }, [0.5, 1]), [0, 1, 14, 8]);
  assert.deepEqual(span({ mode: "margin" }, [-0.2, 1]), [-0.2, 1, 14, 8]);
});

test("one condition shows 0 where no lower limit is; one value is widened by a tenth; both checks share it", () => {
  assert.deepEqual(span(value(null, 5), [3], 1), [0, 5, 8, 14]);
  // Without a limit, one value alone.
  assert.deepEqual(span(value(null, null), [3], 2), [2.7, 3.3, 8, 8]);
  assert.deepEqual(span(value(null, null), [0], 2), [-0.1, 0.1, 8, 8]);
  // Both checks' values on one scale.
  assert.deepEqual(span(value(1, null), [2, 3, 4.5], 2), [1, 4.5, 14, 8]);
});
