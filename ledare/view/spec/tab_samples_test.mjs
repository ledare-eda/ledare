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

// `every(...)` over a Monte Carlo statistic, rendered by the Rust encoder
// (samples_fixture.rs): the judged member's histogram and note, following
// stage and condition, LSB kept unprefixed, and "No samples." where the
// report gives no judged key.
const SAMPLES_FIXTURE = fs.readFileSync(
  path.join(import.meta.dirname, "samples_fixture.html"),
  "utf8",
);

test("every(...) over a statistic names its judged member, keeps LSB unprefixed, and follows stage and condition", async () => {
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

  // Open every(abs(mean(weights.inl))) after layout: cond 0 judged at [13],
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
  const unmergedRows = Array.from(
    detail.querySelectorAll(".cgrid.stat tr"),
  ).map((r) => r.textContent);
  assert.equal(unmergedRows[0], "member[2]");
  assert.ok(unmergedRows.includes("mean0.3"), unmergedRows.join("|"));
  assert.ok(unmergedRows.includes("σ0.2"), unmergedRows.join("|"));
  assert.ok(unmergedRows.includes("estimate0.6"), unmergedRows.join("|"));

  // 3. Logarithmic line (at_most(every(mean(m.outputs.low)), q("10 dBV"))):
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

  // 4. Keyed formula `weights` inside every(mean(m.outputs.low * weights)):
  // weighted histogram, no red error, bound and limit marks drawn.
  await click(dom, row(root, "formulas/weighted_every"));
  assert.ok(detail.querySelectorAll("svg.plot rect.barx").length > 0);
  assert.equal(detail.querySelector(".pane p.bad"), null);
  const wRows = Array.from(detail.querySelectorAll(".cgrid.stat tr")).map(
    (r) => r.textContent,
  );
  assert.equal(wRows[0], "member[outb]");
  assert.ok(wRows.includes("mean700 mV"), wRows.join("|"));
  const wLabels = texts(detail, "svg.plot text.lab, svg.plot text.badt");
  assert.ok(wLabels.includes("95% bound"), wLabels.join("|"));
  assert.ok(wLabels.includes("limit"), wLabels.join("|"));

  // 5. Literal formula `k = 4` in every(k * sigma(m.linearity[:-1])):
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
