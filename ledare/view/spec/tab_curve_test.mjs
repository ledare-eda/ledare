// The Curve tab: the type's figure, the saved curves, their highlight and
// controls, what a figure leaves out.
// Of js/tab_curve.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  descriptionOf,
  isFigure,
  redraw,
} from "../common/figure/js/figure.mjs";
import {
  CURVES,
  FIGURES,
  FREQUENCY,
  RESULTS,
  cell,
  cells,
  check,
  chosen,
  click,
  crowded,
  curves,
  curveTab,
  f32,
  figureTab,
  labelBox,
  line,
  load,
  mains,
  pane,
  placedLimits,
  points,
  q16,
  ranked,
  row,
  specView,
  texts,
  through,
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
      .querySelector(".fcap")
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
  assert.ok(!tab.querySelector(".fcap").textContent.includes("Dashed"));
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

test("a condition chosen redraws the figure's host of its description, which a redraw then keeps", async () => {
  const dom = await load(specView("a", "response/gain@1", false, CURVES));
  const root = viewOf(dom.window.document, "a");
  globalThis.document = dom.window.document;
  const host = curveTab(root).querySelector(".lv-figure");
  assert.ok(isFigure(host));
  const first = descriptionOf(host);
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="3"]'));
  // The same host, its state and what it draws the new condition's.
  assert.equal(curveTab(root).querySelector(".lv-figure"), host);
  assert.notEqual(descriptionOf(host), first);
  const chosen = mains(root);
  redraw(host);
  assert.deepEqual(mains(root), chosen);
  // At a narrower range and back, still the chosen condition's.
  const [lo, hi] = [10, 1000];
  redraw(host, { x: [lo, hi] });
  assert.notDeepEqual(mains(root), chosen);
  redraw(host, {});
  assert.deepEqual(mains(root), chosen);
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
    tab.querySelector(".fcap").textContent,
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
  const caption = figureTab(root).querySelector(".fcap").textContent;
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
  const caption = figureTab(root).querySelector(".fcap").textContent;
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

// The figures' labels, clear of the highlighted curve and of each other,
// and a family of many faint curves, as the tab draws them.
test("labels avoid the highlighted curve and each other", async () => {
  const data = {
    ...FIGURES,
    results: { s: crowded(CURVES.results.s), x: crowded(CURVES.results.x) },
  };
  // A step's output, its overshoot just left of where it settles, and the
  // limit's band just right of it, as a settling time's figure draws them:
  // the label must find the room below the flat curve.
  const overshoot = (stage) => {
    const found = withFigures(stage, 1);
    const times = [];
    for (let t = 0; t <= 100; t++) times.push(t * 1e-9);
    const out = times.map((t) => {
      const ns = t * 1e9;
      return ns < 18 ? (1.9 * ns) / 18 : 1.5 + 0.4 * Math.exp(-(ns - 18) / 6);
    });
    found.fg = {
      ax: found.fg.ax.concat([f32(times)]),
      calls: { ...found.fg.calls },
    };
    for (let i = 0; i < 3; i++)
      found.fg.calls["response/" + i + "/gain"] = {
        e: "",
        sx: 0,
        cap: "gain is where the output settles.",
        f: [["gain", 0, "x"]],
        p: [
          {
            x: ["time since the step", "s", 0],
            y: ["output", "V", 0],
            c: [["output", 1, ...q16(out)]],
            m: [[37e-9, 1.5 + 0.4 * Math.exp(-19 / 6), "settled", "gain"]],
            r: [["y", 1.5, "where it ends"]],
          },
        ],
      };
    found.lines = found.lines.map((l) =>
      l.l === "gain"
        ? {
            ...l,
            fl: placedLimits(
              "gain",
              "gain",
              [null, null, null, null],
              [45e-9, 45e-9, 45e-9, null],
              0,
              "x",
            ),
          }
        : l,
    );
    return found;
  };
  const stepped = {
    ...FIGURES,
    results: { s: overshoot(CURVES.results.s), x: overshoot(CURVES.results.x) },
  };
  for (const [selector, given] of [
    ["response/gain@1", data],
    ["response/high@2", data],
    ["sweep/level@0", data],
    ["response/gain@1", stepped],
  ]) {
    const dom = await load(specView("a", selector, false, given));
    const root = viewOf(dom.window.document, "a");
    for (const svg of figureTab(root).querySelectorAll("svg.plot")) {
      const labels = Array.from(svg.querySelectorAll("text.halo"));
      assert.ok(labels.length > 0, selector);
      // Drawn after every curve, over them.
      const all = Array.from(svg.children);
      const lastCurve = Math.max(
        ...Array.from(svg.querySelectorAll("polyline")).map((c) =>
          all.indexOf(c),
        ),
      );
      for (const label of labels) assert.ok(all.indexOf(label) > lastCurve);
      const boxes = labels.map(labelBox);
      for (let i = 0; i < boxes.length; i++)
        for (let j = i + 1; j < boxes.length; j++) {
          const [a, b] = [boxes[i], boxes[j]];
          assert.ok(
            !(a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]),
            `${selector}: "${labels[i].textContent}" overlaps "${labels[j].textContent}"`,
          );
        }
      // Nor on a limit's hatched band.
      for (const band of svg.querySelectorAll("rect.zonef")) {
        const [x, y] = ["x", "y"].map((k) => Number(band.getAttribute(k)));
        const b = [
          x,
          y,
          x + Number(band.getAttribute("width")),
          y + Number(band.getAttribute("height")),
        ];
        labels.forEach((label, i) => {
          const a = boxes[i];
          assert.ok(
            !(a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]),
            `${selector}: "${label.textContent}" lies on a band`,
          );
        });
      }
      for (const main of svg.querySelectorAll("polyline.main")) {
        const run = points(main);
        labels.forEach((label, i) => {
          for (let k = 1; k < run.length; k++)
            assert.ok(
              !through(boxes[i], run[k - 1], run[k]),
              `${selector}: "${label.textContent}" lies on the curve`,
            );
        });
      }
    }
  }
  // The marker's label went elsewhere than its first place, above it to
  // its right, where the curve rises.
  const dom = await load(specView("a", "response/gain@1", false, data));
  const svg = figureTab(viewOf(dom.window.document, "a")).querySelector(
    "svg.plot",
  );
  const mark = svg.querySelector("circle.mk");
  const label = Array.from(svg.querySelectorAll("text.halo")).find((t) =>
    t.textContent.startsWith("gain "),
  );
  const above =
    Number(label.getAttribute("y")) < Number(mark.getAttribute("cy"));
  const right = label.getAttribute("text-anchor") === "start";
  assert.ok(!(above && right), "not where the curve rises");
});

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

test("discrete point series in a figure draw with roles, multi-series keys, padded code axis and readout", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  const codes = [0, 1, 2, 3];
  const steps = [0.5, 1.5, 2.5];
  // Encoded in the shared-frame shape that figures.rs writes (`fg.h` + `h: 0`).
  const make = (scale) => {
    const calls = {};
    for (let i = 0; i < 3; i++) {
      const shift = i * 0.01;
      calls["response/" + i + "/gain"] = {
        e: "",
        h: 0,
        p: [
          {
            c: [
              [
                "differential current",
                0,
                "p",
                ...q16(codes.map((c) => scale * (c - 1.5 + shift) * 1e-5)),
              ],
              ["endpoint fit", 1, ...q16([-1.5e-5, 1.5e-5])],
            ],
            m: [[1.5, 0, "LSB", "lsb", 1e-5, "A"]],
            r: [],
          },
          {
            c: [
              ["DNL", 2, "p", ...q16([0.01 + shift, -0.02, 0.01])],
              ["INL", 0, "p", ...q16([0, 0.01 + shift, -0.01, 0])],
            ],
            m: [],
            r: [["y", 0, "0 LSB"]],
          },
        ],
      };
    }
    return {
      ax: [f32(codes), f32([0, 3]), f32(steps)],
      h: [
        {
          sx: 1,
          cap: "DNL at half-steps, INL at codes.",
          f: [],
          a: [
            [
              ["code", "1", 0],
              ["differential current", "A", 0],
            ],
            [
              ["code", "1", 0],
              ["linearity", "LSB", 0],
            ],
          ],
        },
      ],
      calls,
    };
  };
  data.results.s.fg = make(1);
  data.results.x.fg = make(0.98);
  for (const stage of [data.results.s, data.results.x])
    for (const l of stage.lines) delete l.fl;
  const dom = await load(specView("a", "response/gain@1", false, data));
  const root = viewOf(dom.window.document, "a");
  const tab = figureTab(root);
  const host = tab.querySelector(".lv-figure");
  const desc = descriptionOf(host);
  // Panel 0 hands discrete points (readout) and continuous fit line; panel 1
  // hands DNL (mark 0) and INL (mark 1), both with readout.
  assert.equal(desc.x.pad, 0.03);
  const p0Chosen = desc.panels[0].series.filter((s) => s.role === "chosen");
  assert.deepEqual(
    Array.from(p0Chosen, (s) => [s.kind, s.name, s.readout]),
    [
      ["points", "differential current", true],
      ["curve", "endpoint fit", false],
    ],
  );
  const p1Chosen = desc.panels[1].series.filter((s) => s.role === "chosen");
  assert.deepEqual(
    Array.from(p1Chosen, (s) => [s.kind, s.name, s.mark, s.readout]),
    [
      ["points", "DNL", 0, true],
      ["points", "INL", 1, true],
    ],
  );
  const [p0, p1] = tab.querySelectorAll("svg.plot");
  assert.equal(p0.querySelectorAll("circle.sp.main").length, 4);
  assert.equal(p0.querySelectorAll("polyline.main").length, 1);
  assert.equal(p0.querySelectorAll("circle.sp.oth").length, 4);
  assert.equal(p0.querySelectorAll("circle.sp.fam").length, 8);
  // Panel 1 title carries the DNL / INL inline key.
  assert.deepEqual(texts(tab, ".ptitle .pkeys > span"), ["DNL", "INL"]);
  assert.equal(p1.querySelectorAll("circle.sp.main").length, 3);
  assert.equal(p1.querySelectorAll("polygon.sp.main.s1").length, 4);
  assert.equal(p1.querySelectorAll("circle.sp.oth").length, 3);
  assert.equal(p1.querySelectorAll("polygon.sp.oth").length, 4);
  // LSB ticks keep no SI prefix.
  const p1Ticks = texts(p1, "text");
  assert.ok(
    p1Ticks.every((t) => !/mLSB/.test(t)),
    p1Ticks.join("|"),
  );
  // Zoomed to codes 1..2 keeps only in-range discrete points.
  globalThis.document = dom.window.document;
  redraw(host, { x: [0.8, 2.2] });
  const [, zoomed] = tab.querySelectorAll("svg.plot");
  assert.equal(zoomed.querySelectorAll("circle.sp.main").length, 1);
  assert.equal(zoomed.querySelectorAll("polygon.sp.main.s1").length, 2);
});

test("collection limits draw for each, every (ringing judged member), dropped conditions and empty keys, from encoder-shaped page data", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  const codes = [0, 1, 2];
  const steps = [0.5, 1.5];
  // Per-condition linearity (LSB) and budget (µA) values, shared by cells,
  // markers and curves so every row's cell agrees with its figure.
  const dnlByCond = [
    [0.02, -0.01],
    [0.015, -0.025],
    [0.01, -0.015],
  ];
  const inlByCond = [
    [0, 0.02, 0],
    [0, 0.015, 0],
    [0, 0.01, 0],
  ];
  const budgetUaByCond = [
    [45.0, 45.2, 45.1],
    [45.0, 45.1, 45.3],
    [44.9, 45.0, 45.2],
  ];
  // Condition 0 worst budget is code 1 (45.2 µA); condition 1 is code 2 (45.3 µA);
  // condition 2 is code 2 (45.2 µA). Condition 2's figure is dropped by the
  // budget, keeping its placed axes in `fg.dp` (with budget on mA to test prefix
  // conversion onto the kept figures' A axis).
  const makeFg = () => {
    const calls = {};
    for (const i of [0, 1]) {
      const bA = budgetUaByCond[i].map((u) => u * 1e-6);
      calls["response/" + i + "/gain"] = {
        e: "",
        h: 0,
        p: [
          {
            c: [
              ["DNL", 0, "p", ...q16(dnlByCond[i])],
              ["INL", 1, "p", ...q16(inlByCond[i])],
            ],
            m: [
              [
                0.5,
                dnlByCond[i][0],
                "dnl_0_1",
                "linearity",
                null,
                "",
                "dnl_0_1",
              ],
              [
                1.5,
                dnlByCond[i][1],
                "dnl_1_2",
                "linearity",
                null,
                "",
                "dnl_1_2",
              ],
              [1, inlByCond[i][1], "inl_1", "linearity", null, "", "inl_1"],
              [0, 0, "empty", "linearity", null, "", ""],
            ],
            r: [["y", 0, "0 LSB"]],
          },
          {
            c: [["static current", 1, "p", ...q16(bA)]],
            m: bA.map((v, k) => [
              k,
              v,
              "code " + k,
              "budget",
              null,
              "",
              String(k),
            ]),
            r: [],
          },
        ],
      };
    }
    return {
      ax: [f32(steps), f32(codes)],
      h: [
        {
          sx: 1,
          cap: "DNL at half-steps, INL at codes.",
          f: [
            ["linearity", 0, "y"],
            ["budget", 1, "y"],
          ],
          a: [
            [
              ["code", "1", 0],
              ["linearity", "LSB", 0],
            ],
            [
              ["code", "1", 0],
              ["static current", "A", 0],
            ],
          ],
        },
      ],
      calls,
      dp: {
        p: [
          [
            [0, "y", ["linearity", "LSB", 0]],
            [1, "y", ["static current", "mA", 0]],
          ],
        ],
        c: { "response/gain": [[0, [2]]] },
      },
    };
  };
  data.tests.response.e = {
    "{}": {
      m: ["gain"],
      v: "each(gain.linearity)",
      k: "within",
      claim: "within ±0.05 LSB",
      h: "",
      rl: 0,
      lim: "−0.05 to 0.05 LSB",
      mb: [],
    },
    budget_all: {
      m: ["gain"],
      v: "every(gain.budget)",
      k: "at_most",
      claim: "at most 49.5 µA",
      h: "",
      rl: 0,
      lim: "≤ 49.5 µA",
      mb: [],
    },
    "budget_code{}": {
      m: ["gain"],
      v: "each(gain.budget)",
      k: "within_relative",
      claim: "45 µA ± 10%",
      h: "",
      rl: 0,
      lim: "40.5 to 49.5 µA",
      mb: [],
    },
    gain_error: {
      m: ["gain"],
      v: "gain.gain_error",
      k: "within",
      claim: "within ±0.03",
      h: "",
      rl: 0,
      lim: "−0.03 to 0.03",
      mb: [],
    },
  };
  const stageLines = () => {
    const linFl = placedLimits(
      "gain",
      "linearity",
      [-0.05, -0.05, -0.05],
      [0.05, 0.05, 0.05],
      0,
      "y",
    );
    // Condition 2's dropped figure placed budget on an axis in mA (0.0405..0.0495 mA),
    // while conditions 0 and 1 placed it in A (40.5e-6..49.5e-6 A).
    const budgetCodeFl = {
      m: "gain",
      f: "budget",
      at: [
        [[1, "y", 40.5e-6, 49.5e-6]],
        [[1, "y", 40.5e-6, 49.5e-6]],
        [[1, "y", 0.0405, 0.0495]],
      ],
    };
    const budgetAllFl = {
      m: "gain",
      f: "budget",
      at: [
        [[1, "y", null, 49.5e-6]],
        [[1, "y", null, 49.5e-6]],
        [[1, "y", null, 0.0495]],
      ],
    };
    const lines = [
      line(
        "response",
        "dnl_0_1",
        [0, 1, 2].map((i) => cell(dnlByCond[i][0], -0.05, 0.05)),
        {
          e: "{}",
          u: "LSB",
          du: "LSB",
          bf: ["gain", "linearity"],
          mk: "dnl_0_1",
          fl: linFl,
        },
      ),
      line(
        "response",
        "dnl_1_2",
        [0, 1, 2].map((i) => cell(dnlByCond[i][1], -0.05, 0.05)),
        {
          e: "{}",
          u: "LSB",
          du: "LSB",
          bf: ["gain", "linearity"],
          mk: "dnl_1_2",
          fl: linFl,
        },
      ),
      line(
        "response",
        "inl_1",
        [0, 1, 2].map((i) => cell(inlByCond[i][1], -0.05, 0.05)),
        {
          e: "{}",
          u: "LSB",
          du: "LSB",
          bf: ["gain", "linearity"],
          mk: "inl_1",
          fl: linFl,
        },
      ),
      line(
        "response",
        "budget_all",
        [
          cell(45.2, null, 49.5, {
            ev: "the one nearest failing of 3, at [1]",
            ek: "1",
          }),
          cell(45.3, null, 49.5, {
            ev: "the one nearest failing of 3, at [2]",
            ek: "2",
          }),
          cell(45.2, null, 49.5, {
            ev: "the one nearest failing of 3, at [2]",
            ek: "2",
          }),
        ],
        {
          e: "budget_all",
          u: "µA",
          du: "µA",
          bf: ["gain", "budget"],
          fl: budgetAllFl,
        },
      ),
      ...[0, 1, 2].map((code) =>
        line(
          "response",
          "budget_code" + code,
          [0, 1, 2].map((i) => cell(budgetUaByCond[i][code], 40.5, 49.5)),
          {
            e: "budget_code{}",
            u: "µA",
            du: "µA",
            bf: ["gain", "budget"],
            mk: String(code),
            fl: budgetCodeFl,
          },
        ),
      ),
      line(
        "response",
        "gain_error",
        [0, 1, 2].map(() => cell(0.01, -0.03, 0.03)),
        {
          e: "gain_error",
          u: "1",
          du: "1",
          bf: ["gain", "gain_error"],
        },
      ),
    ];
    ranked(lines);
    return lines;
  };
  data.tests.response.c = data.tests.response.c.slice(0, 3);
  data.results.s = { ...data.results.s, fg: makeFg(), lines: stageLines() };
  data.results.x = { ...data.results.x, fg: makeFg(), lines: stageLines() };

  // 1. Open member line `dnl_0_1`: own ±0.05 LSB limit (no sibling duplicates
  // from dnl_1_2 / inl_1), ONLY the dnl_0_1 ring marker, collapsed budget siblings.
  const dom = await load(specView("a", "response/dnl_0_1@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const [lin, bud] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(lin.querySelectorAll("line.lim:not(.sib)").length, 2);
  assert.equal(lin.querySelectorAll("line.lim.sib").length, 0);
  assert.deepEqual(texts(lin, "text.badt").sort(), [
    "limit ≤ 0.05 LSB",
    "limit ≥ −0.05 LSB",
  ]);
  assert.equal(lin.querySelectorAll("circle.mk.ring").length, 1);
  assert.ok(
    texts(lin, "text.lab").includes("dnl_0_1 0.02 LSB"),
    texts(lin, "text.lab").join("|"),
  );
  assert.equal(bud.querySelectorAll("circle.mk").length, 0);
  assert.deepEqual(texts(bud, "text.badt").sort(), [
    "budget_all ≤ 49.5 µA",
    "budget_code{} ≤ 49.5 µA",
    "budget_code{} ≥ 40.5 µA",
  ]);

  // 2. Open `every(gain.budget)` line: opens at its worst condition (cond 1,
  // 45.3 µA at code 2), ringing code 2; clicking cond 0 moves the ring to
  // code 1 (45.2 µA).
  await click(dom, cells(row(root, "response/budget_all"))[0]);
  const [lin2, bud2] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(lin2.querySelectorAll("circle.mk").length, 0);
  assert.equal(bud2.querySelectorAll("circle.mk.ring").length, 1);
  assert.ok(
    texts(bud2, "text.lab").includes("code 2 45.3 µA"),
    texts(bud2, "text.lab").join("|"),
  );
  assert.equal(bud2.querySelectorAll("line.lim:not(.sib)").length, 1);
  assert.deepEqual(texts(lin2, "text.badt").sort(), [
    "linearity ≤ 0.05 LSB",
    "linearity ≥ −0.05 LSB",
  ]);
  // Switching to condition 0 moves the ring to code 1 (45.2 µA).
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="0"]'));
  const [, bud2c0] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(bud2c0.querySelectorAll("circle.mk.ring").length, 1);
  assert.ok(
    texts(bud2c0, "text.lab").includes("code 1 45.2 µA"),
    texts(bud2c0, "text.lab").join("|"),
  );

  // 3. Dropped condition 2 (not in fg.calls, kept in fg.dp with budget in mA):
  // draws its limit and forbidden band on the fallback figure, converted to A.
  await click(dom, pane(root).querySelector('.cgrid td[data-cond="2"]'));
  const [, bud2drop] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(bud2drop.querySelectorAll("circle.sp.main").length, 0);
  assert.equal(bud2drop.querySelectorAll("line.lim:not(.sib)").length, 1);
  assert.equal(bud2drop.querySelectorAll("rect.zonef").length, 1);
  assert.ok(
    texts(bud2drop, "text.badt").includes("limit ≤ 49.5 µA"),
    texts(bud2drop, "text.badt").join("|"),
  );

  // 4. Open unplaced `gain_error`: keeps the explanatory sentence under the
  // figure and draws no member markers.
  await click(dom, cells(row(root, "response/gain_error"))[0]);
  const cap = figureTab(root).querySelector(".fcap").textContent;
  assert.ok(
    cap.includes("This figure does not show where gain_error is read."),
    cap,
  );
  for (const svg of figureTab(root).querySelectorAll("svg.plot"))
    assert.equal(svg.querySelectorAll("circle.mk").length, 0);
});

test("an empty map key identifies its member marker for both each and every lines", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  const fg = {
    ax: [f32([0, 1])],
    h: [
      {
        sx: 0,
        cap: "Two members, one keyed by the empty string.",
        f: [["linearity", 0, "y"]],
        a: [
          [
            ["code", "1", 0],
            ["linearity", "LSB", 0],
          ],
        ],
      },
    ],
    calls: {
      "response/0/gain": {
        e: "",
        h: 0,
        p: [
          {
            c: [["INL", 0, "p", ...q16([-0.02, 0.01])]],
            m: [
              [0, -0.02, "empty", "linearity", null, "", ""],
              [1, 0.01, "other", "linearity", null, "", "other"],
            ],
            r: [],
          },
        ],
      },
    },
  };
  data.tests.response.c = data.tests.response.c.slice(0, 1);
  data.tests.response.e = {
    "code_{}": {
      m: ["gain"],
      v: "each(gain.linearity)",
      k: "within",
      claim: "within ±0.05 LSB",
      h: "",
      rl: 0,
      lim: "−0.05 to 0.05 LSB",
      mb: [],
    },
    all_codes: {
      m: ["gain"],
      v: "every(gain.linearity)",
      k: "within",
      claim: "within ±0.05 LSB",
      h: "",
      rl: 0,
      lim: "−0.05 to 0.05 LSB",
      mb: [],
    },
  };
  const lines = ranked([
    line("response", "code_", [cell(-0.02, -0.05, 0.05)], {
      e: "code_{}",
      u: "LSB",
      du: "LSB",
      bf: ["gain", "linearity"],
      mk: "",
      fl: placedLimits("gain", "linearity", [-0.05], [0.05], 0, "y"),
    }),
    line(
      "response",
      "all_codes",
      [
        cell(-0.02, -0.05, 0.05, {
          ev: "the one nearest failing of 2, at []",
          ek: "",
        }),
      ],
      {
        e: "all_codes",
        u: "LSB",
        du: "LSB",
        bf: ["gain", "linearity"],
        fl: placedLimits("gain", "linearity", [-0.05], [0.05], 0, "y"),
      },
    ),
  ]);
  data.results.s = { ...data.results.s, fg, lines };
  data.results.x = { ...data.results.x, fg, lines };

  const dom = await load(specView("a", "response/code_@0", false, data));
  const root = viewOf(dom.window.document, "a");
  const [eachPlot] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(eachPlot.querySelectorAll("circle.mk.ring").length, 1);
  assert.ok(
    texts(eachPlot, "text.lab").includes("empty −0.02 LSB"),
    texts(eachPlot, "text.lab").join("|"),
  );

  await click(dom, cells(row(root, "response/all_codes"))[0]);
  const [everyPlot] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(everyPlot.querySelectorAll("circle.mk.ring").length, 1);
  assert.ok(
    texts(everyPlot, "text.lab").includes("empty −0.02 LSB"),
    texts(everyPlot, "text.lab").join("|"),
  );
});

test("a dropped figure whose axis does not match the fallback figure draws no limit on that panel", async () => {
  const data = JSON.parse(JSON.stringify(FIGURES));
  const after = withFigures(CURVES.results.x, 0.97);
  delete after.fg.calls["response/2/gain"];
  // Condition 2's dropped figure placed gain on panel 0 y, an axis in dB
  // as the fallback's, so that its limit is written, but of another
  // quantity by its label: no axis of the fallback figure.
  after.fg.dp = {
    p: [[[0, "y", ["closed-loop gain", "dB", 0]]]],
    c: { "response/gain": [[0, [2]]] },
  };
  data.results.x = after;
  const dom = await load(specView("a", "response/gain@2", false, data));
  const root = viewOf(dom.window.document, "a");
  const [gain] = figureTab(root).querySelectorAll("svg.plot");
  assert.equal(gain.querySelectorAll("line.lim").length, 0);
  assert.equal(gain.querySelectorAll("rect.zonef").length, 0);
});
