// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The Curve tab: the figure that a line's type shows of each condition,
// with its markers and the line's limit, or the curves that its
// simulations saved; and the figures' legend: each a figure's description
// that the shared renderer draws (ledare/view/common/figure), filled in with
// what is the spec view's: the line's limit and its siblings', the chosen
// condition emphasized, the others faint, the other check dashed, which
// conditions keep curves. `axisScale` and `spanOf` are exported for their
// tests.

import { figure } from "../../common/figure/js/figure.mjs";
import { eng, unprefixed, withUnit } from "../../common/js/format.mjs";
import { spanOf } from "../../common/figure/js/plot.mjs";
import { gridOf } from "./conditions.mjs";
import { STAGES, data, lineOf, rowKey } from "./context.mjs";
import {
  axisOf,
  budgetReason,
  callBudgetDropped,
  callCurves,
  callFigure,
  callOmitted,
  curveBudget,
  curveMeasures,
  droppedPlaceAxis,
  figureCurve,
  hasFigure,
  hasOmittedVectors,
  hasVectors,
  measureBudgetDropped,
  valuesOf,
} from "./data.mjs";
import { el, seg } from "./dom.mjs";
import {
  conditionName,
  measured,
  other,
  shortName,
  skipped,
} from "./model.mjs";
import { R, quiet } from "./state.mjs";

export { spanOf };

// The factor that brings a value on the axis `from`, [label, unit, log],
// onto the axis `to`, the axis of the same role (across or up) of the same
// panel: 1 of one quantity, unit and scale, a power of ten of units that
// differ only by their prefix, ns to s; none of another quantity (its
// label, as the type's figure states it), another dimension, another
// scale, or a level or a temperature written otherwise, whose curves
// another call's figure then can't be drawn with.
export function axisScale(from, to) {
  if (from[0] !== to[0] || !!from[2] !== !!to[2]) return null;
  if (from[1] === to[1]) return 1;
  const [given, base] = unprefixed(from[1]);
  const [wanted, own] = unprefixed(to[1]);
  if (
    !base ||
    base !== own ||
    /^dB|^°|^(LSB|%|ppm|sq)(?:$|[^a-zA-Z])/.test(base)
  )
    return null;
  return Math.pow(10, given - wanted);
}

// `panel`, a panel's description, with its values across multiplied by
// `scale`, as `axisScale` gives it, so that they stand on another axis.
function scaledAcross(panel, scale) {
  if (scale === 1) return panel;
  const by = (v) => (typeof v === "number" ? v * scale : v);
  return {
    ...panel,
    series: panel.series.map((c) =>
      c.kind === "curve" || (c.kind === "points" && Array.isArray(c.x))
        ? { ...c, x: c.x.map(by) }
        : c,
    ),
    markers: panel.markers.map((m) => ({ ...m, x: by(m.x) })),
    lines: panel.lines.map((l) =>
      l.axis === "x" ? { ...l, at: by(l.at) } : l,
    ),
  };
}

// Human-readable label for a collapsed `each(...)` sibling limit whose
// expectation template carries `{}` placeholders: removes bracketed or bare
// placeholders, cleans up doubled or dangling separators left where a
// placeholder stood, and falls back to `field` when nothing remains.
// Exported for its tests.
export function collapsedLabel(template, field) {
  if (!template) return field;
  if (!template.includes("{}")) return template;
  const parts = template.split(
    /\[\s*\{\}\s*\]|\(\s*\{\}\s*\)|<\s*\{\}\s*>|\{\s*\{\}\s*\}|\{\}/,
  );
  const sepOnly = /^[\s_\-./:,;\u2013\u2014]*$/;
  const leadSep = /^[\s_\-./:,;\u2013\u2014]+/;
  const trailSep = /[\s_\-./:,;\u2013\u2014]+$/;
  // Drop separator-only pieces between adjacent placeholders (e.g. `{}_{}`).
  const kept = [parts[0]];
  for (let i = 1; i < parts.length; i++) {
    const p = parts[i];
    if (i < parts.length - 1 && sepOnly.test(p)) continue;
    kept.push(p);
  }
  // Strip dangling separators touching a leading or trailing placeholder.
  if (kept.length > 1 && sepOnly.test(kept[0])) {
    kept.shift();
    kept[0] = kept[0].replace(leadSep, "");
  }
  if (kept.length > 1 && sepOnly.test(kept[kept.length - 1])) {
    kept.pop();
    kept[kept.length - 1] = kept[kept.length - 1].replace(trailSep, "");
  }
  // Join pieces around middle placeholders, collapsing doubled separators and
  // trimming brackets or punctuation left empty or dangling at the join.
  const pairs = { "(": ")", "[": "]", "<": ">", "{": "}" };
  let out = kept[0] || "";
  for (let i = 1; i < kept.length; i++) {
    let right = kept[i];
    const openM = /([([<{])[\s_\-./:,;\u2013\u2014]*$/.exec(out);
    const closeM = /^[\s_\-./:,;\u2013\u2014]*([)\]>}])/.exec(right);
    if (openM && closeM && pairs[openM[1]] === closeM[1]) {
      out = out.slice(0, openM.index);
      right = right.slice(closeM[0].length);
      if (!right) out = out.replace(trailSep, "");
      if (!out) right = right.replace(leadSep, "");
    }
    const lm = trailSep.exec(out);
    const rm = leadSep.exec(right);
    if (lm && rm) {
      const leftSep = lm[0];
      const rightSep = rm[0];
      const sep = leftSep.trim() ? leftSep : rightSep.trim() ? rightSep : " ";
      out =
        out.slice(0, out.length - leftSep.length) +
        sep +
        right.slice(rightSep.length);
    } else if (lm && /^[)\]>}]/.test(right)) {
      out = out.slice(0, out.length - lm[0].length) + right;
    } else if (rm && /[([<{]$/.test(out)) {
      out += right.slice(rm[0].length);
    } else {
      out += right;
    }
  }
  const clean = out.trim();
  return clean || field;
}

// The lines of the row's test whose expectation judges a field (bare, by one
// constant member of a collection, or across a collection with `each(...)`
// or `worst(...)`) that `measure`'s figure places: of each place of its field
// on the chosen condition's figure, its panel and axis and its limit there in
// that axis's unit (results_html.rs, `field_limits`), and whether it is the
// row's own. Multiple lines from one `each(...)` expectation that share the
// exact same bounds on one axis collapse into one entry (the row's own where
// it is among them, else one sibling labelled by the cleaned expectation
// template or field). Exported for its tests.
export function fieldLimits(row, measure, pick) {
  const raw = [];
  const lines = (data.results[R.stage] || {}).lines || [];
  for (const line of lines) {
    if (line.t !== row.test || !line.fl || line.fl.m !== measure) continue;
    for (const [panel, side, lo, hi] of line.fl.at[pick] || []) {
      if (lo === null && hi === null) continue;
      raw.push({
        label: line.l,
        // Its expectation by its key, which tells siblings apart, and the
        // template that names them, its label (results.rs,
        // `expectation_key`; results_html.rs, `lb`).
        expectation: line.e || null,
        template:
          (line.e && (((data.tests[line.t] || {}).e || {})[line.e] || {}).lb) ||
          line.e ||
          null,
        field: line.fl.f,
        panel,
        side,
        lo,
        hi,
        own: rowKey(line) === row.key,
      });
    }
  }
  const groups = new Map();
  const order = [];
  for (const item of raw) {
    const key = item.expectation
      ? [
          item.expectation,
          item.field,
          item.panel,
          item.side,
          item.lo,
          item.hi,
        ].join("|")
      : null;
    if (!key) {
      order.push([item]);
      continue;
    }
    if (!groups.has(key)) {
      const bucket = [];
      groups.set(key, bucket);
      order.push(bucket);
    }
    groups.get(key).push(item);
  }
  const strip = (b) => ({
    label: b.label,
    field: b.field,
    panel: b.panel,
    side: b.side,
    lo: b.lo,
    hi: b.hi,
    own: b.own,
  });
  const found = [];
  const collapsedByPanelLabel = new Map();
  for (const bucket of order) {
    if (bucket.length === 1) {
      found.push(strip(bucket[0]));
      continue;
    }
    const mine = bucket.find((b) => b.own);
    if (mine) {
      found.push(strip(mine));
      continue;
    }
    const first = bucket[0];
    const entry = {
      ...strip(first),
      label: collapsedLabel(first.template, first.field),
    };
    found.push(entry);
    const key = entry.panel + "|" + entry.label;
    if (!collapsedByPanelLabel.has(key)) collapsedByPanelLabel.set(key, []);
    collapsedByPanelLabel.get(key).push(entry);
  }
  // Disambiguate colliding collapsed sibling labels on the same panel when
  // they belong to different fields.
  for (const entries of collapsedByPanelLabel.values()) {
    if (new Set(entries.map((e) => e.field)).size <= 1) continue;
    for (const entry of entries) {
      if (entry.label !== entry.field)
        entry.label = `${entry.label} (${entry.field})`;
    }
  }
  return found;
}

const hasMarkerKey = (mk) => mk.length > 6 && typeof mk[6] === "string";

// Format an explicit marker value: finite numbers in engineering form,
// non-finite values as the page's display word ("inf", "−inf", "NaN") with
// their unit.
const markerValue = (v, unit) =>
  typeof v === "string"
    ? withUnit(v, unit)
    : Number.isFinite(v)
      ? eng(v, unit)
      : withUnit(
          v === Infinity ? "inf" : v === -Infinity ? "\u2212inf" : "NaN",
          unit,
        );

// The figure that a measure's type shows at the chosen condition and stage: its
// panels, the chosen condition's curves highlighted, its markers and its
// references; the line's other conditions' faint, the other check's
// dashed; and the limits of the lines that judge its fields bare, by one
// constant member, or across a placed collection with `each(...)` or
// `worst(...)`, the row's own emphasized.
function figureOf(row, measure, pick) {
  const box = [];
  const n = row.c.cells.length;
  // The conditions whose figures the page keeps, a type's error too.
  const kept = [];
  for (let i = 0; i < n; i++)
    if (callFigure(R.stage, row.test, i, measure)) kept.push(i);
  const drawn = kept.find((i) => callFigure(R.stage, row.test, i, measure).p);
  const given = callFigure(R.stage, row.test, pick, measure);
  if (given && !given.p)
    return [el("p", { class: "bad" }, given.e || "Its type gave no figure.")];
  const pickName = conditionName(row.test, pick);
  const stageBudget = curveBudget(R.stage);
  const pickDropped = measureBudgetDropped(R.stage, row.test, pick, measure);
  const stageLine = lineOf(R.stage, row.key);
  const stageCell = stageLine && stageLine.c ? stageLine.c[pick] : null;
  const cellError =
    stageCell && !measured(stageCell) && stageCell.e ? stageCell.e : "";
  if (!given && !pickDropped && cellError)
    return [el("p", { class: skipped(stageCell) ? "dim" : "bad" }, cellError)];
  if (!given && drawn === undefined) {
    if (pickDropped)
      return [
        droppedNotice(
          "No figure was kept for " +
            pickName +
            ": " +
            budgetReason(stageBudget) +
            ".",
          [stageBudget.rule, ALL_CURVES_NOTE].filter(Boolean).join(" "),
          cellError,
        ),
      ];
    return [
      el("p", { class: "dim" }, "No figure was kept for " + pickName + "."),
    ];
  }
  // A condition whose figure the page didn't keep: the kept ones' faint,
  // on the axes of the first of them, and the chosen condition's limits.
  const chosen = given || callFigure(R.stage, row.test, drawn, measure);
  const own = !!given;
  const theirs = other();
  const limits = fieldLimits(row, measure, pick);
  // Of another call's figure, only a panel of the same axes, converted
  // where only a prefix differs (`axisScale`); the rest is left out, and
  // the legend says how much.
  let leftOut = 0;
  const onThese = (theirPanel, panel, stage) => {
    const sx = axisScale(theirPanel.x, panel.x);
    const sy = axisScale(theirPanel.y, panel.y);
    if (sx === null || sy === null) {
      leftOut += theirPanel.c.length;
      return [];
    }
    return theirPanel.c.map((c) => {
      const curve = figureCurve(stage, c);
      return sx === 1 && sy === 1
        ? curve
        : {
            ...curve,
            x: curve.x.map((v) => v * sx),
            y: curve.y.map((v) => v * sy),
          };
    });
  };
  // What each panel draws: the chosen condition's curves, the other
  // conditions' faint, the other check's dashed; the renderer spans each
  // axis by everything that it draws, of a shared x axis every panel's.
  const dashedFigure =
    theirs && own ? callFigure(theirs, row.test, pick, measure) : null;
  const openLine = stageLine || lineOf(other(), row.key);
  const openField =
    openLine &&
    (openLine.bf || (openLine.fl ? [openLine.fl.m, openLine.fl.f] : null));
  const openFieldName =
    openField && openField[0] === measure ? openField[1] : "";
  const openKey =
    openField && openField[0] === measure
      ? typeof openLine.mk === "string"
        ? openLine.mk
        : stageCell && typeof stageCell.ek === "string"
          ? stageCell.ek
          : null
      : null;
  // Matched in Rust (`results_html.rs`, `matched_collection`) between the
  // open line's judged field path and the measure's keyed-curve collections.
  const openCollection =
    openField && openField[0] === measure && typeof openLine.mc === "string"
      ? openLine.mc
      : null;
  const belongsToOpenCol = (c) =>
    openCollection !== null &&
    (Array.isArray(c.collections)
      ? c.collections.includes(openCollection)
      : c.collection === openCollection);
  const isJudgedMember = (c) =>
    belongsToOpenCol(c) && openKey !== null && c.key === openKey;
  const shownMarker = (mk) =>
    !hasMarkerKey(mk) ||
    (mk[3] === openFieldName && openKey !== null && mk[6] === openKey);
  const anyPoints = chosen.p.some((p) => p.c.some((c) => c[2] === "p"));
  let keyedPanels = 0;
  let ownLimitDrawn = false;
  const missingPanels = [];
  const panels = chosen.p.map((panel, k) => {
    const faint = [];
    for (let i = 0; i < n; i++) {
      if (i === pick) continue;
      const f = callFigure(R.stage, row.test, i, measure);
      if (f && f.p && f.p[k])
        for (const trace of onThese(f.p[k], panel, R.stage)) faint.push(trace);
    }
    const dashed =
      dashedFigure && dashedFigure.p && dashedFigure.p[k]
        ? onThese(dashedFigure.p[k], panel, theirs)
        : [];
    const mains = own ? panel.c.map((c) => figureCurve(R.stage, c)) : [];
    const discreteNames = [];
    for (const c of panel.c)
      if (c[2] === "p" && !discreteNames.includes(c[0]))
        discreteNames.push(c[0]);
    const seriesOf = (role) => (c) =>
      c.kind === "points"
        ? {
            kind: "points",
            role,
            name: c.name,
            x: c.x,
            y: c.y,
            mark: Math.max(0, discreteNames.indexOf(c.name)),
          }
        : { kind: "curve", role, name: c.name, x: c.x, y: c.y };
    const hasPoints = mains.some((c) => c.kind === "points");
    // A panel is keyed for the open line only when the open line judges a
    // member of a collection that appears on this panel's curves. A line of
    // another collection leaves the panel as a panel without keyed curves.
    const panelKeyed =
      openCollection !== null &&
      openKey !== null &&
      (mains.some(belongsToOpenCol) ||
        faint.some(belongsToOpenCol) ||
        dashed.some(belongsToOpenCol));
    const judgedMains = panelKeyed ? mains.filter(isJudgedMember) : [];
    const otherMains = panelKeyed
      ? mains.filter((c) => !isJudgedMember(c))
      : [];
    if (panelKeyed) {
      keyedPanels++;
      if (own ? judgedMains.length === 0 : !faint.some(isJudgedMember))
        missingPanels.push(k);
    }
    const padX =
      !panel.x[2] && (anyPoints || panel.c.some((c) => c[2] === "p"))
        ? 0.03
        : undefined;
    // The limits whose fields lie on this panel, each on its own place's
    // axis, in its unit (for a dropped figure, converted where its axis
    // matches the fallback panel's); the row's own with its forbidden side.
    const lines = [];
    for (const limit of limits) {
      if (limit.panel !== k) continue;
      const to = limit.side === "x" ? panel.x : panel.y;
      let scale = 1;
      if (!own) {
        const from = droppedPlaceAxis(
          R.stage,
          row.test,
          pick,
          measure,
          limit.panel,
          limit.side,
        );
        if (from !== undefined) {
          scale = from ? axisScale(from, to) : null;
          if (scale === null) continue;
        }
      }
      const unit = to[1];
      const name = limit.own ? "limit" : limit.label;
      for (const [bound, word, lower] of [
        [limit.lo === null ? null : limit.lo * scale, "≥", true],
        [limit.hi === null ? null : limit.hi * scale, "≤", false],
      ]) {
        if (bound === null) continue;
        if (limit.own) ownLimitDrawn = true;
        lines.push({
          axis: limit.side,
          at: bound,
          role: limit.own ? "limit" : "sibling",
          label: name + " " + word + " " + eng(bound, unit),
          forbidden: limit.own ? (lower ? "lower" : "upper") : null,
          // Up the plot, its label on its allowed side; across it, inside
          // its forbidden side where it is free.
          left: limit.side === "x" ? lower : undefined,
          below: limit.side === "y" ? lower : undefined,
        });
      }
    }
    // A reference's label below it at the right, a marker's being above
    // its point.
    for (const r of panel.r)
      lines.push(
        r[0] === "x"
          ? { axis: "x", at: r[1], role: "ref", label: r[2] }
          : {
              axis: "y",
              at: r[1],
              role: "ref",
              label: r[2],
              right: true,
              below: true,
            },
      );
    const fieldOf = (mk) =>
      mk[3] ? chosen.f.find((f) => f[0] === mk[3] && f[1] === k) : null;
    const markers = (own ? panel.m : []).filter(shownMarker).map((mk) => {
      const place = fieldOf(mk);
      const value = place ? (place[2] === "x" ? mk[0] : mk[1]) : null;
      const unit = place ? (place[2] === "x" ? panel.x[1] : panel.y[1]) : "";
      // A marker of a field that is no position on these axes, as a slew
      // rate, gives its value; one of no field, as a spot density, shows
      // where it is: its x and its y, as the page writes them.
      return {
        x: mk[0],
        y: mk[1],
        ...(hasPoints && hasMarkerKey(mk) ? { ring: true } : {}),
        label:
          mk[2] +
          (value !== null
            ? " " + eng(value, unit)
            : mk.length > 4 && mk[4] !== null
              ? " " + markerValue(mk[4], mk[5])
              : " " + eng(mk[0], panel.x[1]) + ": " + eng(mk[1], panel.y[1])),
      };
    });
    return {
      title:
        panel.y[0] || panel.y[1]
          ? panel.y[0] + (panel.y[1] ? ", " + panel.y[1] : "")
          : "",
      x: {
        label: panel.x[0],
        unit: panel.x[1],
        log: !!panel.x[2],
        title: panel.x[0],
        ...(padX ? { pad: padX } : {}),
        ...(own && panel.ox ? { open: panel.ox } : {}),
        ticks: { count: 5 },
      },
      y: {
        label: panel.y[0],
        unit: panel.y[1],
        log: !!panel.y[2],
        // Room above the highest point for a marker's label; and the
        // markers of a figure whose condition keeps no curve, which aren't
        // drawn, spanned all the same, as the kept figure's are.
        headroom: 0.08,
        ...(own && panel.oy ? { open: panel.oy } : {}),
        include: own ? [] : panel.m.filter(shownMarker).map((mk) => mk[1]),
        ticks: { count: 4 },
      },
      series: (panelKeyed ? faint.filter(isJudgedMember) : faint)
        .map(seriesOf("faint"))
        .concat(
          (panelKeyed ? dashed.filter(isJudgedMember) : dashed).map(
            seriesOf("other"),
          ),
        )
        .concat(
          panelKeyed
            ? otherMains.map(seriesOf("plain")).concat(
                judgedMains.map((c) => ({
                  ...seriesOf("chosen")(c),
                  readout: true,
                })),
              )
            : mains.map((c) => ({
                ...seriesOf("chosen")(c),
                readout: true,
              })),
        ),
      markers,
      lines,
    };
  });
  // Where the chosen condition keeps no figure, explain why right above the
  // fallback figure and name whose figure supplies its axes and references.
  // Keep the notice slot present (hidden when `own`) so the figure host stays
  // at the same child index and `fillIn` updates it in place across clicks.
  if (own) {
    box.push(el("div", { class: "cnote", hidden: "" }));
  } else {
    const drawnKept = kept.filter((i) => {
      const f = callFigure(R.stage, row.test, i, measure);
      return !!(f && f.p);
    });
    const drawnName = conditionName(row.test, drawn);
    const hasRefs = chosen.p.some((p) => p.r.length > 0);
    const faintPhrase =
      drawnKept.length === 1 && drawnKept[0] === drawn
        ? "its curve faint"
        : drawnKept.length <= 6
          ? "faint curves of " +
            drawnKept.map((i) => shortName(row.test, i)).join("; ")
          : drawnKept.length + " kept conditions faint";
    const shownBelow =
      "Shown below: " +
      (hasRefs ? "axes and reference lines of " : "axes of ") +
      drawnName +
      ", with " +
      faintPhrase +
      ".";
    const where = conditionView(row);
    const dimHint =
      drawnKept.length > 6
        ? "In the " + where + ", conditions without curves are dimmed."
        : "";
    if (pickDropped) {
      box.push(
        droppedNotice(
          "No figure was kept for " +
            pickName +
            ": " +
            budgetReason(stageBudget) +
            ". " +
            shownBelow,
          [stageBudget.rule, ALL_CURVES_NOTE, dimHint]
            .filter(Boolean)
            .join(" "),
          cellError,
        ),
      );
    } else {
      box.push(
        droppedNotice(
          ["No figure was kept for " + pickName + ".", shownBelow, dimHint]
            .filter(Boolean)
            .join(" "),
          "",
        ),
      );
    }
  }
  const notes = [];
  if (missingPanels.length > 0)
    notes.push(
      missingMemberNote(chosen.p, keyedPanels, missingPanels, openKey, own),
    );
  // Of a figure whose panels share their x axis, one axis, the first
  // panel's, every other panel's values across brought onto it where only
  // a prefix differs; where any panel's is another quantity, unit or
  // scale, each panel keeps its own.
  const across = chosen.sx
    ? chosen.p.map((panel) => axisScale(panel.x, chosen.p[0].x))
    : null;
  const shared = across && across.every((scale) => scale !== null);
  const sameSharedX =
    shared &&
    chosen.p.every(
      (panel) =>
        panel.x[1] === chosen.p[0].x[1] && !!panel.x[2] === !!chosen.p[0].x[2],
    );
  const sharedAxis = shared
    ? own && chosen.ox && sameSharedX
      ? { ...panels[0].x, open: chosen.ox }
      : panels[0].x
    : undefined;
  box.push(
    figure({
      x: sharedAxis,
      left: 76,
      panels: shared
        ? panels.map((panel, k) =>
            Object.fromEntries(
              Object.entries(scaledAcross(panel, across[k])).filter(
                ([key]) => key !== "x",
              ),
            ),
          )
        : panels,
      notes,
      legend: own
        ? curveLegend(
            row,
            pick,
            theirs,
            n > 1
              ? kept.length < n
                ? "the conditions whose curves the page keeps"
                : "the line's other conditions"
              : null,
            anyPoints,
          )
        : null,
      caption: captionOf([
        chosen.cap,
        gap(row, measure, chosen, pick, own, ownLimitDrawn),
        leftOut
          ? leftOut +
            (leftOut === 1 ? " curve" : " curves") +
            " of other calls' figures are left out: their axes aren't these, in unit or scale."
          : null,
      ]),
    }),
  );
  return box;
}

// Note under a figure when keyed panels lack a curve for the judged member.
// Says the figure shows no curve only when no keyed panel has one; otherwise
// names the missing panel or panels by their y axis label.
function missingMemberNote(
  rawPanels,
  keyedPanels,
  missingPanels,
  openKey,
  own,
) {
  // Of the chosen condition's own figure, the check is of its curves at
  // this condition and stage: other conditions' and the other stage's
  // curves of the member may still be drawn, faint or dashed.
  const member =
    (openKey || "this member") +
    (own ? " at the chosen condition and stage" : "");
  if (missingPanels.length === keyedPanels)
    return "The figure shows no curve for " + member + ".";
  const counts = new Map();
  for (const p of rawPanels) {
    const label = p.y[0];
    if (label) counts.set(label, (counts.get(label) || 0) + 1);
  }
  const uniqueLabel = (k) => {
    const label = rawPanels[k].y[0];
    return label && counts.get(label) === 1 ? label : null;
  };
  if (missingPanels.length === 1) {
    const k = missingPanels[0];
    const unique = uniqueLabel(k);
    const label = rawPanels[k].y[0];
    const subject = unique
      ? "The " + unique + " panel"
      : label
        ? "Panel " + (k + 1) + " (" + label + ")"
        : "Panel " + (k + 1);
    return subject + " shows no curve for " + member + ".";
  }
  const names = missingPanels.map((k) => {
    const unique = uniqueLabel(k);
    const label = rawPanels[k].y[0];
    if (unique) return unique;
    return label ? "panel " + (k + 1) + " (" + label + ")" : "panel " + (k + 1);
  });
  return (
    "These panels show no curve for " + member + ": " + names.join("; ") + "."
  );
}

// How a figure is read, its sentences, open as the reader left it.
function captionOf(sentences) {
  return { text: sentences.filter(Boolean).join(" "), open: !!quiet().read };
}

// Whether `row`'s conditions are shown as a grid or a list (`conditions.mjs`).
const conditionView = (row) =>
  gridOf(row.conditions, row.grid) ? "grid" : "list";

// Which conditions keep their curves, in words: each where they are
// few, else how many, which the grid or list dims.
function keptWords(row, kept, faint = true) {
  const drawn = faint ? "faint, the " : "the ";
  const where = conditionView(row);
  return kept.length <= 6
    ? drawn +
        "conditions that have one: " +
        kept.map((i) => shortName(row.test, i)).join("; ")
    : drawn +
        kept.length +
        " conditions that have one; in the " +
        where +
        ", those without one are dimmed";
}

// What a figure leaves out of a line that reads it, in one plain
// sentence: where this line's limit was not drawn on the shown figure
// (unplaced field, dropped figure whose field does not land on these axes, or
// expression of fields); null where the limit was drawn or none applies, as
// of a line that converts its field to dB (`bc`), whose limit in plain dB no
// figure draws (results_html.rs, `converts_judged_field`).
function gap(row, measure, figure, pick, own, drawn) {
  if (drawn) return null;
  const stageLine = lineOf(R.stage, row.key);
  const line = stageLine || lineOf(other(), row.key);
  if (line && line.bc) return null;
  const bare = line && (line.bf || (line.fl ? [line.fl.m, line.fl.f] : null));
  if (bare && bare[0] !== measure) return null;
  if (bare) {
    const cell = stageLine && stageLine.c ? stageLine.c[pick] : null;
    const hasBounds = !!(
      cell &&
      cell.e === undefined &&
      (cell.lo !== null || cell.hi !== null)
    );
    const placedOnShown = figure.f.some((f) => f[0] === bare[1]);
    if (placedOnShown) {
      if (!hasBounds) return null;
      return !own
        ? "No limit of this line is drawn: this condition's figure does not place " +
            bare[1] +
            " on these axes."
        : "No limit of this line is drawn: this figure does not place " +
            bare[1] +
            " on an axis matching the limit.";
    }
    const key =
      typeof line.mk === "string"
        ? line.mk
        : cell && typeof cell.ek === "string"
          ? cell.ek
          : null;
    const marked =
      own &&
      figure.p.some((p) =>
        p.m.some(
          (m) =>
            m[3] === bare[1] &&
            (!hasMarkerKey(m) || (key !== null && m[6] === key)),
        ),
      );
    return marked
      ? "The figure marks " +
          bare[1] +
          " but draws no limit of it: it is no position on these axes."
      : "This figure does not show where " + bare[1] + " is read.";
  }
  return row.spec && row.spec.v
    ? "No limit of this line is drawn: it judges " +
        row.spec.v +
        ", not one field that the figure places."
    : null;
}

// Short visible notice for a condition without a figure or saved curves, with
// the full kept-conditions rule tucked behind a "more" disclosure and an
// optional failure sentence above it when another measure of the line failed.
function droppedNotice(shortText, moreText, failure = "") {
  const parts = [];
  if (failure) parts.push(el("p", { class: "bad" }, failure));
  parts.push(el("p", { class: "dim" }, shortText));
  if (moreText)
    parts.push(
      el(
        "details",
        { class: "about" },
        el("summary", {}, "more"),
        el("p", {}, moreText),
      ),
    );
  return el("div", { class: "cnote" }, parts);
}

const ALL_CURVES_NOTE = "The page can be built with every condition's curves.";

const OMITTED_VECTORS_NOTE =
  "Saved vectors were omitted to keep this page small; the page can be built with them.";

// The Curve tab: the types' figures, or what the simulations saved,
// chosen from what the picked condition's call has (keeping the reader's
// "Saved vectors" choice across calls that offer the switch).
export function curveTab(row, pick) {
  const rowMeasures = curveMeasures(row);
  const pickFigure = rowMeasures.some(
    (m) => !!callFigure(R.stage, row.test, pick, m),
  );
  const pickVectors = rowMeasures.some((m) => {
    const found = callCurves(R.stage, row.test, pick, m);
    return !!(found && found.a.length);
  });
  const pickOmitted = rowMeasures.some((m) =>
    callOmitted(R.stage, row.test, pick, m),
  );
  const anyFigure = hasFigure(row);
  const pickBudgetDropped =
    callBudgetDropped(row, pick) && (hasVectors(row) || hasOmittedVectors(row));
  const hasFigureView = pickFigure || anyFigure;
  const hasVectorsView = pickVectors || pickOmitted || pickBudgetDropped;
  const showing =
    hasFigureView && (R.cview !== "vectors" || !hasVectorsView)
      ? "figure"
      : "vectors";
  const box = el("div", { class: "curves" });
  if (hasFigureView && hasVectorsView)
    box.appendChild(
      el(
        "div",
        { class: "rtabs" },
        seg(
          "cview",
          [
            ["figure", "Figure"],
            ["vectors", "Saved vectors"],
          ],
          showing,
        ),
      ),
    );
  if (showing === "vectors") {
    box.appendChild(curvesTab(row, pick));
    return box;
  }
  const measures = rowMeasures.filter((measure) => {
    for (let i = 0; i < row.c.cells.length; i++) {
      const f = callFigure(R.stage, row.test, i, measure);
      if (f) return true;
    }
    return false;
  });
  for (const measure of measures) {
    if (measures.length > 1) box.appendChild(el("h4", {}, measure));
    box.append(...figureOf(row, measure, pick));
  }
  return box;
}

// A plot's label as a measurement's role spells what it names, in lower
// case: Ledare's label (sim_label's `label`), each component with its `\`,
// `/`, `(`, `)`, `[` and `]` escaped by a `\` and joined by `/`, with its
// escapes taken away, so that a probe of a bus's net, `DUT/d[3]`, is found
// as `v(DUT/d\[3\])`, and a net whose own name holds a `.`, `DUT/mid.tap`,
// as `v(DUT/mid.tap)`. No two vectors of a plot spell alike: the compile
// program resolves a probe's spelling to one net, and an analysis saves no
// other net inside an instance.
function spelledOf(label) {
  return label.replace(/\\(.)/g, "$1").toLowerCase();
}

// The vectors that a measurement's roles name, as their labels in its plots
// spell them (`spelledOf`): a net's voltage, `v(out)`; a voltage source's
// current, `i(VIN)`; a probe's voltage, of its path as the role spells it,
// its parts joined by a `/` as a label's are, `v(DUT/mid)` of `DUT/mid`; and
// of a probe that reads a device's terminal or an instance's port, the
// view's own series of its mean, by its key, `mean:v(DUT/M1.g)`, and the
// nodes that its binding in `analysis` names (`ReadingCurve`, `analysis.r`),
// whose mean it is, rather than a saved vector of its label, which a dotted
// name that an extraction keeps would be
// (proposals/done/names_and_terminals.md, step 5).
function roleVectors(instance, analysis) {
  const found = [];
  for (const [, binds, names] of (data.measurements[instance] || {}).roles ||
    []) {
    for (const name of names) {
      const label = (
        (binds === "source" ? "i(" : "v(") +
        name +
        ")"
      ).toLowerCase();
      const read = ((analysis && analysis.r) || []).filter(
        ([, , , , vector]) => spelledOf(vector) === label,
      );
      if (!read.length) found.push(label);
      for (const [key, , nodes] of read) {
        found.push(spelledOf(key));
        for (const node of nodes) if (node) found.push(spelledOf(node));
      }
    }
  }
  return found;
}

// The words that name `vector`, a series' key of `shown`'s analyses, of its
// bindings in `of`'s, `shown`'s by default: of a reading's own series, its
// path's label and the mean that it is in words, `v(DUT/M1.g), mean of 2
// fingers`, where every binding says the same mean, and of none, where a
// saved vector of `shown` has its label too, `v(DUT/M1.g), its reading`, so
// that the two read apart; of any other, its label, which never starts with
// a reading's key's `mean:`.
function vectorName(shown, vector, of = shown) {
  const found = of
    .map(({ analysis }) => bindingIn(analysis, vector))
    .filter(Boolean);
  if (!found.length) return vector;
  const label = found[0][4];
  const mean = found.every((binding) => binding[1] === found[0][1])
    ? found[0][1]
    : "";
  if (mean) return label + ", " + mean;
  const saved = shown.some(({ analysis }) =>
    analysis.s.some((series) => series[0] === label),
  );
  return saved ? label + ", its reading" : label;
}

// The binding of `vector`, a series' key, where it is a reading's own series
// in `analysis` (`analysis.r`), `[key, mean, nodes, weights, label]`, its
// mean in words empty of one node before layout; else null. Two analyses
// of a line, of two measurements, can bind one path apart.
function bindingIn(analysis, vector) {
  return (analysis.r || []).find((found) => found[0] === vector) || null;
}

// Whether `vector` is a reading's own series in one of `shown`'s analyses.
function isReading(shown, vector) {
  return shown.some(({ analysis }) => bindingIn(analysis, vector));
}

// What the curve of `binding`, a reading's in one analysis (`bindingIn`),
// is, in words, or of null, of a saved vector: of the terms that carry
// weight alone (`weighted`), the sum of its nodes' saved curves, each times
// its weight, which the solver saved none of, a node on the ground counted
// 0 V, whose share it gives, or, where the ground carries all of the weight,
// a constant 0 V; whatever its mean's words, which are empty of one node
// before layout.
function curveWords(binding) {
  if (!binding) return "The simulated curve as it was saved.";
  const terms = weighted(binding);
  if (!terms.some(([node]) => node))
    return "A constant reading of 0 V: all of the weight that the reading binds is on the testbench's ground, which no saved curve holds, so the view draws 0 V; the solver saved no curve of it.";
  if (terms.some(([node]) => !node))
    return `The weighted mean of the nodes that the reading binds, as the view sums it: each saved node's curve times its weight, and the testbench's ground, which no saved curve holds, as 0 V, so that its share, ${groundShare(terms)}, adds nothing; the solver saved no curve of it.`;
  return "The weighted mean of the saved curves of the nodes that the reading binds, each times its weight, as the view sums them; the solver saved no curve of it.";
}

// What a curve's caption says after what it is.
const NOT_SHOWN_YET = "How the line's value is read from it is not shown yet.";

// The terms of `reading`'s binding, `[key, mean, nodes, weights, label]`, that
// carry weight, each `[node, weight]`, a node's label or "" of the ground: a
// node of weight 0, as a pin's point at a segment's end is, adds nothing to
// the curve, so the caption's words leave it out.
function weighted(reading) {
  const [, , nodes, weights] = reading;
  return nodes
    .map((node, index) => [node, weights[index]])
    .filter(([, weight]) => weight > 0);
}

// The share of `terms`, a binding's that carry weight (`weighted`), some on
// a saved node, that is on the testbench's ground, in words: its nodes there
// of the terms' nodes and their weights' sum, "1 of 2 nodes, 50% of the
// weight", to three significant digits, and "more than 99.9%" where that
// rounds it to 100%, as a saved node still adds to the curve.
function groundShare(terms) {
  const ground = terms.filter(([node]) => !node);
  const weight = ground.reduce((sum, [, share]) => sum + share, 0);
  const percent = Number((weight * 100).toPrecision(3));
  const shown = percent >= 100 ? "more than 99.9" : `${percent}`;
  return `${ground.length} of ${terms.length} ${terms.length === 1 ? "node" : "nodes"}, ${shown}% of the weight`;
}

// One panel of a curve, on its analysis's sweep: the chosen condition's,
// highlighted, which the crosshair reads out; the line's other
// conditions', faint; the other check's at the chosen one, dashed.
function panelOf(curves, opts) {
  const curve = (role) => (c) => ({ kind: "curve", role, x: c.x, y: c.y });
  return {
    title: opts.title,
    y: {
      label: opts.title,
      unit: opts.unit,
      log: opts.log,
      ticks: { count: 4 },
    },
    series: curves.faint
      .map(curve("faint"))
      .concat(curves.other ? [curve("other")(curves.other)] : [])
      .concat([{ ...curve("chosen")(curves.main), readout: true }]),
  };
}

// The chosen line's curves: for each measure that it reads and each
// analysis of its call that swept something, its plot of the chosen
// vector, a control to choose among the vectors that the measurement's
// roles name and the plot's others.
function curvesTab(row, pick) {
  const box = el("div", { class: "curves" });
  const theirs = other();
  const shown = [];
  const omitted = [];
  const savedNothing = [];
  let anyAbsent = false;
  for (const measure of curveMeasures(row)) {
    const found = callCurves(R.stage, row.test, pick, measure);
    if (found && found.a.length) {
      found.a.forEach((analysis, index) =>
        shown.push({ measure, analysis, index, found }),
      );
    } else if (found) {
      savedNothing.push(found);
    } else if (callOmitted(R.stage, row.test, pick, measure)) {
      omitted.push(measure);
    } else {
      anyAbsent = true;
    }
  }
  const budget = curveBudget(R.stage);
  const note = ((data.results[R.stage] || {}).cv || {}).note;
  if (!shown.length) {
    if (omitted.length) {
      box.appendChild(el("p", { class: "dim" }, OMITTED_VECTORS_NOTE));
      return box;
    }
    const curveErr = (savedNothing.find((f) => f.e) || {}).e || "";
    if (savedNothing.length && !anyAbsent) {
      box.appendChild(
        el("p", { class: "dim" }, curveErr || "This call saved no curves."),
      );
      return box;
    }
    const kept = row.c.cells
      .map((c, i) => i)
      .filter((i) =>
        curveMeasures(row).some((m) => {
          const found = callCurves(R.stage, row.test, i, m);
          return found && found.a.length;
        }),
      );
    const pickName = conditionName(row.test, pick);
    const droppedByBudget = !!budget && callBudgetDropped(row, pick);
    const stageLine = lineOf(R.stage, row.key);
    const stageCell = stageLine && stageLine.c ? stageLine.c[pick] : null;
    const cellError =
      stageCell && !measured(stageCell) && stageCell.e ? stageCell.e : "";
    const failure = cellError || curveErr;
    if (!droppedByBudget && failure) {
      box.appendChild(
        el(
          "p",
          { class: skipped(stageCell) && !curveErr ? "dim" : "bad" },
          failure,
        ),
      );
      return box;
    }
    if (droppedByBudget) {
      const keptText =
        kept.length === 0
          ? ""
          : kept.length === 1
            ? " Saved vectors were kept for " +
              shortName(row.test, kept[0]) +
              "."
            : kept.length <= 6
              ? " Saved vectors were kept for: " +
                kept.map((i) => shortName(row.test, i)).join("; ") +
                "."
              : " Saved vectors were kept for " + kept.length + " conditions.";
      const where = conditionView(row);
      const moreText = [
        budget.rule,
        ALL_CURVES_NOTE,
        kept.length > 6
          ? "In the " + where + ", conditions without curves are dimmed."
          : "",
      ]
        .filter(Boolean)
        .join(" ");
      box.appendChild(
        droppedNotice(
          "No curve was kept for " +
            pickName +
            ": " +
            budgetReason(budget) +
            "." +
            keptText,
          moreText,
          failure,
        ),
      );
      return box;
    }
    box.appendChild(
      el(
        "p",
        { class: "dim" },
        kept.length
          ? "No curve was kept for " +
              pickName +
              "; " +
              keptWords(row, kept, false) +
              "."
          : (!budget && note) || "No curve was kept for " + pickName + ".",
      ),
    );
    return box;
  }
  // The vectors to choose among: the roles' first, in the plots' order,
  // then the plots' others; of a noise analysis its output's density,
  // whichever its plot holds first. A reading's mean, which the view adds
  // after the plot's vectors, is moved ahead of the first of the nodes that
  // it reads, and no further, so that every other vector keeps its place.
  const own = [];
  for (const { measure, analysis } of shown) {
    const named = roleVectors(row.measures[measure][0], analysis);
    if (analysis.k === "noise") named.unshift("output_noise_spectrum");
    for (const series of analysis.s) {
      const vector = series[0];
      if (named.indexOf(spelledOf(vector)) >= 0 && own.indexOf(vector) < 0)
        own.push(vector);
    }
  }
  for (const { analysis } of shown)
    for (const [vector, , nodes] of analysis.r || []) {
      const at = own.indexOf(vector);
      const first = own.findIndex((v) =>
        nodes.some((node) => node && spelledOf(node) === spelledOf(v)),
      );
      if (at >= 0 && first >= 0 && first < at) {
        own.splice(at, 1);
        own.splice(first, 0, vector);
      }
    }
  // The plots' others, in the plots' order, which the tab opens on the first
  // of where no role names a vector of the plots; shown apart, the view's
  // own series of a reading that no role names, as a type's own reading is,
  // and then the saved vectors.
  const others = [];
  for (const { analysis } of shown)
    for (const series of analysis.s)
      if (own.indexOf(series[0]) < 0 && others.indexOf(series[0]) < 0)
        others.push(series[0]);
  const readings = others.filter((v) => isReading(shown, v));
  const vectors = others.filter((v) => !isReading(shown, v));
  const choices = own.concat(others);
  const chosen = choices.indexOf(R.vec) >= 0 ? R.vec : choices[0];
  // A group of options, each named by its words (`vectorName`), never by a
  // reading's key.
  const group = (label, list) =>
    list.length
      ? el(
          "optgroup",
          { label },
          list.map((v) =>
            el(
              "option",
              { value: v, selected: v === chosen ? "" : null },
              vectorName(shown, v),
            ),
          ),
        )
      : null;
  if (choices.length > 1)
    box.appendChild(
      el(
        "label",
        { class: "vecs" },
        "Vector ",
        el(
          "select",
          { "data-vec": "1" },
          group("Named by the measurement", own),
          group("Read at a terminal or a port", readings),
          group("Also saved", vectors),
        ),
      ),
    );
  const n = row.c.cells.length;
  // The series `part` of `vector` of the call's analysis `index`, of
  // `stage` at `condition`, with its abscissa.
  const curveAt = (stage, condition, measure, index, vector, part) => {
    const found = callCurves(stage, row.test, condition, measure);
    const analysis = found && found.a[index];
    if (!analysis) return null;
    const series = analysis.s.find((s) => s[0] === vector && s[2] === part);
    if (!series) return null;
    const x = axisOf(stage, analysis.x);
    return { x, y: valuesOf(series, x.length), unit: series[1] };
  };
  // The parts that an analysis's curve is drawn in, each with its words.
  const partsOf = (analysis) =>
    analysis.k === "ac"
      ? [
          ["db", "magnitude"],
          ["phase", "phase in degrees"],
        ]
      : analysis.k === "noise"
        ? [
            ["", "density"],
            ["sum", "summed up to each frequency, rms"],
          ]
        : [["", ""]];
  const saves = (analysis) =>
    partsOf(analysis).every(([part]) =>
      analysis.s.some((s) => s[0] === chosen && s[2] === part),
    );
  // The curves that each analysis's figure draws of the chosen vector, in
  // each of its panels' parts: the chosen condition's, solid; the other
  // check's at it, dashed; and the line's other conditions', faint; each
  // with the words of its own stage's and condition's binding (`bindingIn`,
  // `curveWords`), as a reading's binding can differ between the stages,
  // before layout on the ground alone and after it half a saved node. A
  // curve that no panel draws, as of a condition whose curves the page's
  // budget trimmed, or of an analysis of the other stage that saves none of
  // these parts, is left out: the panels, the caption and the legend are all
  // of these curves.
  const figures = shown
    .filter(({ analysis }) => saves(analysis))
    .map((entry) => {
      const { measure, analysis, index } = entry;
      const parts = partsOf(analysis);
      const curves = [];
      const add = (stage, condition, style) => {
        const panels = parts.map(([part]) =>
          curveAt(stage, condition, measure, index, chosen, part),
        );
        if (!panels.some(Boolean)) return;
        const found = callCurves(stage, row.test, condition, measure);
        curves.push({
          style,
          panels,
          words: curveWords(bindingIn(found.a[index], chosen)),
          name: conditionName(row.test, condition) + ", " + STAGES[stage],
        });
      };
      add(R.stage, pick, "solid");
      if (theirs) add(theirs, pick, "dashed");
      for (let i = 0; i < n; i++) if (i !== pick) add(R.stage, i, "faint");
      return { entry, parts, curves };
    });
  const styled = (curves, style) => curves.filter((c) => c.style === style);
  const drawnDashed = figures.some(
    ({ curves }) => styled(curves, "dashed").length,
  );
  const drawnFaint = figures.some(
    ({ curves }) => styled(curves, "faint").length,
  );
  // The faint curves as the legend names them: of fewer than the line's
  // other conditions in a panel, as where the page's budget trimmed some,
  // those whose curves the page keeps.
  const faintWords = figures.some(({ parts, curves }) =>
    parts.some(
      (_, k) =>
        styled(curves, "faint").filter((c) => c.panels[k]).length < n - 1,
    ),
  )
    ? "the conditions whose curves the page keeps"
    : "the line's other conditions";
  // What a figure's curves are, in sentences: of curves whose words are
  // alike, the words alone; else each set of curves alike named as the
  // legend names them, by their condition and stage, before its words.
  const described = (curves) => {
    const alike = [];
    for (const { words } of curves)
      if (alike.indexOf(words) < 0) alike.push(words);
    if (alike.length === 1) return [alike[0], NOT_SHOWN_YET];
    const faint = styled(curves, "faint");
    const sentences = alike.map((words) => {
      const named = curves.filter((curve) => curve.words === words);
      const faintNamed = styled(named, "faint");
      const names = named
        .filter(({ style }) => style !== "faint")
        .map(({ name, style }) => name + ", " + style);
      // Every faint curve, as the legend names them; else each by its own.
      if (faintNamed.length && faintNamed.length === faint.length)
        names.push(faintWords + ", " + STAGES[R.stage] + ", faint");
      else for (const { name } of faintNamed) names.push(name + ", faint");
      return names.join("; ") + ": " + words;
    });
    return sentences.concat([NOT_SHOWN_YET]);
  };
  // One caption under the figures where every figure's sentences are alike,
  // else each figure's under it, as two measurements of a line can bind one
  // path apart, one on the testbench's ground alone and one not.
  const captions = figures.map(({ curves }) => described(curves));
  const apart = captions.some(
    (said) => said.join(" ") !== captions[0].join(" "),
  );
  for (const entry of shown) {
    const { measure, analysis } = entry;
    const drawn = figures.find((found) => found.entry === entry);
    if (!drawn) {
      box.appendChild(
        el(
          "p",
          { class: "dim" },
          vectorName(shown, chosen) + " isn't saved by " + analysis.t + ".",
        ),
      );
      continue;
    }
    const { parts, curves } = drawn;
    box.appendChild(
      el(
        "h4",
        {},
        vectorName(shown, chosen, [entry]) + ", " + analysis.t,
        shown.length > 1 ? el("span", { class: "dim" }, " · " + measure) : null,
      ),
    );
    const panels = parts.map(([part, words], k) => {
      const of = (style) =>
        styled(curves, style)
          .map((curve) => curve.panels[k])
          .filter(Boolean);
      const [main] = of("solid");
      const [dashed = null] = of("dashed");
      const log = analysis.k === "noise" && part === "";
      return panelOf(
        { main, faint: of("faint"), other: dashed },
        {
          log,
          unit: main.unit,
          title:
            part === "phase" ? words : words ? words + ", " + main.unit : "",
        },
      );
    });
    // Its parts stacked on the one sweep, its labels under the last,
    // across the chosen curves' extent, of a log sweep their positive
    // values'.
    box.appendChild(
      figure({
        x: {
          label: analysis.xn,
          unit: analysis.xu,
          log: analysis.k === "ac" || analysis.k === "noise",
          title: analysis.xn,
          extent: "chosen",
          ticks: { count: 5 },
        },
        left: 76,
        panels,
        caption: apart ? captionOf(described(curves)) : null,
      }),
    );
  }
  const said = apart || !captions.length ? [] : captions[0].slice();
  if (note && !budget) said.push(note);
  if (figures.length)
    box.appendChild(
      figure({
        panels: [],
        legend: curveLegend(
          row,
          pick,
          drawnDashed ? theirs : null,
          drawnFaint ? faintWords : null,
        ),
        caption: captionOf(said),
      }),
    );
  if (omitted.length)
    box.appendChild(el("p", { class: "dim" }, OMITTED_VECTORS_NOTE));
  return box;
}

// What a figure's curves are, a row of swatches under it: the chosen
// condition's, of this check, solid; the same condition's of the other
// check, dashed (or hollow for discrete points); and the others, faint,
// `faint` saying which.
function curveLegend(row, pick, theirs, faint, points = false) {
  const words = [
    conditionName(row.test, pick) +
      ", " +
      STAGES[R.stage] +
      (points ? ": solid / filled" : ": solid"),
    theirs
      ? STAGES[theirs] + (points ? ": dashed / hollow" : ": dashed")
      : null,
    faint ? faint + ": faint" : null,
  ];
  // Short words that fit, the whole on hover.
  return {
    title: words.filter(Boolean).join("; "),
    entries: [
      { swatch: "chosen", text: "chosen" },
      theirs ? { swatch: "other", text: STAGES[theirs] } : null,
      faint ? { swatch: "faint", text: "others" } : null,
    ].filter(Boolean),
  };
}
