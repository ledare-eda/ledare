// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The Across conditions tab: a line's values across its conditions, one
// curve for each value of an axis, or one row for each condition, each a
// figure's description that the shared renderer draws (ledare/view/common/figure).
// `limitLines` and `scaleTitle` are exported for their tests.

import { figure } from "../../common/figure/js/figure.mjs";
import { num, withUnit } from "../../common/js/format.mjs";
import { extent, padded } from "../../common/figure/js/plot.mjs";
import { gridOf } from "./conditions.mjs";
import { STAGES } from "./context.mjs";
import {
  conditionName,
  measured,
  place,
  reportOrder,
  shortName,
  valueText,
} from "./model.mjs";
import { R, quiet } from "./state.mjs";

// The limit's lines on a row's scale: of a line shown by its margin, the
// margin's 0; else each bound, the upper one's label below it.
export function limitLines(row) {
  if (row.mode === "margin") return [{ v: 0, label: "limit, margin 0" }];
  const found = [];
  if (row.lo !== null)
    found.push({
      v: row.lo,
      label: "limit ≥ " + withUnit(num(row.lo), row.c.unit),
    });
  if (row.hi !== null)
    found.push({
      v: row.hi,
      label: "limit ≤ " + withUnit(num(row.hi), row.c.unit),
      upper: true,
    });
  return found;
}

// The title of a row's scale: its line and its unit, or its margin's unit.
export const scaleTitle = (row) =>
  row.mode === "margin"
    ? "margin, " + (row.c.line.du || "1")
    : row.label + (row.c.unit && row.c.unit !== "1" ? ", " + row.c.unit : "");

// How the figure is read, open as the reader left it.
const caption = (text) => ({ text, open: !!quiet().read });

// A row's value against temperature, a line a corner, the chosen
// condition's corner highlighted; or where its conditions are no grid, a
// row a condition, the tightest first.
export function across(row, pick) {
  const view = row.c;
  const grid = gridOf(row.conditions, row.grid);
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
  const point = (i, x, y, on) => ({
    x,
    y,
    size: i === pick ? 5 : 4,
    tip: tip(i),
    on,
    chosen: i === pick,
    failing: !view.cells[i].ok,
    data: { cond: i },
  });
  if (grid) {
    // One line for each of the rows' values against the columns', of
    // the slice that the switches show; the other slices' faint behind.
    const yd = padded(
      placed.concat(
        theirs,
        limits.map((l) => l.v),
      ),
      0.1,
    );
    const cols = grid.cols;
    const xOf = (v) => (cols.number ? v : cols.values.indexOf(v));
    const xs = cols.values.map(xOf);
    const [x0, x1] = extent(xs);
    const pad = (x1 - x0) * 0.12 || 0.5;
    const chosen = grid.ax.values(pick);
    const sameSlice = (i) => {
      const v = grid.ax.values(i);
      return grid.switches.every((a) => v[a.key] === chosen[a.key]);
    };
    const curves = [];
    const points = [];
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
      curves.push({
        kind: "curve",
        role: !slice.mine ? "faint" : main ? "chosen" : "plain",
        x: own.map((i) => xOf(grid.ax.values(i)[cols.key])),
        y: own.map((i) => place(row, view.cells[i])),
      });
      if (!slice.mine) continue;
      for (const i of own)
        points.push(
          point(
            i,
            xOf(grid.ax.values(i)[cols.key]),
            place(row, view.cells[i]),
            main,
          ),
        );
    }
    const rank = { faint: 0, plain: 1, chosen: 2 };
    curves.sort((a, b) => rank[a.role] - rank[b.role]);
    points.sort((a, b) => a.on - b.on);
    const at = grid.switches.map((a) => a.word(chosen[a.key])).join(", ");
    const others = grid.switches.map((a) => a.name).join(" and ");
    return [
      figure({
        panels: [
          {
            x: {
              label: cols.name,
              title: cols.name,
              domain: [x0 - pad, x1 + pad],
              ticks: cols.values.map((v) => [xOf(v), cols.word(v)]),
            },
            y: {
              label: row.label,
              unit: view.unit,
              title: scaleTitle(row),
              domain: yd,
              ticks: { count: 6, style: "number" },
            },
            series: [...curves, { kind: "points", points }],
            lines: limits.map((l) => ({
              axis: "y",
              at: l.v,
              role: "limit",
              label: l.label,
              below: l.upper,
            })),
          },
        ],
        caption: caption(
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
        ),
      }),
    ];
  }
  const order = reportOrder(view.cells).filter((i) => measured(view.cells[i]));
  const xd = padded(placed.concat(limits.map((l) => l.v)), 0.08);
  return [
    figure({
      left: 128,
      panels: [
        {
          height: 24 + order.length * 16 + 30,
          fixedHeight: true,
          x: {
            label: row.label,
            unit: view.unit,
            title: scaleTitle(row),
            domain: xd,
            ticks: { count: 5, style: "number" },
          },
          y: { domain: [order.length, -1], ticks: [] },
          rowLabels: order.map((i, k) => ({
            y: k,
            text: shortName(row.test, i).slice(0, 22),
          })),
          series: [
            {
              kind: "points",
              points: order.map((i, k) =>
                point(i, place(row, view.cells[i]), k, true),
              ),
            },
          ],
          lines: limits.map((l) => ({
            axis: "x",
            at: l.v,
            role: "limit",
            label: l.label,
          })),
        },
      ],
      caption: caption(
        "One row for each condition, the tightest first, " +
          STAGES[R.stage] +
          ". Click a point to choose its condition.",
      ),
    }),
  ];
}
