// The Schematic tab: the operating point on the block's schematic, the
// device table, each device's share of the noise, and the words of a
// device's saturation; of a line whose measures kept different operating
// points, which of them it shows. `opChoice`, `whoseText` and the
// margin's and share's words (`marginTag`, `marginWords`, `marginClass`,
// `shareText`) are exported for their tests.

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

export const volts = (v) => (v === null ? "no value" : eng(v, "V"));
export const amps = (a) => (a === null ? "no value" : eng(a, "A"));
// A saturation margin in a tag: "+187 mV", or past it "42 mV past"; in
// words: "187 mV in saturation", "42 mV past saturation".
export const marginTag = (v) =>
  v >= 0 ? "+" + eng(v, "V") : eng(-v, "V") + " past";
export const marginWords = (v) =>
  v >= 0 ? eng(v, "V") + " in saturation" : eng(-v, "V") + " past saturation";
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
    for (const [, binds, names] of m.roles)
      for (const name of names) {
        if (binds === "net")
          for (const port of ports[name] || []) found.add(port.toLowerCase());
        else if (binds === "probe" && name.indexOf(".") > 0)
          found.add(name.split(".").slice(1).join(".").toLowerCase());
      }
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
  for (const net of view.data.nets || []) {
    const strong = read.has(net.toLowerCase());
    if (mode === "noise" && !strong) continue;
    const v = voltsAt(point, netKey(point.fixture, net));
    notes.push({
      net,
      text: v === null ? "not kept" : volts(v),
      class: "value" + (strong ? " strong" : ""),
      mark: strong,
    });
  }
  for (const part of view.data.parts || []) {
    const kind = (parts[part] || [])[0];
    if (kind === "instance") continue;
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
  return notes;
}

// What hovering `it`, a part or a net of the block, tells: every
// quantity of it at `pick`, a net's range over the line's conditions,
// and its values in the other check.
export function blockTip(it, row, pick, point, mode) {
  if (!it) return null;
  // Of the same measure's call, in the other check and at each condition.
  const theirs = other() ? pointOf(row, pick, other(), point.measure) : null;
  const where = conditionName(row.test, pick);
  const parts = data.bp || {};
  if (it.kind === "net") {
    const key = netKey(point.fixture, it.name);
    const v = voltsAt(point, key);
    const all = (row.c ? row.c.cells : [])
      .map((_, k) => voltsAt(pointOf(row, k, R.stage, point.measure), key))
      .filter((x) => x !== null);
    let text =
      it.name + ": " + volts(v) + " at " + where + ", " + STAGES[R.stage];
    if (all.length > 1)
      text +=
        "; " +
        volts(Math.min(...all)) +
        " to " +
        volts(Math.max(...all)) +
        " over " +
        all.length +
        " conditions";
    if (solved(theirs))
      text += "; " + STAGES[other()] + " " + volts(voltsAt(theirs, key));
    return text + ".";
  }
  const part = it.name;
  const kind = (parts[part] || [])[0];
  if (kind === "instance") {
    const pins = Object.entries((parts[part] || [])[2] || {}).map(
      ([pin, net]) =>
        pin + " " + volts(voltsAt(point, netKey(point.fixture, net))),
    );
    return (
      part +
      ", a block: " +
      pins.join(", ") +
      ". What is inside it is not shown: its own schematic's view would need its nets' and devices' names under this instance."
    );
  }
  if (mode === "noise") {
    const shares = sharesOf(point);
    const share = shares && shares.devices.find((d) => d.part === part);
    if (!share) return part + ": no share of the noise.";
    return (
      part +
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
      "."
    );
  }
  const d = deviceAt(point, part);
  if (!d) return part + ": not in the listing.";
  const mine = deviceText(part, d);
  const their = solved(theirs) ? deviceAt(theirs, part) : null;
  return (
    mine +
    (their
      ? " " +
        capital(STAGES[other()]) +
        ": " +
        amps(their.id) +
        (their.mos ? ", " + marginWords(their.margin) : "") +
        "."
      : "")
  );
}

// A device's quantities in a sentence.
function deviceText(part, d) {
  if (!d.mos) return part + ": " + amps(d.id) + ".";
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
    eng(d.gm, "S") +
    ", gds " +
    eng(d.gds, "S") +
    "; " +
    marginWords(d.margin) +
    (d.pieces > 1
      ? "; " +
        d.pieces +
        " fingers, of which the one of least margin is shown, their vds " +
        eng(d.spread, "V") +
        " apart"
      : "") +
    "."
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
      const where = conditionName(row.test, pick) + ", " + STAGES[R.stage];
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
        const largest = Math.max(...shares.devices.map((d) => d.power), 0);
        const listed = shares.devices.map((d) => [d.part, d.power]);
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
            second: d && d.mos ? marginTag(d.margin) : "",
            secondTip: d && d.mos ? marginWords(d.margin) : null,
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
          eng(NEAR_SATURATION, "V") +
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
