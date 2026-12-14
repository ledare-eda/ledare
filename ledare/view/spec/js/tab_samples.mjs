// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The Samples tab: a Monte Carlo line's samples as a histogram, its marks,
// and their figures, plus (for `worst(...)` lines whose report keeps
// members) the spread across every member above the histogram, where
// clicking a member shows its samples below; of a line of groups of its
// test's conditions, each group's histogram (`groupSamples`); drawn by the
// shared figure renderer (ledare/view/common/figure). `sampleMarks`, `binWidth`,
// `readingOf` and `spreadDescription` are exported for their tests.

import { figure } from "../../common/figure/js/figure.mjs";
import {
  eng,
  num,
  prefixOf,
  sig,
  unprefixed,
  withUnit,
} from "../../common/js/format.mjs";
import { extent, padded } from "../../common/figure/js/plot.mjs";
import { STAGES } from "./context.mjs";
import { everyMembers, groupSamplesOf, memberSampleData } from "./data.mjs";
import { el } from "./dom.mjs";
import { conditionName, limitOf, measured } from "./model.mjs";
import { R, quiet } from "./state.mjs";

// The role of a mark's line in the figure: the samples' mean or the
// estimate, the bound that is judged, a limit.
const ROLE = { ref: "ref", refh: "bound", lim: "limit" };

// Left margin shared by the spread and stacked histogram so their plot
// frames align vertically.
const SPREAD_LEFT = 64;

// Note written by results.rs when a cell merges several runner conditions that
// the report records alike.
const MERGED_SAMPLES_NOTE =
  "This cell holds several conditions that the report records alike, so their samples cannot be told apart; no samples are shown.";

const isFiniteNum = (v) => typeof v === "number" && isFinite(v);

// Display text for a member key: bare on ticks/hover (with `[]` for an empty
// map key), bracketed (`[16]`, `[outa]`, `[]`) in sentences, markers and tables.
const memberLabel = (key) => (key === "" ? "[]" : key);
const memberTag = (key) => "[" + key + "]";

const nonFiniteWord = (v) =>
  v === Infinity ? "∞" : v === -Infinity ? "\u2212∞" : "NaN";

const formatValue = (v, unit) =>
  isFiniteNum(v) ? withUnit(num(v), unit) : nonFiniteWord(v);

// Whether the Samples tab has figures or a spread to show at this condition
// (used by both the left-column figures table and its visibility check).
export function hasSampleView(cell, found) {
  if (!found) return false;
  if (found.nt === MERGED_SAMPLES_NOTE) return false;
  if (measured(cell) && everyMembers(cell)?.length) return true;
  return !found.e && !found.nt && found.v.length > 0;
}

// Whether the line's statistic is a geometric one (`found.g`, results.rs's
// `Samples.geometric`): 1 of linear samples, drawn on a logarithmic axis, 2
// of samples in dB or levels, drawn in equal steps of dB.
const geometricOf = (found) => (found && found.g) || 0;

// Words of a geometric line's figures beside an arithmetic one's.
const meanWord = (found) => (geometricOf(found) ? "geometric mean" : "mean");
const sigmaWord = (found) => (geometricOf(found) ? "geometric σ" : "σ");

// The moments of `values` as the line's statistic reads them: of a
// geometric one of linear samples (`g` 1), the exponentials of their
// logarithms' mean and standard deviation, a factor, none of a sample that
// isn't positive; else their mean and standard deviation.
function momentsOf(values, g) {
  if (g !== 1) return meanSigma(values);
  if (!values.every((v) => v > 0)) return [NaN, NaN];
  const [mean, sigma] = meanSigma(values.map(Math.log));
  return [Math.exp(mean), Math.exp(sigma)];
}

// Sample mean and sample standard deviation of `values`.
function meanSigma(values) {
  const n = values.length;
  if (!n) return [0, 0];
  const mean = values.reduce((a, b) => a + b, 0) / n;
  const sigma =
    n > 1
      ? Math.sqrt(
          values.reduce((a, b) => a + (b - mean) * (b - mean), 0) / (n - 1),
        )
      : 0;
  return [mean, sigma];
}

// Which member of `cell`'s `worst(...)` members is currently active: the
// chosen member (`selectedKey`) where it exists among the cell's members
// and differs from the judged member, else the judged member.
function activeMemberOf(cell, selectedKey) {
  const members = everyMembers(cell);
  const judgedKey = typeof cell.ek === "string" ? cell.ek : null;
  if (!members || !members.length)
    return { members: null, judgedKey, chosen: null, isJudged: true };
  if (
    selectedKey !== null &&
    selectedKey !== undefined &&
    selectedKey !== judgedKey
  ) {
    const hit = members.find((m) => m.key === selectedKey);
    if (hit) return { members, judgedKey, chosen: hit, isJudged: false };
  }
  const hit =
    judgedKey !== null
      ? members.find((m) => m.key === judgedKey) || null
      : null;
  return { members, judgedKey, chosen: hit, isJudged: true };
}

// Plain-data description of the spread figure for a `worst(...)` statistic
// line: every member's bound and estimate as discrete point series (never
// joined), the line's limit with its forbidden side, the judged member ringed,
// and any chosen non-judged member marked by a vertical line and accent ring.
export function spreadDescription(row, cell, members, active, caption = null) {
  const unit = row.c.unit;
  const isIntKey = (k) => /^-?(?:0|[1-9]\d*)$/.test(k);
  const intNums = members.every((m) => isIntKey(m.key))
    ? members.map((m) => Number(m.key))
    : null;
  const numbered =
    !!intNums &&
    intNums.every(Number.isSafeInteger) &&
    new Set(intNums).size === members.length;
  const xs = numbered ? intNums : members.map((_, i) => i);
  const keys = members.map((m) => m.key);
  let xAxis;
  if (numbered) {
    const [minX, maxX] = extent(xs);
    const span = maxX - minX;
    if (members.length === 1) {
      xAxis = {
        label: "member",
        title: "member",
        domain: [xs[0] - 0.5, xs[0] + 0.5],
        ticks: [[xs[0], memberLabel(members[0].key)]],
        thinTicks: true,
        readoutTicks: true,
      };
    } else if (span <= 8 && members.length <= 8) {
      const sorted = xs
        .map((x, i) => [x, memberLabel(members[i].key)])
        .sort((a, b) => a[0] - b[0]);
      xAxis = {
        label: "member",
        title: "member",
        include: [minX, maxX],
        pad: 0.03,
        ticks: sorted,
        thinTicks: true,
        readoutTicks: true,
      };
    } else {
      xAxis = {
        label: "member",
        title: "member",
        include: [minX, maxX],
        pad: 0.03,
        ticks: { count: 6, style: "number" },
      };
    }
  } else {
    xAxis = {
      label: "member",
      title: "member",
      domain: [-0.5, members.length - 0.5],
      ticks: members.map((m, i) => [i, memberLabel(m.key)]),
      thinTicks: true,
      readoutTicks: true,
    };
  }
  const boundName = cell.conf ? sig(cell.conf * 100) + "% bound" : "bound";
  const bounds = members.map((m) => m.value);
  const hasEstimateField = members.some((m) => m.estimate !== undefined);
  const estimates = hasEstimateField ? members.map((m) => m.estimate) : [];
  const hasFiniteEstimates = estimates.some(isFiniteNum);
  const isMissing = (m) =>
    !isFiniteNum(m.value) && !(hasEstimateField && isFiniteNum(m.estimate));
  const isPartial = (m) =>
    !isMissing(m) &&
    (!isFiniteNum(m.value) || (hasEstimateField && !isFiniteNum(m.estimate)));
  const missing = members.filter(isMissing);
  const partial = members.filter(isPartial);
  const plottedCount = members.length - missing.length;
  const describeNonFinite = (list) => {
    const shown = list.slice(0, 5).map((m) => {
      const parts = [];
      if (!isFiniteNum(m.value))
        parts.push(boundName + " " + nonFiniteWord(m.value));
      if (hasEstimateField && !isFiniteNum(m.estimate))
        parts.push("estimate " + nonFiniteWord(m.estimate));
      return memberTag(m.key) + " (" + parts.join(", ") + ")";
    });
    return list.length > 5
      ? shown.join(", ") + " and " + (list.length - 5) + " more"
      : shown.join(", ");
  };
  const spreadNotes = [];
  if (missing.length)
    spreadNotes.push(
      "Not plotted (non-finite): " + describeNonFinite(missing) + ".",
    );
  if (partial.length)
    spreadNotes.push(
      "Non-finite figure omitted: " + describeNonFinite(partial) + ".",
    );
  const nonFiniteTips = missing.length
    ? members.map((m) =>
        isMissing(m)
          ? memberLabel(m.key) +
            ": " +
            boundName +
            " " +
            nonFiniteWord(m.value) +
            (hasEstimateField ? ", estimate " + nonFiniteWord(m.estimate) : "")
          : null,
      )
    : null;
  const seriesData = nonFiniteTips
    ? { member: keys, tip: nonFiniteTips }
    : { member: keys };
  const series = [
    {
      kind: "points",
      role: "chosen",
      name: boundName,
      x: xs,
      y: bounds,
      mark: 0,
      readout: true,
      data: seriesData,
    },
  ];
  if (hasFiniteEstimates) {
    series.push({
      kind: "points",
      role: "chosen",
      name: "estimate",
      x: xs,
      y: estimates,
      mark: 1,
      readout: true,
      data: seriesData,
    });
  }
  const lines = [];
  for (const [bound, word, lower] of [
    [cell.lo, "≥", true],
    [cell.hi, "≤", false],
  ]) {
    if (!isFiniteNum(bound)) continue;
    lines.push({
      axis: "y",
      at: bound,
      role: "limit",
      label: "limit " + word + " " + eng(bound, unit),
      forbidden: lower ? "lower" : "upper",
      below: lower,
    });
  }
  const markers = [];
  const yOf = (m) =>
    isFiniteNum(m.value)
      ? m.value
      : hasEstimateField && isFiniteNum(m.estimate)
        ? m.estimate
        : null;
  const judgedIdx =
    active.judgedKey !== null
      ? members.findIndex((m) => m.key === active.judgedKey)
      : -1;
  if (judgedIdx >= 0) {
    const jy = yOf(members[judgedIdx]);
    if (jy !== null) {
      markers.push({
        x: xs[judgedIdx],
        y: jy,
        ring: true,
        label: "judged " + memberTag(members[judgedIdx].key),
      });
    } else {
      lines.push({
        axis: "x",
        at: xs[judgedIdx],
        role: "ref",
        label: "judged " + memberTag(members[judgedIdx].key),
      });
    }
  }
  if (!active.isJudged && active.chosen) {
    const chosenIdx = members.findIndex((m) => m.key === active.chosen.key);
    if (chosenIdx >= 0) {
      lines.push({
        axis: "x",
        at: xs[chosenIdx],
        role: "bound",
        label: "shown " + memberTag(active.chosen.key),
      });
      const cy = yOf(members[chosenIdx]);
      if (cy !== null) {
        markers.push({
          x: xs[chosenIdx],
          y: cy,
          ring: true,
          role: "chosen",
        });
      }
    }
  }
  const allY = bounds.concat(estimates, [cell.lo, cell.hi]).filter(isFiniteNum);
  const nonNegative = allY.length > 0 && allY.every((v) => v >= 0);
  const title = missing.length
    ? "Spread across " + plottedCount + " of " + members.length + " members"
    : "Spread across " + members.length + " members";
  return {
    left: SPREAD_LEFT,
    panels: [
      {
        title,
        height: 175,
        x: xAxis,
        y: {
          label: row.label,
          unit,
          title: "",
          include: nonNegative ? [0] : [],
          headroom: 0.12,
          ticks: { count: 5 },
        },
        series,
        markers,
        lines,
      },
    ],
    ...(spreadNotes.length ? { notes: spreadNotes } : {}),
    caption,
  };
}

// A histogram of positive samples `v`, in `u`, on a logarithmic axis, with
// the marks at `markXs` and the samples' geometric mean `meanS`: bins of a
// round step in decades (`binWidth`), each from 10 to the power of its
// start to 10 to the power of its end; or, where the samples can't step
// across bins or occupy too small a part of the axis, one bar about the
// geometric mean, as the linear histogram draws it. Its bars, its domain,
// its top and a note of samples that don't spread.
export function logHistogram(v, markXs, meanS, u) {
  const back = (l) => Math.pow(10, l);
  const logs = v.map(Math.log10);
  const marked = markXs.filter((x) => x > 0 && isFinite(x)).map(Math.log10);
  const [lo, hi] = extent(logs);
  const all = marked.concat([lo, hi]);
  const axisSpan = Math.max(...all) - Math.min(...all);
  const span = hi - lo;
  const width = span === 0 ? 0 : binWidth(span);
  const exact = v.every((x) => x === v[0]);
  if (
    exact ||
    span === 0 ||
    !(lo + width > lo) ||
    (axisSpan > 0 && span < axisSpan * 0.005)
  ) {
    const centre = Math.log10(meanS);
    const refSpan = axisSpan > 0 ? axisSpan : 0.1;
    const half = refSpan * 0.02;
    const within = withUnit(num(back(span)), "1");
    return {
      bars: [
        {
          x0: back(centre - half),
          x1: back(centre + half),
          n: v.length,
          tip: exact
            ? v.length +
              " of " +
              v.length +
              " samples at " +
              withUnit(num(meanS), u)
            : v.length +
              " of " +
              v.length +
              " samples within a factor of " +
              within +
              " of each other",
        },
      ],
      xd: padded(
        [centre - refSpan * 0.5, centre + refSpan * 0.5].concat(marked),
        0.04,
      ).map(back),
      top: v.length * 1.5,
      note: exact
        ? "All " +
          v.length +
          " samples are equal (" +
          withUnit(num(meanS), u) +
          ")."
        : "All " +
          v.length +
          " samples lie within a factor of " +
          within +
          " of each other.",
    };
  }
  const start = Math.floor(lo / width) * width;
  const counts = [];
  for (const x of logs) {
    const idx = Math.min(
      Math.floor((x - start) / width + 1e-9),
      Math.max(0, Math.ceil((hi - start) / width) - 1),
    );
    counts[idx] = (counts[idx] || 0) + 1;
  }
  const bars = [];
  counts.forEach((n, idx) => {
    if (!n) return;
    const a = start + idx * width;
    bars.push({
      x0: back(a),
      x1: back(a + width),
      n,
      tip:
        n +
        " of " +
        v.length +
        " samples from " +
        num(back(a)) +
        " to " +
        withUnit(num(back(a + width)), u),
    });
  });
  return {
    bars,
    xd: padded(
      logs.concat(marked, [start, start + counts.length * width]),
      0.04,
    ).map(back),
    top: Math.max(...counts.filter(Boolean)) * 1.5,
    note: "",
  };
}

// The width of a histogram's bins: a round step that makes about 12 to
// 18 of them over `span`.
export function binWidth(span) {
  let best = null;
  const magnitude = Math.pow(10, Math.floor(Math.log10(span / 15)));
  for (const k of [0.1, 1, 10]) {
    for (const q of [1, 1.5, 2, 2.5, 3, 4, 5, 6, 8]) {
      const step = q * k * magnitude;
      const count = Math.ceil(span / step);
      const off = count < 12 ? 12 - count : count > 18 ? count - 18 : 0;
      const score = off * 100 + Math.abs(count - 15);
      if (!best || score < best[0]) best = [score, step];
    }
  }
  return best[1];
}

// The marks of a sampled line's histogram, of its samples' `found` and its
// cell at the condition, `cell`, scaled by `s`: the samples' mean always;
// the report's estimate, bound and limit only where its value maps onto
// the samples' axis (`found.ax`, statistic.rs's `recorded_axis`, with `found.mk`
// holding them converted to `found.u` where the line's unit differs): of a
// bare mean where they are, of abs(mean) either side of 0, the bound on the
// mean's side, of a spread either side of the samples' mean, each limit
// that the line has, lower and upper; of a geometric mean where they are,
// and of a geometric spread, a factor, either side of the samples'
// geometric mean by ratio, over and times it, or of samples in dB or
// levels less and plus it; of any other none, `drawn` false.
export function sampleMarks(found, cell, s) {
  const mean = s(found.m);
  if (found.ax === "geometric_spread") return geometricMarks(found, cell, s);
  const spread = found.ax === "spread";
  const mark = found.mk
    ? {
        v: found.mk[0],
        est: found.mk[1] === null ? undefined : found.mk[1],
        lo: found.mk[2],
        hi: found.mk[3],
        conf: cell.conf,
      }
    : cell;
  const marks = [];
  if (spread) {
    // Either side of the mean, labelled on the upper side; prefer the lower
    // side for "mean" so it stays clear of estimate and bound on narrow spreads.
    marks.push({ x: mean, label: "mean", cls: "ref", row: 0, left: true });
    const either = (width, label, cls, row) => {
      marks.push({ x: mean - width, label: "", cls, row });
      marks.push({ x: mean + width, label, cls, row, left: true });
    };
    if (isFiniteNum(mark.est)) either(s(mark.est), "estimate", "ref", 1);
    if (isFiniteNum(mark.v))
      either(
        s(mark.v),
        mark.conf ? sig(mark.conf * 100) + "% bound" : "bound",
        "refh",
        2,
      );
    for (const bound of [mark.lo, mark.hi])
      if (isFiniteNum(bound)) either(s(bound), "limit", "lim", 3);
    return { marks, spread, drawn: true };
  }
  marks.push({
    x: mean,
    label: meanWord(found) + " " + found.mt,
    cls: "ref",
    row: 0,
  });
  if (
    found.ax !== "mean" &&
    found.ax !== "abs" &&
    found.ax !== "geometric_mean"
  )
    return { marks, spread, drawn: false };
  const mirrored = found.ax === "abs";
  const sign = mirrored && mean < 0 ? -1 : 1;
  if (isFiniteNum(mark.v))
    marks.push({
      x: sign * s(mark.v),
      label: mark.conf ? sig(mark.conf * 100) + "% bound" : "bound",
      cls: "refh",
      row: 1,
    });
  for (const bound of [mark.lo, mark.hi]) {
    if (!isFiniteNum(bound)) continue;
    const x = s(bound);
    marks.push({ x, label: "limit", cls: "lim", row: 2 });
    if (mirrored) marks.push({ x: -x, label: "", cls: "lim", row: 2 });
  }
  return { marks, spread, drawn: true };
}

// The marks of a geometric spread's histogram (`sampleMarks`): the samples'
// geometric mean, and either side of it the estimate, the bound and each
// limit, factors that no prefix of the samples' scales: by ratio, over and
// times the factor, of linear samples (`g` 1), and less and plus it, in dB,
// of samples in dB or levels.
function geometricMarks(found, cell, s) {
  const mean = s(found.m);
  const ratio = geometricOf(found) === 1;
  const mark = found.mk
    ? {
        v: found.mk[0],
        est: found.mk[1] === null ? undefined : found.mk[1],
        lo: found.mk[2],
        hi: found.mk[3],
        conf: cell.conf,
      }
    : cell;
  const marks = [
    { x: mean, label: "geometric mean", cls: "ref", row: 0, left: true },
  ];
  const either = (factor, label, cls, row) => {
    if (ratio && !(factor > 0)) return;
    marks.push({
      x: ratio ? mean / factor : mean - factor,
      label: "",
      cls,
      row,
    });
    marks.push({
      x: ratio ? mean * factor : mean + factor,
      label,
      cls,
      row,
      left: true,
    });
  };
  if (isFiniteNum(mark.est)) either(mark.est, "estimate", "ref", 1);
  if (isFiniteNum(mark.v))
    either(
      mark.v,
      mark.conf ? sig(mark.conf * 100) + "% bound" : "bound",
      "refh",
      2,
    );
  for (const bound of [mark.lo, mark.hi])
    if (isFiniteNum(bound)) either(bound, "limit", "lim", 3);
  return { marks, spread: true, drawn: true };
}

// How the line's figures stand on the samples' axis, of each form of its
// value, `statistic` (`ax`, statistic.rs's `recorded_axis`), for "how this is
// read". Where `fromUnit` and `axisUnit` are given and differ, states the
// conversion onto the samples' axis. Of a geometric statistic, `g` says how
// its samples are drawn: 1 on a logarithmic axis, 2 in equal steps of dB.
export function readingOf(ax, statistic, fromUnit, axisUnit, g = 0) {
  const mapped =
    fromUnit && axisUnit && fromUnit !== axisUnit
      ? axisUnit === "°C"
        ? "Its figures in " + fromUnit + " are converted to this axis. "
        : "Its figures in " +
          fromUnit +
          " are converted to " +
          axisUnit +
          " on this axis. "
      : "";
  if (ax === "mean")
    return (
      "The line judges " +
      statistic +
      ", the samples' mean, so its estimate, bound and limit stand where they are on this axis. " +
      mapped
    );
  if (ax === "abs")
    return (
      "The line judges " +
      statistic +
      ", the mean's distance from 0: its bound stands on the mean's side of 0, and its limit either side of 0. " +
      mapped
    );
  if (ax === "spread")
    return (
      "The line judges " +
      statistic +
      ", a distance from the mean: the lines stand at the mean, and either side of it at the estimate, the bound and the limit. " +
      mapped
    );
  const steps =
    g === 2 ? "this axis, in equal steps of dB" : "this logarithmic axis";
  if (ax === "geometric_mean")
    return (
      "The line judges " +
      statistic +
      ", the samples' geometric mean, the mean of their logarithms, so its estimate, bound and limit stand where they are on " +
      steps +
      ". " +
      mapped
    );
  if (ax === "geometric_spread")
    return (
      "The line judges " +
      statistic +
      ", a factor, the samples' spread by ratio, the standard deviation of their logarithms: the lines stand at the geometric mean, and either side of it " +
      (g === 2 ? "less and plus" : "over and times") +
      " the estimate, the bound and the limit, on " +
      steps +
      ". "
    );
  if (ax === "unmapped")
    return fromUnit && axisUnit
      ? "No line stands for the line's figures: they are in " +
          fromUnit +
          ", which does not convert onto this axis in " +
          axisUnit +
          "; they are the figures beside. "
      : "No line stands for the line's figures: their unit does not map onto this axis; they are the figures beside. ";
  return (
    "No line stands for the line's figures: its value, " +
    statistic +
    ", is no bare mean, abs(mean), sigma or k * sigma of one sample's figure, so its estimate, bound and limit are of no point of this axis; they are the figures beside. "
  );
}

// A sampled line's samples at the chosen condition: for `worst(...)` lines
// whose report keeps members, the spread figure across every member above
// the histogram; and the active member's histogram with the mean, estimate,
// bound and limit where they stand on its axis (`sampleMarks`). Of a line
// of groups, `at` is the group's place, its cell and its name, in place of
// the condition `pick` (`groupSamples`).
export function samples(row, pick, found, at = null) {
  const cell = at ? at.cell : row.c.cells[pick];
  const where = at ? at.name : conditionName(row.test, pick);
  if (found.nt === MERGED_SAMPLES_NOTE)
    return [el("p", { class: "dim" }, found.nt)];

  const active = measured(cell)
    ? activeMemberOf(cell, R.member)
    : { members: null, judgedKey: null, chosen: null, isJudged: true };
  const hasSpread = !!(active.members && active.members.length);

  if (!hasSpread) {
    if (found.e) return [el("p", { class: "bad" }, found.e)];
    if (found.nt) return [el("p", { class: "dim" }, found.nt)];
    if (!found.v.length || !measured(cell))
      return [el("p", { class: "dim" }, "No samples.")];
  }

  const boundName = cell.conf ? sig(cell.conf * 100) + "% bound" : "bound";
  const spreadHelp = hasSpread
    ? "The upper plot shows every member's " +
      boundName +
      " and estimate against the limit; the judged member is ringed. Click a member or pick one in the table to see its samples below. "
    : "";

  // Resolve the active member's sample values, report figures and marks.
  let rawValues = found.v;
  let memberError = "";
  let memberNote = "";
  let activeFound = found;
  let activeCell = cell;
  let activeBoundText = isFiniteNum(cell.v)
    ? withUnit(cell.t, row.c.unit)
    : nonFiniteWord(cell.v);
  let activeEstText = cell.estt;

  if (active.isJudged) {
    // Use the packed float64 member value for the judged member's marks too
    // so they match the report and spread without cell.v's 6-digit rounding.
    if (active.chosen) {
      activeBoundText = formatValue(active.chosen.value, row.c.unit);
      activeEstText =
        active.chosen.estimate !== undefined
          ? formatValue(active.chosen.estimate, row.c.unit)
          : cell.estt;
      activeCell = {
        ...cell,
        v: active.chosen.value,
        est:
          active.chosen.estimate !== undefined
            ? active.chosen.estimate
            : cell.est,
      };
    }
    if (found.e) {
      rawValues = [];
      memberError = found.e;
    } else if (found.nt) {
      rawValues = [];
      memberNote = found.nt;
    } else if (!found.v.length) {
      rawValues = [];
      memberNote = "No samples.";
    }
  } else if (active.chosen) {
    const chosen = active.chosen;
    const extra = memberSampleData(found, chosen.key);
    activeBoundText = formatValue(chosen.value, row.c.unit);
    activeEstText =
      chosen.estimate !== undefined
        ? formatValue(chosen.estimate, row.c.unit)
        : undefined;
    if (!extra || !extra.values.length) {
      rawValues = [];
      if (extra && extra.error) memberError = extra.error;
      else if (extra && extra.note) memberNote = extra.note;
      else if (found.mb)
        memberNote =
          "Samples for " +
          memberTag(chosen.key) +
          " are not kept at this condition to stay within the page's size budget. Per-member samples are kept at the line's worst, nominal and axis-worst conditions; the judged member's samples are kept at every condition.";
      else if (found.e) memberError = found.e;
      else if (found.nt) memberNote = found.nt;
      else
        memberNote = "No samples are kept for " + memberTag(chosen.key) + ".";
    } else {
      rawValues = extra.values;
      const [mean] = momentsOf(rawValues, geometricOf(found));
      const hasMemberMarks =
        found.mm && Object.prototype.hasOwnProperty.call(found.mm, chosen.key);
      const mmPair = hasMemberMarks ? found.mm[chosen.key] : undefined;
      const ax =
        found.ax === "unmapped" ||
        (hasMemberMarks && mmPair === null && !found.mk)
          ? "unmapped"
          : found.ax;
      const mk = found.mk
        ? Array.isArray(mmPair)
          ? [mmPair[0], mmPair[1], found.mk[2], found.mk[3]]
          : hasMemberMarks
            ? [null, null, found.mk[2], found.mk[3]]
            : undefined
        : undefined;
      activeFound = {
        ...found,
        v: rawValues,
        m: mean,
        mt: withUnit(num(mean), found.u),
        ax,
        mk,
      };
      activeCell = {
        v: chosen.value,
        est: chosen.estimate,
        lo: cell.lo,
        hi: cell.hi,
        conf: cell.conf,
      };
    }
  }

  const activeKeyForText = active.chosen ? active.chosen.key : active.judgedKey;
  const memberSentence =
    !active.isJudged && active.chosen
      ? "Samples at " +
        memberTag(active.chosen.key) +
        (active.judgedKey !== null
          ? " (judged: " + memberTag(active.judgedKey) + ")"
          : "") +
        "."
      : cell.ev
        ? "Samples of " + cell.ev + "."
        : typeof cell.ek === "string"
          ? "Samples at " + memberTag(cell.ek) + "."
          : "";

  const memberBar = hasSpread
    ? el(
        "div",
        { class: "smember" },
        el("span", {}, memberSentence),
        !active.isJudged && active.judgedKey !== null
          ? el(
              "button",
              {
                type: "button",
                class: "smback",
                "data-member-reset": "1",
              },
              "Back to judged " + memberTag(active.judgedKey),
            )
          : null,
      )
    : null;

  if (!rawValues.length) {
    const spreadCaption = hasSpread
      ? {
          open: !!quiet().read,
          text:
            spreadHelp +
            (activeKeyForText !== null
              ? "At " + memberTag(activeKeyForText) + ", "
              : "") +
            boundName +
            " is " +
            activeBoundText +
            (activeEstText ? " (estimate " + activeEstText + ")" : "") +
            " against " +
            (limitOf(cell, row.c.unit) || "its limit") +
            " at " +
            where +
            ", " +
            STAGES[R.stage] +
            ".",
        }
      : null;
    return [
      hasSpread
        ? figure(
            spreadDescription(row, cell, active.members, active, spreadCaption),
          )
        : null,
      memberBar,
      memberError
        ? el("p", { class: "bad" }, memberError)
        : el("p", { class: "dim" }, memberNote || "No samples."),
    ].filter(Boolean);
  }

  // The samples in the unit that reads best for their range, by the
  // page's own prefixes: mV, not ±6000 µV; units that take no SI prefix
  // (dB, degrees, LSB, %, ppm, sq, 1) keep theirs.
  const [given, base] = unprefixed(found.u);
  const prefixable =
    base &&
    base !== "1" &&
    !/^(dB|°)|^(LSB|%|ppm|sq)(?:$|[^a-zA-Z])/.test(base);
  const markV = activeFound.mk ? activeFound.mk[0] : activeCell.v;
  const [rawLo, rawHi] = extent(rawValues);
  // A geometric spread's figures are factors, of no size on this axis.
  const onAxis =
    activeFound.ax &&
    activeFound.ax !== "unmapped" &&
    activeFound.ax !== "geometric_spread";
  let largest =
    Math.max(
      Math.abs(rawLo),
      Math.abs(rawHi),
      onAxis && isFiniteNum(markV) ? Math.abs(markV) : 0,
    ) * Math.pow(10, given);
  if (largest === 0 && onAxis) {
    const loLim = activeFound.mk ? activeFound.mk[2] : activeCell.lo;
    const hiLim = activeFound.mk ? activeFound.mk[3] : activeCell.hi;
    largest =
      Math.max(
        0,
        isFiniteNum(loLim) ? Math.abs(loLim) : 0,
        isFiniteNum(hiLim) ? Math.abs(hiLim) : 0,
      ) * Math.pow(10, given);
  }
  const [power, symbol] = prefixable ? prefixOf(largest) : [given, ""];
  const k = Math.pow(10, given - power);
  const u = prefixable ? symbol + base : found.u;
  const s = (x) => (x === null || x === undefined ? x : x * k);
  const v = rawValues.map(s);
  const { marks, spread } = sampleMarks(activeFound, activeCell, s);
  const rawSpan = rawHi - rawLo;
  const exact = rawHi === rawLo;
  const spanS = s(rawSpan);
  const [lo, hi] = extent(v);
  const meanS = s(activeFound.m);
  const markXs = marks.map((m) => m.x).filter(isFinite);
  const allXs = markXs.concat([lo, hi]);
  const axisSpan = Math.max(...allXs) - Math.min(...allXs);
  const sampleSpan = hi - lo;
  const width = sampleSpan === 0 ? 0 : binWidth(sampleSpan);
  // Draw one centered bar only when all samples are equal, cannot step across
  // bins in float64 (including when display-unit scaling rounds unequal samples
  // to one float64), or occupy too tiny a fraction of the axis given by the
  // marks and limit (< 0.5%, under ~2 px on a 400 px plot) to bin visibly.
  const unbinnable =
    exact ||
    sampleSpan === 0 ||
    !(lo + width > lo) ||
    (axisSpan > 0 && spanS < axisSpan * 0.005);

  const bars = [];
  let xd;
  let top;
  let unspreadNote = "";
  // A geometric statistic of linear samples draws them on a logarithmic
  // axis; one of samples in dB or levels in equal steps of dB, as any.
  const logAxis = geometricOf(activeFound) === 1;

  if (logAxis) {
    const drawn = logHistogram(v, markXs, meanS, u);
    bars.push(...drawn.bars);
    xd = drawn.xd;
    top = drawn.top;
    unspreadNote = drawn.note;
  } else if (unbinnable) {
    const refSpan = axisSpan > 0 ? axisSpan : Math.abs(meanS) * 0.2 || 1;
    const half = refSpan * 0.02;
    bars.push({
      x0: meanS - half,
      x1: meanS + half,
      n: v.length,
      tip: exact
        ? v.length +
          " of " +
          v.length +
          " samples at " +
          withUnit(num(meanS), u)
        : v.length +
          " of " +
          v.length +
          " samples within " +
          withUnit(num(spanS), u) +
          " of " +
          withUnit(num(meanS), u),
    });
    xd = padded(
      [meanS - refSpan * 0.5, meanS + refSpan * 0.5].concat(
        marks.map((m) => m.x),
      ),
      0.04,
    );
    top = v.length * 1.5;
    unspreadNote = exact
      ? "All " +
        v.length +
        " samples are equal (" +
        withUnit(num(meanS), u) +
        ")."
      : "All " +
        v.length +
        " samples lie within " +
        withUnit(num(spanS), u) +
        " of " +
        withUnit(num(meanS), u) +
        ".";
  } else {
    const start =
      Math.abs(lo) / width > 1e12 ? lo : Math.floor(lo / width) * width;
    const counts = [];
    for (const x of v) {
      const idx = Math.min(
        Math.floor((x - start) / width + 1e-9),
        Math.max(0, Math.ceil((hi - start) / width) - 1),
      );
      counts[idx] = (counts[idx] || 0) + 1;
    }
    counts.forEach((n, idx) => {
      if (!n) return;
      const a = start + idx * width;
      bars.push({
        x0: a,
        x1: a + width,
        n,
        tip:
          n +
          " of " +
          v.length +
          " samples from " +
          num(a) +
          " to " +
          withUnit(num(a + width), u),
      });
    });
    xd = padded(
      v.concat(
        marks.map((m) => m.x),
        [start, start + counts.length * width],
      ),
      0.04,
    );
    top = Math.max(...counts.filter(Boolean)) * 1.5;
  }

  const statistic = found.s;
  const argument = /\(([^()]+)\)/.exec(statistic);
  const histNotes = hasSpread
    ? unspreadNote
      ? [unspreadNote]
      : []
    : [memberSentence, unspreadNote].filter(Boolean);
  const histDesc = {
    ...(hasSpread ? { left: SPREAD_LEFT } : {}),
    panels: [
      {
        ...(hasSpread ? { height: 185 } : {}),
        x: {
          label: argument ? argument[1] : "a figure",
          unit: u,
          ...(logAxis ? { log: true } : {}),
          title: (argument ? argument[1] : "a figure") + " of one sample, " + u,
          domain: xd,
          ticks: { count: 8, style: "number" },
        },
        y: {
          label: "samples",
          title: "samples",
          domain: [0, top],
          ticks: { count: 5, style: "number" },
        },
        series: [{ kind: "bars", bars }],
        lines: marks.map((m) => ({
          axis: "x",
          at: m.x,
          role: ROLE[m.cls],
          label: m.label,
          left: m.left,
        })),
      },
    ],
    notes: histNotes,
    caption: {
      open: !!quiet().read,
      text:
        spreadHelp +
        (spread && activeEstText !== undefined
          ? statistic +
            " of these " +
            v.length +
            " samples is " +
            activeEstText +
            ". "
          : "The " +
            meanWord(activeFound) +
            " of these " +
            v.length +
            " samples is " +
            activeFound.mt +
            ". ") +
        (active.isJudged
          ? "The line is judged at "
          : "This member's bound is ") +
        activeBoundText +
        (active.isJudged && cell.conf
          ? ", its " + sig(cell.conf * 100) + "% bound,"
          : "") +
        " against " +
        (limitOf(cell, row.c.unit) || "its limit") +
        ". " +
        readingOf(
          activeFound.ax,
          statistic,
          activeFound.mk || activeFound.ax === "unmapped" ? row.c.unit : "",
          u,
          geometricOf(activeFound),
        ) +
        v.length +
        " Monte Carlo samples at " +
        where +
        ", " +
        STAGES[R.stage] +
        ".",
    },
  };
  if (!hasSpread) return [figure(histDesc)];
  return [
    figure(spreadDescription(row, cell, active.members, active)),
    memberBar,
    figure(histDesc),
  ];
}

// A line of groups' samples: each group's own, those that the run computed
// the group's statistic from (results_html.rs, `Samples.group`), in the
// groups' order, each under its name, its worst's said, and drawn as a
// condition's are (`samples`), its marks of its own cell.
export function groupSamples(row) {
  const view = row.c;
  const drawn = [];
  view.groups.forEach((group, i) => {
    const found = groupSamplesOf(row, i);
    if (!found) return;
    const name = group.name || "the whole test";
    drawn.push(
      el(
        "div",
        { class: "smember" },
        el("span", {}, (i === view.worstGroup ? "Worst, " : "") + name + "."),
      ),
      ...samples(row, i, found, { cell: group.cell, name }),
    );
  });
  return drawn.length ? drawn : [el("p", { class: "dim" }, "No samples.")];
}

// The samples' figures in short, following the active member when a
// `worst(...)` line carries members, with a keyboard-accessible select in
// the `member` row bound to the same selection state as clicking the spread.
export function sampleFigures(row, pick, found) {
  const cell = row.c.cells[pick];
  const line = (k, v) => el("tr", {}, el("th", {}, k), el("td", {}, v));
  const active = measured(cell)
    ? activeMemberOf(cell, R.member)
    : { members: null, judgedKey: null, chosen: null, isJudged: true };

  if (active.members && active.members.length) {
    const activeKey = active.chosen
      ? active.chosen.key
      : active.judgedKey !== null
        ? active.judgedKey
        : active.members[0].key;
    const options = [];
    if (
      active.judgedKey !== null &&
      !active.members.some((m) => m.key === active.judgedKey)
    ) {
      options.push({
        key: active.judgedKey,
        text: memberTag(active.judgedKey) + " (judged)",
      });
    }
    for (const m of active.members) {
      options.push({
        key: m.key,
        text:
          memberTag(m.key) + (m.key === active.judgedKey ? " (judged)" : ""),
      });
    }
    const selectEl = el(
      "select",
      {
        class: "smselect",
        "data-member-select": "1",
        "aria-label": "Member",
      },
      options.map((o) =>
        el(
          "option",
          { value: o.key, selected: o.key === activeKey ? "" : null },
          o.text,
        ),
      ),
    );
    selectEl.value = activeKey;

    let hasSamples = false;
    let sampleCountText = "unavailable";
    let meanText = "";
    let sigmaText = "";
    if (active.isJudged) {
      if (found && !found.e && !found.nt && found.v.length) {
        hasSamples = true;
        sampleCountText = String(found.v.length);
        meanText = found.mt;
        sigmaText = found.sdt;
      }
    } else if (active.chosen) {
      const extra = memberSampleData(found, active.chosen.key);
      if (extra && extra.values.length) {
        const [mean, sigma] = momentsOf(extra.values, geometricOf(found));
        const sigmaUnit = found.su || found.u;
        hasSamples = true;
        sampleCountText = String(extra.values.length);
        meanText = withUnit(num(mean), found.u);
        sigmaText = withUnit(num(sigma), sigmaUnit);
      } else if (extra && (extra.error || extra.note)) {
        sampleCountText = "unavailable";
      } else if (found && found.mb) {
        sampleCountText = "not kept";
      } else {
        sampleCountText = "unavailable";
      }
    }

    const boundText = active.chosen
      ? formatValue(active.chosen.value, row.c.unit)
      : isFiniteNum(cell.v)
        ? withUnit(cell.t, row.c.unit)
        : nonFiniteWord(cell.v);
    const hasEst = active.chosen
      ? active.chosen.estimate !== undefined
      : cell.est !== undefined;
    const estText = active.chosen
      ? active.chosen.estimate !== undefined
        ? formatValue(active.chosen.estimate, row.c.unit)
        : undefined
      : cell.estt;

    return el(
      "table",
      { class: "cgrid stat" },
      el("caption", {}, STAGES[R.stage]),
      el(
        "tbody",
        {},
        line("member", selectEl),
        line("samples", sampleCountText),
        hasSamples ? line(meanWord(found), meanText) : null,
        hasSamples ? line(sigmaWord(found), sigmaText) : null,
        hasEst ? line("estimate", estText) : null,
        line(cell.conf ? sig(cell.conf * 100) + "% bound" : "bound", boundText),
        line("limit", limitOf(cell, row.c.unit)),
      ),
    );
  }

  return el(
    "table",
    { class: "cgrid stat" },
    el("caption", {}, STAGES[R.stage]),
    el(
      "tbody",
      {},
      measured(cell) && typeof cell.ek === "string"
        ? line("member", memberTag(cell.ek))
        : null,
      line("samples", String(found.v.length)),
      line(meanWord(found), found.mt),
      line(sigmaWord(found), found.sdt),
      measured(cell) && cell.est !== undefined
        ? line("estimate", cell.estt)
        : null,
      measured(cell)
        ? line(
            cell.conf ? sig(cell.conf * 100) + "% bound" : "judged",
            withUnit(cell.t, row.c.unit),
          )
        : null,
      measured(cell) ? line("limit", limitOf(cell, row.c.unit)) : null,
    ),
  );
}
