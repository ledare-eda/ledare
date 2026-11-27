// Plots: a family of many faint curves.
// Of js/plot.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  CURVES,
  RESULTS,
  cell,
  check,
  curveTab,
  curves,
  line,
  load,
  ranked,
  specView,
  viewOf,
} from "./testing.mjs";

test("a family of many faint curves is shaded by how many: each fainter, all together no darker than a few", async () => {
  const eight = [];
  for (const corner of ["tt", "ss", "ff", "fs"])
    for (const t of [-40, 125])
      eight.push([
        corner + ", " + (t < 0 ? "−40" : "125") + " °C",
        corner,
        "",
        t,
        1,
        1.8,
        "",
      ]);
  const stage = (after) => {
    const k = after ? 0.97 : 1;
    const found = check(after);
    found.lines = found.lines.filter((l) => l.l !== "high");
    found.lines[0] = line(
      "response",
      "gain",
      eight.map((_, i) => cell(k * (34 - i / 4), 30, null)),
      { u: "dB", du: "dB", lim: "≥ 30 dB", bm: 1 },
    );
    ranked(found.lines);
    found.err = [];
    const cv = curves(k);
    for (let i = 4; i < 8; i++)
      cv.calls["response/" + i + "/gain"] =
        cv.calls["response/" + (i - 4) + "/gain"];
    return { ...found, cv };
  };
  const data = JSON.parse(JSON.stringify(RESULTS));
  data.tests.response.c = eight;
  delete data.tests.response.e.high;
  data.results = { s: stage(false), x: stage(true) };
  const dom = await load(specView("a", "response/gain@0", false, data));
  const [magnitude] = curveTab(
    viewOf(dom.window.document, "a"),
  ).querySelectorAll("svg.plot");
  const group = magnitude.querySelector("g.famg");
  assert.ok(group, "the family in a group");
  assert.equal(group.querySelectorAll("polyline.fam").length, 7);
  assert.equal(magnitude.querySelectorAll("polyline.fam").length, 7);
  const shade = Number(group.getAttribute("opacity"));
  const each = Number(group.querySelector("polyline.fam").style.opacity);
  // One curve alone fainter than a few's .32, yet seen; where all of them
  // overlap, no darker than the group's shade.
  assert.ok(shade * each < 0.32 && shade * each > 0.15, String(shade * each));
  assert.ok(shade <= 0.6, String(shade));
  // A family of three, as ever: each at its CSS's .32, no group.
  const few = await load(specView("b", "response/gain@1", false, CURVES));
  const plot = curveTab(viewOf(few.window.document, "b")).querySelector(
    "svg.plot",
  );
  assert.equal(plot.querySelector("g.famg"), null);
  assert.equal(plot.querySelectorAll("polyline.fam").length, 3);
  assert.equal(plot.querySelector("polyline.fam").style.opacity, "");
});
