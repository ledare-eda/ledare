// The glue to the embedded views: copies of the fixtures' and the block's
// schematic views placed in the detail, the annotations handed to them,
// and the measurements' accounts.

import { cards, data, placer } from "./context.mjs";
import { deliveredBy, measureOf, pointOf, solved, voltsAt } from "./data.mjs";
import { fillIn } from "./dom.mjs";
import { model } from "./model.mjs";
import { selected, showNamed } from "./selectors.mjs";
import { R, quiet } from "./state.mjs";
import {
  amps,
  blockNotes,
  blockTip,
  opModel,
  volts,
} from "./tab_schematic.mjs";
import { tabShown } from "./tabs.mjs";

// A copy of the view of the fixture that a slot names, `fixture:<name>`,
// or of a measurement's fixture with its roles, placed in `slot`.
let copies = 0;
function placeView(slot) {
  const name = slot.dataset.pic;
  const measurement = data.measurements[name] ? name : null;
  const fixture = measurement
    ? data.measurements[name].fixture
    : name.indexOf("fixture:") === 0
      ? name.slice("fixture:".length)
      : null;
  const id = fixture && (data.fixtures[fixture] || {}).v;
  if (!id || !placer) return;
  copies += 1;
  const view = placer.place(id, id + "-" + copies, slot);
  if (!view) return;
  slot.dataset.fixture = fixture;
  slot._view = view;
  const row =
    measurement && slot.dataset.op !== undefined
      ? model().find((r) => r.key === slot.dataset.oprow)
      : null;
  // The measurement's own call's, never another measure's of the line.
  const point = row
    ? pointOf(
        row,
        Number(slot.dataset.op),
        R.stage,
        measureOf(row, measurement),
      )
    : null;
  if (measurement) view.annotate(fixtureNotes(view, measurement, point));
  if (measurement) {
    const host = slot.firstElementChild;
    view.onPoint = (it) => {
      const text = fixtureTip(it, measurement, point);
      if (!host) return;
      if (text) host.setAttribute("data-tip", text);
      else host.removeAttribute("data-tip");
    };
  }
  if (selected && view.follow) view.follow(selected);
}

// The measurements' accounts and their fixtures' views of `container`.
export function fillSlots(container) {
  for (const slot of container.querySelectorAll(".slot[data-card]")) {
    const card =
      cards &&
      Array.from(cards.content.children).find(
        (c) => c.dataset.card === slot.dataset.card,
      );
    if (card) slot.appendChild(card.cloneNode(true));
  }
  for (const slot of container.querySelectorAll(".slot[data-pic]")) {
    placeView(slot);
  }
  showNamed(container);
}

// A fixture's element's values as its tag shows them at `point`: its
// values, of a voltage source's DC that varies with the condition the
// voltage between its pins there; its value's expression on hover.
function elementShown(element, point) {
  const [, kind, shown, , varies, pins] = element;
  if (!varies || kind !== "vsource" || !solved(point)) return shown;
  const net = (pin) => (pins.find((p) => p[0] === pin) || [])[1];
  const f = (data.fixtures[point.fixture] || {}).g;
  const at = (n) =>
    n === undefined ? null : n === f ? 0 : voltsAt(point, n.toLowerCase());
  const p = at(net("p"));
  const n = at(net("n"));
  if (p === null || n === null) return shown;
  const rest = shown.split(", ").slice(1);
  return [volts(p - n)].concat(rest).join(", ");
}

// A measurement's fixture's view: one tag of each element and net that
// something is known of, which holds all of it: the role that binds it,
// the element's values, and at `point` a net's voltage and a voltage
// source's current as it delivers it; what the measurement reads strong.
function fixtureNotes(view, name, point) {
  const m = data.measurements[name];
  const f = data.fixtures[m.fixture] || {};
  const tags = new Map();
  const add = (at, text, strong, mark) => {
    const key = at.part !== undefined ? "part:" + at.part : "net:" + at.net;
    if (!tags.has(key))
      tags.set(key, { at, texts: [], strong: false, mark: false });
    const tag = tags.get(key);
    if (text) tag.texts.push(text);
    tag.strong = tag.strong || strong;
    tag.mark = tag.mark || mark;
  };
  for (const [field, binds, names] of m.roles)
    for (const bound of names) {
      if (binds === "source") add({ part: bound }, field, true, true);
      else if (binds === "probe")
        add({ part: bound.split(".")[0] }, field + ": " + bound, true, false);
      else add({ net: bound }, field, true, true);
    }
  for (const element of f.el || []) {
    if (element[1] === "dut" || !element[2]) continue;
    add({ part: element[0] }, elementShown(element, point), false, false);
  }
  if (solved(point)) {
    for (const net of view.data.nets || []) {
      const v = net === f.g ? 0 : voltsAt(point, net.toLowerCase());
      if (v !== null) add({ net }, volts(v), false, false);
    }
    for (const part of view.data.parts || []) {
      const a = deliveredBy(point, part);
      if (a !== null) add({ part }, amps(a), false, false);
    }
  }
  return Array.from(tags.values())
    .filter((t) => t.texts.length)
    .map((t) => ({
      ...t.at,
      text: t.texts.join(" · "),
      class: "value" + (t.strong ? " strong" : ""),
      mark: t.mark,
    }));
}

// What hovering a fixture's net or part tells: of an element, its values
// and their expressions; at `point`, a net's voltage and a source's
// current.
function fixtureTip(it, name, point) {
  if (!it) return null;
  const f = data.fixtures[(data.measurements[name] || {}).fixture] || {};
  if (it.kind === "net") {
    if (!solved(point)) return null;
    const v = it.name === f.g ? 0 : voltsAt(point, it.name.toLowerCase());
    return it.name + ": " + volts(v) + ".";
  }
  const said = [];
  const element = (f.el || []).find((e) => e[0] === it.name);
  if (element && element[2])
    said.push(
      it.name + ": " + elementShown(element, point) + " (" + element[3] + ").",
    );
  const a = solved(point) ? deliveredBy(point, it.name) : null;
  if (a !== null)
    said.push(
      it.name + " delivers " + amps(a) + " out of its positive terminal.",
    );
  return said.length ? said.join(" ") : null;
}

// The views that an element holds let go: the fixtures' and the block's.
export function letGo(target) {
  for (const old of target.querySelectorAll(".schematic-view"))
    if (old._schematicView) old._schematicView.destroy();
}

// The block's view of the Schematic tab, placed where the tab shows the
// chosen line's operating point, with its notes, hover text and device
// marking; which the tab's device table chooses in. It reads the chosen
// device unwatched, so that choosing one places no view anew.
export let blockView = null;
export function placeBlock(slot) {
  const shown = tabShown() === "schem";
  const op = shown ? opModel(quiet().dev) : null;
  letGo(slot);
  fillIn(slot);
  blockView = null;
  if (!op || !op.solved || !placer || !data.bv) return;
  const { row, pick, point, mode } = op;
  copies += 1;
  const view = placer.place(data.bv, data.bv + "-" + copies, slot);
  if (!view) return;
  slot._view = view;
  blockView = view;
  const host = slot.firstElementChild;
  view.annotate(blockNotes(view, row, pick, point, mode));
  view.onPoint = (it) => {
    const text = it && blockTip(it, row, pick, point, mode);
    if (host) {
      if (text) host.setAttribute("data-tip", text);
      else host.removeAttribute("data-tip");
    }
  };
  view.onSelect = (sel) => {
    R.dev = sel && sel.kind === "part" ? sel.name : null;
  };
  const dev = quiet().dev;
  if (dev && view.choose) view.choose({ kind: "part", name: dev });
}
