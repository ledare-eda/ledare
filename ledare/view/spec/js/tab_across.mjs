// The Across conditions tab: a line's values across its conditions, one
// curve for each value of an axis, or one row for each condition.

import { gridOf } from "./conditions.mjs";
import { STAGES } from "./context.mjs";
import { num } from "./format.mjs";
import {
  conditionName,
  measured,
  place,
  reportOrder,
  shortName,
  valueText,
} from "./model.mjs";
import {
  domain,
  legendRow,
  limitLines,
  nice,
  plot,
  scaleTitle,
} from "./plot.mjs";
import { R } from "./state.mjs";

// A row's value against temperature, a line a corner, the chosen
// condition's corner highlighted; or where its conditions are no grid, a
// row a condition, the tightest first.
export function across(row, pick) {
  const view = row.c;
  const grid = gridOf(row.conditions);
  const placed = view.cells.filter(measured).map((c) => place(row, c));
  const theirs = row.o
    ? row.o.cells.filter(measured).map((c) => place(row, c))
    : [];
  const limits = limitLines(row);
  const tip = (i) =>
    conditionName(row.test, i) +
    ": " +
    valueText(row, view.cells[i], view.unit) +
    (row.mode === "margin" ? " (margin " + view.cells[i].mt + ")" : "");
  const cls = (i, on) =>
    (on ? "on" : "") +
    (i === pick ? " pick" : "") +
    (view.cells[i].ok ? "" : " out");
  if (grid) {
    // One line for each of the rows' values against the columns', of
    // the slice that the switches show; the other slices' faint behind.
    const yd = domain(
      placed.concat(
        theirs,
        limits.map((l) => l.v),
      ),
      0.1,
    );
    const cols = grid.cols;
    const xOf = (v) => (cols.number ? v : cols.values.indexOf(v));
    const xs = cols.values.map(xOf);
    const x0 = Math.min(...xs);
    const x1 = Math.max(...xs);
    const pad = (x1 - x0) * 0.12 || 0.5;
    const chosen = grid.ax.values(pick);
    const sameSlice = (i) => {
      const v = grid.ax.values(i);
      return grid.switches.every((a) => v[a.key] === chosen[a.key]);
    };
    const lines = [];
    const pts = [];
    const slices = new Map();
    row.conditions.forEach((c, i) => {
      if (!measured(view.cells[i])) return;
      const v = grid.ax.values(i);
      const key =
        String(v[grid.rows.key]) +
        "|" +
        grid.switches.map((a) => String(v[a.key])).join("|");
      if (!slices.has(key))
        slices.set(key, {
          mine: sameSlice(i),
          row: v[grid.rows.key],
          at: [],
        });
      slices.get(key).at.push(i);
    });
    for (const slice of slices.values()) {
      const own = slice.at.sort(
        (a, b) =>
          xOf(grid.ax.values(a)[cols.key]) - xOf(grid.ax.values(b)[cols.key]),
      );
      const main = slice.mine && slice.row === chosen[grid.rows.key];
      lines.push({
        cls: !slice.mine ? "fam" : main ? "main" : "cor",
        pts: own.map((i) => [
          xOf(grid.ax.values(i)[cols.key]),
          place(row, view.cells[i]),
        ]),
      });
      if (!slice.mine) continue;
      for (const i of own)
        pts.push({
          x: xOf(grid.ax.values(i)[cols.key]),
          y: place(row, view.cells[i]),
          cond: i,
          cls: cls(i, main),
          r: i === pick ? 5 : 4,
          tip: tip(i),
        });
    }
    const rank = { fam: 0, cor: 1, main: 2 };
    lines.sort((a, b) => rank[a.cls] - rank[b.cls]);
    pts.sort(
      (a, b) => (a.cls.indexOf("on") === 0) - (b.cls.indexOf("on") === 0),
    );
    const at = grid.switches.map((a) => a.word(chosen[a.key])).join(", ");
    const others = grid.switches.map((a) => a.name).join(" and ");
    return [
      plot({
        H: 210,
        x: {
          dom: [x0 - pad, x1 + pad],
          ticks: cols.values.map((v) => [xOf(v), cols.word(v)]),
          title: cols.name,
        },
        y: {
          dom: yd,
          ticks: nice(yd[0], yd[1], 6).map((v) => [v, num(v)]),
          title: scaleTitle(row),
        },
        lines,
        pts,
        hl: limits.map((l) => ({
          y: l.v,
          label: l.label,
          cls: "lim",
          below: l.upper,
        })),
      }),
      legendRow(null, [
        "One line for each " +
          grid.rows.name +
          " against " +
          cols.name +
          (at ? " at " + at : "") +
          ", " +
          STAGES[R.stage] +
          ". The highlighted line is " +
          grid.rows.word(chosen[grid.rows.key]) +
          ", the " +
          grid.rows.name +
          " of the chosen condition." +
          (others ? " Faint: the other " + others + " values'." : "") +
          " Click a point to choose its condition.",
      ]),
    ];
  }
  const order = reportOrder(view.cells).filter((i) => measured(view.cells[i]));
  const xd = domain(placed.concat(limits.map((l) => l.v)), 0.08);
  const H = 24 + order.length * 16 + 30;
  return [
    plot({
      H,
      left: 128,
      x: {
        dom: xd,
        ticks: nice(xd[0], xd[1], 5).map((v) => [v, num(v)]),
        title: scaleTitle(row),
      },
      y: { dom: [order.length, -1], ticks: [] },
      labels: order.map((i, k) => ({
        y: k,
        text: shortName(row.test, i).slice(0, 22),
      })),
      pts: order.map((i, k) => ({
        x: place(row, view.cells[i]),
        y: k,
        cond: i,
        cls: cls(i, true),
        r: i === pick ? 5 : 4,
        tip: tip(i),
      })),
      vl: limits.map((l) => ({ x: l.v, label: l.label, cls: "lim" })),
    }),
    legendRow(null, [
      "One row for each condition, the tightest first, " +
        STAGES[R.stage] +
        ". Click a point to choose its condition.",
    ]),
  ];
}
