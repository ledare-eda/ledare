// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The How it is measured tab: each measurement's account and its
// fixture's picture, with the readings of its own call. `readingsAt` is
// exported for its tests.

import { STAGES, data } from "./context.mjs";
import { measureOf, pointOf, solved } from "./data.mjs";
import { el } from "./dom.mjs";
import { conditionName, instances } from "./model.mjs";
import { R } from "./state.mjs";
import { POINT_NOTE, aboutValues, ranAt } from "./tab_schematic.mjs";

// What a measurement's picture's readings are of: its call's condition,
// the line's `condition` unless the call ran at another, its measurement's
// own, which it then says in full as the call's record holds it
// (`point.ran`), else as the measurement sets it (`point.at`).
export function readingsAt(point, condition, stage) {
  const own = ranAt(point);
  return own && own !== condition
    ? "Voltages and currents of its call at its own condition, " +
        own +
        ", " +
        stage +
        ", not the line's " +
        condition +
        "."
    : "Voltages and currents at " + condition + ", " + stage + ".";
}

// How a row's line is measured: of each measurement, its account and
// its fixture's description at the left, its roles on its fixture's
// picture at the right, and under it the readings of its own call.
export function how(row, pick) {
  const box = el("div", { class: "hows" });
  let last = null;
  for (const instance of instances(row)) {
    const point =
      pick === undefined
        ? null
        : pointOf(row, pick, R.stage, measureOf(row, instance));
    const m = data.measurements[instance] || {};
    const fixture = data.fixtures[m.fixture] || {};
    box.appendChild(
      el(
        "div",
        { class: "howpair" },
        el(
          "div",
          { class: "howleft" },
          el(
            "h4",
            {},
            instance,
            m.type
              ? el(
                  "span",
                  { class: "dim" },
                  ", " + m.type + (m.fixture ? " on " + m.fixture : ""),
                )
              : null,
          ),
          el("div", { class: "slot", "data-card": instance }),
        ),
        el(
          "div",
          { class: "howright" },
          el("div", {
            class: "slot",
            "data-pic": instance,
            "data-op": pick === undefined ? null : String(pick),
            "data-oprow": row.key,
          }),
          fixture.doc
            ? el(
                "details",
                { class: "fdoc" },
                el("summary", {}, "Fixture " + m.fixture),
                el("p", {}, fixture.doc),
              )
            : null,
          solved(point)
            ? (last = el(
                "div",
                { class: "opnow" },
                el(
                  "div",
                  { class: "cap" },
                  readingsAt(
                    point,
                    conditionName(row.test, pick),
                    STAGES[R.stage],
                  ),
                ),
              ))
            : null,
        ),
      ),
    );
  }
  // Under the last picture's readings, the rest behind "About these
  // values".
  if (last)
    last.appendChild(
      aboutValues([
        "A source's current is what it delivers out of its positive terminal.",
        POINT_NOTE,
      ]),
    );
  return box;
}
