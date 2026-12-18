// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The table: its names' widths, the Test column's rule, its heading rows
// and bodies, the verdict and the legend, a line's worst and margin.

import { STAGES, data, listen, results, stages, win } from "./context.mjs";
import { el } from "./dom.mjs";
import { capital, withUnit } from "../../common/js/format.mjs";
import {
  conditionName,
  decibels,
  describeUnsimulated,
  leftToLayout,
  leftToLayoutWords,
  limitText,
  ordered,
  other,
  rankOf,
  rows,
  stageHasError,
  unsimulatedOf,
  worstCellOf,
} from "./model.mjs";
import { R, memo, unwatched } from "./state.mjs";

// The widths in characters that the table's test and line names may
// take so that every row is one line at the pane's width, and whether
// the Test column is shown: in the spec's order never, as each test's
// name heads its lines; tightest first where every name fits whole beside
// the other columns and a strip of STRIP_MIN pixels. A line's name takes
// its longest where it fits, else less, shortened by `middle`, the Test
// column's in proportion. Characters are of the names' and figures' type
// sizes; `names` are the line names as the rows show them, each its
// name and the test after it, of a name that two tests' lines have.
const STRIP_MIN = 150;
const MONO = 6.9;
const SANS = 6.4;
const FIGURE = 7.0;
function nameWidths(rows, others, names, squeeze = 0) {
  const width = R.fitWidth || 712;
  const longest = (texts) =>
    Math.max(0, ...texts.map((t) => String(t || "").length));
  const fixed =
    others.reduce((sum, texts) => sum + longest(texts) * FIGURE, 0) +
    (stages.length ? 7 : 6) * 8 +
    12;
  const room = Math.max(0, width - fixed - STRIP_MIN);
  const needT = longest(rows.map((r) => r.test)) * SANS + 8;
  const needL = longest(rows.map((r) => r.label)) * MONO;
  if (!squeeze && R.sort !== "spec" && needT + needL <= room)
    return { test: true, testMost: Infinity, lineMost: Infinity };
  // A name's test after it is in the sans type.
  const need = Math.max(
    0,
    ...names.map(([name, of]) => name.length * MONO + of.length * SANS),
  );
  // Of a table that the browser laid out wider than its frame, the
  // characters that it lacks taken from the names (`fitTable`).
  const longestName = Math.max(
    0,
    ...names.map(([name, of]) => name.length + of.length),
  );
  const most = need <= room ? longestName : Math.floor(room / MONO);
  return {
    test: false,
    testMost: 0,
    lineMost: need <= room && !squeeze ? Infinity : Math.max(8, most - squeeze),
  };
}

// The table fitted to its frame by measure, where the estimate of its
// columns' widths, by their characters, leaves it wider: the characters
// that the names give up to fit (`R.squeeze`), more of them while it is
// wider and its names have more to give, laid out again each time.
const frameOf = () => results?.querySelector(":scope > .tframe");
const tableOf = (frame) => frame?.querySelector(":scope > table.lines");
let measuredFrameWidth;
let measuredTableWidth;
function fitTable() {
  const frame = frameOf();
  const table = tableOf(frame);
  if (!table) return;
  measuredFrameWidth = frame.clientWidth;
  measuredTableWidth = table.offsetWidth;
  if (!measuredFrameWidth) return;
  const style = win.getComputedStyle(frame);
  const room =
    measuredFrameWidth -
    (parseFloat(style.paddingLeft) || 0) -
    (parseFloat(style.paddingRight) || 0);
  const over = measuredTableWidth - room;
  const least = widthsOf().lineMost <= 8;
  // Scrolled by its frame only where its names have nothing more to give.
  frame.classList.toggle("wide", over > 0.5 && least);
  if (over <= 0.5 || least) return;
  R.squeeze += Math.ceil(over / MONO);
  scheduleFit();
}

let fitPending = false;
function scheduleFit() {
  if (fitPending) return;
  fitPending = true;
  win.setTimeout(() => {
    fitPending = false;
    fitTable();
  }, 0);
}

// Fitted anew, from its estimate, where the table's rows or the page's
// width change. Not where its height alone does: a host that gives the
// page its natural height resizes the window all the while a detail
// opens, and each fit anew shows the names whole for a frame. The width
// that it is fitted to is state (`R.fitWidth`), so that the names' estimate
// is made again at another width whether or not they had given anything
// up.
const paneWidth = () => (results ? results.clientWidth : 0);
export function refitTable() {
  R.fitWidth = paneWidth();
  R.squeeze = 0;
  scheduleFit();
}
const widthChanged = () => {
  if (paneWidth() !== R.fitWidth) refitTable();
  else {
    const frame = frameOf();
    if (
      frame?.clientWidth !== measuredFrameWidth ||
      tableOf(frame)?.offsetWidth !== measuredTableWidth
    )
      scheduleFit();
  }
};
export function listenFit() {
  listen("resize", widthChanged);
}
// Follow the pane even when the window does not resize, and measure the
// table again when a font changes its width at the same pane width. Only
// a change of pane width starts over from the estimate.
export function followPane() {
  if (!results || typeof win.ResizeObserver !== "function") return;
  const frame = frameOf();
  const table = tableOf(frame);
  const observer = new win.ResizeObserver(widthChanged);
  for (const target of [results, frame, table])
    if (target) observer.observe(target);
}

// A long revealed name wraps before the visible right edge of the frame.
export function fitWholeName(cell) {
  const frame = cell.closest(".tframe");
  if (!frame) return;
  const room =
    frame.getBoundingClientRect().left +
    frame.clientLeft +
    frame.clientWidth -
    cell.getBoundingClientRect().left;
  cell.style.setProperty("--bv-name-room", Math.max(0, room) + "px");
}

// `name` within `most` characters: whole where it fits, else its start
// and its end about an ellipsis.
function middle(name, most) {
  if (name.length <= most) return name;
  const keep = most - 1;
  const head = Math.ceil(keep / 2);
  return name.slice(0, head) + "…" + name.slice(name.length - (keep - head));
}

// A table's name cell: the name, shortened where it must be; with
// `hint`, its test, on hover where the table doesn't show it beside it;
// and `of`, its test in muted type after it, of a line whose name another
// test's line has too. A shortened name is written whole over its cell
// and the next while the pointer is on it (`data-whole`, which the style
// draws), and is the cell's label, as its shortened text says it to
// nobody.
export const nameCell = (cls, name, most, hint, of) => {
  const shown = of ? name + " · " + of : name;
  const cut = shown.length > most;
  const text = cut ? middle(shown, most) : name;
  return el(
    "td",
    {
      class: cls,
      title: hint ? hint + " / " + name : null,
      "data-whole": cut ? shown : null,
      "aria-label": cut ? shown : null,
    },
    text,
    of && !cut ? el("span", { class: "of" }, " · " + of) : null,
  );
};

// What a name cell made by `nameCell` says besides its text, given to
// `target`, the cell that the markup keeps.
export function carryName(target, made) {
  for (const name of ["title", "data-whole", "aria-label"]) {
    const value = made.getAttribute(name);
    if (value === null) target.removeAttribute(name);
    else target.setAttribute(name, value);
  }
}

// The verdict's words, and the tightest line, of `all`.
function header(all) {
  if (!stages.length) {
    const tests = new Set(all.map((r) => r.test)).size;
    return [
      all.length +
        " lines of " +
        tests +
        " tests, not simulated: how each is measured",
      null,
    ];
  }
  const checked = all.filter((r) => r.c && r.c.status !== "unchecked");
  const failing = checked.filter((r) => r.c.status !== "pass").length;
  const unchecked = all.length - checked.length;
  // The first line tightest first whose worst cell has a tightness, as
  // the summary names it (results.rs, `tightest`).
  let tightest = null;
  for (const row of checked)
    if (
      row.c.line.rg === 2 &&
      worstCellOf(row.c) &&
      (!tightest || rankOf(row) < rankOf(tightest))
    )
      tightest = row;
  // A line's worst cell, a condition's or its worst group's, and where.
  const tightAt = (row) =>
    row.c.groups
      ? row.c.groups[row.c.worstGroup].name
      : conditionName(row.test, row.c.worst);
  const tightText = (row) => {
    const cell = worstCellOf(row.c);
    return decibels(cell)
      ? cell.mt + " (" + decibels(cell) + ")"
      : cell.rt || cell.mt;
  };
  return [
    (failing
      ? "✕ " + failing + " of " + checked.length + " lines fail "
      : checked.length + " of " + checked.length + " lines pass ") +
      STAGES[R.stage] +
      (unchecked ? ", " + unchecked + " not checked" : "") +
      (tightest
        ? " · tightest " +
          tightest.label +
          " " +
          tightText(tightest) +
          " at " +
          tightAt(tightest)
        : ""),
    tightest,
  ];
}

// The verdict: how many lines pass, and which is tightest.
export function verdictOf() {
  return memo("verdict", R.stage, () => {
    const [text, tightest] = header(rows());
    // A failure's short notice for the top row: how many fail, at
    // which stage, without the tightest line (Tightest first shows it).
    const fail = /^✕/.test(text);
    return unwatched({
      text,
      fail,
      short: fail ? text.split(" · ")[0] : "",
      tightest,
    });
  });
}

// The legend's items: the limit, a dot, the nominal condition's ring and
// the other check's range.
export function legendOf() {
  return memo("legend", R.stage, () => {
    const nominal = rows().find(
      (r) =>
        r.c && r.c.cells.length > 1 && r.nominal >= 0 && r.mode !== "holds",
    );
    return unwatched(
      [
        { cls: "lg-z", text: "limit, forbidden side" },
        { cls: "lg-dot", text: STAGES[R.stage] + ", one condition" },
        nominal
          ? {
              cls: "lg-typ",
              text: conditionName(nominal.test, nominal.nominal),
            }
          : null,
        other()
          ? { cls: "lg-o", text: STAGES[other()] + ", range and typical" }
          : null,
      ].filter(Boolean),
    );
  });
}

// The check's errors, its notes, the measurements that no line reads and
// what sign-off assumes.
export function problemsOf() {
  return memo("problems", stages.join(""), () => {
    const errors = [];
    const notes = [];
    for (const check of stages) {
      const found = data.results[check];
      for (const [test, condition, message, label] of found.err || []) {
        const target = label && condition ? test + "/" + label : test;
        errors.push(
          (stages.length > 1 ? capital(STAGES[check]) + ": " : "") +
            target +
            " at " +
            condition +
            ": " +
            message,
        );
      }
      for (const note of found.notes || [])
        notes.push(
          (stages.length > 1 ? capital(STAGES[check]) + ": " : "") + note,
        );
    }
    const curveNotes = stages
      .map((check) => [
        check,
        ((data.results[check] || {}).cv || {}).note || "",
      ])
      .filter(([, note]) => note);
    if (
      curveNotes.length > 1 &&
      curveNotes.length === stages.length &&
      curveNotes.every(([, note]) => note === curveNotes[0][1])
    ) {
      notes.push(curveNotes[0][1]);
    } else {
      for (const [check, note] of curveNotes)
        notes.push(
          (stages.length > 1 ? capital(STAGES[check]) + ": " : "") + note,
        );
    }
    const unsimulated = data.us
      ? describeUnsimulated(Object.entries(data.us))
      : [];
    const unjudged = data.un || [];
    const assumed = data.as || [];
    const count =
      notes.length + unsimulated.length + unjudged.length + assumed.length;
    return unwatched({
      errors,
      errorsTitle:
        "The check found " +
        errors.length +
        (errors.length === 1 ? " error" : " errors") +
        ":",
      notes,
      unsimulated,
      unjudged,
      assumed,
      count,
      restName: stages.length
        ? "What the results rest on"
        : "What the bench rests on",
    });
  });
}

// The table's groups: in the spec's order each test's lines under its
// heading, tightest first one group of all, without a heading.
function groupsOf() {
  return memo("groups", R.stage + "|" + R.sort, () => {
    const all = ordered(rows());
    if (R.sort !== "spec")
      return unwatched([
        unwatched({ key: "all", test: "", head: false, rows: all }),
      ]);
    const found = [];
    for (const row of all) {
      const last = found[found.length - 1];
      if (last && last.test === row.test) last.rows.push(row);
      else
        found.push(
          unwatched({
            key: "t:" + row.test,
            test: row.test,
            head: true,
            rows: [row],
          }),
        );
    }
    return unwatched(found);
  });
}

// The table's bodies, each a test's heading or a line, the first line
// under a heading marked: what the table's rows are made of, so that a
// line's detail row moves with its line when the order changes.
export function itemsOf() {
  return memo("items", R.stage + "|" + R.sort, () => {
    const items = [];
    for (const g of groupsOf()) {
      if (g.head)
        items.push(unwatched({ key: "h:" + g.test, head: true, test: g.test }));
      g.rows.forEach((row, i) =>
        items.push(
          unwatched({
            key: row.key,
            head: false,
            row,
            first: g.head && i === 0,
          }),
        ),
      );
    }
    return unwatched(items);
  });
}

// Whether a row's name is another test's line's too, tightest first.
export function sharedNames(all) {
  const tests = new Map();
  for (const row of all) {
    if (!tests.has(row.label)) tests.set(row.label, new Set());
    tests.get(row.label).add(row.test);
  }
  return (row) => R.sort !== "spec" && tests.get(row.label).size > 1;
}

// The widths of the names, and whether the Test column is shown.
export function widthsOf() {
  const width = R.fitWidth || 712;
  const squeeze = R.squeeze || 0;
  return memo("widths", [R.stage, R.sort, width, squeeze].join("|"), () => {
    const all = rows();
    const shared = sharedNames(all);
    const texts = all.map(tableTextOf);
    return unwatched(
      nameWidths(
        all,
        [
          texts.map((t) => t.limit).concat("Limit"),
          ...(stages.length
            ? [
                texts.map((t) => t.value).concat("Worst"),
                texts.map((t) => t.margin).concat("Margin"),
                texts.map((t) => t.unit),
              ]
            : []),
        ],
        all.map((r) => [r.label, shared(r) ? " · " + r.test : ""]),
        squeeze,
      ),
    );
  });
}

function withoutUnit(text, unit) {
  const suffix = " " + unit;
  return unit && text.endsWith(suffix) ? text.slice(0, -suffix.length) : text;
}

// The same texts for the cells and the width estimate, cached by model row.
// The report's value unit includes its display prefix. A difference can
// have a different unit (dB of a level, K of °C), and the limit may have
// no numeric text. Only a matching written unit moves out of either cell.
const tableTexts = new WeakMap();
export function tableTextOf(row) {
  if (tableTexts.has(row)) return tableTexts.get(row);
  const { c: view } = row;
  const limitView = view || row.o;
  const worst = worstCellOf(view);
  const measured =
    worst && !view.mixed && (view.status === "pass" || view.status === "fail");
  const quantity =
    limitView && !limitView.mixed && row.mode !== "holds" ? limitView.unit : "";
  const common = ["1", "°", "%"].includes(quantity) ? "" : quantity;
  const fullLimit = limitText(row);
  const limit = fullLimit
    .split(" to ")
    .map((bound) => withoutUnit(bound, common))
    .join(" to ");
  const unit = measured || limit !== fullLimit ? common : "";
  const failed = view?.status === "fail";
  const failure = failed ? "✕ " : "";
  const text = { limit, unit, value: "", margin: "" };
  if (!view || view.status === "unchecked") {
    const erred = stageHasError(row, R.stage);
    const why = erred ? "" : unsimulatedOf(row);
    // A test that the check before layout leaves out, as it needs the
    // drawn layout; its test's error stands before either, as in the
    // detail pane.
    const left =
      !why && !erred && leftToLayout(row, R.stage) && leftToLayoutWords();
    Object.assign(text, {
      value: why ? "unsimulated" : left ? left.value : "not checked",
      valueClass: "dim",
      valueTip: why || (left ? left.tip : null),
    });
  } else if (view.status === "error") {
    Object.assign(text, {
      value: "✕ error",
      valueClass: "bad",
      valueTip: view.error,
    });
  } else if (row.mode === "holds") {
    text.value = failed ? "false" : "holds";
    if (failed)
      Object.assign(text, {
        valueClass: "bad",
        margin: "✕ at " + view.line.f + " of " + view.line.n,
        marginClass: "bad",
      });
  } else if (view.mixed) {
    Object.assign(text, {
      value: failure + view.line.n + " evaluations of different quantities",
      valueClass: failed ? "bad" : "dim",
      valueTip: view.mixed,
    });
  } else if (measured) {
    text.value = withUnit(worst.t, unit ? "" : view.unit);
    text.margin =
      failure +
      (view.line.du === unit ? withoutUnit(worst.mt, unit) : worst.mt);
    text.marginClass = failed ? "bad" : null;
    const ratio = decibels(worst);
    text.marginTip = ratio
      ? ratio +
        ", the ratio that " +
        worst.mt +
        " stands for, less 1, by which it ranks among relative margins"
      : worst.rm !== null && worst.rm !== undefined
        ? "relative margin " + worst.rt
        : null;
  }
  tableTexts.set(row, text);
  return text;
}

export function figuresOf(row) {
  const { value, valueClass, valueTip, margin, marginClass, marginTip } =
    tableTextOf(row);
  return [
    valueClass
      ? el("span", { class: valueClass, "data-tip": valueTip }, value)
      : value,
    margin
      ? el("span", { class: marginClass, "data-tip": marginTip }, margin)
      : "",
  ];
}

// A test's facts, as its heading row and a line's detail show them.
export function factsOf(test) {
  return memo("facts:" + test, test, () => {
    const t = data.tests[test] || {};
    return unwatched({
      paras: (t.d || "").split("\n\n").filter(Boolean),
      cw: t.cw || "",
      cs: t.cs || "",
      ms: (t.ms || []).map(([written, type, fixture, population]) => ({
        written,
        type,
        fixture,
        population,
      })),
    });
  });
}
