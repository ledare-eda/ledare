// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The Schematic tab: the operating point, the device table, the noise
// shares, a device's saturation in words.
// Of js/tab_schematic.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  button,
  click,
  load,
  opView,
  pane,
  tags,
  tick,
  unitView,
  viewOf,
} from "./testing.mjs";

test("Schematic: a probe's net strong, of a terminal or a port the net that it is on", async () => {
  // A probe of the block's net `tail` reads it; of a net inside a child's
  // instance, `DUT/XBUF/mid`, a net that the block's own view hasn't, none of
  // its nets; and of a device's terminal, `DUT/M1.s`, the net that the
  // terminal is on (`on`; proposals/done/names_and_terminals.md, step 5).
  const strong = async (roles) => {
    const page = opView((data) => {
      data.measurements.gain.roles = roles;
    });
    const dom = await load(page, "#result:response/gain@0");
    const root = viewOf(dom.window.document, "a");
    await click(dom, button(root, "tab", "schem"));
    const block = pane(root).querySelector(
      ".rdetail .opslot > .schematic-view",
    );
    return tags(block)
      .filter(([, c]) => /strong/.test(c))
      .map(([t]) => t);
  };
  assert.deepEqual(await strong([["output", "probe", ["DUT/tail"]]]), [
    "200 mV",
  ]);
  assert.deepEqual(await strong([["output", "probe", ["DUT/XBUF/mid"]]]), []);
  assert.deepEqual(
    await strong([["output", "probe", ["DUT/M1.s"], ["tail"]]]),
    ["200 mV"],
  );
});

test("Schematic: the call's operating point on the block, a device table and its marks", async () => {
  const dom = await load(opView(), "#result:response/gain@0");
  const root = viewOf(dom.window.document, "a");
  await click(dom, button(root, "tab", "schem"));
  const detail = pane(root).querySelector(".rdetail");
  const block = detail.querySelector(".opslot > .schematic-view");
  assert.ok(block, detail.innerHTML.slice(0, 400));
  const found = tags(block);
  // The read net strong, after layout the fixture's net that the block's
  // port is on, named so; a net inside the block by the DUT's instance, one
  // that the snapshot lacks said so, and each MOSFET's current and margin.
  assert.ok(
    found.some(([t, c]) => t === "out: 900 mV" && /strong/.test(c)),
    found,
  );
  assert.ok(
    found.some(([t]) => t === "200 mV"),
    found,
  );
  assert.ok(
    found.some(([t]) => t === "not kept"),
    found,
  );
  assert.ok(
    found.some(([t, c]) => t === "10 µA · +200 mV" && c === "note value"),
  );
  assert.ok(found.some(([t, c]) => t === "10 µA · +20 mV" && /near/.test(c)));
  // The table: each device's current and margin.
  const table = Array.from(detail.querySelectorAll("table.devs tr[data-dev]"));
  assert.deepEqual(
    table.map((tr) => tr.textContent),
    ["M110 µA+200 mV", "M210 µA+20 mV"],
  );
  assert.ok(table[1].querySelector("td.near"));
  // One sentence of what is drawn here; the rest behind a closed
  // disclosure, written once.
  const cap = detail.querySelector(".optab .opnow > .cap").textContent;
  assert.equal(
    cap,
    "Voltages and currents at tt, −40 °C, after layout. Dashed: within 50 mV of leaving saturation; amber: past saturation, as no failure of the spec is.",
  );
  const about = detail.querySelector(".optab .opnow > details.about");
  assert.ok(!about.open);
  assert.equal(
    about.querySelector("summary").textContent,
    "About these values",
  );
  const more = about.textContent;
  assert.ok(
    more.includes("DC solution with every source at its DC value"),
    more,
  );
  assert.ok(
    more.includes("1 extracted devices are no schematic device's"),
    more,
  );
  assert.ok(more.includes("fingers"), more);
  // Hovering a net tells its values, its range and the other check's.
  const wire = block.querySelector('.wire[data-net="out"]');
  wire.dispatchEvent(new dom.window.Event("pointerover", { bubbles: true }));
  await tick(dom);
  const tip = block.getAttribute("data-tip");
  // The block's port: the fixture's net that it is on, named so, whose
  // reading it is, and the other check's, whose that is.
  assert.match(
    tip,
    /^out: the net out of follower, which this port is on: 900 mV at tt, −40 °C, after layout, of the call of gain\. After layout the block's own node at this port lies apart from it/,
  );
  assert.ok(
    tip.includes("; 990 mV at tt, −40 °C, before layout, of the call of gain."),
    tip,
  );
  // A device chosen in the table is marked in the drawing, its details below.
  await click(dom, table[0]);
  assert.ok(table[0].classList.contains("pick"));
  assert.ok(
    block.querySelector('.part[data-part="M1"]').classList.contains("is-sel"),
  );
  const said = detail.querySelector(".opdev").textContent;
  assert.match(said, /^M1: id 10 µA, vgs 700 mV, vds 300 mV/);
  assert.ok(said.includes("2 fingers"), said);
  // It follows the condition: a failed solve says so in place.
  await click(
    dom,
    pane(root).querySelectorAll("tr.row.open .lv-strip .dot")[1],
  );
  const failed = pane(root).querySelector(".optab").textContent;
  assert.ok(failed.includes("no operating point"), failed);
  assert.ok(!pane(root).querySelector(".opslot > .schematic-view"));
});

test("Schematic of a noise line: each device's share, largest first, and the rest after layout", async () => {
  const dom = await load(opView(), "#result:sweep/level@0");
  const root = viewOf(dom.window.document, "a");
  await click(dom, button(root, "tab", "schem"));
  const detail = pane(root).querySelector(".rdetail");
  assert.equal(
    button(root, "ov", "noise").getAttribute("aria-pressed"),
    "true",
  );
  const table = Array.from(detail.querySelectorAll("table.devs tr")).slice(1);
  assert.deepEqual(
    table.map((tr) => tr.firstChild.textContent),
    ["M1", "M2", "wiring and other"],
  );
  assert.ok(table[0].textContent.includes("60%"), table[0].textContent);
  const block = detail.querySelector(".opslot > .schematic-view");
  assert.ok(tags(block).some(([t]) => t === "60%"));
  const about = detail.querySelector(
    ".optab .opnow > details.about",
  ).textContent;
  assert.ok(about.includes("whole band"), about);
  // Hovering a device tells its thermal and flicker parts.
  block
    .querySelector('.part[data-part="M1"] .outline')
    .dispatchEvent(new dom.window.Event("pointerover", { bubbles: true }));
  await tick(dom);
  assert.match(block.getAttribute("data-tip"), /thermal 50%, flicker 10%/);
  // Voltages and currents instead.
  await click(dom, button(root, "ov", "v"));
  assert.ok(
    tags(pane(root).querySelector(".opslot > .schematic-view")).some(
      ([t]) => t === "out: 800 mV",
    ),
  );
});

test("a device past saturation says so in words, in the warning colour, not a failure's; the column says by how much it is in saturation", async () => {
  // M2's vds 58 mV against its vdsat of 100 mV: 42 mV past saturation.
  const html = opView().replaceAll(
    "[1,1,0.00001,0.7,0.12,0.1,",
    "[1,1,0.00001,0.7,0.058,0.1,",
  );
  const dom = await load(html, "#result:response/gain@0");
  const root = viewOf(dom.window.document, "a");
  await click(dom, button(root, "tab", "schem"));
  const detail = pane(root).querySelector(".rdetail");
  const heads = Array.from(
    detail.querySelectorAll("table.devs tr:first-child th"),
  ).map((t) => t.textContent);
  assert.equal(heads[2], "in saturation by");
  const rowOf = (part) =>
    detail.querySelector(`table.devs tr[data-dev="${part}"]`);
  const second = (part) => rowOf(part).children[2];
  assert.equal(second("M2").textContent, "42 mV past");
  assert.ok(second("M2").classList.contains("past"));
  assert.ok(!second("M2").classList.contains("bad"));
  assert.equal(
    second("M2").dataset.tip,
    "42 mV past saturation at tt, −40 °C, after layout, of the call of gain",
  );
  assert.equal(second("M1").textContent, "+200 mV");
  assert.equal(
    second("M1").dataset.tip,
    "200 mV in saturation at tt, −40 °C, after layout, of the call of gain",
  );
  // On the drawing, its tag short and of the class `past`.
  const block = detail.querySelector(".opslot > .schematic-view");
  const tag = Array.from(block.querySelectorAll("svg.notes g.note")).find((g) =>
    g.textContent.includes("past"),
  );
  assert.equal(tag.textContent, "10 µA · 42 mV past");
  assert.match(tag.getAttribute("class"), /\bpast\b/);
  assert.ok(!/\bbad\b/.test(tag.getAttribute("class")));
});

// Which call's operating point the tab shows, and its caption, on calls
// as data.mjs's `pointsOf` gives them.
unitView();
const { opChoice, whoseText } = await import("./js/tab_schematic.mjs");
const call = (measure, index, snap, at = "") => ({ measure, index, snap, at });
const SOLVED = { n: [0.5] };
const FAILED = { e: "no operating point" };

test("a line whose measures kept different operating points offers each, and shows the chosen one", () => {
  const points = [
    call("offset", 0, SOLVED),
    call("nominal_offset", 1, SOLVED, "tt, 27 °C"),
  ];
  const first = opChoice(points, null);
  assert.equal(first.point.measure, "offset");
  assert.deepEqual(first.measures, [
    { name: "offset", on: true },
    { name: "nominal_offset", on: false },
  ]);
  const chosen = opChoice(points, "nominal_offset");
  assert.equal(chosen.point.measure, "nominal_offset");
  assert.deepEqual(
    chosen.measures.map((m) => m.on),
    [false, true],
  );
  // A name that isn't an option: the default.
  assert.equal(opChoice(points, "gain").point.measure, "offset");
});

test("measures that share one snapshot are one option, and none is offered of one; a failed solve gives way", () => {
  const shared = [call("a", 3, SOLVED), call("b", 3, SOLVED)];
  assert.deepEqual(opChoice(shared, "b"), { point: shared[0], measures: [] });
  const failedFirst = [call("a", 0, FAILED), call("b", 1, SOLVED)];
  assert.equal(opChoice(failedFirst, null).point.measure, "b");
  // A call that kept no snapshot is no option.
  const none = [call("a", -1, null), call("b", 2, SOLVED)];
  assert.deepEqual(opChoice(none, null).measures, []);
  assert.deepEqual(opChoice([], null), { point: null, measures: [] });
});

test("the tab says whose operating point it shows, of how many calls, and a pinned measurement's own condition in full", () => {
  const line = "ss, 125 °C";
  assert.equal(
    whoseText(call("offset", 0, SOLVED), 1, line),
    "Of the call of offset.",
  );
  assert.equal(
    whoseText(call("offset", 0, SOLVED), 3, line),
    "Of the call of offset, one of 3 calls.",
  );
  // Its own condition as its call's record holds it, all of it, though
  // the measurement sets its temperature alone.
  const pinned = {
    ...call("nominal_offset", 1, SOLVED, "27 °C"),
    ran: "ss, 27 °C",
  };
  assert.equal(
    whoseText(pinned, 2, line),
    "Of the call of nominal_offset, one of 2 calls, which runs at its own condition, ss, 27 °C.",
  );
  // Of no record, the measurement's own words.
  assert.equal(
    whoseText(call("nominal_offset", 1, SOLVED, "tt, 27 °C"), 1, line),
    "Of the call of nominal_offset, which runs at its own condition, tt, 27 °C.",
  );
  assert.equal(whoseText(null, 0, line), "");
});

// A device's saturation and a noise share in words.
const { marginClass, marginTag, marginWords, shareText } =
  await import("./js/tab_schematic.mjs");

test("a MOSFET's margin: in saturation signed, past it in words; near it within 50 mV, in the warning colour", () => {
  assert.equal(marginTag(0.187), "+187 mV");
  assert.equal(marginTag(-0.042), "42 mV past");
  assert.equal(marginWords(0.187), "187 mV in saturation");
  assert.equal(marginWords(-0.042), "42 mV past saturation");
  assert.equal(marginWords(0), "0 V in saturation");
  const mos = (margin) => ({ mos: true, margin });
  assert.equal(marginClass(mos(-0.001)), " past");
  assert.equal(marginClass(mos(0)), " near");
  assert.equal(marginClass(mos(0.0499)), " near");
  assert.equal(marginClass(mos(0.05)), "");
  assert.equal(marginClass({ mos: false, margin: null }), "");
  assert.equal(marginClass(null), "");
});

test("a noise share in three digits", () => {
  assert.equal(shareText(0.5), "50%");
  assert.equal(shareText(0.12345), "12.3%");
  assert.equal(shareText(0.000123), "0.0123%");
  assert.equal(shareText(1), "100%");
});

test("a failed solve and a call that kept no operating point each say why, in a sentence", async () => {
  const why = async (page) => {
    const dom = await load(page, "#result:response/gain@1");
    const root = viewOf(dom.window.document, "a");
    const detail = pane(root).querySelector(".rdetail");
    await click(dom, detail.querySelector('[data-set="tab"][data-v="schem"]'));
    const said = Array.from(detail.querySelectorAll(".optab p.dim")).find(
      (p) =>
        p.style.display !== "none" &&
        p.textContent.startsWith("No operating point"),
    );
    return said ? said.textContent : null;
  };
  // The fixture's call at condition 1 kept a failed solve's snapshot.
  assert.equal(
    await why(opView()),
    "No operating point at tt, 125 °C, after layout: no operating point (the capture's solve failed; the analyses did not).",
  );
  const none = opView().replaceAll(
    '"response/1/gain":[1,-1,""]',
    '"response/1/gain":[-1,-1,"its simulations kept none"]',
  );
  assert.equal(
    await why(none),
    "No operating point at tt, 125 °C, after layout: its simulations kept none.",
  );
});

test("a tag of the operating point is a value of no state but strong, near and past", async () => {
  // The classes whose every combination the schematic view's stylesheet
  // holds to 4.5:1 (html_tests.rs, `every_value_tags_text_reads_...`).
  const allowed = new Set(["note", "value", "strong", "near", "past", "bad"]);
  const dom = await load(opView(), "#result:response/gain@0");
  const root = viewOf(dom.window.document, "a");
  await click(dom, button(root, "tab", "schem"));
  const block = pane(root).querySelector(".opslot > .schematic-view");
  const found = tags(block);
  assert.ok(found.length > 0);
  for (const [, cls] of found)
    for (const c of cls.split(/\s+/)) assert.ok(allowed.has(c), cls);
  assert.ok(found.some(([, cls]) => /near/.test(cls)));
});

// A level inside the block's instances: a buffer whose X2 is an `inv`, its
// `a` on the buffer's `mid` and its `y` on the buffer's port `y`, which the
// fixture `fx` has on its net `out`; X2's own net `n`.
const inside = await import("./js/tab_schematic.mjs");
const { pointOf } = await import("./js/data.mjs");
const context = await import("./js/context.mjs");
const state = await import("./js/state.mjs");
const MODULES = [
  {
    title: "buffer",
    instances: { X2: { module: 2, title: "inv", pins: { a: "mid", y: "y" } } },
  },
  { title: "inv", instances: {} },
];
const insidePoint = () => ({
  fixture: "fx",
  measure: "curve",
  at: "",
  ran: "",
  op: { k: ["out", "xdut.mid", "xdut.x2/n"], q: [], p: ["X2/MN", "X2/MP"] },
  snap: {
    n: [0.003279, 1.62, 0.8],
    d: [[1, 1, 1e-8, 0.7, 0.2, 0.1, 0.5, 1e-4, 1e-6, 0], null],
  },
  noise: { z: [1e-8, 1e-3, [[0, 4e-9, 3e-9, 1e-9]], 2e-9] },
});

test("inside an instance, a port's voltage is named as the parent's net it is, after layout", () => {
  context.data.fixtures.fx = { d: "DUT", p: { out: ["y"] } };
  const point = insidePoint();
  const at = inside.insideOf(MODULES, ["X2"], point);
  const y = at.read("y");
  assert.deepEqual([y.key, y.name, y.of, y.own], ["out", "out", "fx", false]);
  const a = at.read("a");
  assert.deepEqual(
    [a.key, a.name, a.of, a.own],
    ["xdut.mid", "mid", "buffer", false],
  );
  const n = at.read("n");
  assert.deepEqual([n.key, n.own], ["xdut.x2/n", true]);
  const where = "tt, 27 °C, after layout, of the call of curve";
  const provenance = " at " + where;
  // After layout: the parent's net's reading, named as that.
  state.R.stage = "x";
  assert.equal(inside.readText(y, 0.003279), "out: 3.279 mV");
  assert.equal(inside.readText(n, 0.8), "800 mV");
  const tip = inside.insideTip(
    { kind: "net", name: "y" },
    at,
    point,
    "v",
    provenance,
  );
  assert.equal(
    tip,
    "y: the net out of fx, which this port is on: 3.279 mV at " +
      where +
      ". After layout X2's own node at this port lies apart from it, across the extraction's wiring, and the capture keeps no reading of it.",
  );
  // A net that the capture lacks says so, and why.
  assert.match(
    inside.insideTip({ kind: "net", name: "q" }, at, point, "v", provenance),
    /^q: the capture of this call holds no voltage of it, as the extraction names no node of it/,
  );
  // Before layout, one node with the port: its voltage, plainly.
  state.R.stage = "s";
  assert.equal(inside.readText(y, 0.003279), "3.279 mV");
  assert.match(
    inside.insideTip({ kind: "net", name: "y" }, at, point, "v", provenance),
    /^y: 3\.279 mV at .*, on the net out of fx, one node with this port before layout\.$/,
  );
  state.R.stage = "x";
});

test("a label names the condition that its call ran at, its check and its call", () => {
  const point = {
    ...insidePoint(),
    at: "−40 °C",
    ran: "tt, −40 °C, 0.9x supply",
  };
  state.R.stage = "x";
  assert.equal(
    inside.whereOf({ test: "t" }, 3, point),
    "tt, −40 °C, 0.9x supply, after layout, of the call of curve",
  );
});

test("inside an instance, its devices' shares of the noise; the rest stays the block's", () => {
  context.data.fixtures.fx = { d: "DUT", p: { out: ["y"] } };
  const point = insidePoint();
  const at = inside.insideOf(MODULES, ["X2"], point);
  const view = {
    data: { nets: ["a", "y", "n"], parts: ["MN", "MP"], instances: {} },
  };
  // Only the devices' shares, by their paths; no net's voltage, no rest.
  assert.deepEqual(
    inside.insideNotes(view, at, point, "noise").map((n) => [n.part, n.text]),
    [["MN", "40%"]],
  );
  // Each share whose it is; a device without one says so, whose.
  assert.equal(
    inside.insideTip({ kind: "part", name: "MN" }, at, point, "noise", " at c"),
    "MN: 40% of the output noise power, 63.25 µV rms; thermal 30%, flicker 10% at c.",
  );
  assert.equal(
    inside.insideTip({ kind: "part", name: "MP" }, at, point, "noise", " at c"),
    "MP: no share of the noise at c.",
  );
});

// Every hover text that states a snapshot's value says whose it is, at
// every level, of every kind of thing, and of a call pinned to its own
// condition that condition: one helper (`whoseOf`) gives it to all.
test("every hover text of a snapshot's value says whose it is, at the block's level and inside, pinned or not", () => {
  context.data.fixtures.fx = { d: "DUT", p: { out: ["y"] } };
  context.data.bp = {
    X2: ["instance", "", { a: "mid", y: "y" }],
    M9: ["nmos", "1/1", {}],
  };
  const block = { shared: { modules: MODULES } };
  const row = { test: "t", c: { cells: [{}, {}, {}] }, spec: { m: [] } };
  for (const pinned of [false, true]) {
    const point = {
      ...insidePoint(),
      ...(pinned ? { at: "−40 °C", ran: "tt, −40 °C, 0.9x supply" } : {}),
    };
    point.op.p.push("M9");
    point.snap.d.push([1, 1, 2e-6, 0.7, 0.3, 0.1, 0.5, 1e-4, 1e-6, 0]);
    for (const stage of ["s", "x"]) {
      state.R.stage = stage;
      const provenance = inside.whoseOf(row, 1, point);
      const named = pinned ? "tt, −40 °C, 0.9x supply" : null;
      if (named) assert.ok(provenance.includes(named), provenance);
      assert.ok(provenance.endsWith(", of the call of curve"), provenance);
      const tips = [
        // At the block's level: a net, a port, an instance and a device.
        inside.blockTip(
          { kind: "net", name: "mid" },
          row,
          1,
          point,
          "v",
          block,
        ),
        inside.blockTip({ kind: "net", name: "y" }, row, 1, point, "v", block),
        inside.blockTip(
          { kind: "part", name: "X2" },
          row,
          1,
          point,
          "v",
          block,
        ),
        inside.blockTip(
          { kind: "part", name: "M9" },
          row,
          1,
          point,
          "v",
          block,
        ),
        // Inside X2: a net of its own, a port, a device and a share.
        ...["n", "y", "a"].map((name) =>
          inside.insideTip(
            { kind: "net", name },
            inside.insideOf(MODULES, ["X2"], point),
            point,
            "v",
            provenance,
          ),
        ),
        inside.insideTip(
          { kind: "part", name: "MN" },
          inside.insideOf(MODULES, ["X2"], point),
          point,
          "v",
          provenance,
        ),
        inside.insideTip(
          { kind: "part", name: "MN" },
          inside.insideOf(MODULES, ["X2"], point),
          point,
          "noise",
          provenance,
        ),
      ];
      for (const tip of tips) assert.ok(tip.includes(provenance), tip);
      // The block's port after layout: the fixture's net, named; before
      // it, its voltage plainly.
      const port = tips[1];
      if (stage === "x")
        assert.match(
          port,
          /^y: the net out of fx, which this port is on: 3\.279 mV at .*\. After layout the block's own node at this port lies apart from it/,
        );
      else
        assert.match(
          port,
          /^y: 3\.279 mV at .*, on the net out of fx, one node with this port before layout\.$/,
        );
    }
  }
  state.R.stage = "x";
  delete context.data.bp;
});

test("a net's range counts the distinct conditions that its values are of: a pinned call's is one value", () => {
  context.data.fixtures.fx = {
    d: "DUT",
    g: "gnd",
    p: { out: ["y"], gnd: ["vss"] },
  };
  const snap = (mid) => ({ n: [0.003, mid], d: [] });
  const results = (ran) => ({
    x: {
      op: {
        k: ["out", "xdut.mid"],
        q: [],
        p: [],
        u: [],
        s: [snap(1.6), snap(1.8)],
        c: {
          "t/0/curve": [0, -1, "", ran],
          "t/1/curve": [1, -1, "", ran],
        },
      },
    },
  });
  const row = {
    test: "t",
    spec: { m: ["curve"] },
    measures: { curve: ["transfer_curve"] },
    c: { cells: [{}, {}] },
  };
  const block = { shared: { modules: MODULES } };
  state.R.stage = "x";
  const saved = context.data.results;
  // Of the line's two conditions: a range over two.
  context.data.measurements.transfer_curve = { fixture: "fx" };
  context.data.results = results("");
  const at0 = pointOf(row, 0, "x", "curve");
  assert.match(
    inside.blockTip({ kind: "net", name: "mid" }, row, 0, at0, "v", block),
    /^mid: 1\.6 V at condition 0, after layout, of the call of curve; 1\.6 V to 1\.8 V over 2 conditions\.$/,
  );
  // The ground is 0 V by definition, of every call: no range of it.
  const ground = inside.blockTip(
    { kind: "net", name: "vss" },
    row,
    0,
    at0,
    "v",
    block,
  );
  assert.match(ground, /0 V/);
  assert.ok(!/ over \d+ conditions/.test(ground), ground);
  // Pinned to its own condition, both calls at it: one value, no range.
  context.data.measurements.transfer_curve = { fixture: "fx", at: "−40 °C" };
  context.data.results = results("tt, −40 °C, 0.9x supply");
  const pinned = pointOf(row, 0, "x", "curve");
  assert.equal(
    inside.blockTip({ kind: "net", name: "mid" }, row, 0, pinned, "v", block),
    "mid: 1.6 V at tt, −40 °C, 0.9x supply, after layout, of the call of curve.",
  );
  context.data.results = saved;
});
