// The Curve tab: the figure that a line's type shows of each condition,
// with its markers and the line's limit, or the curves that its
// simulations saved; and the figures' legend. `axisScale` and `spanOf`
// are exported for their tests.

import { STAGES, data, lineOf } from "./context.mjs";
import {
  axisOf,
  callCurves,
  callFigure,
  curveMeasures,
  figureCurve,
  hasFigure,
  hasVectors,
  valuesOf,
} from "./data.mjs";
import { el, seg } from "./dom.mjs";
import { eng, unprefixed } from "./format.mjs";
import { conditionName, other, shortName } from "./model.mjs";
import { curveDomain, legendRow, plot, ticksOf } from "./plot.mjs";
import { R } from "./state.mjs";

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
  if (!base || base !== own || /^dB|^°/.test(base)) return null;
  return Math.pow(10, given - wanted);
}

// The extent of the finite values of `values`, of a log axis the positive
// ones; null of none.
export function spanOf(values, log) {
  const kept = values.filter(
    (v) => v !== null && v !== undefined && isFinite(v) && (!log || v > 0),
  );
  return kept.length ? [Math.min(...kept), Math.max(...kept)] : null;
}

// The lines of the row's test whose expectation judges bare a field that
// `measure`'s figure places: of each place of its field on the chosen
// condition's figure, its panel and axis and its limit there in that
// axis's unit (results_html.rs, `field_limits`), and whether it is the
// row's own. Exported for its tests.
export function fieldLimits(row, measure, pick) {
  const found = [];
  const lines = (data.results[R.stage] || {}).lines || [];
  for (const line of lines) {
    if (line.t !== row.test || !line.fl || line.fl.m !== measure) continue;
    for (const [panel, side, lo, hi] of line.fl.at[pick] || []) {
      if (lo === null && hi === null) continue;
      found.push({
        label: line.l,
        field: line.fl.f,
        panel,
        side,
        lo,
        hi,
        own: line.l === row.label,
      });
    }
  }
  return found;
}

// The figure that a measure's type shows at the chosen condition: its
// panels, the chosen condition's curves highlighted, its markers and its
// references; the line's other conditions' faint, the other check's
// dashed; and the limits of the lines that judge its fields bare, the
// row's own emphasized.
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
  if (!given && drawn === undefined)
    return [el("p", { class: "dim" }, "No figure is kept of this condition.")];
  // A condition whose figure the page didn't keep: the kept ones' faint,
  // on the axes of the first of them, and the chosen condition's limits.
  const chosen = given || callFigure(R.stage, row.test, drawn, measure);
  const own = !!given;
  const theirs = other();
  const limits = fieldLimits(row, measure, pick);
  const last = chosen.p.length - 1;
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
  // conditions' faint, the other check's dashed; and every value across
  // that it draws, of its curves, limits, references and markers, which
  // its x axis spans, of a shared x axis every panel's.
  const dashedFigure =
    theirs && own ? callFigure(theirs, row.test, pick, measure) : null;
  const parts = chosen.p.map((panel, k) => {
    const faint = [];
    for (let i = 0; i < n; i++) {
      if (i === pick) continue;
      const f = callFigure(R.stage, row.test, i, measure);
      if (f && f.p && f.p[k]) faint.push(...onThese(f.p[k], panel, R.stage));
    }
    const dashed =
      dashedFigure && dashedFigure.p && dashedFigure.p[k]
        ? onThese(dashedFigure.p[k], panel, theirs)
        : [];
    const mains = own ? panel.c.map((c) => figureCurve(R.stage, c)) : [];
    const xs = mains
      .concat(dashed, faint)
      .flatMap((c) => c.x)
      .concat(
        limits
          .filter((l) => l.panel === k && l.side === "x")
          .flatMap((l) => [l.lo, l.hi]),
        panel.r.filter((r) => r[0] === "x").map((r) => r[1]),
        (own ? panel.m : []).map((mk) => mk[0]),
      );
    return { faint, dashed, mains, xs };
  });
  const sharedXs = chosen.sx ? parts.flatMap((d) => d.xs) : null;
  chosen.p.forEach((panel, k) => {
    const { faint, dashed, mains } = parts[k];
    const xlog = !!panel.x[2];
    const ylog = !!panel.y[2];
    // The limits whose fields lie on this panel, by their axes.
    const zones = [];
    const hl = [];
    const vl = [];
    const extra = { x: [], y: [] };
    for (const limit of limits) {
      // Each limit on its own place's panel and axis, in its unit.
      if (limit.panel !== k) continue;
      const sideOf = limit.side;
      const unit = sideOf === "x" ? panel.x[1] : panel.y[1];
      const cls = "lim" + (limit.own ? "" : " sib");
      const name = limit.own ? "limit" : limit.label;
      for (const [bound, word, lower] of [
        [limit.lo, "≥", true],
        [limit.hi, "≤", false],
      ]) {
        if (bound === null) continue;
        extra[sideOf].push(bound);
        const label = name + " " + word + " " + eng(bound, unit);
        if (sideOf === "x") {
          vl.push({
            x: bound,
            label,
            cls,
            row: limit.own ? 0 : 1,
            left: lower,
          });
          if (limit.own) zones.push({ side: "x", at: bound, lower });
        } else {
          // Its label inside its forbidden side where it is free.
          hl.push({ y: bound, label, cls, below: lower });
          if (limit.own) zones.push({ side: "y", at: bound, lower });
        }
      }
    }
    // The x axis spans everything drawn across (`parts`), so that a
    // failing threshold past the sweep's end, the other check's wider
    // curve and a shared axis's other panels are in view.
    const xdom = spanOf(sharedXs || parts[k].xs, xlog) || [
      xlog ? 1 : 0,
      xlog ? 10 : 1,
    ];
    const ys = mains
      .concat(dashed, faint)
      .flatMap((c) => c.y)
      .concat(
        panel.m.map((mk) => mk[1]),
        panel.r.filter((r) => r[0] === "y").map((r) => r[1]),
        extra.y,
      );
    const ydom = curveDomain([ys], ylog);
    // Room above the highest point for a marker's label.
    if (!ylog) ydom[1] += (ydom[1] - ydom[0]) * 0.08;
    const pairs = (c) => c.x.map((v, i) => [v, c.y[i]]);
    for (const r of panel.r) {
      if (r[0] === "x") vl.push({ x: r[1], label: r[2], cls: "ref", row: 2 });
      // A reference's label below it at the right, a marker's being above
      // its point.
      else
        hl.push({
          y: r[1],
          label: r[2],
          cls: "ref",
          right: true,
          below: true,
        });
    }
    const fieldOf = (mk) =>
      mk[3] ? chosen.f.find((f) => f[0] === mk[3] && f[1] === k) : null;
    const marks = (own ? panel.m : []).map((mk) => {
      const place = fieldOf(mk);
      const value = place ? (place[2] === "x" ? mk[0] : mk[1]) : null;
      const unit = place ? (place[2] === "x" ? panel.x[1] : panel.y[1]) : "";
      // A marker of a field that is no position on these axes, as a slew
      // rate, gives its value; one of no field, as a spot density, shows
      // where it is: its x and its y, as the page writes them.
      return {
        x: mk[0],
        y: mk[1],
        label:
          mk[2] +
          (value !== null
            ? " " + eng(value, unit)
            : mk.length > 4
              ? " " + eng(mk[4], mk[5])
              : " " + eng(mk[0], panel.x[1]) + ": " + eng(mk[1], panel.y[1])),
      };
    });
    const hide = chosen.sx && k < last;
    if (panel.y[0] || panel.y[1])
      box.push(
        el(
          "div",
          { class: "ptitle" },
          panel.y[0] + (panel.y[1] ? ", " + panel.y[1] : ""),
        ),
      );
    box.push(
      plot({
        H: chosen.p.length > 1 ? (hide ? 118 : 142) : 210,
        left: 76,
        x: {
          dom: xdom,
          log: xlog,
          hide,
          ticks: ticksOf(xdom, xlog, panel.x[1], 5),
          title: panel.x[0],
        },
        y: {
          dom: ydom,
          log: ylog,
          ticks: ticksOf(ydom, ylog, panel.y[1], 4),
        },
        zones,
        lines: faint
          .map((c) => ({ cls: "fam", pts: pairs(c) }))
          .concat(dashed.map((c) => ({ cls: "oth", pts: pairs(c) })))
          .concat(mains.map((c) => ({ cls: "main", pts: pairs(c) }))),
        hl,
        vl,
        marks,
        read: mains.length
          ? {
              pts: pairs(mains[0]),
              fx: (v) => eng(v, panel.x[1]),
              fy: (v) => eng(v, panel.y[1]),
            }
          : null,
      }),
    );
  });
  // Where the chosen condition keeps no curve, which ones do; then what
  // is drawn how, a row of swatches, the type's sentence behind it.
  if (!own)
    box.push(
      el(
        "div",
        { class: "cap" },
        "No curve was kept for " +
          conditionName(row.test, pick) +
          "; " +
          keptWords(row, kept) +
          ".",
      ),
    );
  box.push(
    legendRow(
      own
        ? curveLegend(
            row,
            pick,
            theirs,
            n > 1
              ? kept.length < n
                ? "the conditions whose curves the page keeps"
                : "the line's other conditions"
              : null,
          )
        : null,
      [
        chosen.cap,
        gap(row, measure, chosen),
        leftOut
          ? leftOut +
            (leftOut === 1 ? " curve" : " curves") +
            " of other calls' figures are left out: their axes aren't these, in unit or scale."
          : null,
      ],
    ),
  );
  return box;
}

// Which conditions keep their curves, in words: each where they are
// few, else how many, which the grid marks.
function keptWords(row, kept, faint = true) {
  const drawn = faint ? "faint, the " : "the ";
  return kept.length <= 6
    ? drawn +
        "conditions that have one: " +
        kept.map((i) => shortName(row.test, i)).join("; ")
    : drawn +
        kept.length +
        " conditions that have one; in the grid, those without one are dimmed";
}

// What a figure leaves out of a line that reads it, in one plain
// sentence: where the line judges a field that the figure places on no
// axis, or an expression of more than one field, whose limit the figure
// can't draw; null where it places the line's field.
function gap(row, measure, figure) {
  const line = lineOf(R.stage, row.key) || lineOf(other(), row.key);
  const bare = line && (line.bf || (line.fl ? [line.fl.m, line.fl.f] : null));
  if (bare && bare[0] !== measure) return null;
  if (bare) {
    if (figure.f.some((f) => f[0] === bare[1])) return null;
    const marked = figure.p.some((p) => p.m.some((m) => m[3] === bare[1]));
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

// The Curve tab: the types' figures, or what the simulations saved,
// where the line has both as its reader chooses.
export function curveTab(row, pick) {
  const figures = hasFigure(row);
  const vectors = hasVectors(row);
  const showing =
    figures && (R.cview !== "vectors" || !vectors) ? "figure" : "vectors";
  const box = el("div", { class: "curves" });
  if (figures && vectors)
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
  const measures = curveMeasures(row).filter((measure) => {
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

// The vectors that a measurement's roles name, as ngspice names them: a
// net's voltage, a voltage source's current, a probe's voltage.
function roleVectors(instance) {
  const found = [];
  for (const [, binds, names] of (data.measurements[instance] || {}).roles ||
    []) {
    for (const name of names) {
      const lower = name.toLowerCase();
      if (binds === "source")
        found.push("i(v" + lower + ")", "i(" + lower + ")");
      else found.push("v(" + lower + ")");
    }
  }
  return found;
}

// One panel of a curve: the chosen condition's, highlighted; the line's
// other conditions', faint; the other check's at the chosen one, dashed.
function panel(curves, x, opts) {
  const xs = curves.main.x;
  const xdom = [
    Math.min(...xs.filter(isFinite)),
    Math.max(...xs.filter(isFinite)),
  ];
  const ydom = curveDomain(
    [curves.main.y, curves.other ? curves.other.y : []].concat(
      curves.faint.map((f) => f.y),
    ),
    opts.log,
  );
  const pairs = (c) => c.x.map((v, i) => [v, c.y[i]]);
  const lines = curves.faint
    .map((f) => ({ cls: "fam", pts: pairs(f) }))
    .concat(curves.other ? [{ cls: "oth", pts: pairs(curves.other) }] : [])
    .concat([{ cls: "main", pts: pairs(curves.main) }]);
  const drawn = plot({
    H: opts.H,
    left: 76,
    x: {
      dom: xdom,
      log: x.log,
      hide: opts.hide,
      ticks: ticksOf(xdom, x.log, x.unit, 5),
      title: x.title,
    },
    y: {
      dom: ydom,
      log: opts.log,
      ticks: ticksOf(ydom, opts.log, opts.unit, 4),
    },
    lines,
    read: {
      pts: pairs(curves.main),
      fx: (v) => eng(v, x.unit),
      fy: (v) => eng(v, opts.unit),
    },
  });
  // Its title above it, apart from the curves.
  return opts.title
    ? [el("div", { class: "ptitle" }, opts.title), drawn]
    : [drawn];
}

// The chosen line's curves: for each measure that it reads and each
// analysis of its call that swept something, its plot of the chosen
// vector, a control to choose among the vectors that the measurement's
// roles name and the plot's others.
function curvesTab(row, pick) {
  const box = el("div", { class: "curves" });
  const theirs = other();
  const shown = [];
  for (const measure of curveMeasures(row)) {
    const found = callCurves(R.stage, row.test, pick, measure);
    if (!found) continue;
    found.a.forEach((analysis, index) =>
      shown.push({ measure, analysis, index, found }),
    );
  }
  const note = ((data.results[R.stage] || {}).cv || {}).note;
  if (!shown.length) {
    const kept = row.c.cells
      .map((c, i) => i)
      .filter((i) =>
        curveMeasures(row).some((m) => callCurves(R.stage, row.test, i, m)),
      );
    box.appendChild(
      el(
        "p",
        { class: "dim" },
        kept.length
          ? "No curve was kept for " +
              conditionName(row.test, pick) +
              "; " +
              keptWords(row, kept, false) +
              "."
          : note || "No curve is kept of this condition.",
      ),
    );
    return box;
  }
  // The vectors to choose among: the roles' first, then the plots' others.
  const vectors = [];
  const own = [];
  for (const { measure, analysis } of shown) {
    const named = roleVectors(row.measures[measure][0]);
    if (analysis.k === "noise") named.unshift("onoise_spectrum");
    for (const series of analysis.s) {
      const vector = series[0];
      if (named.indexOf(vector) >= 0 && own.indexOf(vector) < 0)
        own.push(vector);
    }
  }
  for (const { analysis } of shown)
    for (const series of analysis.s)
      if (own.indexOf(series[0]) < 0 && vectors.indexOf(series[0]) < 0)
        vectors.push(series[0]);
  const choices = own.concat(vectors);
  const chosen =
    choices.indexOf(R.vec) >= 0 ? R.vec : own.length ? own[0] : choices[0];
  if (choices.length > 1)
    box.appendChild(
      el(
        "label",
        { class: "vecs" },
        "Vector ",
        el(
          "select",
          { "data-vec": "1" },
          own.length
            ? el(
                "optgroup",
                { label: "Named by the measurement" },
                own.map((v) =>
                  el(
                    "option",
                    { value: v, selected: v === chosen ? "" : null },
                    v,
                  ),
                ),
              )
            : null,
          vectors.length
            ? el(
                "optgroup",
                { label: "Also saved" },
                vectors.map((v) =>
                  el(
                    "option",
                    { value: v, selected: v === chosen ? "" : null },
                    v,
                  ),
                ),
              )
            : null,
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
  for (const { measure, analysis, index } of shown) {
    const has = (part) =>
      analysis.s.some((s) => s[0] === chosen && s[2] === part);
    const parts =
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
    if (!parts.every(([part]) => has(part))) {
      box.appendChild(
        el(
          "p",
          { class: "dim" },
          chosen + " isn't saved by " + analysis.t + ".",
        ),
      );
      continue;
    }
    box.appendChild(
      el(
        "h4",
        {},
        chosen + ", " + analysis.t,
        shown.length > 1 ? el("span", { class: "dim" }, " · " + measure) : null,
      ),
    );
    const x = {
      log: analysis.k === "ac" || analysis.k === "noise",
      unit: analysis.xu,
      title: analysis.xn,
    };
    parts.forEach(([part, words], k) => {
      const main = curveAt(R.stage, pick, measure, index, chosen, part);
      const faint = [];
      for (let i = 0; i < n; i++)
        if (i !== pick) {
          const f = curveAt(R.stage, i, measure, index, chosen, part);
          if (f) faint.push(f);
        }
      const dashed = theirs
        ? curveAt(theirs, pick, measure, index, chosen, part)
        : null;
      const log = analysis.k === "noise" && part === "";
      box.append(
        ...panel({ main, faint, other: dashed }, x, {
          H: parts.length > 1 ? (k === 0 ? 118 : 142) : 210,
          hide: parts.length > 1 && k === 0,
          log,
          unit: main.unit,
          title:
            part === "phase" ? words : words ? words + ", " + main.unit : "",
        }),
      );
    });
  }
  const said = [
    "The simulated curve as it was saved. How the line's value is read from it is not shown yet.",
  ];
  if (note) said.push(note);
  box.appendChild(
    legendRow(
      curveLegend(
        row,
        pick,
        theirs,
        n > 1 ? "the line's other conditions" : null,
      ),
      said,
    ),
  );
  return box;
}

// What a figure's curves are, a row of swatches under it: the chosen
// condition's, of this check, solid; the same condition's of the other
// check, dashed; and the others, faint, `faint` saying which.
function curveLegend(row, pick, theirs, faint) {
  const words = [
    conditionName(row.test, pick) + ", " + STAGES[R.stage] + ": solid",
    theirs ? STAGES[theirs] + ": dashed" : null,
    faint ? faint + ": faint" : null,
  ];
  // Short words that fit, the whole on hover.
  return el(
    "span",
    { class: "clegend", title: words.filter(Boolean).join("; ") },
    el("span", {}, el("i", { class: "m" }), "chosen"),
    theirs ? el("span", {}, el("i", { class: "d" }), STAGES[theirs]) : null,
    faint ? el("span", {}, el("i", { class: "f" }), "others") : null,
  );
}
