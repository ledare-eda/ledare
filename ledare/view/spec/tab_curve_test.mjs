// The Curve tab: the type's figure, the saved curves, their highlight and
// controls, what a figure leaves out.
// Of js/tab_curve.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  CURVES,
  FIGURES,
  FREQUENCY,
  cells,
  chosen,
  click,
  curveTab,
  f32,
  figureTab,
  load,
  mains,
  pane,
  placedLimits,
  q16,
  row,
  specView,
  texts,
  tick,
  unitView,
  viewOf,
  withFigures,
} from "./testing.mjs";

test("Curve is the first tab and the default where a line has curves", async () => {
  const dom = await load(specView("a", "response/gain@1", false, CURVES));
  const root = viewOf(dom.window.document, "a");
  const detail = pane(root).querySelector(".rdetail");
  const tabs = Array.from(detail.querySelectorAll('[data-set="tab"]')).map(
    (b) => b.dataset.v,
  );
  assert.deepEqual(tabs, ["curve", "across", "how"]);
  assert.equal(
    detail.querySelector('[data-set="tab"][aria-pressed="true"]').dataset.v,
    "curve",
  );
  const tab = curveTab(root);
  assert.equal(tab.querySelector("h4").textContent, "v(out), AC analysis");
  // Magnitude above phase: in each, the chosen condition highlighted, the
  // other three faint, before layout's at the chosen one dashed.
  const plots = tab.querySelectorAll("svg.plot");
  assert.equal(plots.length, 2);
  for (const svg of plots) {
    assert.equal(svg.querySelectorAll("polyline.main").length, 1);
    assert.equal(svg.querySelectorAll("polyline.fam").length, 3);
    assert.equal(svg.querySelectorAll("polyline.oth").length, 1);
    // No limit, no marker: the type says how the value is read, later.
    assert.equal(svg.querySelectorAll(".lim, .pt, .mk").length, 0);
    assert.equal(
      svg.querySelector("polyline.main").getAttribute("points").split(" ")
        .length,
      6,
    );
  }
  // The magnitude's x axis is the phase's: its labels below the phase.
  assert.deepEqual(
    Array.from(plots[1].querySelectorAll("text"))
      .map((t) => t.textContent)
      .filter((t) => /Hz$/.test(t)),
    ["1 Hz", "10 Hz", "100 Hz", "1 kHz", "10 kHz", "100 kHz"],
  );
  assert.ok(
    tab
      .querySelector(".cap")
      .textContent.startsWith(
        "The simulated curve as it was saved. How the line's value is read from it is not shown yet.",
      ),
  );
  // What is drawn how, a row of swatches: the other check's dashed.
  assert.deepEqual(texts(tab, ".clegend > span"), [
    "chosen",
    "before layout",
    "others",
  ]);
  // The chosen condition by name on the legend's hover.
  assert.ok(
    tab
      .querySelector(".clegend")
      .title.startsWith("tt, 125 °C, after layout: solid"),
  );
  assert.ok(tab.querySelector(".clegend i.d"));
  assert.ok(!tab.querySelector(".cap").textContent.includes("Dashed"));
});

test("choosing a condition highlights its curve, and a vector its own", async () => {
  const dom = await load(specView("a", "response/gain@1", false, CURVES));
  const root = viewOf(dom.window.document, "a");
  const before = mains(root);
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
  assert.equal(
    pane(root).querySelector('[data-set="tab"][aria-pressed="true"]').dataset.v,
    "curve",
  );
  assert.notDeepEqual(mains(root), before);
  // The roles' vectors first, then the plot's others.
  const select = curveTab(root).querySelector("select[data-vec]");
  const groups = Array.from(select.querySelectorAll("optgroup")).map((g) => [
    g.label,
    Array.from(g.querySelectorAll("option")).map((o) => o.value),
  ]);
  assert.deepEqual(groups, [
    ["Named by the measurement", ["v(out)", "i(vvin)"]],
    ["Also saved", ["v(x)"]],
  ]);
  select.value = "i(vvin)";
  select.dispatchEvent(new dom.window.Event("change", { bubbles: true }));
  await tick(dom);
  assert.equal(
    curveTab(root).querySelector("h4").textContent,
    "i(vvin), AC analysis",
  );
  // The vector stays chosen across conditions, and is its line's: another
  // line opened shows its own, and this one opened again shows it as left.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="0"]'));
  assert.equal(
    curveTab(root).querySelector("h4").textContent,
    "i(vvin), AC analysis",
  );
  await click(dom, cells(row(root, "response/high"))[1]);
  assert.equal(chosen(root), "response/high");
  await click(dom, cells(row(root, "response/gain"))[1]);
  assert.equal(
    curveTab(root).querySelector("h4").textContent,
    "i(vvin), AC analysis",
  );
  assert.equal(pane(root).querySelector(".cgrid td.pick").dataset.cond, "0");
});

test("noise: its density on log scales above its sum, and a condition without curves says why", async () => {
  const dom = await load(specView("a", "sweep/level@0", false, CURVES));
  const root = viewOf(dom.window.document, "a");
  const tab = curveTab(root);
  assert.equal(
    tab.querySelector("h4").textContent,
    "onoise_spectrum, Noise analysis",
  );
  const titles = Array.from(tab.querySelectorAll(".ptitle")).map(
    (t) => t.textContent,
  );
  assert.deepEqual(titles, [
    "density, V/√Hz",
    "summed up to each frequency, rms, V",
  ]);
  // Density ticks a decade each, in engineering units.
  const ticks = Array.from(
    tab.querySelectorAll("svg.plot")[0].querySelectorAll("text"),
  ).map((t) => t.textContent);
  assert.ok(ticks.includes("10 nV/√Hz"), ticks.join("|"));
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="1"]'));
  // A condition that keeps no curve says so, and which conditions do.
  assert.equal(
    curveTab(root).textContent,
    "No curve was kept for tt, 27 °C, iin 20 uA; the conditions that have one: iin 5 uA.",
  );
  // A statistic's samples are its own; it has no curve.
  await click(dom, cells(row(root, "mismatch/spread"))[1]);
  assert.equal(
    pane(root).querySelectorAll('[data-set="tab"][data-v="curve"]').length,
    0,
  );
});

test("the Curve tab shows the type's figure: its markers, references and the line's limit", async () => {
  const dom = await load(specView("a", "response/gain@1", false, FIGURES));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  // Figure first, the saved vectors one click away.
  assert.deepEqual(
    Array.from(tab.querySelectorAll('[data-set="cview"]')).map((b) => [
      b.dataset.v,
      b.getAttribute("aria-pressed"),
    ]),
    [
      ["figure", "true"],
      ["vectors", "false"],
    ],
  );
  const [gain, high] = tab.querySelectorAll("svg.plot");
  // The chosen condition's curve, the others faint, after layout dashed.
  assert.equal(gain.querySelectorAll("polyline.main").length, 1);
  assert.equal(gain.querySelectorAll("polyline.fam").length, 2);
  assert.equal(gain.querySelectorAll("polyline.oth").length, 1);
  // Its marker, the chosen condition's alone, its value the page's.
  assert.equal(gain.querySelectorAll("circle.mk").length, 1);
  assert.ok(
    texts(gain, "text.lab").includes("gain 32.01 dB"),
    texts(gain, "text").join("|"),
  );
  // Its reference, and the line's own limit, its forbidden side hatched.
  assert.ok(texts(gain, "text").includes("0 dB"));
  assert.ok(texts(gain, "text.badt").includes("limit ≥ 30 dB"));
  assert.equal(gain.querySelectorAll("line.lim:not(.sib)").length, 1);
  assert.equal(gain.querySelectorAll("rect.zonef").length, 1);
  assert.ok(gain.querySelectorAll("line.hatch").length > 0);
  // The sibling's, high's, at the chosen condition, thinner and unhatched.
  assert.ok(texts(high, "text.badt").includes("high ≥ 1.62 V"));
  assert.equal(high.querySelectorAll("line.lim.sib").length, 1);
  assert.equal(high.querySelectorAll("rect.zonef").length, 0);
  // The type's caption, then what is drawn how.
  assert.equal(
    tab.querySelector(".cap").textContent,
    "gain is the gain at the lowest frequency.",
  );
  assert.equal(tab.querySelector(".clegend > span").textContent, "chosen");
  // The type's sentence behind "how this is read", closed.
  assert.ok(!tab.querySelector("details.howread").open);
});

test("a sibling's figure emphasizes its own limit, and a condition's own limit is drawn", async () => {
  const dom = await load(specView("a", "response/high@2", false, FIGURES));
  const root = viewOf(dom.window.document, "a");
  const [gain, high] = figureTab(root).querySelectorAll("svg.plot");
  assert.ok(texts(high, "text.badt").includes("limit ≥ 1.5 V"));
  assert.equal(high.querySelectorAll("line.lim:not(.sib)").length, 1);
  assert.ok(texts(gain, "text.badt").includes("gain ≥ 30 dB"));
  assert.equal(gain.querySelectorAll("line.lim.sib").length, 1);
  // A condition whose type gave no figure says why.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
  assert.equal(
    figureTab(root).querySelector("p.bad").textContent,
    "ValueError: no gain",
  );
});

test("a two-sided limit hatches both sides, and the saved vectors are one click away", async () => {
  const dom = await load(specView("a", "sweep/level@0", false, FIGURES));
  const root = viewOf(dom.window.document, "a");
  const svg = figureTab(root).querySelector("svg.plot");
  assert.deepEqual(texts(svg, "text.badt").sort(), [
    "limit ≤ 1 V",
    "limit ≥ 800 mV",
  ]);
  assert.equal(svg.querySelectorAll("rect.zonef").length, 2);
  await click(
    dom,
    figureTab(root).querySelector('[data-set="cview"][data-v="vectors"]'),
  );
  assert.equal(
    figureTab(root).querySelector("h4").textContent,
    "onoise_spectrum, Noise analysis",
  );
  // The choice is its line's: another line opens on its figure, and this
  // one, opened again, on its vectors.
  await click(dom, cells(row(root, "response/gain"))[1]);
  assert.ok(figureTab(root).querySelector("svg.plot text.badt"));
  assert.equal(
    figureTab(root).querySelector('[data-set="cview"][aria-pressed="true"]')
      .dataset.v,
    "figure",
  );
  await click(dom, cells(row(root, "sweep/level"))[1]);
  assert.equal(
    figureTab(root).querySelector("h4").textContent,
    "onoise_spectrum, Noise analysis",
  );
});

test("a line whose type shows no figure keeps its saved vectors, with no control", async () => {
  const dom = await load(specView("a", "response/gain@1", false, CURVES));
  const root = viewOf(dom.window.document, "a");
  assert.equal(
    figureTab(root).querySelectorAll('[data-set="cview"]').length,
    0,
  );
  assert.equal(
    figureTab(root).querySelector("h4").textContent,
    "v(out), AC analysis",
  );
});

test("a figure says what it leaves out of the line that reads it", async () => {
  const data = {
    ...FIGURES,
    results: {
      s: withFigures(CURVES.results.s, 1),
      x: {
        ...withFigures(CURVES.results.x, 0.97),
        lines: withFigures(CURVES.results.x, 0.97).lines.map((l) =>
          l.l === "gain"
            ? { ...l, fl: undefined, bf: ["gain", "unplaced"] }
            : l,
        ),
      },
    },
  };
  const dom = await load(specView("a", "response/gain@1", false, data));
  const root = viewOf(dom.window.document, "a");
  const caption = figureTab(root).querySelector(".cap").textContent;
  assert.ok(
    caption.includes("This figure does not show where unplaced is read."),
    caption,
  );
});

test("a condition whose curves the page didn't keep: its family faint, and which have one", async () => {
  const data = {
    ...FIGURES,
    results: { ...FIGURES.results },
  };
  const after = withFigures(CURVES.results.x, 0.97);
  delete after.fg.calls["response/2/gain"];
  after.cv = { ...after.cv, calls: { ...after.cv.calls } };
  delete after.cv.calls["response/2/gain"];
  data.results.x = after;
  const dom = await load(specView("a", "response/gain@2", false, data));
  const root = viewOf(dom.window.document, "a");
  const [gain] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(gain.querySelectorAll("polyline.main").length, 0);
  assert.equal(gain.querySelectorAll("polyline.fam").length, 2);
  assert.ok(gain.querySelectorAll("line.lim").length > 0, "its limit drawn");
  const caption = figureTab(root).querySelector(".cap").textContent;
  assert.ok(
    caption.includes(
      "No curve was kept for ss, −40 °C; faint, the conditions that have one:",
    ),
    caption,
  );
  // The grid dims it, as the condition that keeps no curve.
  const dimmed = Array.from(pane(root).querySelectorAll(".cgrid td.nk")).map(
    (td) => td.dataset.cond,
  );
  assert.deepEqual(dimmed, ["2"]);
});

// Another call's figure on this one's axes, and what a domain spans.
unitView();
const { axisScale, spanOf } = await import("./js/tab_curve.mjs");

test("another call's figure is drawn on these axes only where they agree, converted where only the prefix differs", () => {
  assert.equal(axisScale(["time", "s", false], ["time", "s", false]), 1);
  assert.equal(axisScale(["time", "ns", false], ["time", "s", false]), 1e-9);
  assert.equal(axisScale(["time", "s", false], ["time", "ns", false]), 1e9);
  assert.equal(axisScale(["f", "kHz", true], ["f", "MHz", true]), 1e-3);
  assert.equal(axisScale(["t", "µs", false], ["t", "us", false]), 1);
  // A log scale against a linear one, another dimension, a level against
  // a ratio: none.
  assert.equal(axisScale(["f", "Hz", true], ["f", "Hz", false]), null);
  assert.equal(axisScale(["t", "s", false], ["t", "V", false]), null);
  assert.equal(axisScale(["g", "dB", false], ["g", "V/V", false]), null);
  assert.equal(axisScale(["g", "mdB", false], ["g", "dB", false]), null);
  // Another quantity of the same unit, as two panels' swapped axes are.
  assert.equal(axisScale(["gain", "V/V", false], ["high", "V/V", false]), null);
});

test("a domain spans every finite value given, of a log axis the positive ones", () => {
  // A sweep from 1 Hz to 1 MHz with a 2 MHz minimum: the limit is in view.
  assert.deepEqual(spanOf([1, 1e3, 1e6, 2e6], true), [1, 2e6]);
  assert.deepEqual(spanOf([1, -3, 0, NaN, null, 10], true), [1, 10]);
  assert.deepEqual(spanOf([1, -3, 0, NaN, 10], false), [-3, 10]);
  assert.equal(spanOf([NaN], false), null);
});

// The Curve tab's drawing as the page draws it: a figure of two panels on a
// shared x axis, a field placed twice, the other check's curve wider than
// the chosen one's.
test("everything that a figure draws is inside its plot's frame, of a shared axis on every panel", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  // Before layout, the calls' curves over a sweep a hundred times wider.
  const wider = FREQUENCY.concat([
    FREQUENCY.at(-1) * 10,
    FREQUENCY.at(-1) * 100,
  ]);
  const s = data.results.s;
  s.fg.ax.push(f32(wider));
  for (let i = 0; i < 3; i++)
    for (const panel of s.fg.calls["response/" + i + "/gain"].p)
      panel.c = panel.c.map(([name]) => [
        name,
        1,
        ...q16(wider.map((f, j) => 30 - j)),
      ]);
  // After layout, the gain's limit up on its own panel and across on the
  // second, at twice the sweep's end.
  const end = FREQUENCY.at(-1) * 20;
  const gain = data.results.x.lines.find((l) => l.l === "gain");
  gain.fl = placedLimits(
    "gain",
    "gain",
    [30, 30, 30, null],
    [null, null, null, null],
    0,
    "y",
  );
  gain.fl.at[0].push([1, "x", end, null]);
  const dom = await load(specView("a", "response/gain@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const plots = Array.from(figureTab(root).querySelectorAll("svg.plot"));
  assert.equal(plots.length, 2);
  // The plot's frame: 76 px at the left (tab_curve.mjs), 12 at the right
  // of its 470.
  const [left, right] = [76, 470 - 12];
  const inside = (x) => x >= left - 0.5 && x <= right + 0.5;
  for (const svg of plots) {
    for (const line of svg.querySelectorAll("polyline")) {
      const xs = line
        .getAttribute("points")
        .split(" ")
        .map((p) => Number(p.split(",")[0]));
      assert.ok(
        xs.every(inside),
        line.getAttribute("class") +
          ": " +
          Math.min(...xs) +
          " to " +
          Math.max(...xs),
      );
    }
    for (const line of svg.querySelectorAll("line.lim, line.ref")) {
      const x = Number(line.getAttribute("x1"));
      if (line.getAttribute("x1") === line.getAttribute("x2"))
        assert.ok(inside(x), "a line at " + x);
    }
  }
  // The other check's curve drawn, reaching past the chosen one's end.
  const oth = plots[0].querySelector("polyline.oth");
  const main = plots[0].querySelector("polyline.main");
  const last = (line) =>
    Math.max(
      ...line
        .getAttribute("points")
        .split(" ")
        .map((p) => Number(p.split(",")[0])),
    );
  assert.ok(oth && main && last(oth) > last(main));
  // The limit across stands on the second panel alone, the one up on the
  // first.
  const across = (svg) =>
    Array.from(svg.querySelectorAll("line.lim")).filter(
      (l) => l.getAttribute("x1") === l.getAttribute("x2"),
    );
  assert.equal(across(plots[0]).length, 0);
  assert.equal(across(plots[1]).length, 1);
});

test("a faint curve of another condition alone, wider than the rest, widens the shared x axis of every panel", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  // After layout, the calls' curves of condition 1 alone over a sweep a
  // hundred times wider; the chosen condition's and the other check's
  // over the first sweep.
  const wider = FREQUENCY.concat([
    FREQUENCY.at(-1) * 10,
    FREQUENCY.at(-1) * 100,
  ]);
  const x = data.results.x;
  x.fg.ax.push(f32(wider));
  const axis = x.fg.ax.length - 1;
  for (const panel of x.fg.calls["response/1/gain"].p)
    panel.c = panel.c.map(([name]) => [
      name,
      axis,
      ...q16(wider.map((f, j) => 30 - j)),
    ]);
  const dom = await load(specView("a", "response/gain@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const plots = Array.from(figureTab(root).querySelectorAll("svg.plot"));
  assert.equal(plots.length, 2);
  const [left, right] = [76, 470 - 12];
  const xs = (line) =>
    line
      .getAttribute("points")
      .split(" ")
      .map((p) => Number(p.split(",")[0]));
  for (const svg of plots) {
    for (const line of svg.querySelectorAll("polyline"))
      assert.ok(
        xs(line).every((v) => v >= left - 0.5 && v <= right + 0.5),
        line.getAttribute("class"),
      );
    // The faint curve reaches the frame's end; the chosen one, short of
    // it, ends where the axis's tenth of a hundredth would be.
    const faint = Math.max(
      ...Array.from(svg.querySelectorAll("polyline.fam")).flatMap(xs),
    );
    const main = Math.max(...xs(svg.querySelector("polyline.main")));
    assert.ok(faint > right - 2, "the faint curve at " + faint);
    assert.ok(main < right - 50, "the chosen curve at " + main);
  }
});

test("another figure whose axes are swapped, though of the same units, is left out and said so", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  // Before layout, the response's figures' panels in the other order: the
  // high's axes on the first, the gain's on the second.
  for (let i = 0; i < 3; i++) {
    const call = data.results.s.fg.calls["response/" + i + "/gain"];
    call.p.reverse();
  }
  const dom = await load(specView("a", "response/gain@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  assert.equal(tab.querySelectorAll("polyline.oth").length, 0);
  assert.match(
    tab.textContent,
    /curves of other calls' figures are left out: their axes aren't these/,
  );
});
