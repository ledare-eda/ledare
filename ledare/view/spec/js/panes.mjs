// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// What the detail says of its line, and filling its tab's pane.

import { resize as resizeFigure } from "../../common/figure/js/figure.mjs";
import { STAGES, stages, win } from "./context.mjs";
import { samplesOf } from "./data.mjs";
import { finishFoldouts } from "./detail.mjs";
import { fillIn } from "./dom.mjs";
import { fillSlots, letGo } from "./embedded.mjs";
import {
  NO_READOUT,
  chosenRow,
  groupsText,
  leftToLayout,
  leftToLayoutWords,
  pickOf,
  readoutOf,
  remarks,
  repeatsOf,
  sentence,
  stageHasError,
  unsimulatedOf,
} from "./model.mjs";
import { R, memo } from "./state.mjs";
import { across } from "./tab_across.mjs";
import { curveTab } from "./tab_curve.mjs";
import { how } from "./tab_how.mjs";
import { groupSamples, samples } from "./tab_samples.mjs";
import { tabShown } from "./tabs.mjs";
import { wholeSoon } from "./whole_pixels.mjs";

// What the detail says of the chosen line: a note where it has no
// values, else its condition's sentence and the remarks beside it.
export function saidOf() {
  return memo("said", [R.sel, R.cond, R.stage].join("|"), () => {
    const row = chosenRow();
    const none = {
      note: "",
      readout: NO_READOUT,
      full: "",
      remarks: "",
      repeats: "",
    };
    if (!row) return none;
    if (!stages.length) {
      const note = unsimulatedOf(row);
      return note ? { ...none, note } : none;
    }
    const view = row.c;
    const erred = stageHasError(row, R.stage);
    // Why it has no values: its kind left unsimulated, or its test left
    // out before layout, as it needs the drawn layout.
    const why =
      (erred ? "" : unsimulatedOf(row)) ||
      (!erred && leftToLayout(row, R.stage) ? leftToLayoutWords().note : "");
    if (!view)
      return {
        ...none,
        note: why || "Not checked " + STAGES[R.stage] + ".",
      };
    if (view.status === "unchecked")
      return {
        ...none,
        note:
          why ||
          "The report holds no measurement of this line " +
            STAGES[R.stage] +
            ".",
      };
    const pick = pickOf(row);
    // A line of no condition: its readout's sentence alone; of a line of
    // groups of its test's conditions, beneath it what it reduces and each
    // group, a place of its own.
    if (!view.cells.length) {
      const readout = readoutOf(row, pick);
      return {
        ...none,
        readout,
        full: readout.value,
        repeats: view.groups ? groupsText(row) : "",
      };
    }
    const said = remarks(row, pick);
    return {
      note: "",
      readout: readoutOf(row, pick),
      full: sentence(row, pick).textContent,
      remarks: said ? said.textContent : "",
      repeats: [view.mixed, repeatsOf(row, pick, true)]
        .filter(Boolean)
        .join(" "),
    };
  });
}
function fitFigures(target) {
  for (const fig of target.querySelectorAll(".lv-figure")) resizeFigure(fig);
}

// Fit figures in `target` now if visible, and once Alpine unhides the pane
// (`x-show`, which toggles display in requestAnimationFrame) before paint.
function fitFiguresSoon(target) {
  fitFigures(target);
  if (R.$nextTick) {
    win.queueMicrotask(() => win.queueMicrotask(() => fitFigures(target)));
    R.$nextTick(() => fitFigures(target));
  }
  if (typeof win.requestAnimationFrame === "function")
    win.requestAnimationFrame(() => fitFigures(target));
}

// A tab's pane, made of the chosen line where the tab is shown; its old
// views let go.
const paneLines = new WeakMap();
export function fillPane(target, name) {
  const shown = tabShown() === name;
  const row = chosenRow();
  finishFoldouts(target);
  letGo(target);
  const line = shown && row ? row.key : null;
  // A figure host keeps its own caption state on redraw. A new line
  // needs a new host with that line's saved state.
  if (line !== paneLines.get(target)) fillIn(target);
  paneLines.set(target, line);
  if (line === null) return;
  const pick = pickOf(row);
  if (name === "curve") {
    fillIn(target, curveTab(row, pick));
    fitFiguresSoon(target);
  } else if (name === "across") {
    fillIn(target, across(row, pick));
    fitFiguresSoon(target);
  } else if (name === "samples") {
    fillIn(
      target,
      row.c.groups
        ? groupSamples(row)
        : samples(row, pick, samplesOf(row, pick)),
    );
    fitFiguresSoon(target);
  } else if (name === "how") {
    fillIn(target, how(row, stages.length ? pick : undefined));
    // Its fixture views placed once the pane is shown, as their notes
    // are placed by measuring: after the microtask in which Alpine shows
    // it (`x-show`), yet in the same task, before the views' own fitting
    // runs, as Alpine's `$nextTick`, a timer's, would race it.
    const made = target.firstChild;
    const place = () => {
      if (target.firstChild !== made) return;
      fillSlots(target);
      wholeSoon();
    };
    if (R.$nextTick) win.queueMicrotask(() => win.queueMicrotask(place));
    else place();
  }
}
