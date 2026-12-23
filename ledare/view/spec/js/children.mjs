// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// A spliced variant's child forms: top-row toggle tally, recursive box
// contents, and schematic-instance badges / hover text at any nesting depth.

import { data } from "./context.mjs";
import { el, fillIn } from "./dom.mjs";
import { R, memo, unwatched } from "./state.mjs";

const ownOf = (object, key) =>
  object && Object.prototype.hasOwnProperty.call(object, key)
    ? object[key]
    : undefined;

// The levels of `pex` that reduce the extracted wiring.
const REDUCTIONS = ["reduced", "aggressively_reduced", "capacitance_only"];

function fromLayout(form) {
  return form === "extracted" || REDUCTIONS.includes(form);
}

// Compact tally of direct children by form, growing with distinct forms
// rather than with the number of children (matching child_forms.rs::tally).
export function tallyOf(list) {
  let schematic = 0;
  let extracted = 0;
  const other = new Map();
  let unplaced = 0;
  for (const entry of list || []) {
    if (entry.up) {
      unplaced += 1;
      continue;
    }
    const form = entry.fm || "";
    if (form === "schematic") schematic += 1;
    else if (form === "extracted") extracted += 1;
    else if (form) other.set(form, (other.get(form) || 0) + 1);
  }
  const parts = [];
  if (schematic > 0) parts.push(schematic + " schematic");
  if (extracted > 0) parts.push(extracted + " extracted");
  for (const name of Array.from(other.keys()).sort()) {
    parts.push(other.get(name) + " " + name);
  }
  if (unplaced > 0) parts.push(unplaced + " unplaced");
  return parts.join(", ");
}

// First 12 characters of a GDS SHA-256 hex digest.
export function shortHash(digest) {
  return typeof digest === "string" ? digest.slice(0, 12) : "";
}

// A reduced model carries the LVS evidence of its source layout.
export function lvsDetail(entry) {
  const details = [];
  if (entry.cell) details.push("cell " + entry.cell);
  if (entry.gds) details.push("GDS " + shortHash(entry.gds));
  const status = REDUCTIONS.includes(entry.fm)
    ? "Source layout passes LVS"
    : "LVS passes";
  return details.length ? status + " (" + details.join(", ") + ")" : status;
}

// Detail words for an unplaced child field on the view's process.
export function unplacedDetail(pdk = data.pdk) {
  return pdk ? "not placed on " + pdk : "not placed on this process";
}

// The active check's child-forms summary for the top-row toggle and box.
export function childrenInfo(stage = R.stage) {
  return memo("children", String(stage || ""), () => {
    const cf = (data.results[stage] || {}).cf;
    if (!cf || !Array.isArray(cf.list) || !cf.list.length) {
      return unwatched({ shown: false, tally: "", unwired: "", list: [] });
    }
    return unwatched({
      shown: true,
      tally: cf.tally || tallyOf(cf.list),
      unwired: cf.unwired || "",
      list: cf.list,
    });
  });
}

function formLabel(entry) {
  return entry.req ? entry.fm + " (requested " + entry.req + ")" : entry.fm;
}

// Recursively builds the child-forms list DOM for the expandable Children box.
export function renderChildrenList(list, unwired, nested = false) {
  const ul = el("ul", { class: nested ? "clist nested" : "clist" });
  for (const entry of list || []) {
    const isUnplaced = Boolean(entry.up);
    const form = entry.fm || "";
    const row = el(
      "div",
      { class: "crow" },
      el("code", { class: "chip" }, entry.f || ""),
      isUnplaced
        ? el("span", { class: "cform unplaced" }, form || "unplaced")
        : form
          ? el("span", { class: "cform", "data-form": form }, formLabel(entry))
          : null,
      entry.t ? el("span", { class: "ctarget" }, entry.t) : null,
      isUnplaced
        ? el("span", { class: "cmeta" }, unplacedDetail())
        : fromLayout(form)
          ? el(
              "span",
              {
                class: "cmeta",
                "data-tip":
                  entry.gds && entry.gds.length > 12
                    ? "GDS SHA-256: " + entry.gds
                    : null,
              },
              lvsDetail(entry),
            )
          : null,
    );
    const item = el("li", { class: "citem" }, row);
    if (!isUnplaced && Array.isArray(entry.ch) && entry.ch.length) {
      for (const node of renderChildrenList(entry.ch, entry.uw || "", true)) {
        item.appendChild(node);
      }
    }
    ul.appendChild(item);
  }
  if (nested && unwired) {
    ul.appendChild(el("li", { class: "cunwired-item" }, unwired));
  }
  const nodes = [ul];
  if (!nested && unwired) {
    nodes.push(el("p", { class: "cunwired dim" }, unwired));
  }
  return nodes;
}

// Fills `.children-box` with the active check's child-forms tree.
export function fillChildrenBox(target) {
  const info = childrenInfo();
  if (!info.shown) {
    fillIn(target);
    return;
  }
  fillIn(target, ...renderChildrenList(info.list, info.unwired, false));
}

// Resolves `{ forms, level }` for the level reached by walking `inside`
// (instance names entered from the block's own drawing), supporting arbitrary
// nesting when schematic children carry their own `child_forms`.
export function childFormLevel(modules, inside = [], stage = R.stage) {
  const cf = (data.results[stage] || {}).cf;
  if (!cf || !Array.isArray(cf.list) || !cf.list.length) return null;
  const bcf = data.bcf || {};
  let forms = cf.list;
  let level = 0;
  for (const name of inside) {
    const field = ownOf(bcf[String(level)], name);
    if (!field) return null;
    const entry = forms.find((c) => c.f === field);
    if (!entry || entry.up || !Array.isArray(entry.ch) || !entry.ch.length) {
      return null;
    }
    forms = entry.ch;
    const mod = modules && modules[level];
    const inst = mod && mod.instances && ownOf(mod.instances, name);
    if (!inst || !inst.module) return null;
    level = inst.module - 1;
  }
  return { forms, level };
}

// Returns the placed ChildForm entry for schematic instance `part` at
// `(modules, inside)`, or null if none applies.
export function childFormOfPart(modules, inside, part, stage = R.stage) {
  const at = childFormLevel(modules, inside, stage);
  if (!at) return null;
  const bcf = data.bcf || {};
  const field = ownOf(bcf[String(at.level)], part);
  if (!field) return null;
  const entry = at.forms.find((c) => c.f === field);
  return entry && !entry.up ? entry : null;
}

// Schematic-annotation badge for a placed child form: uses contrast-tested
// value classes (`value strong` for all layout forms, `value` for schematic).
export function childFormBadge(entry) {
  if (!entry || entry.up || !entry.fm) return null;
  return {
    text: entry.req ? entry.fm + "*" : entry.fm,
    class: fromLayout(entry.fm) ? "value strong" : "value",
  };
}

// Compact parenthetical summary for an instance's hover tip.
export function childFormBrief(entry) {
  const parts = [];
  if (entry.f) parts.push(entry.f);
  if (entry.fm) parts.push(formLabel(entry));
  if (entry.t) parts.push(entry.t);
  if (fromLayout(entry.fm)) parts.push(lvsDetail(entry));
  return parts.join(", ");
}

// Standalone hover text for a child instance with a recorded form.
export function childFormTip(entry, part) {
  if (!entry) return null;
  return (
    part +
    ", a block (" +
    childFormBrief(entry) +
    "). Double-click it to open its schematic."
  );
}

// Shared level record backing a root `level_fragment` view (whose `view.data`
// keeps empty default `parts`/`anchors` while `view.shared.modules` holds the
// drawn level's parts and anchors).
function sharedLevelOf(view, modules) {
  if (!view || (view.level && view.level.moduleIndex !== 0)) return null;
  const level = view.data && view.data.level;
  if (typeof level !== "number" || level < 1) return null;
  return (modules && modules[level - 1]) || null;
}

// Builds one schematic-annotation note for a child instance `part` with `badge`,
// supplying anchor coordinates from the shared level when `view.data.anchors`
// omits them (a root `level_fragment` view).
export function childFormNote(view, modules, part, badge) {
  const note = { part, ...badge };
  const anchors = view && view.data && view.data.anchors;
  if (!ownOf(anchors, "part:" + part)) {
    const mod = sharedLevelOf(view, modules);
    const point = ownOf(mod && mod.anchors, "part:" + part);
    if (Array.isArray(point)) note.point = point;
  }
  return note;
}

// Child-form badge annotations for every placed child instance in `view` at
// `(modules, inside)` (also used when no operating point was solved).
export function childFormNotes(view, modules, inside = []) {
  const notes = [];
  const mod = sharedLevelOf(view, modules);
  const parts =
    (view && view.data && view.data.parts && view.data.parts.length
      ? view.data.parts
      : mod && mod.parts) || [];
  for (const part of parts) {
    const badge = childFormBadge(childFormOfPart(modules, inside, part));
    if (badge) notes.push(childFormNote(view, modules, part, badge));
  }
  return notes;
}
