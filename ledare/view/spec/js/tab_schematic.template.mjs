// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The Schematic tab: the operating point on the block's schematic, the
// device table, each device's share of the noise, and the words of a
// device's saturation; of a line whose measures kept different operating
// points, which of them it shows. `opChoice`, `whoseText` and the
// margin's and share's words (`marginTag`, `marginWords`, `marginClass`,
// `shareText`) are exported for their tests.
//
// The template of js/tab_schematic.mjs, which the build writes of it
// (tab_units.rs): each string literal of `@unit:`, a word and `@`, as of
// `@unit:vgs@`, is the unit of the quantity that a capture's listing names
// so, `vgs` (`sim_capture::LISTED`,
// ledare/sim/capture.rs), which a look's devices.arrow states too, so that
// the tab and the look can't name a quantity's unit apart. A net's voltage
// is in a listed voltage's unit, `v`'s, and a source's current in a listed
// current's, `i`'s. The noise's volts are no listed quantity's, and stay
// written here.

import {
  childFormBadge,
  childFormBrief,
  childFormNote,
  childFormNotes,
  childFormOfPart,
  childFormTip,
  childrenInfo,
} from "./children.mjs";
import { STAGES, data } from "./context.mjs";
import {
  deviceAt,
  netKey,
  pointOf,
  pointsOf,
  sharesOf,
  solved,
  voltsAt,
} from "./data.mjs";
import { el } from "./dom.mjs";
import { extent } from "../../common/figure/js/plot.mjs";
import { capital, eng, num } from "../../common/js/format.mjs";
import {
  chosenRow,
  conditionName,
  instances,
  other,
  pickOf,
} from "./model.mjs";
import { R, memo, unwatched } from "./state.mjs";

// A MOSFET whose saturation margin, its vds less its vdsat as it
// conducts, is under this, in volts, is marked as near leaving
// saturation; under zero it has left it.
const NEAR_SATURATION = 0.05;
// What an operating point is, said where it matters (docs/simulations.md,
// "What every simulation keeps of its operating point").
export const POINT_NOTE =
  "The operating point is the DC solution with every source at its DC value at this condition: after a DC sweep it is at the swept source's DC value, not at a point of the sweep, and of a transient it is the start only where every source starts at its DC value.";

export const volts = (v) => (v === null ? "no value" : eng(v, "@unit:v@"));
export const amps = (a) => (a === null ? "no value" : eng(a, "@unit:i@"));
// A saturation margin in a tag: "+187 mV", or past it "42 mV past"; in
// words: "187 mV in saturation", "42 mV past saturation".
export const marginTag = (v) =>
  v >= 0 ? "+" + eng(v, "@unit:vds@") : eng(-v, "@unit:vds@") + " past";
export const marginWords = (v) =>
  v >= 0
    ? eng(v, "@unit:vds@") + " in saturation"
    : eng(-v, "@unit:vds@") + " past saturation";
export const shareText = (x) => num(Number((100 * x).toPrecision(3))) + "%";

// The class of a MOSFET's tag by its saturation margin: past it or
// near it, in the warning colour, as no failure of the spec is.
export const marginClass = (d) =>
  d && d.mos
    ? d.margin < 0
      ? " past"
      : d.margin < NEAR_SATURATION
        ? " near"
        : ""
    : "";

// The block's nets that `row`'s measurement reads: its roles' nets on
// its fixture that are the block's ports, and the nets inside the block
// that its probes name.
function readNets(row) {
  const found = new Set();
  for (const instance of instances(row)) {
    const m = data.measurements[instance];
    if (!m) continue;
    const ports = (data.fixtures[m.fixture] || {}).p || {};
    for (const [, binds, names, on] of m.roles)
      names.forEach((name, k) => {
        if (binds === "net")
          for (const port of ports[name] || []) found.add(port.toLowerCase());
        // A probe of a device's terminal or an instance's port reads the
        // net that it is on (`on`).
        else if (binds === "probe" && on && on[k])
          found.add(on[k].toLowerCase());
        else if (binds === "probe" && name.indexOf("/") > 0)
          found.add(name.split("/").slice(1).join(".").toLowerCase());
      });
  }
  return found;
}

// The block's view of `row`'s operating point at `pick`: each net's
// voltage, the read ones strong, and each MOSFET's current and margin,
// or in "noise" `mode` each device's share; a name that the snapshot
// lacks says so.
export function blockNotes(view, row, pick, point, mode) {
  const notes = [];
  const read = readNets(row);
  const parts = data.bp || {};
  const shares = mode === "noise" ? sharesOf(point) : null;
  const at = blockReader(view, point);
  for (const net of view.data.nets || []) {
    const strong = read.has(net.toLowerCase());
    if (mode === "noise" && !strong) continue;
    const reading = at.read(net);
    const v = voltsAt(point, reading.key);
    notes.push({
      net,
      text: v === null ? "not kept" : readText(reading, v),
      class: "value" + (strong ? " strong" : ""),
      mark: strong,
    });
  }
  const modules = (view && view.shared && view.shared.modules) || [];
  const viewInstances = (view && view.data && view.data.instances) || {};
  const seenParts = new Set();
  for (const part of view.data.parts || []) {
    seenParts.add(part);
    const kind = (parts[part] || [])[0];
    if (kind === "instance" || ownOf(viewInstances, part)) {
      const badge = childFormBadge(childFormOfPart(modules, [], part));
      if (badge) notes.push(childFormNote(view, modules, part, badge));
      continue;
    }
    if (shares) {
      const share = shares.devices.find((d) => d.part === part);
      if (share)
        notes.push({
          part,
          text: shareText(share.power / shares.total),
          class: "value",
        });
      continue;
    }
    const d = deviceAt(point, part);
    if (!d) {
      if (kind !== "capacitor")
        notes.push({ part, text: "not listed", class: "value" });
      continue;
    }
    if (d.mos)
      notes.push({
        part,
        text: amps(d.id) + " · " + marginTag(d.margin),
        class: "value" + marginClass(d),
      });
    else if (d.id !== null)
      notes.push({ part, text: amps(d.id), class: "value" });
  }
  if (childrenInfo().shown) {
    for (const note of childFormNotes(view, modules, [])) {
      if (!seenParts.has(note.part)) notes.push(note);
    }
  }
  return notes;
}

// What a value of `point` is of, which every label of it names: the
// condition that its call ran at, its measurement's own where it sets one
// (`ranAt`), else the line's at `pick`; the check, `stage`; and the call.
export function whereOf(row, pick, point, stage = R.stage) {
  return (
    (ranAt(point) || conditionName(row.test, pick)) +
    ", " +
    STAGES[stage] +
    (point && point.measure ? ", of the call of " + point.measure : "")
  );
}

// Whose a value stated in a hover text is, " at <condition>, <check>, of
// the call of <measure>" (`whereOf`): the one place that every hover text
// of a snapshot's value takes it from, so that none states one without it.
export function whoseOf(row, pick, point, stage = R.stage) {
  return " at " + whereOf(row, pick, point, stage);
}

// The reader of the block's own level (`insideOf` of no instance), of the
// levels that `view`'s host holds, where it holds them.
export function blockReader(view, point) {
  return insideOf(
    (view && view.shared && view.shared.modules) || [],
    [],
    point,
  );
}

// What hovering a net tells, of its reading `read` at `point`, `v` (null
// where the capture holds none), whose it is (`whoseOf`), and `owner`, the
// instance whose level is shown, or "the block": its value where it is the
// net's own; of a port, the net that it is on, named, and after layout,
// that the port's own node lies apart from it. Without its full stop.
function netSaid(name, read, v, provenance, owner) {
  if (v === null)
    return (
      name +
      ": the capture of this call holds no voltage of it" +
      (R.stage === "x"
        ? ", as the extraction names no node of it by the schematic's name"
        : "") +
      provenance
    );
  if (read.own) return name + ": " + volts(v) + provenance;
  if (R.stage !== "x")
    return (
      name +
      ": " +
      volts(v) +
      provenance +
      ", on the net " +
      read.name +
      " of " +
      read.of +
      ", one node with this port before layout"
    );
  return (
    name +
    ": the net " +
    read.name +
    " of " +
    read.of +
    ", which this port is on: " +
    volts(v) +
    provenance +
    ". After layout " +
    owner +
    "'s own node at this port lies apart from it, across the extraction's wiring, and the capture keeps no reading of it"
  );
}

// A net's values over the line's conditions, of the same measure's calls:
// a range where they are of more than one distinct condition, each call's
// as its snapshot records it (`ranAt`), so that a call pinned to its own
// condition has one value, not a range over the line's conditions. The
// ground has none: it is 0 V by definition, of a call that has no
// snapshot too, so its "range" would count calls that solved nothing.
function rangeOver(row, point, key) {
  if (key === "0") return "";
  const byCondition = new Map();
  (row.c ? row.c.cells : []).forEach((_, k) => {
    const p = pointOf(row, k, R.stage, point.measure);
    if (!solved(p)) return;
    const v = voltsAt(p, key);
    if (v !== null) byCondition.set(ranAt(p) || conditionName(row.test, k), v);
  });
  if (byCondition.size < 2) return "";
  const [lo, hi] = extent(byCondition.values());
  return (
    "; " +
    volts(lo) +
    " to " +
    volts(hi) +
    " over " +
    byCondition.size +
    " conditions"
  );
}

// What hovering `it`, a part or a net of the block, tells: every
// quantity of it at `pick`, whose it is, a net's range over the line's
// conditions, and its values in the other check, whose those are.
export function blockTip(it, row, pick, point, mode, view = null) {
  if (!it) return null;
  // Of the same measure's call, in the other check and at each condition.
  const theirs = other() ? pointOf(row, pick, other(), point.measure) : null;
  const provenance = whoseOf(row, pick, point);
  const at = blockReader(view, point);
  const parts = data.bp || {};
  if (it.kind === "net") {
    const read = at.read(it.name);
    const v = voltsAt(point, read.key);
    let text = netSaid(it.name, read, v, provenance, "the block");
    if (v !== null) text += rangeOver(row, point, read.key);
    if (solved(theirs) && voltsAt(theirs, read.key) !== null)
      text +=
        "; " +
        volts(voltsAt(theirs, read.key)) +
        whoseOf(row, pick, theirs, other());
    return text + ".";
  }
  const part = it.name;
  const kind = (parts[part] || [])[0];
  if (kind === "instance") {
    const modules = (view && view.shared && view.shared.modules) || [];
    const cf = childFormOfPart(modules, [], part);
    const formNote = cf ? " (" + childFormBrief(cf) + ")" : "";
    const ports = Object.entries((parts[part] || [])[2] || {}).map(
      ([port, net]) => {
        const read = at.read(net);
        const v = voltsAt(point, read.key);
        return (
          port +
          " " +
          (v === null
            ? "not kept"
            : read.own || R.stage !== "x"
              ? volts(v)
              : "on " + read.name + ", " + volts(v))
        );
      },
    );
    return (
      part +
      ", a block" +
      formNote +
      ": " +
      ports.join(", ") +
      provenance +
      ". Double-click it to open its schematic."
    );
  }
  if (mode === "noise") return shareSaid(part, part, point, provenance);
  const d = deviceAt(point, part);
  if (!d) return part + ": not in the listing" + provenance + ".";
  const their = solved(theirs) ? deviceAt(theirs, part) : null;
  return (
    deviceText(part, d) +
    provenance +
    "." +
    (their
      ? " " +
        capital(STAGES[other()]) +
        ": " +
        amps(their.id) +
        (their.mos ? ", " + marginWords(their.margin) : "") +
        whoseOf(row, pick, theirs, other()) +
        "."
      : "")
  );
}

// A device's share of `point`'s noise, `path` its name in the snapshot, in
// words, and whose it is; that it has none, where it has none.
function shareSaid(name, path, point, provenance) {
  const shares = sharesOf(point);
  const share = shares && shares.devices.find((d) => d.part === path);
  if (!share) return name + ": no share of the noise" + provenance + ".";
  return (
    name +
    ": " +
    shareText(share.power / shares.total) +
    " of the output noise power, " +
    eng(Math.sqrt(share.power), "V") +
    " rms" +
    (share.thermal || share.flicker
      ? "; thermal " +
        shareText(share.thermal / shares.total) +
        ", flicker " +
        shareText(share.flicker / shares.total)
      : "") +
    provenance +
    "."
  );
}

// What a level inside the block's instances shows of `point`: `inside`
// the instances entered from the block's own drawing, `modules` the levels
// that the page holds (the block's the first), each instance's ports' nets
// the parent's (schematic view's `shared_levels`). A net of the level is
// read (`read`) as the instance's own, `x<dut>.x1/mid`, which the capture
// keeps before layout and after it alike (op.rs, `nested_net`), or, of the
// instance's port, as the net that the port is on, up to the block's or
// the fixture's, which it names: before layout one node with the port,
// after it apart from the instance's own node at the port by the
// extraction's wiring, of which the capture keeps no reading. A device is
// the instance's, by its path, `X1/MN`. Null where the page holds no such
// instances.
export function insideOf(modules, inside, point) {
  let mod = modules[0];
  const frames = [];
  const titles = [mod ? mod.title : "the block"];
  for (const name of inside) {
    const instance = mod && mod.instances && ownOf(mod.instances, name);
    if (!instance) return null;
    frames.push(instance.pins || {});
    mod = modules[instance.module - 1];
    titles.push(mod ? mod.title : instance.title || "");
  }
  const fixture = data.fixtures[point.fixture] || {};
  const dut = "x" + (fixture.d || "dut").toLowerCase();
  const prefix = inside.join("/");
  return {
    // The reading of the level's net `net`: its snapshot's key, the net
    // and where it is whose reading it is, and whether that is the net
    // itself (`own`), not a parent's that its port is on.
    read(net) {
      let depth = frames.length;
      let name = net;
      while (depth > 0 && ownOf(frames[depth - 1], name) !== undefined) {
        name = frames[depth - 1][name];
        depth -= 1;
      }
      if (depth > 0)
        return {
          key:
            dut +
            "." +
            inside.slice(0, depth).join("/").toLowerCase() +
            "/" +
            name.toLowerCase(),
          name,
          of: inside[depth - 1] + " (" + titles[depth] + ")",
          own: depth === frames.length,
        };
      // The block's net, or the fixture's that the block's port is on.
      const outer = Object.keys(fixture.p || {}).find((n) =>
        (fixture.p[n] || []).some(
          (p) => p.toLowerCase() === name.toLowerCase(),
        ),
      );
      // A block's port is the fixture's net that it is on, read there,
      // at the block's own level too: the capture names it the fixture's.
      return {
        key: netKey(point.fixture, name),
        name: outer || name,
        of: outer ? point.fixture : titles[0],
        own: !outer && frames.length === 0,
      };
    },
    part: (name) => prefix + "/" + name,
    // The instance whose level is shown.
    instance: inside[inside.length - 1],
  };
}

// `Object.hasOwn`'s value, as a name may be an object's own property.
const ownOf = (object, key) =>
  object && Object.prototype.hasOwnProperty.call(object, key)
    ? object[key]
    : undefined;

// A net's tag of its reading `read` (`insideOf`), `v`: its value where it
// is the net's own, or before layout, where a port and the net that it is
// on are one node; after layout, a parent's net's reading, which names it,
// so that no one takes it for the voltage at the instance's own node.
export function readText(read, v) {
  return read.own || R.stage !== "x" ? volts(v) : read.name + ": " + volts(v);
}

// The annotations of a level inside the block's instances (`insideOf`):
// each net's voltage that the snapshot keeps, each device's current and
// margin (or in "noise" `mode` its share), and a form badge on any nested
// child instance carrying a recorded child form.
export function insideNotes(view, at, point, mode, inside = []) {
  const notes = [];
  const shares = mode === "noise" ? sharesOf(point) : null;
  for (const net of view.data.nets || []) {
    if (mode === "noise") break;
    const read = at.read(net);
    const v = voltsAt(point, read.key);
    if (v !== null)
      notes.push({ net, text: readText(read, v), class: "value" });
  }
  const modules = (view && view.shared && view.shared.modules) || [];
  const instances = view.data.instances || {};
  for (const part of view.data.parts || []) {
    if (ownOf(instances, part)) {
      const badge = childFormBadge(childFormOfPart(modules, inside, part));
      if (badge) notes.push({ part, ...badge });
      continue;
    }
    if (shares) {
      const share = shares.devices.find((d) => d.part === at.part(part));
      if (share)
        notes.push({
          part,
          text: shareText(share.power / shares.total),
          class: "value",
        });
      continue;
    }
    const d = deviceAt(point, at.part(part));
    if (d && d.mos)
      notes.push({
        part,
        text: amps(d.id) + " · " + marginTag(d.margin),
        class: "value" + marginClass(d),
      });
    else if (d && d.id !== null)
      notes.push({ part, text: amps(d.id), class: "value" });
  }
  return notes;
}

// What hovering `it` at a level inside the block's instances tells, and
// whose it is, `provenance` (`whoseOf`).
export function insideTip(
  it,
  at,
  point,
  mode,
  provenance,
  view = null,
  inside = [],
) {
  if (!it) return null;
  if (it.kind === "net") {
    const read = at.read(it.name);
    return (
      netSaid(
        it.name,
        read,
        voltsAt(point, read.key),
        provenance,
        at.instance,
      ) + "."
    );
  }
  const modules = (view && view.shared && view.shared.modules) || [];
  const cf = childFormOfPart(modules, inside, it.name);
  if (cf) return childFormTip(cf, it.name);
  if (mode === "noise")
    return shareSaid(it.name, at.part(it.name), point, provenance);
  const d = deviceAt(point, at.part(it.name));
  return d ? deviceText(it.name, d) + provenance + "." : null;
}

// A device's quantities in a sentence, without its full stop, which
// follows whose they are (`whoseOf`).
function deviceText(part, d) {
  if (!d.mos) return part + ": " + amps(d.id);
  return (
    part +
    ": id " +
    amps(d.id) +
    ", vgs " +
    volts(d.vgs) +
    ", vds " +
    volts(d.vds) +
    ", vdsat " +
    volts(d.vdsat) +
    ", vth " +
    volts(d.vth) +
    ", gm " +
    eng(d.gm, "@unit:gm@") +
    ", gds " +
    eng(d.gds, "@unit:gds@") +
    "; " +
    marginWords(d.margin) +
    (d.pieces > 1
      ? "; " +
        d.pieces +
        " fingers, of which the one of least margin is shown, their vds " +
        eng(d.spread, "@unit:vds@") +
        " apart"
      : "")
  );
}

// The Schematic tab of the chosen line: its switch, the device table,
// why it has no values, and what the drawing shows.
// Which call's operating point the tab shows of a line's calls at one
// condition, `points` (data.mjs, `pointsOf`): where they kept different
// snapshots, the one of the measure `chosen`, and an option of each
// snapshot by its first measure's name, `measures`; else, or where none is
// chosen, the first whose snapshot is a solve's, else the first.
export function opChoice(points, chosen) {
  const options = points.filter(
    (p, i) =>
      p.index >= 0 && points.findIndex((q) => q.index === p.index) === i,
  );
  const first = points.find((p) => solved(p)) || points[0] || null;
  const several = options.length > 1;
  const point = (several && options.find((p) => p.measure === chosen)) || first;
  return {
    point,
    measures: several
      ? options.map((p) => ({
          name: p.measure,
          on: !!point && p.index === point.index,
        }))
      : [],
  };
}

// The condition that `point`'s call ran at where its measurement sets one
// of its own: in full as the call's record holds it, else in the
// measurement's words; "" of a call at its test's condition.
export function ranAt(point) {
  if (!point || !point.at) return "";
  return point.ran || point.at;
}

// Whose operating point the tab shows: its call's measure, one of how
// many calls of the line at its condition, `condition`, where it has
// several (`calls`), and the condition that the call ran at where its
// measurement sets one of its own that isn't the line's.
export function whoseText(point, calls, condition) {
  if (!point) return "";
  const own = ranAt(point);
  return (
    "Of the call of " +
    point.measure +
    (calls > 1 ? ", one of " + calls + " calls" : "") +
    (own && own !== condition
      ? ", which runs at its own condition, " + own
      : "") +
    "."
  );
}

export function opModel(chosenDevice) {
  const dev = chosenDevice === undefined ? R.dev : chosenDevice;
  return memo(
    "op",
    [R.sel, R.cond, R.stage, R.ov, R.opm, dev].join("|"),
    () => {
      const row = chosenRow();
      const none = {
        noisy: false,
        mode: "v",
        why: "",
        solved: false,
        devices: [],
        detail: "",
        now: "",
        about: "",
        measures: [],
        whose: "",
      };
      if (!row || !row.c) return unwatched(none);
      const pick = pickOf(row);
      const points = pointsOf(row, pick, R.stage);
      const { point, measures } = opChoice(points, R.opm);
      const whose = whoseText(
        point,
        points.length,
        conditionName(row.test, pick),
      );
      const noisy = !!(point && sharesOf(point));
      const mode = noisy && R.ov !== "v" ? "noise" : "v";
      // The condition that the call shown ran at, its measurement's own
      // where it sets one, as its values are of it.
      const where =
        (ranAt(point) || conditionName(row.test, pick)) +
        ", " +
        STAGES[R.stage];
      if (!solved(point)) {
        const why = !point
          ? "This check kept no operating point of this line's calls."
          : point.snap && point.snap.e
            ? "No operating point at " +
              where +
              ": " +
              point.snap.e +
              " (the capture's solve failed; the analyses did not)."
            : "No operating point at " +
              where +
              ": " +
              (point.error || "its simulations kept none") +
              ".";
        return unwatched({ ...none, noisy, mode, why, measures, whose });
      }
      const shares = mode === "noise" ? sharesOf(point) : null;
      const devices = [];
      if (shares) {
        // The block's own devices: those inside its instances, by their
        // paths, count toward their instances' shares already.
        const ownShares = shares.devices.filter((d) => d.part.indexOf("/") < 0);
        const largest = Math.max(extent(ownShares.map((d) => d.power))[1], 0);
        const listed = ownShares.map((d) => [d.part, d.power]);
        if (R.stage === "x" && shares.rest > 0)
          listed.push([null, shares.rest]);
        for (const [part, power] of listed)
          devices.push({
            key: part || "rest",
            part,
            name: part || "wiring and other",
            bar: largest > 0 ? Math.round((60 * power) / largest) : 0,
            first: shareText(power / shares.total),
            second: eng(Math.sqrt(power), "V"),
            secondCls: "",
            secondTip: null,
          });
      } else {
        const parts = data.bp || {};
        for (const part of Object.keys(parts)) {
          const d = deviceAt(point, part);
          const cf =
            parts[part][0] === "instance"
              ? childFormOfPart([], [], part)
              : null;
          devices.push({
            key: part,
            part,
            name: part,
            bar: null,
            first:
              parts[part][0] === "instance"
                ? "block"
                : d && d.id !== null
                  ? amps(d.id)
                  : "—",
            second: cf ? cf.fm : d && d.mos ? marginTag(d.margin) : "",
            secondTip: cf
              ? childFormTip(cf, part)
              : d && d.mos
                ? marginWords(d.margin) + whoseOf(row, pick, point)
                : null,
            secondCls: marginClass(d).trim(),
          });
        }
      }
      const now = shares
        ? "Each device's share of the output noise power, " +
          eng(Math.sqrt(shares.total), "V") +
          " rms in all, at " +
          where +
          "."
        : "Voltages and currents at " +
          where +
          ". Dashed: within " +
          eng(NEAR_SATURATION, "@unit:vds@") +
          " of leaving saturation; amber: past saturation, as no failure of the spec is.";
      const about = [];
      if (shares)
        about.push(
          "The totals cover the noise analysis's whole band, which may be wider than the line's." +
            (R.stage === "x"
              ? " After layout, the rest is the extraction's wiring and what joins no device."
              : ""),
        );
      else
        about.push(
          'A MOSFET\'s tag is its current and by how much it is in saturation, vds less vdsat as it conducts ("+187 mV"), or past it ("42 mV past", in amber); the nets that the measurement reads are marked.',
        );
      if (
        Object.keys(data.bp || {}).some((part) => {
          const d = deviceAt(point, part);
          return d && d.pieces > 1;
        })
      )
        about.push(
          "Of a device of several fingers, its current is theirs summed and its voltages the finger's of least margin, as it conducts.",
        );
      const unjoined = point.op.u || [];
      if (unjoined.length && R.stage === "x")
        about.push(
          unjoined.length +
            " extracted devices are no schematic device's, as dummies, and are left out.",
        );
      about.push(POINT_NOTE);
      about.push(
        "Hover a net or a device for all of its values; click a device to mark it.",
      );
      return unwatched({
        noisy,
        mode,
        why: "",
        solved: true,
        row,
        pick,
        point,
        measures,
        whose,
        devices,
        detail: dev
          ? blockTip({ kind: "part", name: dev }, row, pick, point, mode) || ""
          : "",
        now,
        about: about.join(" "),
      });
    },
  );
}

// The rest of what a view of an operating point needs said, closed under
// a small disclosure.
export function aboutValues(sentences) {
  return el(
    "details",
    { class: "about" },
    el("summary", {}, "About these values"),
    el("p", {}, sentences.join(" ")),
  );
}
