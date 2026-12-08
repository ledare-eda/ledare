// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The lines of the chosen check as the page shows them (`rows`): each
// line's cells, limit, mode, values and words, the tightness rule's order,
// the report's order of a line's conditions, and a condition's names.
// `worstAmong` and `reportOrder` are exported for their tests.

import {
  NONE,
  NOT_RUN_AFTER_LAYOUT,
  STAGES,
  data,
  lineOf,
  stages,
} from "./context.mjs";
import { el } from "./dom.mjs";
import { extent } from "../../common/figure/js/plot.mjs";
import { article, capital, num, withUnit } from "../../common/js/format.mjs";
import { R, unwatched } from "./state.mjs";

export const other = () =>
  stages.length > 1 ? (R.stage === "x" ? "s" : "x") : null;
// A condition's name, in the words of the summary (`short_condition`).
export const conditionName = (test, i) =>
  (((data.tests[test] || {}).c || [])[i] || ["condition " + i])[0];

// Each condition's name in the words that it alone has among its
// test's: those that every one of them shares left out.
const distinct = new Map();
export function shortName(test, i) {
  if (!distinct.has(test)) {
    const conditions = (data.tests[test] || {}).c || [];
    const parts = conditions.map((c) => c[0].split(", "));
    const shared = (parts[0] || []).filter((p) =>
      parts.every((q) => q.indexOf(p) >= 0),
    );
    distinct.set(
      test,
      parts.map((p, k) => {
        const left = p.filter((q) => shared.indexOf(q) < 0);
        return left.length ? left.join(", ") : conditions[k][0];
      }),
    );
  }
  return distinct.get(test)[i] || conditionName(test, i);
}

export const measured = (cell) => cell && "v" in cell;
export const skipped = (cell) =>
  !!cell && !measured(cell) && cell.e === NOT_RUN_AFTER_LAYOUT;

// What a line's condition `i` is beside its value: how many times its test
// states it (the page's data's count, its conditions' eighth), a condition
// of one identity being one cell; and of several evaluations under the
// line's label there, which the report holds where they differ, their
// count, and in `full` each of them.
export function repeatsOf(row, i, full) {
  const condition = ((data.tests[row.test] || {}).c || [])[i] || [];
  const stated = condition[7] || 1;
  const alike = condition[8] || "";
  const cell = row.c && row.c.cells ? row.c.cells[i] : null;
  // Its evaluations (`es`); `ev` is `worst(...)`'s sentence, a string.
  const ev = (cell && cell.es) || [];
  const said = [];
  if (stated > 1)
    said.push(
      "Stated " +
        stated +
        " times in this test's conditions" +
        (full ? "; one condition, one cell." : "."),
    );
  if (alike) said.push(alike + ".");
  // Of a line of different quantities (`mx`), which the report gives no
  // worst: each evaluation with its own limit and verdict, and of several
  // in one cell, the shown one only one of them.
  const mixed = row.c && row.c.line && row.c.line.mx;
  if (mixed && ev.length === 1)
    said.push((full ? "This condition's evaluation: " : "") + ev[0] + ".");
  else if (mixed && ev.length > 1)
    said.push(
      full
        ? "One of " +
            ev.length +
            " evaluations of different quantities at this condition: " +
            ev.join("; ") +
            "."
        : ev.length + " evaluations of different quantities.",
    );
  else if (ev.length > 1)
    said.push(
      ev.length +
        " evaluations under this label at this condition" +
        (full
          ? ": " +
            ev.join("; ") +
            ". The cell shows the worst by the report's order."
          : "."),
    );
  return said.join(" ");
}

// A cell's place in the report's order of nearest failing, which the
// page's data carries (`or`, 1 the worst; results.rs, `worst_first`), so
// that the page never ranks its conditions by a rule of its own.
const placeOf = (cell) => (measured(cell) && cell.or > 0 ? cell.or : Infinity);

// The worst of the measured cells of `cells` at `indices` by the report's
// order, or -1.
export function worstAmong(cells, indices) {
  let worst = -1;
  for (const i of indices)
    if (
      placeOf(cells[i]) < Infinity &&
      (worst < 0 || placeOf(cells[i]) < placeOf(cells[worst]))
    )
      worst = i;
  return worst;
}

// The indices of `cells`: unmeasured non-skipped first, then measured by the
// report's order (worst first), then conditions omitted after layout.
export function reportOrder(cells) {
  const rank = (c) => (measured(c) ? 1 : skipped(c) ? 2 : 0);
  return cells
    .map((_, i) => i)
    .sort((a, b) => {
      const ra = rank(cells[a]);
      const rb = rank(cells[b]);
      if (ra !== rb) return ra - rb;
      return placeOf(cells[a]) - placeOf(cells[b]) || a - b;
    });
}

// A check's line as the pane reads it: its worst cell, the report's or
// the first in its order, and the error that it shows where a measurement
// failed or it is of no one expectation.
function stageOf(line) {
  if (!line) return null;
  if (line.gr) return groupStageOf(line);
  const cells = line.c;
  let worst = line.w >= 0 && measured(cells[line.w]) ? line.w : -1;
  if (worst < 0)
    worst = worstAmong(
      cells,
      cells.map((_, i) => i),
    );
  const failed = cells.find(
    (c) => !measured(c) && !skipped(c) && c.e && c.e !== NONE,
  );
  const missing = cells.find((c) => !measured(c) && !skipped(c));
  // A line of no expectation of the spec, or of several, says so first
  // (results.rs, `owner`), as its claim and account would be a guess.
  const error = line.uo
    ? line.uo
    : line.rf
      ? line.rf
      : failed
        ? failed.e
        : line.k && missing
          ? missing.e || NONE
          : null;
  const status = error
    ? "error"
    : !line.k
      ? "unchecked"
      : line.p
        ? "pass"
        : "fail";
  // A line of different quantities: why it has no worst (results.rs,
  // `Line.mixed`).
  return {
    line,
    cells,
    worst,
    error,
    status,
    unit: line.u,
    mixed: line.mx || "",
  };
}

// A check's line held at groups of its test's conditions, of a reduction
// over them (results_html.rs, `gr`): each group a place of its own, its
// name, the conditions whose calls it reads and its cell; no condition's
// cell, as no condition is a group's, so its `worst` is none and its
// worst group `worstGroup`; and what it reduces, in words (`rd`).
function groupStageOf(line) {
  const groups = line.gr.map((g) => ({
    name: g.n,
    conditions: g.cs,
    cell: g.c,
  }));
  const worstGroup =
    line.wg >= 0 && measured(groups[line.wg] && groups[line.wg].cell)
      ? line.wg
      : worstAmong(
          groups.map((g) => g.cell),
          groups.map((_, i) => i),
        );
  // A group that the runner planned and no measurement is of says why, its
  // expectation's error at it, which errs the line; one of no error, as of a
  // check that left its test out, is missing, as a condition's cell is:
  // an error of a checked line alone (results.rs, `erred_groups`).
  const failed = groups.find(
    (g) =>
      !measured(g.cell) && !skipped(g.cell) && g.cell.e && g.cell.e !== NONE,
  );
  const missing = groups.find((g) => !measured(g.cell) && !skipped(g.cell));
  const error = line.uo
    ? line.uo
    : line.rf
      ? line.rf
      : failed
        ? failed.name + ": " + failed.cell.e
        : line.k && missing
          ? missing.name + ": " + (missing.cell.e || NONE)
          : null;
  const status = error
    ? "error"
    : !line.k
      ? "unchecked"
      : line.p
        ? "pass"
        : "fail";
  return {
    line,
    cells: [],
    groups,
    worst: -1,
    worstGroup,
    reduced: line.rd || [],
    error,
    status,
    unit: line.u,
    mixed: "",
  };
}

// The cells of a line's view that hold its measurements: its conditions',
// or of a line of groups its groups'.
export const cellsOf = (view) =>
  view.groups ? view.groups.map((g) => g.cell) : view.cells;

// The cell of a line's view's worst measurement, a condition's or a
// group's; none where it has none.
export function worstCellOf(view) {
  if (!view) return null;
  if (view.groups)
    return view.worstGroup >= 0 ? view.groups[view.worstGroup].cell : null;
  return view.worst >= 0 ? view.cells[view.worst] : null;
}

// A line of groups in words: what it reduces, then each group, its value
// and margin, and the conditions whose calls it reads, or of a reduction
// that reads no measure, as of `condition().temperature`, which reads no
// call, the conditions that it reads.
export function groupsText(row) {
  const view = row.c;
  if (!view || !view.groups) return "";
  const calls = !!(row.spec && row.spec.m && row.spec.m.length);
  const at = calls ? ", of the calls at " : ", of the conditions ";
  const said = view.reduced.length
    ? capital(view.reduced[0]) +
      (view.reduced.length > 1 ? ": " + view.reduced.slice(1).join("; ") : "") +
      "."
    : "";
  const each = view.groups.map((group, i) => {
    const cell = group.cell;
    const where = group.conditions
      .map((k) => conditionName(row.test, k))
      .join("; ");
    const value = measured(cell)
      ? valueText(row, cell, view.unit) +
        ", margin " +
        cell.mt +
        (cell.ok ? "" : " ✕")
      : "✕ " + (cell.e || NONE);
    return (
      (i === view.worstGroup ? "Worst, " : "") +
      (group.name || "the whole test") +
      ": " +
      value +
      (where ? at + where : "") +
      "."
    );
  });
  return [said, ...each].filter(Boolean).join(" ");
}

// Whether every measured cell of `stages` has one limit.
function oneLimit(views) {
  let first = null;
  for (const view of views) {
    if (!view) continue;
    for (const c of cellsOf(view)) {
      if (!measured(c)) continue;
      if (!first) {
        first = c;
        continue;
      }
      const same = (a, b) =>
        (a === null && b === null) ||
        (a !== null &&
          b !== null &&
          Math.abs(a - b) <= 1e-9 * Math.max(Math.abs(a), Math.abs(b)));
      if (!same(c.lo, first.lo) || !same(c.hi, first.hi)) return null;
    }
  }
  return first ? { lo: first.lo, hi: first.hi } : { lo: null, hi: null };
}

// The pane's rows: each line of the checks, in the spec's order, with
// what it is drawn on: its values, its margins where its limit differs
// between conditions, or whether it holds, of a functional check.
export function model() {
  if (!stages.length) return benchRows();
  const shown = data.results[R.stage];
  const others = other() ? data.results[other()] : null;
  const keys = [];
  for (const lines of [shown, others]) {
    if (!lines) continue;
    for (const l of lines.lines) {
      const key = rowKey(l);
      if (keys.indexOf(key) < 0) keys.push(key);
    }
  }
  return keys.map((key) => {
    const c = stageOf(lineOf(R.stage, key));
    const o = other() ? stageOf(lineOf(other(), key)) : null;
    const line = (c || o).line;
    const test = data.tests[line.t] || { c: [], e: {}, m: {}, nom: -1 };
    // A line of a member of `each({...})` judges its member alone: its
    // measures, its value and its claim (results_html.rs, `sp`).
    const whole = line.e && test.e ? test.e[line.e] : null;
    const spec = whole && line.sp ? { ...whole, ...line.sp } : whole;
    const limit = oneLimit([c, o]);
    const mode =
      spec && spec.k === "is_true" ? "holds" : limit ? "value" : "margin";
    return {
      key,
      test: line.t,
      label: line.l,
      spec,
      conditions: test.c || [],
      grid: test.g || null,
      nominal: test.nom,
      measures: test.m || {},
      mode,
      lo: limit ? limit.lo : null,
      hi: limit ? limit.hi : null,
      c,
      o,
    };
  });
}

// The rows of a view without results: each expectation's line in the
// spec's order, a member of `each({...})` its own, of nothing measured,
// each named by its label, or of a label that several rows have by the id
// of its expectation's position and of a member its index, begun with `#`s
// that no label of the test begins with, as results_html.rs's `bench_rows`
// names them: a label is no row's identity.
function benchRows() {
  const rows = [];
  for (const [name, test] of Object.entries(data.tests)) {
    // Each expectation by its key, which is its label but of a label that
    // another expectation of the test has too (results.rs,
    // `expectation_key`), whose label it gives apart (`lb`).
    const listed = [];
    const labels = [];
    Object.entries(test.e || {}).forEach(([key, spec], k) => {
      const label = spec.lb || key;
      labels.push(label);
      const members = spec.mb && spec.mb.length ? spec.mb : null;
      if (members)
        members.forEach(([l, v, m, claim], i) => {
          labels.push(l);
          listed.push([l, { ...spec, m, v, claim }, k + "." + i]);
        });
      else listed.push([label, spec, String(k)]);
    });
    const prefix = idPrefix(labels);
    for (const [l, own, id] of listed) {
      const shared = listed.filter(([other]) => other === l).length > 1;
      rows.push({
        key: name + "/" + (shared ? prefix + id : l),
        test: name,
        label: l,
        spec: own,
        conditions: test.c || [],
        grid: test.g || null,
        nominal: test.nom,
        measures: test.m || {},
        mode: "value",
        lo: null,
        hi: null,
        c: null,
        o: null,
      });
    }
  }
  return rows;
}

// A prefix of `#`s longer than any that one of `labels` begins with, so
// that an id that it begins is none of them (results.rs, `id_prefix`).
export function idPrefix(labels) {
  let longest = 0;
  for (const label of labels) {
    let n = 0;
    while (label[n] === "#") n += 1;
    longest = Math.max(longest, n);
  }
  return "#".repeat(longest + 1);
}

// A line's row's key, its test's and its row's name: its row id where a
// label is several rows' (`r`, results.rs `assign_rows`), else its label.
export const rowKey = (line) => line.t + "/" + (line.r || line.l);

// The rows in the spec's order, or the tightest first, as the view's
// rule ranks them (results.rs, `tightest_first`), which the summary's
// "Tightest" reads too; a line that this check doesn't hold last.
export const rankOf = (row) => (row.c ? row.c.line.rk : Infinity);
export function ordered(rows) {
  if (R.sort === "spec") return rows;
  return rows
    .map((row, i) => [rankOf(row), i, row])
    .sort((a, b) => a[0] - b[0] || a[1] - b[1])
    .map((x) => x[2]);
}

// A cell's margin as a fraction, where the page writes one beside other
// lines': its relative margin, "+3.3%", or of a margin in dB the ratio
// that it stands for, "≈ +6.7%"; else null.
const fraction = (cell) =>
  decibels(cell) ||
  (cell.rm !== null && cell.rm !== undefined ? cell.rt : null);
// A dB margin's tightness as the page writes it beside relative margins,
// as results.rs's `decibel_percent` does: "≈ +6.7%"; else null.
export const decibels = (cell) =>
  cell.td
    ? "≈ " + (cell.tg >= 0 ? "+" : "") + (cell.tg * 100).toFixed(1) + "%"
    : null;

export const pickOf = (row, state = R) =>
  row.c && row.c.cells.length > 1
    ? state.cond !== null && state.cond < row.c.cells.length
      ? state.cond
      : Math.max(row.c.worst, 0)
    : 0;

// Where a cell stands on its row's scale.
export const place = (row, cell) => (row.mode === "margin" ? cell.mg : cell.v);

export function limitOf(cell, unit) {
  const shown = (v) => withUnit(num(v), unit);
  if (cell.lo !== null && cell.hi !== null)
    return num(cell.lo) + " to " + shown(cell.hi);
  if (cell.lo !== null) return "≥ " + shown(cell.lo);
  if (cell.hi !== null) return "≤ " + shown(cell.hi);
  return "";
}

// The limit in the table: its bounds, or where they differ between
// conditions, or of a line of groups between groups, which side they are
// on.
export function limitText(row) {
  if (!row.c && !row.o) return row.spec ? row.spec.lim || "" : "";
  if (row.mode === "holds") return "holds true";
  const view = row.c || row.o;
  if (row.mode === "margin") {
    // The range of the limit across the conditions; of a two-sided one,
    // where it is symmetric about 0, of its magnitude.
    const cells = cellsOf(view).filter(measured);
    if (!cells.length) return "";
    const span = (values) => {
      const [lo, hi] = extent(values);
      return num(lo) + " to " + withUnit(num(hi), view.unit);
    };
    const first = cells[0];
    if (first.lo !== null && first.hi !== null)
      return cells.every((c) => Math.abs(c.lo + c.hi) <= 1e-9 * Math.abs(c.hi))
        ? "±" + span(cells.map((c) => c.hi))
        : view.groups
          ? "by group"
          : "by condition";
    return first.lo !== null
      ? "≥ " + span(cells.map((c) => c.lo))
      : "≤ " + span(cells.map((c) => c.hi));
  }
  return view.line.lim;
}

export const valueText = (row, cell, unit) =>
  row.mode === "holds" ? (cell.ok ? "true" : "false") : withUnit(cell.t, unit);

// What measures a row's line: each measure's measurement, its type and
// fixture, and its population.
export function measuredBy(row) {
  const names = row.spec ? row.spec.m : [];
  const parts = [];
  for (const name of names) {
    const measure = row.measures[name];
    if (!measure) continue;
    const [instance, population, samples] = measure;
    const m = data.measurements[instance] || {};
    parts.push(
      instance +
        (m.type ? ", " + article(m.type) + m.type : "") +
        (m.fixture ? " on fixture " + m.fixture : "") +
        (population === "monte_carlo"
          ? ", over " + samples + " Monte Carlo samples"
          : population === "gradients"
            ? ", over the 16 cases of gradients across the die"
            : ""),
    );
  }
  if (parts.length) return "Measured by " + parts.join("; ") + ".";
  if (row.spec && row.spec.rl)
    return "Read of the layout that the block's layout action draws, with no simulation.";
  return "";
}

// The instances that measure a row's line.
export function instances(row) {
  const found = [];
  for (const name of row.spec ? row.spec.m : []) {
    const measure = row.measures[name];
    if (measure && found.indexOf(measure[0]) < 0) found.push(measure[0]);
  }
  return found;
}

// What the target's spec checks leave out, matching
// `reading::words::describe_unsimulated`: each entry is `[kind, [words, why]]`,
// sorted in reverse key order (`monte_carlo` before `gradients`) and grouped by
// identical `why`.
export function describeUnsimulated(entries) {
  const sorted = entries
    .slice()
    .sort(([a], [b]) => (a < b ? 1 : a > b ? -1 : 0));
  const byWhy = [];
  for (const [, [words, why]] of sorted) {
    const existing = byWhy.find((item) => item[0] === why);
    if (existing) existing[1].push(words);
    else byWhy.push([why, [words]]);
  }
  return byWhy.map(([why, kinds]) => {
    const joined =
      kinds.length === 1
        ? kinds[0]
        : kinds.slice(0, -1).join(", ") + " and " + kinds[kinds.length - 1];
    return (
      "Its tests " +
      joined +
      " aren't simulated, as its BUILD.bazel lists: " +
      why
    );
  });
}

function joinSentences(sentences) {
  let out = "";
  for (const sentence of sentences) {
    if (out) out += /[.!?]\s*$/.test(out) ? " " : ". ";
    out += sentence;
  }
  return out;
}

// If `row.test` declares any measure whose population is listed in `data.us`
// (matching the runner's rule that any test declaring a measure of an
// unsimulated population is skipped), returns the sentence(s) describing why;
// else "".
export function unsimulatedOf(row) {
  if (!row || !data.us) return "";
  const seen = new Set();
  const matched = [];
  for (const measure of Object.values(row.measures || {})) {
    const population = measure && measure[1];
    if (
      population &&
      Object.prototype.hasOwnProperty.call(data.us, population) &&
      !seen.has(population)
    ) {
      seen.add(population);
      matched.push([population, data.us[population]]);
    }
  }
  return matched.length ? joinSentences(describeUnsimulated(matched)) : "";
}

// Whether `stage`'s check, before layout, left `row.test` to the check after
// layout, as it needs the drawn layout (`data.results[stage].lt`).
export function leftToLayout(row, stage) {
  if (!row || !stage) return false;
  const left =
    (data.results && data.results[stage] && data.results[stage].lt) || [];
  return left.includes(row.test);
}

// What a line that a check before layout left out, as it needs the drawn
// layout, says: "after layout" where the page holds a check after layout
// (`data.results.x`), which judges it; else "needs layout", promising no
// check after layout, which a target that draws no layout lacks and of
// which a page before layout alone can't tell. Its value, its tip and the
// detail's note; as fill.rs's `left_to_layout` says it.
export function leftToLayoutWords() {
  return data.results && data.results.x
    ? {
        value: "after layout",
        tip: "Left to the check after layout, as it needs the drawn layout",
        note: "Left to the check after layout, which judges it: it needs the drawn layout, which the check before layout doesn't read.",
      }
    : {
        value: "needs layout",
        tip: "Needs the drawn layout, which a check before layout doesn't read",
        note: "Not checked before layout: it needs the drawn layout, which a check before layout doesn't read.",
      };
}

// Whether `stage`'s report recorded a test-level error for `row.test`
// (`data.results[stage].err`, matching `summary.rs` and `live.rs`).
export function stageHasError(row, stage) {
  if (!row || !stage) return false;
  const errors =
    (data.results && data.results[stage] && data.results[stage].err) || [];
  // An error that carries a label, a group's or a label's that the run
  // refused, is its own line's, which its group's cell or its line holds,
  // and no other's (results.rs, `line_errors`).
  return errors.some(
    ([test, , , label]) =>
      (test === row.test || test === "test_" + row.test) && !label,
  );
}

// The sentence of the chosen condition: its value and margin, the worst,
// and the other check's value there.
export function sentence(row, pick) {
  const view = row.c;
  const n = view.cells.length;
  const cell = view.cells[pick];
  const where = conditionName(row.test, pick) + ", " + STAGES[R.stage] + ": ";
  if (skipped(cell)) {
    const parts = [where, el("span", { class: "dim" }, cell.e + ".")];
    const theirs = row.o && row.o.cells[pick];
    if (measured(theirs))
      parts.push(
        " ",
        el(
          "span",
          { class: "dim" },
          capital(STAGES[other()]) +
            ": " +
            valueText(row, theirs, row.o.unit) +
            ".",
        ),
      );
    return el("p", {}, parts);
  }
  if (!measured(cell))
    return el(
      "p",
      {},
      where,
      el("span", { class: "bad" }, "✕ " + (cell.e || NONE)),
    );
  const worst = view.cells[view.worst];
  const parts = [where, el("b", {}, valueText(row, cell, view.unit))];
  if (row.mode !== "holds") {
    parts.push(", margin ");
    parts.push(
      cell.ok ? cell.mt : el("span", { class: "bad" }, "✕ " + cell.mt),
    );
    if (fraction(cell)) parts.push(" (" + fraction(cell) + ")");
  }
  const hasSkipped = view.cells.some(skipped);
  const measuredCount = hasSkipped ? view.cells.filter(measured).length : n;
  if (n === 1) parts.push(", its only condition.");
  else if (pick === view.worst)
    parts.push(
      hasSkipped && measuredCount < n
        ? ", the worst of its " + measuredCount + " of " + n + " conditions."
        : ", the worst of its " + n + " conditions.",
    );
  else if (measured(worst))
    parts.push(
      ". The worst is " +
        valueText(row, worst, view.unit) +
        " at " +
        conditionName(row.test, view.worst) +
        ".",
    );
  else parts.push(".");
  const theirs = row.o && row.o.cells[pick];
  if (measured(theirs))
    parts.push(
      " ",
      el(
        "span",
        { class: "dim" },
        capital(STAGES[other()]) +
          ": " +
          valueText(row, theirs, row.o.unit) +
          ".",
      ),
    );
  return el("p", {}, parts);
}

export const NO_READOUT = {
  shown: false,
  cond: "",
  short: "",
  frac: "",
  value: "",
  margin: "",
  bad: false,
  other: "",
};
// The chosen condition in short, as the tab row's end reads it: the
// condition, its value, its margin and the other check's value there.
export function readoutOf(row, pick) {
  const view = row.c;
  // A line of groups: its worst group's measurement, by the group's name.
  if (view.groups) {
    const group = view.groups[view.worstGroup];
    const cell = group ? group.cell : null;
    if (!measured(cell))
      return {
        shown: true,
        cond: group ? group.name : "",
        short: group ? group.name : "",
        frac: "",
        value: cell
          ? "✕ " + (cell.e || NONE)
          : "No group of this line was measured " + STAGES[R.stage] + ".",
        margin: "",
        bad: !!cell,
        other: "",
      };
    return {
      shown: true,
      cond: group.name,
      short: group.name,
      value: valueText(row, cell, view.unit),
      margin: (cell.ok ? "" : "✕ ") + cell.mt,
      frac: fraction(cell) || "",
      bad: !cell.ok,
      other: "",
    };
  }
  const cell = view.cells[pick];
  // A line of no condition that the report holds: a sentence that says
  // so, as there is no value to read.
  if (!cell)
    return {
      shown: true,
      cond: "",
      short: "",
      frac: "",
      value: "No condition of this line was measured " + STAGES[R.stage] + ".",
      margin: "",
      bad: false,
      other: "",
    };
  const cond = conditionName(row.test, pick);
  if (skipped(cell)) {
    const theirs = row.o && row.o.cells[pick];
    return {
      shown: true,
      cond,
      short: shortName(row.test, pick),
      frac: "",
      value: cell.e,
      margin: "",
      bad: false,
      other: measured(theirs)
        ? STAGES[other()] + " " + valueText(row, theirs, row.o.unit)
        : "",
    };
  }
  if (!measured(cell))
    return {
      shown: true,
      cond,
      short: shortName(row.test, pick),
      frac: "",
      value: "✕ " + (cell.e || NONE),
      margin: "",
      bad: true,
      other: "",
    };
  const theirs = row.o && row.o.cells[pick];
  return {
    shown: true,
    cond,
    short: shortName(row.test, pick),
    value: valueText(row, cell, view.unit),
    margin: row.mode === "holds" ? "" : (cell.ok ? "" : "✕ ") + cell.mt,
    frac: row.mode === "holds" ? "" : fraction(cell) || "",
    bad: !cell.ok,
    other: measured(theirs)
      ? STAGES[other()] + " " + valueText(row, theirs, row.o.unit)
      : "",
  };
}

// What the chosen value is beside a figure: a bound of a sampled
// estimate, one of several values, of a limit that differs between
// conditions.
export function remarks(row, pick) {
  const cell = row.c.cells[pick];
  const said = [];
  if (row.mode === "margin" && measured(cell))
    said.push(
      "The limit differs between conditions; here it is " +
        limitOf(cell, row.c.unit) +
        ". The strip and the plot show the margin, the headroom to the bound that applies, positive inside it, with the bound at 0.",
    );
  if (measured(cell) && cell.sa) said.push("The value is " + cell.sa + ".");
  if (measured(cell) && cell.ev) said.push("The value is " + cell.ev + ".");
  if (row.spec && row.spec.h)
    said.push("The limit holds the PDK's guideline " + row.spec.h + ".");
  return said.length ? el("p", { class: "dim" }, said.join(" ")) : null;
}

// The rows of the chosen check, the same objects while the check is.
const rowsOf = new Map();
export function rows() {
  const key = R.stage;
  if (!rowsOf.has(key)) rowsOf.set(key, unwatched(model().map(unwatched)));
  return rowsOf.get(key);
}

// The chosen row, of the chosen check.
export const chosenRow = () => rows().find((r) => r.key === R.sel) || null;
