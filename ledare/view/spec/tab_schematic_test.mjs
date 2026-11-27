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

test("Schematic: the call's operating point on the block, a device table and its marks", async () => {
  const dom = await load(opView(), "#result:response/gain@0");
  const root = viewOf(dom.window.document, "a");
  await click(dom, button(root, "tab", "schem"));
  const detail = pane(root).querySelector(".rdetail");
  const block = detail.querySelector(".opslot > .schematic-view");
  assert.ok(block, detail.innerHTML.slice(0, 400));
  const found = tags(block);
  // The read net strong, a net inside the block by the DUT's instance, one
  // that the snapshot lacks said so, and each MOSFET's current and margin.
  assert.ok(
    found.some(([t, c]) => t === "900 mV" && /strong/.test(c)),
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
  assert.match(tip, /^out: 900 mV at tt, −40 °C, after layout/);
  assert.ok(tip.includes("before layout 990 mV"), tip);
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
    pane(root).querySelector('.conds [data-cond="1"]') ||
      pane(root).querySelector('[data-cond="1"]'),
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
      ([t]) => t === "800 mV",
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
  assert.equal(second("M2").dataset.tip, "42 mV past saturation");
  assert.equal(second("M1").textContent, "+200 mV");
  assert.equal(second("M1").dataset.tip, "200 mV in saturation");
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
