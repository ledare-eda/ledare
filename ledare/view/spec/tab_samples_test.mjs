// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The Samples tab: a statistic's histogram, its marks and figures.
// Of js/tab_samples.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import {
  button,
  click,
  load,
  pane,
  row,
  specView,
  texts,
  unitView,
  viewOf,
} from "./testing.mjs";

test("a statistic's samples: their histogram, its marks and figures", async () => {
  const dom = await load(specView("a", "mismatch/spread", false));
  const root = viewOf(dom.window.document, "a");
  const detail = pane(root).querySelector(".rdetail");
  assert.equal(
    detail.querySelector('[data-set="tab"][aria-pressed="true"]').dataset.v,
    "samples",
  );
  const bars = detail.querySelectorAll("svg.plot rect.barx").length;
  assert.ok(bars >= 12 && bars <= 18, `${bars} bins`);
  const labels = Array.from(
    detail.querySelectorAll("svg.plot text.lab, svg.plot text.badt"),
  ).map((t) => t.textContent);
  for (const label of ["mean", "estimate", "95% bound", "limit"])
    assert.ok(labels.includes(label), label);
  const figures = Array.from(detail.querySelectorAll(".cgrid.stat tr")).map(
    (r) => r.textContent,
  );
  assert.deepEqual(figures, [
    "samples30",
    "mean0.07 V/V",
    "σ0.018 V/V",
    "estimate0.066 V/V",
    "95% bound0.0776 V/V",
    "limit≤ 0.1 V/V",
  ]);
  assert.ok(detail.textContent.includes("over 30 Monte Carlo samples"));
  // Its axis in the unit that reads best for the samples' range: 40 to 100
  // mV/V, not 0.04 to 0.1 V/V.
  const plot = detail.querySelector("svg.plot");
  const texts = Array.from(plot.querySelectorAll("text")).map(
    (t) => t.textContent,
  );
  assert.ok(
    texts.some((t) => t.endsWith(" of one sample, mV/V")),
    texts.join("|"),
  );
  assert.ok(texts.includes("100"), texts.join("|"));
  // Its y axis's title above the plot's area, left-aligned over the tick
  // labels, where no line or bar is drawn; the marks' labels on no bar and
  // on no other label.
  const boxOf = (t) => {
    const x = Number(t.getAttribute("x"));
    const y = Number(t.getAttribute("y"));
    const w = t.textContent.length * 6.2;
    const a = t.getAttribute("text-anchor");
    const left = a === "end" ? x - w : a === "middle" ? x - w / 2 : x;
    return [left, y - 10, left + w, y + 3];
  };
  const rectOf = (r) => {
    const [x, y, w, h] = ["x", "y", "width", "height"].map((k) =>
      Number(r.getAttribute(k)),
    );
    return [x, y, x + w, y + h];
  };
  const hit = (a, b) =>
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
  const title = Array.from(plot.querySelectorAll("text")).find(
    (t) => t.textContent === "samples",
  );
  const bins = Array.from(plot.querySelectorAll("rect.barx")).map(rectOf);
  assert.ok(!bins.some((b) => hit(boxOf(title), b)), "the title on a bar");
  assert.equal(title.getAttribute("class"), "ytitle");
  assert.equal(title.getAttribute("x"), "2");
  const top = Math.min(
    ...Array.from(plot.querySelectorAll("line.lim, line.ref, line.refh")).map(
      (l) => Number(l.getAttribute("y1")),
    ),
  );
  assert.ok(boxOf(title)[3] <= top, "above every line");
  const marked = Array.from(plot.querySelectorAll("text.halo")).map(boxOf);
  marked.forEach((a, i) => {
    assert.ok(!bins.some((b) => hit(a, b)), "a label on a bar");
    for (const b of marked.slice(i + 1))
      assert.ok(!hit(a, b), "labels overlap");
  });
});

// The report's figures on the samples' axis, by the mapping that the page's
// data carries (`ax`, results.rs's `sample_axis`), and none of another.
unitView();
const { sampleMarks, readingOf } = await import("./js/tab_samples.mjs");
const at = (marks, cls) => marks.filter((m) => m.cls === cls).map((m) => m.x);
const same = (x) => x;

test("a bare mean's estimate, bound and limit stand where they are on the axis", () => {
  const { marks, drawn } = sampleMarks(
    { ax: "mean", m: 1, mt: "1 mV" },
    { v: 2, lo: null, hi: 3 },
    same,
  );
  assert.equal(drawn, true);
  assert.deepEqual(at(marks, "ref"), [1]);
  assert.deepEqual(at(marks, "refh"), [2]);
  assert.deepEqual(at(marks, "lim"), [3]);
});

test("abs(mean)'s bound and limit stand either side of 0, its bound on the mean's side", () => {
  const { marks } = sampleMarks(
    { ax: "abs", m: -1, mt: "-1 mV" },
    { v: 2, lo: null, hi: 3 },
    same,
  );
  assert.deepEqual(at(marks, "refh"), [-2]);
  assert.deepEqual(at(marks, "lim"), [3, -3]);
});

test("a spread's figures stand either side of the samples' mean", () => {
  const { marks } = sampleMarks(
    { ax: "spread", m: 10, mt: "10 mV" },
    { v: 3, est: 2, lo: null, hi: 4 },
    same,
  );
  assert.deepEqual(at(marks, "ref"), [10, 8, 12]);
  assert.deepEqual(at(marks, "refh"), [7, 13]);
  assert.deepEqual(at(marks, "lim"), [6, 14]);
});

test("a spread's lower limit stands either side of the mean too, of a two-sided or an at-least line", () => {
  const both = sampleMarks(
    { ax: "spread", m: 10, mt: "10 mV" },
    { v: 3, est: 2, lo: 1, hi: 4 },
    same,
  );
  assert.deepEqual(at(both.marks, "lim"), [9, 11, 6, 14]);
  const least = sampleMarks(
    { ax: "spread", m: 10, mt: "10 mV" },
    { v: 3, lo: 1, hi: null },
    same,
  );
  assert.deepEqual(at(least.marks, "lim"), [9, 11]);
});

test("how the histogram is read states each form's mapping onto the samples' axis", () => {
  assert.match(readingOf("mean", "mean(x)"), /where they are on this axis/);
  assert.match(
    readingOf("abs", "abs(mean(x))"),
    /abs\(mean\(x\)\), the mean's distance from 0: its bound stands on the mean's side of 0, and its limit either side of 0/,
  );
  assert.match(
    readingOf("spread", "3 * sigma(x)"),
    /3 \* sigma\(x\), a distance from the mean: the lines stand at the mean, and either side of it at the estimate, the bound and the limit/,
  );
  assert.match(
    readingOf("", 'mean(x) - q("5 mV")'),
    /No line stands for the line's figures: its value, mean\(x\) - q\("5 mV"\), is no bare mean/,
  );
});

test("of another expression no figure of the report is drawn, only the samples' own mean", () => {
  // mean(x) - q("5 mV") at most 3 mV: its limit would stand at 8 mV of x,
  // which the report doesn't say; none is drawn.
  const { marks, drawn } = sampleMarks(
    { ax: "", m: 1, mt: "1 mV" },
    { v: 2, lo: null, hi: 3 },
    same,
  );
  assert.equal(drawn, false);
  assert.deepEqual(
    marks.map((m) => [m.x, m.cls]),
    [[1, "ref"]],
  );
});

test("a geometric mean's figures stand where they are, and a geometric spread's either side of it by ratio", () => {
  const mean = sampleMarks(
    { ax: "geometric_mean", g: 1, m: 2, mt: "2 V" },
    { v: 1.8, lo: 1.5, hi: null },
    same,
  );
  assert.equal(mean.drawn, true);
  assert.deepEqual(at(mean.marks, "ref"), [2]);
  assert.deepEqual(at(mean.marks, "refh"), [1.8]);
  assert.deepEqual(at(mean.marks, "lim"), [1.5]);
  assert.equal(mean.marks[0].label, "geometric mean 2 V");
  // A factor's figures over and times the geometric mean, unscaled by the
  // samples' prefix, which scales the mean alone.
  const ratio = sampleMarks(
    { ax: "geometric_spread", g: 1, m: 2, mt: "2 V" },
    { v: 1.25, est: 1.1, lo: null, hi: 2 },
    (x) => x * 1000,
  );
  assert.equal(ratio.drawn, true);
  assert.equal(ratio.spread, true);
  assert.deepEqual(at(ratio.marks, "ref"), [2000, 2000 / 1.1, 2000 * 1.1]);
  assert.deepEqual(at(ratio.marks, "refh"), [1600, 2500]);
  assert.deepEqual(at(ratio.marks, "lim"), [1000, 4000]);
  // Of samples in dB or levels, less and plus the factor in dB.
  const decibels = sampleMarks(
    { ax: "geometric_spread", g: 2, m: -20, mt: "-20 dBm" },
    { v: 1.5, est: 1, lo: null, hi: 3 },
    same,
  );
  assert.deepEqual(at(decibels.marks, "ref"), [-20, -21, -19]);
  assert.deepEqual(at(decibels.marks, "refh"), [-21.5, -18.5]);
  assert.deepEqual(at(decibels.marks, "lim"), [-23, -17]);
  assert.match(
    readingOf("geometric_spread", "geometric_sigma(x) ** 3", "", "V", 1),
    /a factor, the samples' spread by ratio.*over and times the estimate, the bound and the limit, on this logarithmic axis/,
  );
  assert.match(
    readingOf("geometric_spread", "geometric_sigma(x)", "", "dBm", 2),
    /less and plus the estimate.*in equal steps of dB/,
  );
  assert.match(
    readingOf("geometric_mean", "geometric_mean(x)", "", "V", 1),
    /the samples' geometric mean, the mean of their logarithms, so its estimate, bound and limit stand where they are on this logarithmic axis/,
  );
});

// A geometric statistic's histogram of linear samples, on a logarithmic
// axis: its bins equal in decades.
const { logHistogram } = await import("./js/tab_samples.mjs");

test("a histogram on a logarithmic axis bins its samples in equal steps of their logarithms", () => {
  const v = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512];
  const { bars, xd, top, note } = logHistogram(v, [10], 22.6, "uA");
  assert.equal(note, "");
  assert.equal(
    bars.reduce((n, b) => n + b.n, 0),
    v.length,
  );
  const decades = bars.map((b) => Math.log10(b.x1) - Math.log10(b.x0));
  for (const d of decades) assert.ok(Math.abs(d - decades[0]) < 1e-9, `${d}`);
  assert.ok(xd[0] < 1 && xd[1] > 512, `${xd}`);
  assert.ok(top >= 1.5);
  const equal = logHistogram([5, 5, 5], [], 5, "uA");
  assert.equal(equal.bars.length, 1);
  assert.equal(equal.note, "All 3 samples are equal (5 uA).");
});

// A histogram's bins: a round step, 12 to 18 of them over the span.
const { binWidth } = await import("./js/tab_samples.mjs");

test("a histogram's bins are a round step that makes 12 to 18 of them", () => {
  for (const span of [1, 3, 7.5, 0.02, 450, 1e-6, 12345]) {
    const width = binWidth(span);
    const count = Math.ceil(span / width);
    assert.ok(count >= 12 && count <= 18, `${span}: ${count} of ${width}`);
    const mantissa = width / Math.pow(10, Math.floor(Math.log10(width) + 1e-9));
    assert.ok(
      [1, 1.5, 2, 2.5, 3, 4, 5, 6, 8].some(
        (q) => Math.abs(mantissa - q) < 1e-9,
      ),
      `${span}: ${width}`,
    );
  }
  // Of 1: 0.06, 17 bins, as near 15 as 0.08's 13, and the first found.
  assert.equal(binWidth(1), 0.06);
  assert.equal(binWidth(15), 1);
});

// `worst(...)` over a Monte Carlo statistic, rendered by the Rust encoder
// (samples_fixture.rs): the judged member's histogram and note, following
// stage and condition, LSB kept unprefixed, and "No samples." where the
// report gives no judged key.
const SAMPLES_FIXTURE = fs.readFileSync(
  path.join(import.meta.dirname, "samples_fixture.html"),
  "utf8",
);

test("worst(...) over a statistic names its judged member, keeps LSB unprefixed, and follows stage and condition", async () => {
  const dom = await load(SAMPLES_FIXTURE);
  const root = viewOf(dom.window.document, "ev");
  const detail = pane(root).querySelector(".rdetail");

  // Default stage is after layout, condition 0 (tt): judged at [13].
  assert.equal(
    detail.querySelector('[data-set="tab"][aria-pressed="true"]').dataset.v,
    "samples",
  );
  assert.ok(detail.querySelectorAll("svg.plot rect.barx").length > 0);
  const labels = texts(detail, "svg.plot text.lab, svg.plot text.badt");
  for (const label of ["mean", "estimate", "95% bound", "limit"])
    assert.ok(labels.includes(label), labels.join("|"));
  // LSB takes no SI prefix (never "mLSB").
  const plotTexts = texts(detail, "svg.plot text");
  assert.ok(
    plotTexts.some((t) => t === "weights.dnl[1:] of one sample, LSB"),
    plotTexts.join("|"),
  );
  assert.ok(!plotTexts.some((t) => t.includes("mLSB")), plotTexts.join("|"));
  // Visible note directly under the plot names the judged member.
  assert.equal(
    detail.querySelector(".lv-figure > .fcap").textContent,
    "Samples of the one nearest failing of 31, at [13].",
  );
  assert.equal(
    detail.querySelector(".cgrid.stat tr").textContent,
    "member[13]",
  );

  // Switch to before layout: condition 0 is judged at [16].
  await click(dom, button(root, "stage", "s"));
  assert.equal(
    detail.querySelector(".lv-figure > .fcap").textContent,
    "Samples of the one nearest failing of 31, at [16].",
  );
  assert.equal(
    detail.querySelector(".cgrid.stat tr").textContent,
    "member[16]",
  );

  // Pick condition 1 (ss) before layout: judged at [8].
  await click(dom, detail.querySelector('td[data-cond="1"]'));
  assert.equal(
    detail.querySelector(".lv-figure > .fcap").textContent,
    "Samples of the one nearest failing of 31, at [8].",
  );
  assert.equal(detail.querySelector(".cgrid.stat tr").textContent, "member[8]");

  // Switch back to after layout at condition 1 (older report, no key):
  // shows "No samples." with no red error and no stats table.
  await click(dom, button(root, "stage", "x"));
  assert.equal(detail.querySelector(".pane p.bad"), null);
  assert.equal(detail.querySelector(".pane p.dim").textContent, "No samples.");
  assert.equal(detail.querySelector(".cgrid.stat"), null);

  // Open worst(abs(mean(weights.inl))) after layout: cond 0 judged at [13],
  // mirrored limit lines on both sides of 0; cond 1 (errored) shows "No samples.".
  await click(dom, row(root, "mismatch/inl_abs_mean"));
  assert.equal(
    detail.querySelector(".lv-figure > .fcap").textContent,
    "Samples of the one nearest failing of 32, at [13].",
  );
  assert.equal(
    detail.querySelector(".cgrid.stat tr").textContent,
    "member[13]",
  );
  assert.equal(detail.querySelectorAll("svg.plot line.lim").length, 2);
  await click(dom, detail.querySelector('td[data-cond="1"]'));
  assert.equal(detail.querySelector(".pane p.bad"), null);
  assert.equal(detail.querySelector(".pane p.dim").textContent, "No samples.");
});

test("sampleMarks uses converted marks (`mk`) when the line's unit differs and readingOf explains it", () => {
  const { marks, drawn } = sampleMarks(
    { ax: "mean", m: 0.4, mt: "0.4 V", mk: [0.75, 0.4, null, 3.125] },
    { v: -2.5, est: -7.959, lo: null, hi: 10, conf: 0.95 },
    (x) => x * 1000,
  );
  assert.equal(drawn, true);
  assert.deepEqual(at(marks, "ref"), [400]);
  assert.deepEqual(at(marks, "refh"), [750]);
  assert.deepEqual(at(marks, "lim"), [3125]);
  assert.match(
    readingOf("mean", "mean(m.outputs.low)", "dBV", "mV"),
    /Its figures in dBV are converted to mV on this axis/,
  );
  assert.match(
    readingOf("unmapped", "mean(m.outputs.low)", "dBV", "mV"),
    /No line stands for the line's figures: they are in dBV, which does not convert onto this axis in mV/,
  );
  const unmapped = sampleMarks(
    { ax: "unmapped", m: 0.4, mt: "0.4 V" },
    { v: -2.649, lo: null, hi: 10 },
    same,
  );
  assert.equal(unmapped.drawn, false);
  assert.deepEqual(
    unmapped.marks.map((m) => [m.x, m.cls]),
    [[0.4, "ref"]],
  );
});

const SAMPLES_FIXES_FIXTURE = fs.readFileSync(
  path.join(import.meta.dirname, "samples_fixes_fixture.html"),
  "utf8",
);

test("merged conditions, logarithmic units and spec formulas through the real Rust pipeline", async () => {
  const dom = await load(SAMPLES_FIXES_FIXTURE);
  const root = viewOf(dom.window.document, "fx");
  const detail = pane(root).querySelector(".rdetail");

  // 1. Merged condition (cell 0, worst): no histogram, no red error, no stats
  // table (no mean, sigma or member), plain muted note explaining why.
  assert.equal(detail.querySelectorAll("svg.plot rect.barx").length, 0);
  assert.equal(detail.querySelector(".pane p.bad"), null);
  assert.equal(detail.querySelector(".cgrid.stat"), null);
  assert.equal(
    detail.querySelector(".pane p.dim").textContent,
    "This cell holds several conditions that the report records alike, so their samples cannot be told apart; no samples are shown.",
  );

  // 2. Unmerged condition (cell 1) of the same line: unaffected, shows its
  // histogram and stats table ([0.1, 0.3, 0.5] at [2], mean 0.3, sigma 0.2).
  await click(dom, detail.querySelector('td[data-cond="1"]'));
  assert.ok(detail.querySelectorAll("svg.plot rect.barx").length > 0);
  assert.equal(detail.querySelector(".pane p.bad"), null);
  assert.equal(detail.querySelector("select[data-member-select]").value, "2");
  const unmergedRows = Array.from(
    detail.querySelectorAll(".cgrid.stat tr"),
  ).map((r) => r.textContent);
  assert.ok(unmergedRows.includes("mean0.3"), unmergedRows.join("|"));
  assert.ok(unmergedRows.includes("σ0.2"), unmergedRows.join("|"));
  assert.ok(unmergedRows.includes("estimate0.6"), unmergedRows.join("|"));

  // 3. Logarithmic line (at_most(worst(mean(m.outputs.low)), q("10 dBV"))):
  // linear mV histogram, linear mean 0.4 V and finite sigma 0.2 V, dBV report
  // figures beside, and converted bound/limit marks on the linear axis.
  await click(dom, row(root, "log_unit/out_low_dbv"));
  assert.ok(detail.querySelectorAll("svg.plot rect.barx").length > 0);
  assert.equal(detail.querySelector(".pane p.bad"), null);
  const logTexts = texts(detail, "svg.plot text");
  assert.ok(
    logTexts.some((t) => t === "m.outputs.low of one sample, mV"),
    logTexts.join("|"),
  );
  const logLabels = texts(detail, "svg.plot text.lab, svg.plot text.badt");
  for (const label of ["mean 0.4 V", "95% bound", "limit"])
    assert.ok(logLabels.includes(label), logLabels.join("|"));
  const logRows = Array.from(detail.querySelectorAll(".cgrid.stat tr")).map(
    (r) => r.textContent,
  );
  assert.ok(logRows.includes("mean0.4 V"), logRows.join("|"));
  assert.ok(logRows.includes("σ0.2 V"), logRows.join("|"));
  assert.ok(
    logRows.some((r) => r.includes("estimate") && r.includes("dBV")),
    logRows.join("|"),
  );
  assert.ok(!logRows.some((r) => r.includes("inf")), logRows.join("|"));
  assert.match(
    detail.textContent,
    /Its figures in dBV are converted to mV on this axis/,
  );

  // 4. Keyed formula `weights` inside worst(mean(m.outputs.low * weights)):
  // weighted histogram, no red error, bound and limit marks drawn.
  await click(dom, row(root, "formulas/weighted_every"));
  assert.ok(detail.querySelectorAll("svg.plot rect.barx").length > 0);
  assert.equal(detail.querySelector(".pane p.bad"), null);
  assert.equal(
    detail.querySelector("select[data-member-select]").value,
    "outb",
  );
  const wRows = Array.from(detail.querySelectorAll(".cgrid.stat tr")).map(
    (r) => r.textContent,
  );
  assert.ok(wRows.includes("mean700 mV"), wRows.join("|"));
  const wLabels = texts(detail, "svg.plot text.lab, svg.plot text.badt");
  assert.ok(wLabels.includes("95% bound"), wLabels.join("|"));
  assert.ok(wLabels.includes("limit"), wLabels.join("|"));

  // 5. Literal formula `k = 4` in worst(k * sigma(m.linearity[:-1])):
  // classified as spread, draws mean, estimate, 95% bound and limit marks.
  await click(dom, row(root, "formulas/k_sigma_every"));
  assert.ok(detail.querySelectorAll("svg.plot rect.barx").length > 0);
  assert.equal(detail.querySelector(".pane p.bad"), null);
  const kLabels = texts(detail, "svg.plot text.lab, svg.plot text.badt");
  for (const label of ["mean", "estimate", "95% bound", "limit"])
    assert.ok(kLabels.includes(label), kLabels.join("|"));

  // 6. Expression reading layout() before layout: plain muted note, no red
  // error, no histogram, no stats table.
  await click(dom, row(root, "unreadable/lay_mean"));
  assert.equal(detail.querySelectorAll("svg.plot rect.barx").length, 0);
  assert.equal(detail.querySelector(".pane p.bad"), null);
  assert.equal(detail.querySelector(".cgrid.stat"), null);
  assert.match(detail.querySelector(".pane p.dim").textContent, /layout data/);
});

test("worst(...) spread figure, click and keyboard select to inspect a member, way back, unspread, named keys and budgeted condition", async () => {
  const dom = await load(SAMPLES_FIXES_FIXTURE);
  const root = viewOf(dom.window.document, "fx");
  const detail = pane(root).querySelector(".rdetail");
  const memberSelect = () => detail.querySelector("select[data-member-select]");
  const chooseSelect = async (value) => {
    const sel = memberSelect();
    sel.focus();
    sel.value = value;
    sel.dispatchEvent(new dom.window.Event("change", { bubbles: true }));
    await new Promise((r) => dom.window.setTimeout(r, 0));
  };

  // Open `spread/lin_spread` (condition 0 = tt, 4 whole-number members:
  // [0] unspread 0.0, [1] moderate, [2] judged widest, [3] small).
  await click(dom, row(root, "spread/lin_spread"));
  const figs = () => detail.querySelectorAll(".pane .lv-figure");
  assert.equal(figs().length, 2, "spread figure above histogram");
  const spreadSvg = () => figs()[0].querySelector("svg.plot");
  const histSvg = () => figs()[1].querySelector("svg.plot");

  // Spread draws two discrete point series (bound circles + estimate diamonds),
  // no connecting polylines, inline legend keys, limit + forbidden band, and
  // the judged member [2] ringed.
  assert.equal(spreadSvg().querySelectorAll("polyline").length, 0);
  assert.equal(spreadSvg().querySelectorAll("circle.sp.main.click").length, 4);
  assert.equal(
    spreadSvg().querySelectorAll("polygon.sp.main.s1.click").length,
    4,
  );
  assert.equal(spreadSvg().querySelectorAll("rect.sphit").length, 4);
  assert.deepEqual(texts(figs()[0], ".ptitle .pkeys > span"), [
    "95% bound",
    "estimate",
  ]);
  assert.equal(spreadSvg().querySelectorAll("line.lim").length, 1);
  assert.equal(spreadSvg().querySelectorAll("rect.zonef").length, 1);
  assert.equal(
    spreadSvg().querySelectorAll("circle.mk.ring:not(.pick)").length,
    1,
  );
  assert.equal(spreadSvg().querySelectorAll("circle.mk.ring.pick").length, 0);
  assert.equal(detail.querySelector(".smback"), null);
  assert.equal(memberSelect().getAttribute("aria-label"), "Member");
  assert.equal(memberSelect().value, "2");
  assert.deepEqual(
    Array.from(memberSelect().options).map((o) => [o.value, o.textContent]),
    [
      ["0", "[0]"],
      ["1", "[1]"],
      ["2", "[2] (judged)"],
      ["3", "[3]"],
    ],
  );
  assert.match(detail.querySelector(".smember").textContent, /at \[2\]/);

  // Finding 5: judged member [2]'s histogram bound mark uses exact float64
  // from cell.em rather than 6-digit rounded cell.v.
  const spreadDesc = figs()[0].ledareFigure.description;
  const histDesc = figs()[1].ledareFigure.description;
  const judgedPackedBound = spreadDesc.panels[0].series[0].y[2];
  const histBoundLines = histDesc.panels[0].lines
    .filter((l) => l.role === "bound")
    .map((l) => l.at);
  assert.equal(histBoundLines.length, 2);
  assert.ok(
    Math.abs((histBoundLines[1] - histBoundLines[0]) / 2 - judgedPackedBound) <
      1e-15,
    `expected exact ${judgedPackedBound}, got ${histBoundLines}`,
  );

  // Finding 7: choosing member [1] via the keyboard-accessible native select
  // switches the histogram, table, sentence and spread highlight identically
  // to clicking, and keeps keyboard focus on the select.
  await chooseSelect("1");
  assert.equal(memberSelect().value, "1");
  assert.equal(
    root.activeElement || dom.window.document.activeElement,
    memberSelect(),
  );
  assert.match(
    detail.querySelector(".smember").textContent,
    /Samples at \[1\] \(judged: \[2\]\)/,
  );
  assert.ok(detail.querySelector(".smback"));
  assert.equal(
    detail.querySelector(".smback").textContent,
    "Back to judged [2]",
  );
  assert.equal(
    spreadSvg().querySelectorAll("circle.mk.ring:not(.pick)").length,
    1,
  );
  assert.equal(spreadSvg().querySelectorAll("circle.mk.ring.pick").length, 1);
  assert.equal(spreadSvg().querySelectorAll("line.refh").length, 1);
  const m1Rows = Array.from(detail.querySelectorAll(".cgrid.stat tr")).map(
    (r) => r.textContent,
  );
  assert.ok(m1Rows.includes("mean0.12"), m1Rows.join("|"));
  assert.ok(m1Rows.includes("σ0.02"), m1Rows.join("|"));

  // Click member [0] (all three samples literally 0.0): select follows click,
  // draws one centered bar with truthful tooltip, keeps all report marks,
  // and says all samples are equal.
  await click(dom, spreadSvg().querySelector('.sp[data-member="0"]'));
  assert.equal(memberSelect().value, "0");
  const unspreadBars = histSvg().querySelectorAll("rect.barx");
  assert.equal(unspreadBars.length, 1);
  assert.equal(unspreadBars[0].getAttribute("data-tip"), "3 of 3 samples at 0");
  const unspreadLabels = texts(histSvg(), "text.lab, text.badt");
  for (const label of ["mean", "estimate", "95% bound", "limit"])
    assert.ok(unspreadLabels.includes(label), unspreadLabels.join("|"));
  assert.match(
    figs()[1].querySelector(".fcap").textContent,
    /All 3 samples are equal \(0\)\./,
  );

  // Way back #1: click the "Back to judged [2]" button; select follows.
  await click(dom, detail.querySelector(".smback"));
  assert.equal(memberSelect().value, "2");
  assert.equal(detail.querySelector(".smback"), null);
  assert.equal(spreadSvg().querySelectorAll("circle.mk.ring.pick").length, 0);

  // Way back #2: click [1], then click the judged member [2] directly in the spread.
  await click(dom, spreadSvg().querySelector('rect.sphit[data-member="1"]'));
  assert.equal(memberSelect().value, "1");
  await click(dom, spreadSvg().querySelector('rect.sphit[data-member="2"]'));
  assert.equal(memberSelect().value, "2");
  assert.equal(detail.querySelector(".smback"), null);

  // Way back #3: pick [1] in select, then pick judged [2] in select.
  await chooseSelect("1");
  assert.ok(detail.querySelector(".smback"));
  await chooseSelect("2");
  assert.equal(memberSelect().value, "2");
  assert.equal(detail.querySelector(".smback"), null);

  // Budgeted condition (condition 1 = ss): judged member [2] still has its
  // histogram; clicking [1] keeps the spread and explains why samples were dropped.
  await click(dom, detail.querySelector('td[data-cond="1"]'));
  assert.equal(figs().length, 2);
  assert.ok(histSvg().querySelectorAll("rect.barx").length > 0);
  await click(dom, spreadSvg().querySelector('rect.sphit[data-member="1"]'));
  assert.equal(figs().length, 1, "spread stays visible without histogram");
  assert.match(
    detail.querySelector(".pane p.dim").textContent,
    /not kept at this condition to stay within the page's size budget/,
  );
  assert.equal(memberSelect().value, "1");
  const bRows = Array.from(detail.querySelectorAll(".cgrid.stat tr")).map(
    (r) => r.textContent,
  );
  assert.ok(bRows.includes("samplesnot kept"), bRows.join("|"));
  assert.ok(detail.querySelector(".smback"));

  // Named map keys (`formulas/weighted_every`, keys "outa" and "outb"):
  // names appear as x ticks, and clicking "outa" switches the histogram and table.
  await click(dom, row(root, "formulas/weighted_every"));
  assert.equal(figs().length, 2);
  const namedTexts = texts(spreadSvg(), "text");
  assert.ok(namedTexts.includes("outa"), namedTexts.join("|"));
  assert.ok(namedTexts.includes("outb"), namedTexts.join("|"));
  assert.equal(memberSelect().value, "outb");
  await click(dom, spreadSvg().querySelector('rect.sphit[data-member="outa"]'));
  assert.equal(memberSelect().value, "outa");
  const outaRows = Array.from(detail.querySelectorAll(".cgrid.stat tr")).map(
    (r) => r.textContent,
  );
  assert.ok(outaRows.includes("mean250 mV"), outaRows.join("|"));

  // Older report without `Every.members` (`SAMPLES_FIXTURE`) renders no spread figure
  // and no member select.
  const older = await load(SAMPLES_FIXTURE);
  const olderRoot = viewOf(older.window.document, "ev");
  const olderDetail = pane(olderRoot).querySelector(".rdetail");
  assert.equal(olderDetail.querySelectorAll(".pane .lv-figure").length, 1);
  assert.equal(olderDetail.querySelector(".smember"), null);
  assert.equal(olderDetail.querySelector("select[data-member-select]"), null);
});

test("review findings 1, 2, 4 and 6 through the real Rust pipeline", async () => {
  const dom = await load(SAMPLES_FIXES_FIXTURE);
  const root = viewOf(dom.window.document, "fx");
  const detail = pane(root).querySelector(".rdetail");
  const figs = () => detail.querySelectorAll(".pane .lv-figure");
  const spreadSvg = () => figs()[0].querySelector("svg.plot");
  const histSvg = () => figs()[1].querySelector("svg.plot");
  const memberSelect = () => detail.querySelector("select[data-member-select]");

  // Verify embedded JSON for every non-finite & missing-judged line: the
  // judged member in `cell.em` agrees with the cell's own recorded measurement.
  const embedded = JSON.parse(
    Array.from(
      dom.window.document.querySelectorAll('script[type="application/json"]'),
    )
      .map((s) => s.textContent)
      .find((t) => t.includes('"results"')),
  );
  const unpackF64 = (b64) => {
    const buf = globalThis.Buffer.from(b64, "base64");
    return Array.from(
      new Float64Array(buf.buffer, buf.byteOffset, buf.byteLength / 8),
    );
  };
  const assertJudgedAgrees = (testName, label, expectedKey) => {
    const line = embedded.results.s.lines.find(
      (l) => l.t === testName && l.l === label,
    );
    assert.ok(line, `missing line ${testName}/${label}`);
    const cell = line.c[0];
    assert.equal(cell.ek, expectedKey, `${testName}/${label} judged key`);
    const [keys, valsB64, estsB64] = cell.em;
    const idx = keys.indexOf(expectedKey);
    assert.ok(idx >= 0, `${testName}/${label} judged key in em`);
    const val = unpackF64(valsB64)[idx];
    const est = unpackF64(estsB64)[idx];
    const nonFiniteText = (x) =>
      Number.isNaN(x) ? "NaN" : x > 0 ? "inf" : "-inf";
    if (Number.isFinite(val)) {
      assert.ok(
        Math.abs(val - cell.v) <= Math.abs(val) * 1e-5 + 1e-12,
        `${testName}/${label}: member ${val} vs cell ${cell.v}`,
      );
    } else {
      assert.equal(cell.v, null, `${testName}/${label}: non-finite cell.v`);
      assert.equal(cell.t, nonFiniteText(val));
    }
    if (Number.isFinite(est)) {
      assert.ok(
        Math.abs(est - cell.est) <= Math.abs(est) * 1e-5 + 1e-12,
        `${testName}/${label}: member est ${est} vs cell est ${cell.est}`,
      );
    } else {
      assert.equal(cell.est, null, `${testName}/${label}: non-finite cell.est`);
      assert.equal(cell.estt, nonFiniteText(est));
    }
  };
  assertJudgedAgrees("missing_judged", "lin_missing", "4");
  assertJudgedAgrees("nonfinite", "lin_nonfinite", "1");
  assertJudgedAgrees("nonfinite", "all_nonfinite", "2");
  assertJudgedAgrees("nonfinite", "ends_nonfinite", "1");

  // Finding 1: judged key [4] (recorded on 5-element evaluation) missing from
  // the view's extracted samples still draws the full 5-member spread, shows
  // [4]'s note where the histogram would be, keeps the figures table & select
  // visible, and lets the reader inspect [1]'s histogram.
  await click(dom, row(root, "missing_judged/lin_missing"));
  assert.equal(figs().length, 1, "spread shown even when judged samples fail");
  assert.equal(spreadSvg().querySelectorAll("circle.sp.main.click").length, 5);
  assert.match(detail.querySelector(".pane p.dim").textContent, /\[4\]/);
  assert.equal(memberSelect().value, "4");
  assert.ok(
    Array.from(detail.querySelectorAll(".cgrid.stat tr")).some(
      (r) => r.textContent === "samplesunavailable",
    ),
  );
  await click(dom, spreadSvg().querySelector('rect.sphit[data-member="1"]'));
  assert.equal(figs().length, 2, "readable member [1] shows its histogram");
  assert.equal(memberSelect().value, "1");
  assert.ok(histSvg().querySelectorAll("rect.barx").length > 0);
  const m1Rows = Array.from(detail.querySelectorAll(".cgrid.stat tr")).map(
    (r) => r.textContent,
  );
  assert.ok(m1Rows.includes("samples3"), m1Rows.join("|"));
  assert.ok(m1Rows.includes("mean0.12"), m1Rows.join("|"));

  // Finding 2: real-recorder non-finite members:
  // - [1] overflows sum -> estimate +∞ and lower bound NaN, judged first by the
  //   recorder; omitted from plotting (heading "3 of 4"), marked with a vertical
  //   line (no ring), clickable via its column hit target with data-tip.
  // - [2] has finite mean 0 and overflowing sigma -> partial non-finite (bound
  //   −∞, estimate 0), plotted at estimate 0 and noted as partially omitted.
  // - finite member [3] remains inspectable with its histogram and accent ring.
  await click(dom, row(root, "nonfinite/lin_nonfinite"));
  assert.equal(
    figs().length,
    1,
    "judged [1] has non-finite mean -> spread + note",
  );
  assert.equal(memberSelect().value, "1");
  assert.equal(
    figs()[0].querySelector(".ptitle > span").textContent,
    "Spread across 3 of 4 members",
  );
  const nfNotes = Array.from(figs()[0].querySelectorAll(":scope > .fcap")).map(
    (e) => e.textContent,
  );
  assert.ok(
    nfNotes.some((t) => /Not plotted \(non-finite\): \[1\].*NaN.*∞/.test(t)),
    nfNotes.join("|"),
  );
  assert.ok(
    nfNotes.some((t) => /Non-finite figure omitted: \[2\].*−∞/.test(t)),
    nfNotes.join("|"),
  );
  assert.equal(spreadSvg().querySelectorAll("circle.mk.ring").length, 0);
  assert.equal(spreadSvg().querySelectorAll("line.ref").length, 1);
  const hit1 = spreadSvg().querySelector('rect.sphit[data-member="1"]');
  assert.ok(hit1, "non-finite column still has a click target");
  assert.match(hit1.getAttribute("data-tip"), /NaN.*∞/);
  const nfRows = Array.from(detail.querySelectorAll(".cgrid.stat tr")).map(
    (r) => r.textContent,
  );
  assert.ok(nfRows.includes("samplesunavailable"), nfRows.join("|"));
  assert.ok(nfRows.includes("estimate∞"), nfRows.join("|"));
  assert.ok(nfRows.includes("95% boundNaN"), nfRows.join("|"));
  assert.match(detail.querySelector(".pane p.dim").textContent, /not finite/);
  await click(dom, spreadSvg().querySelector('rect.sphit[data-member="3"]'));
  assert.equal(figs().length, 2, "finite member [3] shows its histogram");
  assert.equal(memberSelect().value, "3");
  assert.equal(spreadSvg().querySelectorAll("circle.mk.ring.pick").length, 1);
  assert.equal(spreadSvg().querySelectorAll("line.refh").length, 1);
  assert.ok(histSvg().querySelectorAll("rect.barx").length > 0);

  // Finding 4: empty map key "" displays as "[]" on tick, hover, sentence,
  // markers and select option while keeping raw "" as its selection value.
  await click(dom, row(root, "empty_key/empty_map_every"));
  assert.equal(figs().length, 2);
  const emptyTickTexts = texts(spreadSvg(), "text");
  assert.ok(emptyTickTexts.includes("[]"), emptyTickTexts.join("|"));
  assert.ok(emptyTickTexts.includes("outa"), emptyTickTexts.join("|"));
  assert.ok(emptyTickTexts.includes("outb"), emptyTickTexts.join("|"));
  assert.equal(memberSelect().options[0].value, "");
  assert.equal(memberSelect().options[0].textContent, "[]");
  // Hover readout on column 0 prints "[]: ..." rather than "0: ...".
  const svgEl = spreadSvg();
  svgEl.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: 470,
    height: 175,
  });
  const col0Dot = svgEl.querySelector("circle.sp.main");
  const x0 = Number(col0Dot.getAttribute("cx"));
  const y0 = Number(col0Dot.getAttribute("cy"));
  svgEl.dispatchEvent(
    new dom.window.MouseEvent("mousemove", {
      bubbles: true,
      composed: true,
      clientX: x0,
      clientY: y0,
    }),
  );
  await new Promise((r) => dom.window.setTimeout(r, 0));
  const hoverText = pane(root).querySelector(".tip").textContent;
  assert.match(hoverText, /^\[\]: /, hoverText);
  assert.ok(!hoverText.startsWith("0:"), hoverText);
  // Clicking column "" selects raw "" and names it [] in sentence and markers.
  await click(dom, spreadSvg().querySelector('rect.sphit[data-member=""]'));
  assert.equal(memberSelect().value, "");
  assert.match(
    detail.querySelector(".smember").textContent,
    /Samples at \[\] \(judged: \[outb\]\)\./,
  );
  assert.ok(
    texts(spreadSvg(), "text.lab").includes("shown []"),
    texts(spreadSvg(), "text.lab").join("|"),
  );

  // Finding 6: samples [1 - 1e-13, 1, 1 + 1e-13] against a tight limit (1e-11)
  // bin into multiple bars rather than collapsing into one bar, keeping all marks;
  // against a wide limit (0.25) they draw one centered bar, keep all marks, and
  // report their true span rather than "within numerical rounding" or "all equal".
  await click(dom, row(root, "tiny_spread/tight_lim"));
  assert.equal(figs().length, 2);
  assert.ok(
    histSvg().querySelectorAll("rect.barx").length > 1,
    "real 1e-13 spread over 1.0 must bin when axis allows it",
  );
  for (const label of ["mean", "estimate", "95% bound", "limit"])
    assert.ok(
      texts(histSvg(), "text.lab, text.badt").includes(label),
      texts(histSvg(), "text.lab, text.badt").join("|"),
    );
  assert.equal(figs()[1].querySelector(":scope > .fcap"), null);

  await click(dom, row(root, "tiny_spread/wide_lim"));
  assert.equal(figs().length, 2);
  assert.equal(histSvg().querySelectorAll("rect.barx").length, 1);
  for (const label of ["mean", "estimate", "95% bound", "limit"])
    assert.ok(
      texts(histSvg(), "text.lab, text.badt").includes(label),
      texts(histSvg(), "text.lab, text.badt").join("|"),
    );
  const wideNote = figs()[1].querySelector(":scope > .fcap").textContent;
  assert.match(wideNote, /^All 3 samples lie within 2e−13 of 1\.$/);
  assert.ok(!/rounding|equal/i.test(wideNote), wideNote);

  // Re-check 1: numbered spreads with all members non-finite or non-finite
  // members at the ends keep every member on the x axis (ticks and hit
  // targets), and the axis does not shift when choosing another member.
  const chooseSelect = async (value) => {
    const sel = memberSelect();
    sel.focus();
    sel.value = value;
    sel.dispatchEvent(
      new dom.window.Event("change", { bubbles: true, composed: true }),
    );
    await new Promise((r) => dom.window.setTimeout(r, 0));
  };
  const xTickLayout = () =>
    Array.from(spreadSvg().querySelectorAll("text"))
      .filter(
        (t) =>
          Number(t.getAttribute("x")) >= 64 && /^[0-3]$/.test(t.textContent),
      )
      .map((t) => [t.textContent, t.getAttribute("x")]);
  const hitMembers = () =>
    Array.from(spreadSvg().querySelectorAll("rect.sphit")).map((r) =>
      r.getAttribute("data-member"),
    );

  await click(dom, row(root, "nonfinite/all_nonfinite"));
  assert.equal(figs().length, 1, "all non-finite -> spread + judged note");
  assert.equal(memberSelect().value, "2");
  assert.equal(
    figs()[0].querySelector(".ptitle").textContent,
    "Spread across 0 of 4 members",
  );
  assert.equal(spreadSvg().querySelectorAll("circle.mk.ring").length, 0);
  assert.equal(spreadSvg().querySelectorAll("line.ref").length, 1);
  assert.deepEqual(hitMembers(), ["0", "1", "2", "3"]);
  const allInitialTicks = xTickLayout();
  assert.deepEqual(
    allInitialTicks.map(([label]) => label),
    ["0", "1", "2", "3"],
  );
  await chooseSelect("0");
  assert.equal(spreadSvg().querySelectorAll("circle.mk.ring.pick").length, 0);
  assert.equal(spreadSvg().querySelectorAll("line.refh").length, 1);
  assert.deepEqual(hitMembers(), ["0", "1", "2", "3"]);
  assert.deepEqual(xTickLayout(), allInitialTicks);
  const all0Rows = Array.from(detail.querySelectorAll(".cgrid.stat tr")).map(
    (r) => r.textContent,
  );
  assert.ok(all0Rows.includes("estimate−∞"), all0Rows.join("|"));
  assert.ok(all0Rows.includes("95% bound−∞"), all0Rows.join("|"));
  await chooseSelect("3");
  assert.deepEqual(hitMembers(), ["0", "1", "2", "3"]);
  assert.deepEqual(xTickLayout(), allInitialTicks);

  await click(dom, row(root, "nonfinite/ends_nonfinite"));
  assert.equal(figs().length, 2, "finite judged [1] opens with histogram");
  assert.equal(memberSelect().value, "1");
  assert.equal(
    figs()[0].querySelector(".ptitle > span").textContent,
    "Spread across 2 of 4 members",
  );
  assert.deepEqual(hitMembers(), ["0", "1", "2", "3"]);
  const endsInitialTicks = xTickLayout();
  assert.deepEqual(
    endsInitialTicks.map(([label]) => label),
    ["0", "1", "2", "3"],
  );
  await chooseSelect("0");
  assert.equal(figs().length, 1, "non-finite end [0] shows note, no histogram");
  assert.equal(spreadSvg().querySelectorAll("circle.mk.ring.pick").length, 0);
  assert.equal(spreadSvg().querySelectorAll("line.refh").length, 1);
  assert.deepEqual(hitMembers(), ["0", "1", "2", "3"]);
  assert.deepEqual(xTickLayout(), endsInitialTicks);
  await chooseSelect("3");
  assert.equal(figs().length, 1);
  assert.deepEqual(hitMembers(), ["0", "1", "2", "3"]);
  assert.deepEqual(xTickLayout(), endsInitialTicks);
  await chooseSelect("2");
  assert.equal(figs().length, 2, "finite [2] draws histogram and accent ring");
  assert.equal(spreadSvg().querySelectorAll("circle.mk.ring.pick").length, 1);
  assert.equal(spreadSvg().querySelectorAll("line.refh").length, 1);
  assert.deepEqual(xTickLayout(), endsInitialTicks);
  assert.ok(histSvg().querySelectorAll("rect.barx").length > 0);

  // Re-check 2: unequal samples [0.10028 V, 0.10028000000000001 V] that round
  // to one float64 when scaled to mV draw one centered bar without falsely
  // claiming all samples are equal, using the pre-scaling span scaled to mV.
  await click(dom, row(root, "scaled_ulps/high_mv_ulps"));
  await chooseSelect("outa");
  assert.equal(figs().length, 2);
  const ulpFig = figs()[1];
  assert.equal(ulpFig.ledareFigure.description.panels[0].x.unit, "mV");
  const ulpBars = ulpFig.querySelectorAll("svg.plot rect.barx");
  assert.equal(ulpBars.length, 1);
  assert.match(
    ulpBars[0].getAttribute("data-tip"),
    /^2 of 2 samples within 1\.388e−14 mV of 100\.3 mV$/,
  );
  const ulpNote = ulpFig.querySelector(":scope > .fcap").textContent;
  assert.match(
    ulpNote,
    /^All 2 samples lie within 1\.388e−14 mV of 100\.3 mV\.$/,
  );
  assert.ok(!/equal/i.test(ulpNote), ulpNote);
});

test("a geometric statistic's samples, marks and figures agree with its report, through the real Rust pipeline", async () => {
  const dom = await load(SAMPLES_FIXES_FIXTURE);
  const root = viewOf(dom.window.document, "fx");
  const detail = pane(root).querySelector(".rdetail");
  const hist = () => detail.querySelector(".pane .lv-figure");
  const embedded = JSON.parse(
    Array.from(
      dom.window.document.querySelectorAll('script[type="application/json"]'),
    )
      .map((s) => s.textContent)
      .find((t) => t.includes('"results"')),
  );
  const lineOf = (label) =>
    embedded.results.s.lines.find((l) => l.t === "geometric" && l.l === label);
  // The page's data writes a cell's figures to six digits, and the marks'
  // own (`mk`) whole.
  const near = (a, b, what, within = 1e-9) =>
    assert.ok(Math.abs(a - b) <= Math.abs(b) * within, `${what}: ${a} vs ${b}`);
  const marksOf = (label) =>
    embedded.results.s.smp["geometric/" + label + "@0"];
  const rows = () =>
    Array.from(detail.querySelectorAll(".cgrid.stat tr")).map(
      (r) => r.textContent,
    );
  const linesAt = (role) =>
    hist()
      .ledareFigure.description.panels[0].lines.filter((l) => l.role === role)
      .map((l) => l.at);
  // Gains of 1.9, 2 and 2.1 V/V: their geometric mean, the exponential of
  // their logarithms' mean.
  const gains = [1.9, 2.0, 2.1];
  const gm = Math.exp(gains.map(Math.log).reduce((a, b) => a + b) / 3);

  // 1. Three sigma of the gain's factor, held at most 2: on a logarithmic
  // axis, its estimate, bound and limit factors over and times the
  // geometric mean, the bound the report's value.
  await click(dom, row(root, "geometric/gain_factor"));
  // Gains in V/V are of a number's dimension, as like units cancel, so
  // they are drawn in 1, the factor's own unit, of which the page writes no
  // converted marks (`mk`) and the cell's bound stands.
  const factor = lineOf("gain_factor").c[0];
  assert.equal(marksOf("gain_factor").mk, undefined);
  const factorBound = factor.v;
  const panel = hist().ledareFigure.description.panels[0];
  assert.equal(panel.x.log, true);
  assert.equal(panel.x.unit, "1");
  const [mean] = linesAt("ref");
  near(mean, gm, "the geometric mean");
  const bound = linesAt("bound");
  near(bound[0], gm / factorBound, "the bound below", 1e-5);
  near(bound[1], gm * factorBound, "the bound above", 1e-5);
  const [below, above] = linesAt("limit");
  near(below, gm / 2, "the limit below");
  near(above, gm * 2, "the limit above");
  const factorRows = rows();
  assert.ok(factorRows[1].startsWith("geometric mean"), factorRows.join("|"));
  assert.ok(factorRows[2].startsWith("geometric σ"), factorRows.join("|"));
  assert.ok(
    factorRows.includes("95% bound" + factor.t),
    factorRows.join("|") + " " + factor.t,
  );
  assert.ok(factorRows.includes("limit≤ 2"), factorRows.join("|"));
  assert.match(detail.textContent, /a factor, the samples' spread by ratio/);

  // 2. The geometric mean of highs of 0.2, 0.4 and 0.6 V, at least 100 mV:
  // on a logarithmic axis in mV, its bound and limit where they are.
  await click(dom, row(root, "geometric/high_mean"));
  const high = lineOf("high_mean").c[0];
  const meanPanel = hist().ledareFigure.description.panels[0];
  assert.equal(meanPanel.x.log, true);
  const scale = meanPanel.x.unit === "mV" ? 1000 : 1;
  const highs = [0.2, 0.4, 0.6];
  const highGm = Math.exp(highs.map(Math.log).reduce((a, b) => a + b) / 3);
  near(linesAt("ref")[0], highGm * scale, "the highs' geometric mean");
  const highBound = (marksOf("high_mean").mk || [high.v])[0];
  near(highBound, high.v, "the report's bound in the page", 1e-5);
  near(
    linesAt("bound")[0] / scale,
    highBound / (lineOf("high_mean").u === "mV" ? 1000 : 1),
    "the bound",
  );
  assert.ok(rows()[1].startsWith("geometric mean"), rows().join("|"));

  // 3. The worked example's spread in dB: in equal steps of dB, its figures
  // less and plus the factor about the mean of the gains' dB.
  await click(dom, row(root, "geometric/gain_3sigma"));
  const decibels = lineOf("gain_3sigma").c[0];
  const dbPanel = hist().ledareFigure.description.panels[0];
  assert.ok(!dbPanel.x.log);
  assert.equal(dbPanel.x.unit, "dB");
  const dbMean =
    gains.map((g) => 20 * Math.log10(g)).reduce((a, b) => a + b) / 3;
  near(linesAt("ref")[0], dbMean, "the mean of the gains' dB");
  const dbBound = linesAt("bound");
  near(dbBound[1] - dbMean, decibels.v, "the bound in dB", 1e-5);
  near(dbMean - dbBound[0], decibels.v, "the bound in dB below", 1e-5);
  assert.ok(
    rows().some((r) => r.startsWith("geometric σ") && r.endsWith("dB")),
    rows().join("|"),
  );

  // 4. The geometric mean of levels in dBV, in equal steps of dB.
  await click(dom, row(root, "geometric/high_dbv"));
  const levelPanel = hist().ledareFigure.description.panels[0];
  assert.ok(!levelPanel.x.log);
  assert.equal(levelPanel.x.unit, "dBV");
  const dbv = highs.map((h) => 20 * Math.log10(h)).reduce((a, b) => a + b) / 3;
  near(linesAt("ref")[0], dbv, "the levels' mean");

  // 5. A factor of samples in %, held to 150 %: its figures are the
  // factor's, 1.5 and not 150, over and times the samples' geometric mean,
  // though the samples and the line are both in %.
  await click(dom, row(root, "geometric/lin_factor_pct"));
  const pct = lineOf("lin_factor_pct").c[0];
  const [pctBound] = marksOf("lin_factor_pct").mk;
  near(
    pctBound * 100,
    pct.v,
    "the bound, a factor, beside the line's in %",
    1e-5,
  );
  const pctPanel = hist().ledareFigure.description.panels[0];
  assert.equal(pctPanel.x.log, true);
  assert.equal(pctPanel.x.unit, "%");
  const pctMean = Math.exp(
    [100, 103, 98].map(Math.log).reduce((a, b) => a + b) / 3,
  );
  near(linesAt("ref")[0], pctMean, "the samples' geometric mean in %");
  const [pctBelow, pctAbove] = linesAt("limit");
  near(pctBelow, pctMean / 1.5, "the limit below");
  near(pctAbove, pctMean * 1.5, "the limit above");
  const pctBounds = linesAt("bound");
  near(pctBounds[1], pctMean * pctBound, "the bound above");

  // 6. A chain of powers, through a derived value, `squared ** 3` of
  // `geometric_sigma(m.gain) ** 2`: drawn as any factor, at the recorded
  // bound.
  await click(dom, row(root, "geometric/gain_chain"));
  const chain = lineOf("gain_chain").c[0];
  const chainPanel = hist().ledareFigure.description.panels[0];
  assert.equal(chainPanel.x.log, true);
  near(linesAt("ref")[0], gm, "the geometric mean");
  const chainBounds = linesAt("bound");
  near(chainBounds[1], gm * chain.v, "the bound above", 1e-5);
  near(chainBounds[0], gm / chain.v, "the bound below", 1e-5);
});
