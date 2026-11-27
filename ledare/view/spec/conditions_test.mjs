// The conditions: a grid of two axes, switches of the others, a list, the
// worst condition chosen.
// Of js/conditions.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  RESULTS,
  button,
  cell,
  cells,
  check,
  click,
  gridData,
  gridOfPage,
  line,
  load,
  lowered,
  pane,
  productOf,
  row,
  specView,
  switchesOf,
  unitView,
  viewOf,
} from "./testing.mjs";

test("each check's own worst condition is chosen where none is", async () => {
  // After layout the worst is ss, −40 °C; before it tt, 125 °C.
  const after = check(true);
  after.lines[0] = line(
    "response",
    "gain",
    [34, 33, 30.5, 32.5].map((v) => cell(v, 30, null)),
    { u: "dB", du: "dB", lim: "≥ 30 dB", bm: 1 },
  );
  const dom = await load(
    specView("a", "response/gain", false, {
      ...RESULTS,
      results: { s: check(false), x: after },
    }),
  );
  const root = viewOf(dom.window.document, "a");
  const sentence = () => pane(root).querySelector(".rdetail .readout").title;
  assert.ok(
    sentence().startsWith("ss, −40 °C, after layout: 30.5 dB"),
    sentence(),
  );
  assert.equal(pane(root).querySelector(".cgrid td.w").dataset.cond, "2");
  await click(dom, button(root, "stage", "s"));
  assert.ok(
    sentence().startsWith("tt, 125 °C, before layout: 31 dB"),
    sentence(),
  );
  assert.equal(pane(root).querySelector(".cgrid td.w").dataset.cond, "1");
  // A condition chosen stays chosen across the stages.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="0"]'));
  await click(dom, button(root, "stage", "x"));
  assert.ok(
    sentence().startsWith("tt, −40 °C, after layout: 34 dB"),
    sentence(),
  );
});

test("conditions of two axes are a grid with no switch", async () => {
  const conditions = productOf({
    corner: ["tt", "ss", "ff"],
    temperature: [-40, 27, 125],
  });
  const dom = await load(
    specView("a", "grid/x", false, gridData(conditions, lowered)),
  );
  const root = viewOf(dom.window.document, "a");
  assert.deepEqual(gridOfPage(root), {
    cols: ["−40 °C", "27 °C", "125 °C"],
    rows: ["tt", "ff", "ss"],
    worst: ["5"],
  });
  assert.deepEqual(switchesOf(root), []);
});

test("a third axis is a switch, which opens on the worst and follows the choice", async () => {
  const conditions = productOf({
    corner: ["tt", "ss", "ff"],
    temperature: [-40, 125],
    supply: [0.9, 1, 1.1],
  });
  const dom = await load(
    specView("a", "grid/x", false, gridData(conditions, lowered)),
  );
  const root = viewOf(dom.window.document, "a");
  // The worst, ss, 125 °C, 0.9x supply, is condition 9.
  assert.equal(pane(root).querySelector(".cgrid td.pick").dataset.cond, "9");
  assert.deepEqual(switchesOf(root), [
    ["supply", ["0.9x on worst", "nominal", "1.1x"]],
  ]);
  assert.deepEqual(gridOfPage(root), {
    cols: ["−40 °C", "125 °C"],
    rows: ["tt", "ff", "ss"],
    worst: ["9"],
  });
  // The switch to nominal: the same corner and temperature at it, and the
  // slice's worst marked, the switch still marking where the line's is.
  await click(
    dom,
    Array.from(pane(root).querySelectorAll(".switch button"))[1],
  );
  assert.equal(pane(root).querySelector(".cgrid td.pick").dataset.cond, "10");
  assert.deepEqual(switchesOf(root), [
    ["supply", ["0.9x worst", "nominal on", "1.1x"]],
  ]);
  assert.deepEqual(gridOfPage(root).worst, ["10"]);
  // A condition chosen elsewhere sets the switch: a dot in the strip.
  await click(dom, row(root, "grid/x").querySelectorAll(".lv-strip .dot")[17]);
  assert.deepEqual(switchesOf(root)[0][1], [
    "0.9x worst",
    "nominal",
    "1.1x on",
  ]);
  // Across conditions follows it: a line a corner against temperature at
  // 1.1x supply, the other supplies' faint behind.
  await click(dom, button(root, "tab", "across"));
  const plot = pane(root).querySelector(".rdetail svg.plot");
  assert.equal(plot.querySelectorAll("polyline.main").length, 1);
  assert.equal(plot.querySelectorAll("polyline.cor").length, 2);
  assert.equal(plot.querySelectorAll("polyline.fam").length, 6);
  assert.equal(plot.querySelectorAll("circle.pt").length, 6);
  assert.ok(
    pane(root)
      .querySelector(".rdetail .dright details.howread .fcap")
      .textContent.startsWith(
        "One line for each corner against temperature at 1.1x supply",
      ),
  );
});

test("four axes: two switches", async () => {
  const conditions = productOf({
    corner: ["tt", "ss"],
    temperature: [-40, 125],
    supply: [0.9, 1.1],
    iin: ["5 uA", "20 uA"],
  });
  const dom = await load(
    specView("a", "grid/x", false, gridData(conditions, lowered)),
  );
  const root = viewOf(dom.window.document, "a");
  assert.deepEqual(switchesOf(root), [
    ["supply", ["0.9x on worst", "1.1x"]],
    ["iin", ["5 uA", "20 uA on worst"]],
  ]);
  assert.equal(gridOfPage(root).rows.length, 2);
  assert.equal(gridOfPage(root).cols.length, 2);
});

test("two axes that aren't corner and temperature: the most values down, a number across", async () => {
  const conditions = productOf({
    supply: [0.9, 1, 1.1],
    iin: ["1 uA", "5 uA", "10 uA", "20 uA"],
  });
  const dom = await load(
    specView(
      "a",
      "grid/x",
      false,
      gridData(conditions, () => 1),
    ),
  );
  const root = viewOf(dom.window.document, "a");
  assert.deepEqual(gridOfPage(root).rows, ["1 uA", "5 uA", "10 uA", "20 uA"]);
  assert.deepEqual(gridOfPage(root).cols, [
    "0.9x supply",
    "nominal",
    "1.1x supply",
  ]);
});

test("conditions that are no full product are a list, its values whole", async () => {
  const conditions = productOf({
    corner: ["tt", "ss", "ff"],
    temperature: [-40, 125],
    supply: [0.9, 1, 1.1],
  }).slice(0, 17);
  const dom = await load(
    specView("a", "grid/x", false, gridData(conditions, lowered)),
  );
  const root = viewOf(dom.window.document, "a");
  assert.equal(gridOfPage(root), null);
  const list = pane(root).querySelector(".dleft .clistbox table.cgrid.list");
  assert.ok(list);
  // A name and its value: no column of a margin that the value tells.
  const first = list.querySelector(":scope > tbody > tr");
  assert.equal(cells(first).length, 2);
  assert.equal(cells(first)[0].className, "nm pick");
  assert.equal(cells(first)[0].title, "ss, 125 °C, 0.9x supply");
});

test("a condition stated twice and a cell of several evaluations say so on hover and in the detail", async () => {
  const conditions = productOf({
    corner: ["tt", "ss"],
    temperature: [-40, 125],
  });
  // The test states its first condition twice (the page's data's count);
  // at its second the report holds two evaluations under the line's label.
  conditions[0] = [
    ...conditions[0],
    2,
    "2 conditions of this test that the report records alike: supply scale 0.56 and 0.5600000000000002",
  ];
  const data = gridData(conditions, lowered);
  const gain = data.results.s.lines[0];
  gain.c[1].es = ["2.5 V, margin +2.5 V", "2.9 V, margin +2.9 V"];
  gain.c[3].ev = "the one nearest failing of 8, at [2]";
  const dom = await load(specView("a", "grid/x", false, data));
  const root = viewOf(dom.window.document, "a");
  const tipOf = (i) =>
    pane(root)
      .querySelector(`.dleft table.cgrid td[data-cond="${i}"]`)
      .getAttribute("data-tip") || "";
  assert.ok(
    tipOf(0).includes("Stated 2 times in this test's conditions."),
    tipOf(0),
  );
  assert.ok(
    tipOf(0).includes(
      "2 conditions of this test that the report records alike: supply scale 0.56 and 0.5600000000000002.",
    ),
    tipOf(0),
  );
  assert.ok(
    tipOf(1).includes("2 evaluations under this label at this condition."),
    tipOf(1),
  );
  assert.ok(!tipOf(2).includes("Stated"), tipOf(2));
  // A cell of `every(...)`, whose sentence the page's data calls `ev`, is
  // one evaluation, never one per character of its sentence.
  assert.ok(!tipOf(3).includes("evaluations"), tipOf(3));
  // The detail, at the condition chosen, lists every evaluation.
  await click(
    dom,
    pane(root).querySelector('.dleft table.cgrid td[data-cond="1"]'),
  );
  const said = pane(root).querySelector(".rdetail p.repeats");
  assert.ok(said, "the detail says it");
  assert.equal(
    said.textContent,
    "2 evaluations under this label at this condition: 2.5 V, margin +2.5 V; 2.9 V, margin +2.9 V. The cell shows the worst by the report's order.",
  );
  await click(
    dom,
    pane(root).querySelector('.dleft table.cgrid td[data-cond="0"]'),
  );
  assert.equal(
    pane(root).querySelector(".rdetail p.repeats").textContent,
    "Stated 2 times in this test's conditions; one condition, one cell. 2 conditions of this test that the report records alike: supply scale 0.56 and 0.5600000000000002.",
  );
});

test("a line of different quantities shows its evaluations in their own units, no worst and no strip", async () => {
  const conditions = productOf({ corner: ["tt", "ss"] });
  const data = gridData(conditions, lowered);
  const line = data.results.s.lines[0];
  line.mx =
    "The report gives this line no worst: its evaluations are of different quantities, in dB and fF, which its test's error says; each is written in its own unit.";
  line.u = "";
  line.w = -1;
  line.p = 0;
  line.c[0] = {
    ...line.c[0],
    t: "34 dB",
    or: 0,
    es: ["34 dB against ≥ 30 dB, passes"],
  };
  line.c[1] = {
    ...line.c[1],
    t: "2 fF",
    or: 0,
    ok: 0,
    es: ["2 fF against ≤ 1 fF, fails", "3 dB against ≥ 30 dB, fails"],
  };
  const dom = await load(specView("a", "grid/x", false, data));
  const root = viewOf(dom.window.document, "a");
  const mixed = row(root, "grid/x");
  assert.equal(
    mixed.querySelector(".judged").textContent,
    "✕ 2 evaluations of different quantities",
  );
  assert.equal(mixed.querySelector(".unit").textContent, "");
  assert.equal(mixed.querySelectorAll(".lv-strip .dot").length, 0);
  // The detail says why, and lists each in its own unit.
  assert.ok(
    pane(root)
      .querySelector(".rdetail p.repeats")
      .textContent.startsWith("The report gives this line no worst"),
  );
  const listed = Array.from(
    pane(root).querySelectorAll(".dleft .cgrid td[data-cond]"),
  ).map((td) => td.textContent);
  assert.ok(
    listed.includes("34 dB") && listed.includes("2 fF"),
    String(listed),
  );
  assert.ok(
    !Array.from(pane(root).querySelectorAll('.rdetail [data-set="tab"]')).some(
      (b) => b.dataset.v === "across",
    ),
  );
  // Each cell's own limit and verdict on hover, and in the detail; of a
  // cell of several, one of them, never "the worst".
  const tipOf = (i) =>
    pane(root)
      .querySelector(`.dleft .cgrid td[data-cond="${i}"]:not(.nm)`)
      .getAttribute("data-tip") || "";
  assert.ok(tipOf(0).includes("34 dB against ≥ 30 dB, passes."), tipOf(0));
  assert.ok(
    tipOf(1).includes("2 evaluations of different quantities."),
    tipOf(1),
  );
  await click(dom, pane(root).querySelector('.dleft .cgrid td[data-cond="1"]'));
  const said = pane(root).querySelector(".rdetail p.repeats").textContent;
  assert.ok(
    said.includes(
      "One of 2 evaluations of different quantities at this condition: 2 fF against ≤ 1 fF, fails; 3 dB against ≥ 30 dB, fails.",
    ),
    said,
  );
  assert.ok(!said.includes("worst by"), said);
  await click(dom, pane(root).querySelector('.dleft .cgrid td[data-cond="0"]'));
  assert.ok(
    pane(root)
      .querySelector(".rdetail p.repeats")
      .textContent.includes(
        "This condition's evaluation: 34 dB against ≥ 30 dB, passes.",
      ),
  );
});

// The grid's shape on conditions as the page's data holds them: [name,
// corner, passive corner, temperature, supply, ..., swept].
unitView();
const { gridOf, sliceOf } = await import("./js/conditions.mjs");
const product = (corners, temperatures, supplies = [1], swept = [""]) =>
  corners.flatMap((c) =>
    temperatures.flatMap((t) =>
      supplies.flatMap((v) =>
        swept.map((w) => [c + ", " + t, c, "", t, v, 1.8 * v, w]),
      ),
    ),
  );

test("two axes are a grid of corners down and temperatures across, with no switch", () => {
  const grid = gridOf(product(["ss", "tt", "ff"], [125, -40, 27]));
  assert.equal(grid.rows.key, "corner");
  assert.equal(grid.cols.key, "temperature");
  // Corners in their order, temperatures as numbers.
  assert.deepEqual(grid.rows.values, ["tt", "ff", "ss"]);
  assert.deepEqual(grid.cols.values, [-40, 27, 125]);
  assert.deepEqual(grid.switches, []);
});

test("a third and a fourth axis are switches; a slice holds the chosen condition's values", () => {
  const three = product(["tt", "ss"], [-40, 125], [0.9, 1.1]);
  const grid = gridOf(three);
  assert.deepEqual(
    grid.switches.map((a) => a.key),
    ["supply"],
  );
  const four = product(
    ["tt", "ss"],
    [-40, 125],
    [0.9, 1.1],
    ["iin=5 uA", "iin=20 uA"],
  );
  const g4 = gridOf(four);
  assert.deepEqual(
    g4.switches.map((a) => a.key),
    ["supply", "swept:iin"],
  );
  // The slice of condition 13 (ss, 125 °C, 0.9x, iin=20 uA): its cells by
  // row and column, the switches at its values, 0.9x and 20 uA.
  assert.deepEqual(four[13].slice(1, 5).concat(four[13][6]), [
    "ss",
    "",
    125,
    0.9,
    "iin=20 uA",
  ]);
  const at = sliceOf(g4, 13);
  assert.equal(at("ss", 125), 13);
  assert.equal(at("ss", -40), 9);
  assert.equal(at("tt", 125), 5);
});

test("conditions that are no full product, or of one axis, are no grid", () => {
  const full = product(["tt", "ss"], [-40, 125]);
  assert.equal(gridOf(full.slice(0, 3)), null);
  assert.equal(gridOf(product(["tt", "ss", "ff"], [27])), null);
  // A condition twice is no product either.
  assert.equal(gridOf(full.concat([full[0]])), null);
});

test("two axes of the block's own: the most values down, a numeric one across, non-numeric values in their order", () => {
  const conditions = ["low", "mid", "high"].flatMap((m) =>
    ["2", "10", "1"].map((n) => [
      "",
      "tt",
      "",
      27,
      1,
      1.8,
      "mode=" + m + ", n=" + n,
    ]),
  );
  const grid = gridOf(conditions);
  assert.equal(grid.rows.key, "swept:mode");
  assert.deepEqual(grid.rows.values, ["low", "mid", "high"]);
  assert.equal(grid.cols.key, "swept:n");
  assert.deepEqual(grid.cols.values, ["1", "2", "10"]);
});
