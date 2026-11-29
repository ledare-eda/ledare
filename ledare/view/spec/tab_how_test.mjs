// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The How it is measured tab: a measurement's account and its roles.
// Of js/tab_how.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  button,
  cells,
  click,
  load,
  pane,
  row,
  shownOf,
  specView,
  unitView,
  viewOf,
} from "./testing.mjs";

test("how it is measured: the measurement's account and its roles on its picture", async () => {
  const dom = await load(specView("a", "response/gain", false));
  const root = viewOf(dom.window.document, "a");
  await click(dom, button(root, "tab", "how"));
  const detail = pane(root).querySelector(".rdetail");
  assert.ok(
    detail
      .querySelector(".slot[data-card] .mcard")
      .textContent.startsWith("probe on follower"),
  );
  assert.ok(
    detail.querySelector(".slot[data-pic] > .schematic-view svg.notes g.note"),
  );
  assert.ok(
    detail.textContent.includes(
      "Measured by gain, a probe on fixture follower.",
    ),
  );
  const placed = detail.querySelector(".slot > .schematic-view")._schematicView;
  // A line of the layout reads no simulation: its sentence alone.
  await click(dom, cells(row(root, "area/area"))[1]);
  // The view of the pane that it replaced, and its listeners, let go.
  assert.ok(placed.destroyed);
  const area = pane(root).querySelector(".rdetail");
  assert.equal(shownOf(area.querySelectorAll(".dbody")).length, 0);
  // Its value in the readout, its sentence on its hover.
  assert.ok(area.querySelector(".readout").textContent.includes("277 um^2"));
  assert.ok(
    area.querySelector(".readout").title.includes("its only condition"),
  );
});

// A picture's readings' caption, on calls as data.mjs gives them.
unitView();
const { readingsAt } = await import("./js/tab_how.mjs");

test("a picture's readings are of its own call: a pinned measurement's says its condition", () => {
  assert.equal(
    readingsAt({ at: "" }, "ss, 125 °C", "before layout"),
    "Voltages and currents at ss, 125 °C, before layout.",
  );
  assert.equal(
    readingsAt({ at: "tt, 27 °C" }, "ss, 125 °C", "after layout"),
    "Voltages and currents of its call at its own condition, tt, 27 °C, after layout, not the line's ss, 125 °C.",
  );
  // At the line's own condition there is nothing to tell apart.
  assert.equal(
    readingsAt({ at: "tt, 27 °C" }, "tt, 27 °C", "after layout"),
    "Voltages and currents at tt, 27 °C, after layout.",
  );
  // A measurement that sets part of its condition, its temperature: the
  // whole condition that its call ran at, as its own record holds it.
  assert.equal(
    readingsAt(
      { at: "125 °C", ran: "ss, 125 °C, 1.1x supply" },
      "ss, \u221240 °C, 1.1x supply",
      "after layout",
    ),
    "Voltages and currents of its call at its own condition, ss, 125 °C, 1.1x supply, after layout, not the line's ss, \u221240 °C, 1.1x supply.",
  );
  assert.equal(
    readingsAt(
      { at: "125 °C", ran: "ss, 125 °C" },
      "ss, 125 °C",
      "after layout",
    ),
    "Voltages and currents at ss, 125 °C, after layout.",
  );
});
