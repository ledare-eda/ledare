// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Which tabs a line's detail has, and which one shows.

import { data, layoutView, stages } from "./context.mjs";
import { hasCurves, hasGroupSamples, pointOf, samplesOf } from "./data.mjs";
import { chosenRow, instances, other, pickOf } from "./model.mjs";
import { R, memo, unwatched } from "./state.mjs";

// The chosen line's tabs, and the one that it shows where none is
// chosen: its curve, its samples or its first.
export function tabsOf() {
  return memo("tabs", [R.sel, R.cond, R.stage].join("|"), () => {
    const row = chosenRow();
    const options = [];
    if (!row) return unwatched({ options, first: null });
    if (!stages.length) {
      if (instances(row).length) options.push(["how", "How it is measured"]);
      if (row.spec && row.spec.rl && layoutView)
        options.push(["layout", "Layout"]);
      return unwatched({
        options,
        first: options.length ? options[0][0] : null,
      });
    }
    const view = row.c;
    if (!view || view.status === "unchecked")
      return unwatched({ options, first: null });
    const pick = pickOf(row);
    const curves = hasCurves(row);
    // Of a line of groups, its groups' samples, each group's own.
    const found = view.groups ? hasGroupSamples(row) : samplesOf(row, pick);
    if (curves) options.push(["curve", "Curve"]);
    if (view.cells.length > 1 && !view.mixed)
      options.push(["across", "Across conditions"]);
    if (found) options.push(["samples", "Samples"]);
    if (
      data.bv &&
      (pointOf(row, pick, R.stage) || (other() && pointOf(row, pick, other())))
    )
      options.push(["schem", "Schematic"]);
    if (instances(row).length) options.push(["how", "How it is measured"]);
    if (row.spec && row.spec.rl && layoutView)
      options.push(["layout", "Layout"]);
    return unwatched({
      options,
      first: curves
        ? "curve"
        : found
          ? "samples"
          : options.length
            ? options[0][0]
            : null,
    });
  });
}
export function tabShown() {
  const { options, first } = tabsOf();
  return options.some((o) => o[0] === R.tab) ? R.tab : first || null;
}
