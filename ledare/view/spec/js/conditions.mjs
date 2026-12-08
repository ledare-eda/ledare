// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// A line's conditions: their axes, the grid of two of them with a switch
// of each other axis, or a list; the model of the conditions' column.

import { CORNERS, STAGES, stages } from "./context.mjs";
import {
  budgetReason,
  callBudgetDropped,
  curveBudget,
  keptAt,
  samplesOf,
} from "./data.mjs";
import { num, sig, withUnit } from "../../common/js/format.mjs";
import {
  chosenRow,
  conditionName,
  measured,
  pickOf,
  repeatsOf,
  reportOrder,
  shortName,
  skipped,
  worstAmong,
} from "./model.mjs";
import { R, memo, unwatched } from "./state.mjs";
import { hasSampleView } from "./tab_samples.mjs";
import { tabShown } from "./tabs.mjs";

// The axes of a test's conditions that take more than one value, in this
// order: corner, temperature, supply, passive corner and each swept
// parameter; each with its values in order, their words, and each
// condition's; and whether the conditions are their full product, one
// condition at each combination of values (`at`).
const axesCache = new WeakMap();
function axesOf(conditions) {
  if (axesCache.has(conditions)) return axesCache.get(conditions);
  const swept = (c) => {
    const found = new Map();
    for (const part of (c[6] || "").split(", ").filter(Boolean)) {
      const at = part.indexOf("=");
      if (at > 0) found.set(part.slice(0, at), part.slice(at + 1));
    }
    return found;
  };
  const defs = [
    { key: "corner", name: "corner", of: (c) => c[1], order: CORNERS },
    {
      key: "temperature",
      name: "temperature",
      of: (c) => c[3],
      number: true,
      word: (v) => num(v) + " °C",
    },
    {
      key: "supply",
      name: "supply",
      of: (c) => c[4],
      number: true,
      word: (v) => (v === 1 ? "nominal" : sig(v) + "x supply"),
      short: (v) => (v === 1 ? "nominal" : sig(v) + "x"),
    },
    { key: "passive", name: "passive corner", of: (c) => c[2] },
  ];
  const names = [];
  for (const c of conditions)
    for (const name of swept(c).keys())
      if (names.indexOf(name) < 0) names.push(name);
  for (const name of names)
    defs.push({
      key: "swept:" + name,
      name,
      of: (c) => (swept(c).has(name) ? swept(c).get(name) : ""),
      word: (v) => v,
    });
  const axes = [];
  for (const def of defs) {
    const values = [];
    for (const c of conditions) {
      const v = def.of(c);
      if (values.indexOf(v) < 0) values.push(v);
    }
    if (values.length < 2) continue;
    if (def.number) values.sort((a, b) => a - b);
    else if (def.order)
      values.sort(
        (a, b) =>
          (def.order.indexOf(a) < 0 ? 99 : def.order.indexOf(a)) -
            (def.order.indexOf(b) < 0 ? 99 : def.order.indexOf(b)) ||
          values.indexOf(a) - values.indexOf(b),
      );
    else if (values.every((v) => isFinite(parseFloat(v))))
      values.sort((a, b) => parseFloat(a) - parseFloat(b));
    axes.push({
      key: def.key,
      name: def.name,
      number: !!def.number,
      values,
      word: def.word || ((v) => String(v)),
      short: def.short || def.word || ((v) => String(v)),
      of: def.of,
    });
  }
  const keyOf = (c) => axes.map((a) => String(a.of(c))).join("|");
  const index = new Map();
  conditions.forEach((c, i) => index.set(keyOf(c), i));
  const count = axes.reduce((n, a) => n * a.values.length, 1);
  const found = {
    axes,
    full:
      axes.length > 0 &&
      index.size === conditions.length &&
      count === conditions.length,
    // The condition at `values`, an axis's key to its value.
    at: (values) => index.get(axes.map((a) => String(values[a.key])).join("|")),
    // The values of condition `i`, by its axes' keys.
    values: (i) => {
      const v = {};
      for (const a of axes) v[a.key] = a.of(conditions[i]);
      return v;
    },
  };
  axesCache.set(conditions, found);
  return found;
}

// The conditions as a grid, using `[rowsKey, colsKey]` chosen in Rust
// (`curves::grid_layout`) and embedded as `tests[name].g` so the view and the
// kept-conditions budget rule never disagree; each remaining varied axis is a
// switch above it. Null where `gridAxes` is absent or conditions aren't a full
// product.
export function gridOf(conditions, gridAxes) {
  if (!Array.isArray(gridAxes) || gridAxes.length !== 2) return null;
  const ax = axesOf(conditions);
  if (!ax.full) return null;
  const rows = ax.axes.find((a) => a.key === gridAxes[0]);
  const cols = ax.axes.find((a) => a.key === gridAxes[1]);
  if (!rows || !cols || rows === cols) return null;
  return {
    ax,
    rows,
    cols,
    switches: ax.axes.filter((a) => a !== rows && a !== cols),
  };
}

// The conditions of the slice of `grid` that holds `pick`, by its rows'
// and its columns' values: each switch at `pick`'s value. Exported, as
// `gridOf` is, for its tests.
export function sliceOf(grid, pick) {
  const at = grid.ax.values(pick);
  return (row, col) =>
    grid.ax.at({ ...at, [grid.rows.key]: row, [grid.cols.key]: col });
}

const cellClass = (view, i, pick, nk = false) => {
  const isSkipped = skipped(view.cells[i]);
  return (
    [
      !isSkipped && (!measured(view.cells[i]) || !view.cells[i].ok)
        ? "out"
        : "",
      i === view.worst ? "w" : "",
      i === pick ? "pick" : "",
      nk || isSkipped ? "nk" : "",
    ]
      .filter(Boolean)
      .join(" ") || null
  );
};

const cellText = (row, cell) =>
  skipped(cell)
    ? "—"
    : !measured(cell)
      ? "error"
      : row.mode === "holds"
        ? cell.ok
          ? "true"
          : "false"
        : cell.t;

// The worst cell among `indices` of `view` by the report's order, or -1.
const worstOf = (view, indices) =>
  worstAmong(
    view.cells,
    indices.filter((i) => i !== undefined),
  );

// The chosen line's conditions: a grid of two of their axes with a
// switch of each other, or a list, the tightest first; and whether the
// left column shows, for them or for a statistic's sample figures.
export function gridModel() {
  const tab = tabShown();
  return memo("grid", [R.sel, R.cond, R.stage, tab].join("|"), () => {
    const row = chosenRow();
    const view = row && row.c;
    const none = {
      shown: false,
      mode: null,
      caption: "",
      captionTitle: "",
      switches: [],
      columns: [],
      rows: [],
      list: [],
      margins: false,
    };
    if (!view || view.status === "unchecked" || !stages.length)
      return unwatched(none);
    // The Schematic, How it is measured and Layout tabs have a left
    // column of their own; the conditions are chosen by the strip's dots.
    if (tab === "schem" || tab === "how" || tab === "layout")
      return unwatched(none);
    const pick = pickOf(row);
    const n = view.cells.length;
    const found = samplesOf(row, pick);
    const figures = !!(
      tab === "samples" && hasSampleView(view.cells[pick], found)
    );
    if (n <= 1) return unwatched({ ...none, shown: figures });
    // The unit at the caption row's end, the stage on hover.
    const unit = row.mode === "holds" ? "" : withUnit("", view.unit).trim();
    const caption = unit;
    const captionTitle =
      (unit ? "Values in " + unit + ", " : "Values ") + STAGES[R.stage] + ".";
    const budget = curveBudget(R.stage);
    // Where the page keeps curves of some conditions alone, those without one
    // carry an explanation on hover (and are dimmed in the grid or list).
    const keeps = row.conditions.map((c, i) => keptAt(row, i));
    const partly = keeps.some(Boolean) && !keeps.every(Boolean);
    const droppedTip = (i) => {
      if (!measured(view.cells[i]) || !partly || keeps[i]) return "";
      if (budget && callBudgetDropped(row, i)) {
        return "No curve was kept: " + budgetReason(budget) + ".";
      }
      return "No curve was kept for this condition.";
    };
    const grid = gridOf(row.conditions, row.grid);
    if (grid) {
      const at = sliceOf(grid, pick);
      const shown = grid.rows.values.flatMap((r) =>
        grid.cols.values.map((c) => at(r, c)),
      );
      const sliceWorst = worstOf(view, shown);
      const worstValues = view.worst >= 0 ? grid.ax.values(view.worst) : null;
      const chosen = grid.ax.values(pick);
      return unwatched({
        ...none,
        shown: true,
        mode: "grid",
        caption,
        captionTitle,
        switches: grid.switches.map((axis) => ({
          key: axis.key,
          name: axis.name,
          options: axis.values.map((v) => {
            const worst = !!(worstValues && worstValues[axis.key] === v);
            return {
              value: String(v),
              cond: grid.ax.at({ ...chosen, [axis.key]: v }),
              pressed: v === chosen[axis.key],
              worst,
              title:
                axis.word(v) +
                (worst ? ". ◂ The line's worst condition is here." : ""),
              text: axis.short(v),
            };
          }),
        })),
        columns: grid.cols.values.map((v) => grid.cols.word(v)),
        rows: grid.rows.values.map((r) => ({
          label: grid.rows.word(r),
          cells: grid.cols.values.map((c) => {
            const i = at(r, c);
            const isSkipped = skipped(view.cells[i]);
            return {
              i,
              text: cellText(row, view.cells[i]),
              cls:
                [
                  !isSkipped && (!measured(view.cells[i]) || !view.cells[i].ok)
                    ? "out"
                    : "",
                  i === sliceWorst ? "w" : "",
                  i === pick ? "pick" : "",
                  isSkipped || (partly && !keeps[i]) ? "nk" : "",
                ]
                  .filter(Boolean)
                  .join(" ") || null,
              tip:
                [
                  measured(view.cells[i])
                    ? i === sliceWorst
                      ? grid.switches.length
                        ? "◂ The worst of these; on a switch, where the line's worst is. Click a condition, here or as a dot in the row above."
                        : "◂ The worst. Click a condition, here or as a dot in the row above."
                      : ""
                    : view.cells[i].e,
                  droppedTip(i),
                  repeatsOf(row, i, false),
                ]
                  .filter(Boolean)
                  .join(" ") || null,
            };
          }),
        })),
      });
    }
    const order = reportOrder(view.cells);
    return unwatched({
      ...none,
      shown: true,
      mode: "list",
      caption,
      captionTitle,
      margins: row.mode === "margin",
      list: order.map((i) => {
        const cell = view.cells[i];
        const nk = skipped(cell) || (partly && !keeps[i]);
        return {
          i,
          name: shortName(row.test, i),
          title: conditionName(row.test, i),
          pick: i === pick,
          nk,
          text: cellText(row, cell),
          cls: cellClass(view, i, pick, nk),
          tip:
            [
              measured(cell)
                ? i === view.worst
                  ? "◂ The worst. Click a condition, here or as a dot in the row above."
                  : ""
                : cell.e,
              droppedTip(i),
              repeatsOf(row, i, false),
            ]
              .filter(Boolean)
              .join(" ") || null,
          margin: measured(cell) ? cell.mt : "",
        };
      }),
    });
  });
}
