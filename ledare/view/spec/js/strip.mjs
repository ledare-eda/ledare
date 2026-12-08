// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The table's strips: each line's description for the shared strip widget
// (ledare/view/common/strip) and marking the chosen condition's dot.
// `stripDescription` is exported for its tests.

import { MARGIN_NOTE, STAGES, results } from "./context.mjs";
import { fillIn } from "./dom.mjs";
import { capital, sig, withUnit } from "../../common/js/format.mjs";
import {
  hasStops,
  isStrip,
  setPick,
  strip as drawStrip,
  update as updateStrip,
} from "../../common/strip/js/strip.mjs";
import {
  conditionName,
  limitOf,
  measured,
  other,
  pickOf,
  place,
  rows,
  valueText,
  worstCellOf,
} from "./model.mjs";
import { quiet } from "./state.mjs";

// Plain-data description of `row`'s strip for the shared widget: its mode,
// limits, dots, comparison stage and sampled estimate stretch.
export function stripDescription(row) {
  const mode = row.mode === "holds" ? "even" : "scale";
  const tip = row.mode === "margin" ? MARGIN_NOTE : null;
  const view = row.c;
  // None of a line whose evaluations are of different quantities, which
  // stand on no one scale.
  if (!view || view.mixed) return { mode, tip };
  // Of a line of groups of its test's conditions, a dot a group, by its
  // name, which says itself on hover and is no condition to choose, so no
  // id; no condition's.
  const grouped = !!view.groups;
  const own = grouped ? view.groups.map((g) => g.cell) : view.cells;
  const n = grouped ? 0 : view.cells.length;
  const dots = own.map((cell, i) =>
    measured(cell)
      ? {
          id: grouped ? null : i,
          value: place(row, cell),
          failing: !cell.ok,
          worst: i === (grouped ? view.worstGroup : view.worst),
          typical: n > 1 && i === row.nominal,
          tip:
            (grouped ? view.groups[i].name : conditionName(row.test, i)) +
            ": " +
            valueText(row, cell, view.unit) +
            (row.mode === "margin"
              ? ", limit " + limitOf(cell, view.unit)
              : "") +
            (row.mode === "holds" ? "" : " (margin " + cell.mt + ")"),
        }
      : null,
  );
  if (mode === "even") return { mode, tip, dots };
  const limits =
    row.mode === "margin"
      ? { low: 0, high: null }
      : { low: row.lo, high: row.hi };
  const otherName = other() ? capital(STAGES[other()]) : "";
  const theirs = row.o
    ? row.o.cells.map((c, i) => [c, i]).filter(([c]) => measured(c))
    : [];
  const shown = (c) =>
    row.mode === "margin" ? c.mt : withUnit(c.t, row.o ? row.o.unit : "");
  let comparison = null;
  if (theirs.length && n > 1) {
    const sorted = theirs
      .slice()
      .sort((a, b) => place(row, a[0]) - place(row, b[0]));
    const lo = sorted[0][0];
    const hi = sorted[sorted.length - 1][0];
    const typical = row.o.cells[row.nominal];
    comparison = {
      kind: "range",
      low: place(row, lo),
      high: place(row, hi),
      tip: otherName + ": " + shown(lo) + " to " + shown(hi),
      typical:
        row.nominal >= 0 && measured(typical)
          ? {
              at: place(row, typical),
              tip:
                otherName +
                ", " +
                conditionName(row.test, row.nominal) +
                ": " +
                shown(typical),
            }
          : null,
    };
  } else if (theirs.length) {
    const worst = row.o.cells[Math.max(row.o.worst, 0)];
    if (measured(worst))
      comparison = {
        kind: "dot",
        at: place(row, worst),
        tip: otherName + ": " + shown(worst),
      };
  }
  const worst = worstCellOf(view);
  const estimate =
    row.mode === "value" && measured(worst) && worst.est !== undefined
      ? {
          from: worst.est,
          to: worst.v,
          tip:
            "estimate " +
            worst.estt +
            "; judged at its " +
            sig(worst.conf * 100) +
            "% bound",
        }
      : null;
  return { mode, tip, limits, dots, comparison, estimate };
}

// Accessible description placed on a row's disclosure button when its strip
// has reachable keyboard stops (`tabStop: false`, entered via ArrowRight).
const STRIP_ENTER_HINT = "Right arrow enters the strip";

// Fill `target`, a row's strip cell, with `row`'s strip (updating an
// existing strip in place), keeping its pick read quietly so that a
// selection redraws no strip.
export function fillStrip(target, row) {
  // A line of groups' dots are each a group's, which say themselves on
  // hover and choose no condition.
  const grouped = !!(row.c && row.c.groups);
  const description = {
    ...stripDescription(row),
    keyboard: !grouped,
    tabStop: false,
    label: row.label || null,
  };
  const now = quiet();
  const chosen =
    !grouped && row.key === now.sel && row.c ? pickOf(row, now) : null;
  const existing = target.firstElementChild;
  let host;
  if (isStrip(existing)) {
    updateStrip(existing, description);
    setPick(existing, chosen);
    host = existing;
  } else {
    host = drawStrip(description, chosen);
    fillIn(target, host);
  }
  const tr =
    target && typeof target.closest === "function"
      ? target.closest("tr.row")
      : null;
  const disc = tr ? tr.querySelector("button.disc") : null;
  if (disc) {
    if (hasStops(host)) {
      disc.setAttribute("aria-description", STRIP_ENTER_HINT);
    } else {
      disc.removeAttribute("aria-description");
    }
  }
}

// The chosen condition's dot marked on its line's strip.
export function markPick() {
  if (!results) return;
  const now = quiet();
  const row = rows().find((r) => r.key === now.sel) || null;
  const chosen = row && row.c && !row.c.groups ? pickOf(row, now) : null;
  for (const tr of results.querySelectorAll("tr.row")) {
    const host = tr.querySelector("td.stripcell > *");
    if (isStrip(host))
      setPick(host, row && tr.dataset.line === row.key ? chosen : null);
  }
}
