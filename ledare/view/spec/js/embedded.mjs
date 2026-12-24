// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The glue to the embedded views: copies of the fixtures' and the block's
// schematic views placed in the detail, the annotations handed to them,
// and the measurements' accounts.
//
// A fixture's block under test opens the block's own drawing, and the
// block's drawing its children's (schematic views' levels, which the page
// holds once). Where each drawing was left, the instances entered from its
// root, is kept per line and drawing (`paths`), as the detail keeps a
// line's other state, so that a copy placed anew, at another condition or
// after another tab, shows the level that the last one showed; and its
// annotations and hover text are of the level shown.

import { childFormNotes, childFormOfPart, childFormTip } from "./children.mjs";
import { cards, data, placer, win } from "./context.mjs";
import { deliveredBy, measureOf, pointOf, solved, voltsAt } from "./data.mjs";
import { fillIn } from "./dom.mjs";
import { model } from "./model.mjs";
import { selected, showNamed } from "./selectors.mjs";
import { R, quiet } from "./state.mjs";
import {
  amps,
  blockNotes,
  blockTip,
  insideNotes,
  insideOf,
  insideTip,
  opModel,
  whoseOf,
  volts,
} from "./tab_schematic.mjs";
import { tabShown } from "./tabs.mjs";

// Where each line's drawings were left: the instances entered from the
// root of each, by the line and the drawing, `<line>|block` or
// `<line>|how|<measurement>`.
const paths = new Map();

// A placed view's level kept as `key`'s, and shown again where it was
// left; `show(path)` called at each change of level, and once now, to put
// its annotations and hover text on the level shown.
function follow(view, key, show) {
  view.onLevel = ({ path }) => {
    if (key) paths.set(key, path.slice());
    show(path);
    // The page's hover text taken anew, which a mouse event alone takes:
    // the level left took its own away, and the block that the reader
    // opened no longer stands under the pointer.
    view.root.dispatchEvent(
      new win.MouseEvent("mousemove", { bubbles: true, composed: true }),
    );
  };
  const kept = key ? paths.get(key) : null;
  // As far as the kept path still opens; where it opens nothing (its
  // first instance no longer there), the root with its own annotations,
  // and the stale path dropped.
  const opened = kept && kept.length && view.openPath ? view.openPath(kept) : 0;
  if (opened === 0) {
    if (key) paths.delete(key);
    show([]);
  }
}

// The hover text of `slot`'s view: `text`, or none.
function tipOf(slot, text) {
  const host = slot.firstElementChild;
  if (!host) return;
  if (text) host.setAttribute("data-tip", text);
  else host.removeAttribute("data-tip");
}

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
  const pick = row ? Number(slot.dataset.op) : null;
  // The measurement's own call's, never another measure's of the line.
  const point = row
    ? pointOf(row, pick, R.stage, measureOf(row, measurement))
    : null;
  const key =
    slot.dataset.oprow !== undefined
      ? slot.dataset.oprow + "|how|" + name
      : null;
  // At the fixture's own level, its roles, values and readings; inside its
  // block under test, what the measurement's own call shows there.
  follow(view, key, (path) => {
    if (!measurement) return;
    const inside =
      path.length > 0
        ? insideBlock(view, path.slice(1), row, pick, point, "v")
        : null;
    view.annotate(
      inside ? inside.notes : fixtureNotes(view, measurement, point),
    );
    view.onPoint = (it) =>
      tipOf(
        slot,
        inside ? inside.tip(it) : fixtureTip(it, measurement, point, row, pick),
      );
  });
  if (selected && view.follow) view.follow(selected);
}

// What a view shows at a level of the block: `inside` the instances
// entered below the block's own drawing, `row`'s call's operating point
// `point` at `pick` in `mode`, "v" or "noise": of the block's own drawing,
// its nets' voltages and its devices' values, as the Schematic tab shows
// them; inside its instances, the instance's own (`insideOf`). Its
// annotations and its hover text.
function insideBlock(view, inside, row, pick, point, mode) {
  const none = { notes: [], tip: () => null };
  const modules = (view.shared && view.shared.modules) || [];
  if (!row || !solved(point)) {
    const notes = childFormNotes(view, modules, inside);
    if (!notes.length) return none;
    return {
      notes,
      tip: (it) =>
        it && it.kind === "part"
          ? childFormTip(childFormOfPart(modules, inside, it.name), it.name)
          : null,
    };
  }
  if (inside.length === 0)
    return {
      notes: blockNotes(view, row, pick, point, mode),
      tip: (it) => (it ? blockTip(it, row, pick, point, mode, view) : null),
    };
  // Inside an instance: that instance's own values, by its path.
  const at = insideOf(modules, inside, point);
  if (!at) return none;
  // Every label names the condition, the check and the call that the value
  // is of, as the snapshot that it came from records them (`whoseOf`).
  const provenance = whoseOf(row, pick, point);
  return {
    notes: insideNotes(view, at, point, mode, inside),
    tip: (it) => insideTip(it, at, point, mode, provenance, view, inside),
  };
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
// voltage between its terminals there; its value's expression on hover.
function elementShown(element, point) {
  const [, kind, shown, , varies, terminals] = element;
  if (!varies || kind !== "vsource" || !solved(point)) return shown;
  const net = (terminal) => (terminals.find((t) => t[0] === terminal) || [])[1];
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
        add({ part: bound.split("/")[0] }, field + ": " + bound, true, false);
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
// and their expressions; at `point`, `row`'s call's at `pick`, a net's
// voltage and a source's current, each whose it is (`whoseOf`).
function fixtureTip(it, name, point, row, pick) {
  if (!it) return null;
  const f = data.fixtures[(data.measurements[name] || {}).fixture] || {};
  const provenance = row && solved(point) ? whoseOf(row, pick, point) : "";
  if (it.kind === "net") {
    if (!solved(point)) return null;
    const v = it.name === f.g ? 0 : voltsAt(point, it.name.toLowerCase());
    return it.name + ": " + volts(v) + provenance + ".";
  }
  const said = [];
  const element = (f.el || []).find((e) => e[0] === it.name);
  if (element && element[2]) {
    // A value that varies with the condition, the snapshot's, says whose.
    const varies = element[4] && element[1] === "vsource" && solved(point);
    said.push(
      it.name +
        ": " +
        elementShown(element, point) +
        (varies ? provenance : "") +
        " (" +
        element[3] +
        ").",
    );
  }
  const a = solved(point) ? deliveredBy(point, it.name) : null;
  if (a !== null)
    said.push(
      it.name +
        " delivers " +
        amps(a) +
        " out of its positive terminal" +
        provenance +
        ".",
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
  // At its root, a device chosen in it is the device table's; inside an
  // instance, the table marks the instance entered.
  view.onSelect = (sel) => {
    if (view.path && view.path().length) return;
    R.dev = sel && sel.kind === "part" ? sel.name : null;
  };
  const dev = quiet().dev;
  if (dev && view.choose) view.choose({ kind: "part", name: dev });
  follow(view, row.key + "|block", (path) => {
    if (path.length) R.dev = path[0];
    const inside = insideBlock(view, path, row, pick, point, mode);
    view.annotate(inside.notes);
    view.onPoint = (it) => tipOf(slot, inside.tip(it));
  });
}
