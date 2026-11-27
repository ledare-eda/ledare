// The table's strips: each line's conditions as dots on its own scale
// against its limit's forbidden side, and the chosen condition's mark.
// `stripScale` is exported for its tests.

import { MARGIN_NOTE, STAGES, results } from "./context.mjs";
import { el } from "./dom.mjs";
import { capital, sig, withUnit } from "../../common/js/format.mjs";
import {
  conditionName,
  limitOf,
  measured,
  other,
  pickOf,
  place,
  rows,
  valueText,
} from "./model.mjs";
import { quiet } from "./state.mjs";

// The strips' scale in pixels at their edges: a limit stands BAND inside
// its edge, the forbidden side hatched beyond it at any width; an edge
// without a limit keeps EDGE for a dot.
const BAND = 14;
const EDGE = 8;

// A strip's scale from `d0` to `d1`, `left` and `right` pixels kept at its
// edges: where a value stands, `at`, and how wide a span is, `wide`, each
// as CSS of the strip's width.
function scaleOf(d0, d1, left, right) {
  const fraction = (v) => (v - d0) / (d1 - d0);
  const css = (px, f) => {
    const k = Number(f.toFixed(5));
    if (k === 0) return px + "px";
    return "calc(" + px + "px + (100% - " + (left + right) + "px) * " + k + ")";
  };
  return {
    at: (v) => css(left, fraction(v)),
    wide: (a, b) => css(0, fraction(b) - fraction(a)),
  };
}

// A strip's domain, of its line `row`'s placed values of both checks,
// `values`, and its conditions' count, `n`: its limits, of a limit by
// condition the margin's 0, `low` and `high`; the values between them fill
// the room between the bands, and a value past its limit widens its band
// as far as it needs, at its true place; of one condition on its own, 0 is
// in view where no lower limit is; a domain of one value is widened by a
// tenth each way; the pixels kept at each edge, `left` and `right`, a
// band's beside a limit, else a dot's.
export function stripScale(row, values, n) {
  const low = row.mode === "margin" ? 0 : row.lo;
  const high = row.mode === "margin" ? null : row.hi;
  const limits = [low, high].filter((v) => v !== null);
  let d0 = Math.min(...values, ...limits);
  let d1 = Math.max(...values, ...limits);
  if (n === 1 && d0 > 0 && low === null) d0 = 0;
  if (d1 === d0) {
    const a = Math.abs(d0) || 1;
    d0 -= a * 0.1;
    d1 += a * 0.1;
  }
  return {
    d0,
    d1,
    low,
    high,
    left: low !== null ? BAND : EDGE,
    right: high !== null ? BAND : EDGE,
  };
}

// A line's strip on its own scale: the limit's forbidden side hatched, a
// dot a condition of the chosen check, the nominal one ringed, the other
// check's range thin with its nominal value's tick, and of a sampled
// statistic its estimate's stretch to the bound that is judged.
export function strip(row) {
  const box = el("div", {
    class: "strip" + (row.mode === "holds" ? " holds" : ""),
    "data-tip": row.mode === "margin" ? MARGIN_NOTE : null,
  });
  const view = row.c;
  // None of a line whose evaluations are of different quantities, which
  // stand on no one scale.
  if (!view || view.mixed) return box;
  // The chosen condition's dot is marked apart (`markPick`), so that
  // choosing one draws no strip anew.
  const chosen = false;
  const pick = -1;
  const n = view.cells.length;
  const otherName = other() ? capital(STAGES[other()]) : "";
  const mine = view.cells.map((c, i) => [c, i]).filter(([c]) => measured(c));
  const theirs = row.o
    ? row.o.cells.map((c, i) => [c, i]).filter(([c]) => measured(c))
    : [];
  const dot = (cell, i, left) =>
    el("div", {
      class:
        "dot" +
        (cell.ok ? "" : " out") +
        (i === view.worst ? " w" : "") +
        (n > 1 && i === row.nominal ? " typ1" : "") +
        (chosen && i === pick ? " pick" : ""),
      style: "left:" + left,
      "data-cond": i,
      "data-tip":
        conditionName(row.test, i) +
        ": " +
        valueText(row, cell, view.unit) +
        (row.mode === "margin" ? ", limit " + limitOf(cell, view.unit) : "") +
        (row.mode === "holds" ? "" : " (margin " + cell.mt + ")"),
    });
  if (row.mode === "holds") {
    for (const [cell, i] of mine)
      box.appendChild(dot(cell, i, (((i + 0.5) / n) * 100).toFixed(2) + "%"));
    return box;
  }
  const values = mine.concat(theirs).map(([c]) => place(row, c));
  if (!values.length) return box;
  const { d0, d1, low, high, left, right } = stripScale(row, values, n);
  const scale = scaleOf(d0, d1, left, right);
  const x = scale.at;
  const span = (a, b) => scale.wide(a, b);
  if (low !== null)
    box.append(
      el("div", { class: "zone", style: "left:0;width:" + x(low) }),
      el("div", { class: "lim", style: "left:" + x(low) }),
    );
  if (high !== null)
    box.append(
      el("div", { class: "zone", style: "left:" + x(high) + ";right:0" }),
      el("div", { class: "lim", style: "left:" + x(high) }),
    );
  const shown = (c) =>
    row.mode === "margin" ? c.mt : withUnit(c.t, row.o ? row.o.unit : "");
  if (theirs.length && n > 1) {
    const sorted = theirs
      .slice()
      .sort((a, b) => place(row, a[0]) - place(row, b[0]));
    const lo = sorted[0][0];
    const hi = sorted[sorted.length - 1][0];
    box.appendChild(
      el("div", {
        class: "rng o",
        style:
          "left:" +
          x(place(row, lo)) +
          ";width:" +
          span(place(row, lo), place(row, hi)),
        "data-tip": otherName + ": " + shown(lo) + " to " + shown(hi),
      }),
    );
    const typical = row.o.cells[row.nominal];
    if (row.nominal >= 0 && measured(typical))
      box.appendChild(
        el("div", {
          class: "otyp",
          style: "left:" + x(place(row, typical)),
          "data-tip":
            otherName +
            ", " +
            conditionName(row.test, row.nominal) +
            ": " +
            shown(typical),
        }),
      );
  } else if (theirs.length) {
    const worst = row.o.cells[Math.max(row.o.worst, 0)];
    if (measured(worst))
      box.appendChild(
        el("div", {
          class: "odot",
          style: "left:" + x(place(row, worst)),
          "data-tip": otherName + ": " + shown(worst),
        }),
      );
  }
  if (mine.length > 1) {
    const placed = mine.map(([c]) => place(row, c));
    const lo = Math.min(...placed);
    const hi = Math.max(...placed);
    box.appendChild(
      el("div", {
        class: "rng c",
        style: "left:" + x(lo) + ";width:" + span(lo, hi),
      }),
    );
  }
  const worst = view.cells[view.worst];
  if (row.mode === "value" && measured(worst) && worst.est !== undefined) {
    const a = Math.min(worst.est, worst.v);
    const b = Math.max(worst.est, worst.v);
    box.appendChild(
      el("div", {
        class: "est",
        style: "left:" + x(a) + ";width:" + span(a, b),
        "data-tip":
          "estimate " +
          worst.estt +
          "; judged at its " +
          sig(worst.conf * 100) +
          "% bound",
      }),
    );
  }
  for (const [cell, i] of mine)
    box.appendChild(dot(cell, i, x(place(row, cell))));
  return box;
}

// The chosen condition's dot marked on its line's strip.
export function markPick() {
  if (!results) return;
  const sel = quiet().sel;
  const row = rows().find((r) => r.key === sel) || null;
  for (const dot of results.querySelectorAll(".strip .dot.pick"))
    dot.classList.remove("pick");
  if (!row || !row.c) return;
  const pick = pickOf(row);
  for (const tr of results.querySelectorAll("tr.row"))
    if (tr.dataset.line === row.key) {
      const dot = tr.querySelector('.strip .dot[data-cond="' + pick + '"]');
      if (dot) dot.classList.add("pick");
    }
}
