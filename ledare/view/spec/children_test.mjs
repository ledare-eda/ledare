// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Step 5 verification-view behavior for spliced `child_forms`:
// top-row Children toggle and compact tally, expandable recursive box
// (single-level extracted, unplaced, nested grandchildren), "What the results
// rest on" count and lines, scroll-into-view on click-opened panels, schematic
// instance form badges (Schematic tab, nested schematic descent, and fixture
// drill-down without OP), and invariance for targets without `child_forms`.
import assert from "node:assert/strict";
import test from "node:test";
import {
  GROUP,
  PICTURE,
  RESULTS,
  button,
  click,
  levelsView,
  load,
  opPoints,
  pane,
  specView,
  tags,
  tick,
  viewOf,
} from "./testing.mjs";

function splicedSingleData({ unplaced = false } = {}) {
  const data = JSON.parse(JSON.stringify(RESULTS));
  // Layoutless variant: schematic check only ("before layout").
  delete data.results.x;
  data.block = "buffer_stages_extracted";
  data.pdk = "sky130A";
  const list = [
    {
      f: "first",
      t: "//blocks/inverter:inverter",
      fm: "extracted",
      m: "inverter_0123456789ab_extracted",
      cell: "inverter",
      gds: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    },
    {
      f: "second",
      t: "//blocks/buffer:inverter_x3",
      fm: "extracted",
      m: "inverter_x3_fedcba987654_extracted",
      cell: "inverter_x3",
      gds: "fedcba9876543210fedcba9876543210",
    },
  ];
  if (unplaced) {
    list.push({
      f: "spare",
      t: "//blocks/spare:spare",
      fm: "extracted",
      up: 1,
    });
  }
  data.results.s.cf = {
    tally: unplaced ? "2 extracted, 1 unplaced" : "2 extracted",
    unwired: "the wiring between buffer's children isn't drawn",
    list,
  };
  data.results.s.notes = [
    "with first and second as extracted from their layouts; the wiring between buffer's children isn't drawn",
    "first: extracted with resistance and capacitance",
    "second: extracted with resistance and capacitance",
  ];
  return data;
}

function splicedNestedData() {
  const data = JSON.parse(JSON.stringify(RESULTS));
  delete data.results.x;
  data.block = "top_mixed";
  data.pdk = "sky130A";
  data.results.s.cf = {
    tally: "1 schematic, 2 extracted",
    unwired: "the wiring between top's children isn't drawn",
    list: [
      {
        f: "stage",
        t: "//pkg:buffer_stages_extracted",
        fm: "schematic",
        m: "buffer_0123456789ab",
        uw: "the wiring between buffer's children isn't drawn",
        ch: [
          {
            f: "first",
            t: "//blocks/inverter:inverter",
            fm: "extracted",
            cell: "inverter",
            gds: "aabbccddeeff0011",
          },
          {
            f: "second",
            t: "//blocks/buffer:inverter_x3",
            fm: "extracted",
            cell: "inverter_x3",
            gds: "1122334455667788",
          },
        ],
      },
      {
        f: "dac",
        t: "//blocks/cdac:cdac",
        fm: "extracted",
        cell: "cdac",
        gds: "9988776655443322",
      },
      {
        f: "comp",
        t: "//blocks/strongarm:strongarm",
        fm: "extracted",
        cell: "strongarm",
        gds: "445566778899aabb",
      },
    ],
  };
  return data;
}

// Multi-level schematic page where `top` places `XSTAGE` (schematic, module 2 =
// `buffer`) and `XDAC` (extracted, module 3 = `cdac`), and `buffer` places `X1`
// (extracted, field `first`) and `X2` (extracted, field `second`).
function nestedSchematicPage({ solvedOp = true } = {}) {
  const data = splicedNestedData();
  data.fixtures.follower = { ...data.fixtures.follower, d: "DUT", g: "gnd" };
  data.bv = "a-block";
  data.bp = {
    XSTAGE: ["instance", "", { inp: "inp", out: "mid" }],
    XDAC: ["instance", "", { inp: "mid", out: "out" }],
  };
  data.bcf = {
    0: { XSTAGE: "stage", XDAC: "dac" },
    1: { X1: "first", X2: "second" },
  };
  if (solvedOp) {
    data.results.s.op = opPoints(1);
    data.results.s.op.p.push("XSTAGE/X1/MN", "XDAC/M0");
    for (const snap of data.results.s.op.s) {
      if (snap.d) {
        snap.d.push([1, 1, 5e-6, 0.7, 0.2, 0.1, 0.5, 1e-4, 1e-6, 0]);
        snap.d.push([1, 1, 2e-6, 0.7, 0.2, 0.1, 0.5, 1e-4, 1e-6, 0]);
      }
    }
  }
  const crumbs = `<nav class="crumbs" aria-label="Hierarchy" hidden></nav>`;
  const fixture = `<div id="a-fixture-0" class="ledare-view schematic-view" tabindex="-1" data-probe-group="${GROUP}">
<div class="body alone"><div class="frame" style="aspect-ratio:600 / 400"><div class="scroller"><div class="content">${PICTURE.replace(
    "</g></svg>",
    '<g class="part" data-part="DUT"><path class="outline" d="M0 0"/></g></g></svg>',
  )}
<svg class="marks" viewBox="0 0 600 400"></svg><svg class="notes" viewBox="0 0 600 400"></svg>
</div></div>${crumbs}<div class="float"><div class="seg zoom"><button class="zoom-out">-</button><button class="fit">Fit</button><button class="zoom-in">+</button></div></div></div></div>
<script type="application/json">${JSON.stringify({
    parts: ["VIN", "CL", "DUT"],
    nets: ["out", "inp"],
    intents: [],
    anchors: {
      "net:out": [150, 100],
      "net:inp": [30, 10],
      "part:VIN": [40, 60],
      "part:CL": [300, 200],
      "part:DUT": [400, 200],
    },
    outside: { "net:out": ["net:out"] },
    title: "follower",
    instances: { DUT: { module: 1, title: "top", pins: { out: "out" } } },
  })}</script></div>`;
  const block = `<div id="a-block" class="ledare-view schematic-view" tabindex="-1" data-probe-group="${GROUP}">
<div class="body alone"><div class="frame" style="aspect-ratio:400 / 300"><div class="scroller"><div class="content" data-level="1"></div></div>${crumbs}<div class="float"><div class="seg zoom"><button class="zoom-out">-</button><button class="fit">Fit</button><button class="zoom-in">+</button></div></div></div></div>
<script type="application/json">${JSON.stringify({ title: "top", level: 1 })}</script></div>`;
  const level = (index, svg, box) =>
    `<template class="level-tpl" data-module="${index}"><div class="content" data-module="${index}">${svg}<svg class="marks" viewBox="${box}"></svg><svg class="notes" viewBox="${box}"></svg></div></template>`;
  const topSvg = `<svg class="schematic" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300">
<g class="wires"><polyline class="wire" data-net="inp" points="0,0 10,0"/><polyline class="wire" data-net="mid" points="0,50 10,50"/><polyline class="wire" data-net="out" points="0,90 10,90"/></g>
<g class="parts"><g class="part" data-part="XSTAGE"><path class="outline" d="M0 0"/></g><g class="part" data-part="XDAC"><path class="outline" d="M0 0"/></g></g></svg>`;
  const bufSvg = `<svg class="schematic" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 200">
<g class="wires"><polyline class="wire" data-net="inp" points="0,0 10,0"/><polyline class="wire" data-net="out" points="0,50 10,50"/></g>
<g class="parts"><g class="part" data-part="X1"><path class="outline" d="M0 0"/></g><g class="part" data-part="X2"><path class="outline" d="M0 0"/></g></g></svg>`;
  const invSvg = `<svg class="schematic" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100">
<g class="wires"><polyline class="wire" data-net="a" points="0,0 10,0"/></g>
<g class="parts"><g class="part" data-part="MN"><path class="outline" d="M0 0"/></g></g></svg>`;
  const levels = `${level(1, topSvg, "0 0 400 300")}${level(2, bufSvg, "0 0 400 200")}${level(3, invSvg, "0 0 200 100")}<script class="levels" type="application/json">${JSON.stringify(
    {
      modules: [
        {
          title: "top",
          probeGroup: GROUP,
          parts: ["XSTAGE", "XDAC"],
          nets: ["inp", "mid", "out"],
          intents: [],
          instances: {
            XSTAGE: {
              module: 2,
              title: "buffer",
              pins: { inp: "inp", out: "mid" },
            },
            XDAC: {
              module: 3,
              title: "cdac",
              pins: { a: "mid" },
            },
          },
          anchors: {
            "net:inp": [5, 0],
            "net:mid": [5, 50],
            "net:out": [5, 90],
            "part:XSTAGE": [120, 100],
            "part:XDAC": [280, 100],
          },
        },
        {
          title: "buffer",
          probeGroup: "//pkg:buffer@sky130A",
          parts: ["X1", "X2"],
          nets: ["inp", "out"],
          intents: [],
          instances: {
            X1: { module: 3, title: "inv", pins: { a: "inp" } },
            X2: { module: 3, title: "inv_x3", pins: { a: "out" } },
          },
          anchors: {
            "net:inp": [5, 0],
            "net:out": [5, 50],
            "part:X1": [100, 100],
            "part:X2": [260, 100],
          },
        },
        {
          title: "inv",
          probeGroup: "//blocks/inverter:inverter@sky130A",
          parts: ["MN"],
          nets: ["a"],
          intents: [],
          anchors: { "net:a": [5, 0], "part:MN": [50, 50] },
        },
      ],
    },
  )}</script>`;
  const page = specView("a", "", false, data);
  const start = page.indexOf('<div class="schematic-views" hidden><template>');
  const end = page.indexOf("</template>", start) + "</template>".length;
  return (
    page.slice(0, start) +
    `<div class="schematic-views" hidden><template>${fixture}${block}</template>${levels}` +
    page.slice(end)
  );
}

test("plain target renders no Children toggle, no Children box, and no instance form badges", async () => {
  const dom = await load(levelsView(), "#result:response/gain@0");
  const root = viewOf(dom.window.document, "a");
  assert.equal(
    pane(root).querySelector('button[data-children="toggle"]'),
    null,
  );
  assert.equal(pane(root).querySelector(".cwrap"), null);
  await click(dom, button(root, "tab", "schem"));
  const block = pane(root).querySelector(".opslot > .schematic-view");
  const labels = tags(block).map(([text]) => text);
  assert.ok(!labels.includes("extracted"), JSON.stringify(labels));
  assert.ok(!labels.includes("schematic"), JSON.stringify(labels));
});

test("the children list explains fallback to full and default wiring", async () => {
  const data = splicedSingleData();
  const cf = data.results.s.cf;
  cf.list[0].fm = "extracted";
  cf.list[0].req = "reduced";
  cf.list[1].fm = "reduced";
  cf.list[1].req = "aggressively_reduced";
  cf.tally = "1 extracted, 1 reduced";
  data.results.s.notes = [cf.unwired];
  const dom = await load(specView("a", "", false, data));
  const root = viewOf(dom.window.document, "a");
  await click(dom, pane(root).querySelector('button[data-children="toggle"]'));
  const box = pane(root).querySelector(".children-box");
  for (const child of cf.list) {
    const badge = box.querySelector('[data-form="' + child.fm + '"]');
    assert.equal(
      badge.textContent,
      child.fm + " (requested " + child.req + ")",
    );
  }
});

test("reduced children identify the layout checked by LVS", async () => {
  const data = splicedSingleData();
  const cf = data.results.s.cf;
  cf.list[0].fm = "reduced";
  cf.list[1].fm = "aggressively_reduced";
  cf.tally = "1 reduced, 1 aggressively_reduced";
  data.results.s.notes = [cf.unwired];
  const dom = await load(specView("a", "", false, data));
  const root = viewOf(dom.window.document, "a");
  const toggle = pane(root).querySelector('button[data-children="toggle"]');
  assert.ok(toggle.textContent.includes(cf.tally));
  await click(dom, toggle);
  const text = pane(root).querySelector(".children-box").textContent;
  for (const child of cf.list) {
    assert.ok(text.includes(child.fm), text);
    assert.ok(
      text.includes(
        `Source layout passes LVS (cell ${child.cell}, GDS ${child.gds.slice(0, 12)})`,
      ),
      text,
    );
  }
  assert.ok(!text.includes("LVS passes"), text);
});

test("single-level extracted children show top-row toggle, closed at first, opening in place with LVS, unplaced, unwired, and resting count", async () => {
  const dom = await load(
    specView("a", "", false, splicedSingleData({ unplaced: true })),
    "",
    { motion: "no-preference" },
  );
  const root = viewOf(dom.window.document, "a");
  const toggle = pane(root).querySelector('button[data-children="toggle"]');
  assert.ok(toggle, "Children toggle exists in top row");
  assert.equal(toggle.getAttribute("aria-expanded"), "false");
  assert.match(
    toggle.textContent.trim(),
    /^Children · 2 extracted, 1 unplaced$/,
  );

  // Stage label stays "before layout".
  const legendText = pane(root).querySelector(".rlegend").textContent;
  assert.match(legendText, /before layout, one condition/);

  // Box is closed at first and sits directly under .rtop before .rlegend / .tframe.
  const wrap = pane(root).querySelector(".cwrap");
  assert.ok(wrap.classList.contains("shut"));
  assert.equal(wrap.querySelector(".children-box"), null);
  const rtop = pane(root).querySelector(".rtop");
  const tframe = pane(root).querySelector(".tframe");
  assert.ok(
    rtop.compareDocumentPosition(wrap) &
      dom.window.Node.DOCUMENT_POSITION_FOLLOWING,
  );
  assert.ok(
    wrap.compareDocumentPosition(tframe) &
      dom.window.Node.DOCUMENT_POSITION_FOLLOWING,
  );

  // Click opens box in place with fields, forms, targets, LVS pass, unplaced, and unwired.
  await click(dom, toggle);
  assert.equal(toggle.getAttribute("aria-expanded"), "true");
  const box = wrap.querySelector(".children-box");
  assert.ok(box, "children-box mounted on open");
  const text = box.textContent;
  assert.ok(text.includes("first"), text);
  assert.ok(text.includes("//blocks/inverter:inverter"), text);
  assert.ok(
    text.includes("LVS passes (cell inverter, GDS 0123456789ab)"),
    text,
  );
  assert.ok(text.includes("second"), text);
  assert.ok(text.includes("//blocks/buffer:inverter_x3"), text);
  assert.ok(
    text.includes("LVS passes (cell inverter_x3, GDS fedcba987654)"),
    text,
  );
  assert.ok(text.includes("spare"), text);
  assert.ok(text.includes("not placed on sky130A"), text);
  assert.ok(
    text.includes("the wiring between buffer's children isn't drawn"),
    text,
  );
  // Full GDS SHA-256 is exposed on hover tip.
  const gdsMeta = Array.from(box.querySelectorAll(".cmeta")).find((n) =>
    n.textContent.includes("0123456789ab"),
  );
  assert.match(
    gdsMeta.getAttribute("data-tip"),
    /0123456789abcdef0123456789abcdef/,
  );

  // "What the results rest on" counts and renders all spliced resting lines.
  const rnotes = pane(root).querySelector("details.rnotes");
  assert.equal(rnotes.querySelector(".count").textContent, "3");
  const noteTexts = Array.from(rnotes.querySelectorAll("ul li")).map(
    (li) => li.textContent,
  );
  assert.equal(noteTexts.length, 3);
  assert.ok(noteTexts[0].includes("with first and second as extracted"));
  assert.equal(
    noteTexts[1],
    "first: extracted with resistance and capacitance",
  );
  assert.equal(
    noteTexts[2],
    "second: extracted with resistance and capacitance",
  );

  // Second click freezes a copy while animating closed, and Escape also closes.
  await click(dom, toggle);
  assert.equal(toggle.getAttribute("aria-expanded"), "false");
  assert.ok(
    wrap.querySelector(".cpad > .frozen"),
    "closing leaves a frozen snapshot during motion",
  );
  // Wait for slide timeout to finish cleanly.
  await new Promise((r) => dom.window.setTimeout(r, 300));
  assert.ok(wrap.classList.contains("shut"));
  assert.equal(wrap.querySelector(".frozen"), null);

  // Open again, then Escape closes it when no line detail is open and focuses toggle.
  await click(dom, toggle);
  assert.equal(toggle.getAttribute("aria-expanded"), "true");
  pane(root).dispatchEvent(
    new dom.window.KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
  );
  await tick(dom);
  assert.equal(toggle.getAttribute("aria-expanded"), "false");
  assert.equal(root.activeElement, toggle);
});

test("tally grows with distinct forms, not with the number of children, and nested trees render recursively", async () => {
  const many = splicedSingleData();
  many.results.s.cf = {
    unwired: "the wiring between adc's children isn't drawn",
    list: Array.from({ length: 12 }, (_, i) => ({
      f: "bit" + i,
      t: "//blocks/cap:cap",
      fm: "extracted",
      cell: "cap",
    })),
  };
  const domMany = await load(specView("a", "", false, many));
  const toggleMany = viewOf(domMany.window.document, "a").querySelector(
    'button[data-children="toggle"]',
  );
  assert.equal(toggleMany.textContent.trim(), "Children · 12 extracted");

  // Nested grandchild tree (Step 6 readiness).
  const dom = await load(specView("a", "", false, splicedNestedData()));
  const root = viewOf(dom.window.document, "a");
  const toggle = pane(root).querySelector('button[data-children="toggle"]');
  assert.equal(
    toggle.textContent.trim(),
    "Children · 1 schematic, 2 extracted",
  );
  await click(dom, toggle);
  const box = pane(root).querySelector(".children-box");
  const nestedList = box.querySelector("ul.clist.nested");
  assert.ok(nestedList, "nested grandchild list renders");
  assert.ok(nestedList.textContent.includes("first"));
  assert.ok(
    nestedList.textContent.includes(
      "LVS passes (cell inverter, GDS aabbccddeeff)",
    ),
  );
  assert.ok(nestedList.textContent.includes("second"));
  assert.ok(
    nestedList
      .querySelector("li.cunwired-item")
      .textContent.includes("the wiring between buffer's children isn't drawn"),
  );
  assert.equal(
    box.querySelector("p.cunwired").textContent,
    "the wiring between top's children isn't drawn",
  );
});

test("opening Children or What the results rest on scrolls into view when out of sight", async () => {
  const dom = await load(specView("a", "", false, splicedSingleData()));
  const root = viewOf(dom.window.document, "a");
  const scrolled = [];
  const wrap = pane(root).querySelector(".cwrap");
  const rnotes = pane(root).querySelector("details.rnotes");
  wrap.scrollIntoView = (opts) => scrolled.push(["cwrap", opts && opts.block]);
  rnotes.scrollIntoView = (opts) =>
    scrolled.push(["rnotes", opts && opts.block]);

  // 1. IntersectionObserver reporting partially out of view triggers scrollIntoView.
  let ratio = 0.4;
  dom.window.IntersectionObserver = class {
    constructor(cb) {
      this.cb = cb;
    }
    observe(target) {
      this.cb([{ target, intersectionRatio: ratio }]);
    }
    disconnect() {}
  };
  const toggle = pane(root).querySelector('button[data-children="toggle"]');
  await click(dom, toggle);
  assert.deepEqual(scrolled, [["cwrap", "nearest"]]);

  // Clicking "What the results rest on" when out of sight scrolls it into view too.
  scrolled.length = 0;
  await click(dom, rnotes.querySelector("summary"));
  assert.deepEqual(scrolled, [["rnotes", "nearest"]]);

  // 2. When already wholly in view (intersectionRatio === 1), no scroll occurs.
  scrolled.length = 0;
  await click(dom, toggle); // close
  ratio = 1;
  await click(dom, toggle); // re-open in view
  assert.deepEqual(scrolled, []);

  // 3. Fallback when IntersectionObserver is unavailable uses getBoundingClientRect.
  delete dom.window.IntersectionObserver;
  await click(dom, toggle); // close
  wrap.getBoundingClientRect = () => ({ top: -20, bottom: 80 });
  await click(dom, toggle); // open above viewport
  assert.deepEqual(scrolled, [["cwrap", "nearest"]]);
});

test("opening a visible row whose detail header opens below the viewport scrolls the detail header into view", async () => {
  const dom = await load(specView("a", "", false, splicedSingleData()));
  const root = viewOf(dom.window.document, "a");
  const row = pane(root).querySelector('tr.row[data-line="response/gain"]');
  const dclaim = pane(root).querySelector(".rdetail .dclaim");
  assert.ok(row && dclaim, "row and detail header present");
  const scrolled = [];
  row.scrollIntoView = (opts) => scrolled.push(["row", opts && opts.block]);
  dclaim.scrollIntoView = (opts) =>
    scrolled.push(["dclaim", opts && opts.block]);

  // Row is wholly visible (ratio 1), but detail header opens below the fold (ratio 0).
  dom.window.IntersectionObserver = class {
    constructor(cb) {
      this.cb = cb;
    }
    observe(target) {
      const intersectionRatio = target === row ? 1 : 0;
      this.cb([{ target, intersectionRatio }]);
    }
    disconnect() {}
  };
  await click(dom, row.querySelector("button.disc"));
  assert.deepEqual(scrolled, [["dclaim", "nearest"]]);
});

test("Escape on Children toggle or panel closes Children first when a line detail is also open", async () => {
  const press = async (dom, target, key) => {
    target.dispatchEvent(
      new dom.window.KeyboardEvent("keydown", {
        key,
        bubbles: true,
        cancelable: true,
      }),
    );
    await tick(dom);
  };
  const dom = await load(specView("a", "", false, splicedSingleData()));
  const root = viewOf(dom.window.document, "a");
  const row = pane(root).querySelector('tr.row[data-line="response/gain"]');
  const toggle = pane(root).querySelector('button[data-children="toggle"]');

  // Open a line detail, then open Children.
  await click(dom, row.querySelector("button.disc"));
  assert.equal(
    pane(root).querySelector(".rdetail").dataset.line,
    "response/gain",
  );
  await click(dom, toggle);
  assert.equal(toggle.getAttribute("aria-expanded"), "true");

  // Escape originating on the Children toggle closes Children and leaves the line open.
  toggle.focus();
  await press(dom, toggle, "Escape");
  assert.equal(toggle.getAttribute("aria-expanded"), "false");
  assert.equal(
    pane(root).querySelector(".rdetail").dataset.line,
    "response/gain",
  );
  assert.equal(root.activeElement, toggle);

  // Re-open Children; Escape originating inside the Children box also closes Children first.
  await click(dom, toggle);
  assert.equal(toggle.getAttribute("aria-expanded"), "true");
  const box = pane(root).querySelector(".children-box");
  await press(dom, box, "Escape");
  assert.equal(toggle.getAttribute("aria-expanded"), "false");
  assert.equal(
    pane(root).querySelector(".rdetail").dataset.line,
    "response/gain",
  );

  // Re-open Children; Escape from the table row (outside Children) closes the line first.
  await click(dom, toggle);
  assert.equal(toggle.getAttribute("aria-expanded"), "true");
  await press(dom, row, "Escape");
  assert.equal(toggle.getAttribute("aria-expanded"), "true");
  assert.equal(row.getAttribute("aria-expanded"), "false");
});

test("schematic view badges each child instance by form at root, inside nested schematic children, and from fixture drill-down without OP", async () => {
  const allowed = new Set(["note", "value", "strong", "near", "past", "bad"]);
  const dom = await load(
    nestedSchematicPage({ solvedOp: true }),
    "#result:response/gain@0",
  );
  const root = viewOf(dom.window.document, "a");
  await click(dom, button(root, "tab", "schem"));
  const block = pane(root).querySelector(".opslot > .schematic-view");
  const rootTags = tags(block);
  assert.ok(
    rootTags.some(([t, c]) => t === "schematic" && c === "note value"),
    JSON.stringify(rootTags),
  );
  assert.ok(
    rootTags.some(([t, c]) => t === "extracted" && c === "note value strong"),
    JSON.stringify(rootTags),
  );
  // Every tag class stays within the contrast-tested set.
  for (const [, cls] of rootTags) {
    for (const c of cls.split(/\s+/)) assert.ok(allowed.has(c), cls);
  }
  // Device table shows child forms in col 2.
  const devRows = Array.from(
    pane(root).querySelectorAll("table.devs tr[data-dev]"),
  ).map((tr) => [
    tr.dataset.dev,
    tr.children[1].textContent,
    tr.children[2].textContent,
  ]);
  assert.deepEqual(devRows, [
    ["XSTAGE", "block", "schematic"],
    ["XDAC", "block", "extracted"],
  ]);

  // Descending into XSTAGE (schematic child carrying extracted grandchildren)
  // badges X1 and X2 as "extracted" on the active level's notes layer.
  const activeTags = (host) =>
    Array.from(host._schematicView.level.notes.querySelectorAll("g.note")).map(
      (g) => [g.textContent, g.getAttribute("class")],
    );
  block._schematicView.openPath(["XSTAGE"]);
  await tick(dom);
  const childTags = activeTags(block);
  const extractedBadges = childTags.filter(
    ([t, c]) => t === "extracted" && c === "note value strong",
  );
  assert.equal(extractedBadges.length, 2, JSON.stringify(childTags));

  // Even without a solved operating point, double-clicking DUT on "How it is
  // measured" still displays child-form badges on the block's schematic.
  const domNoOp = await load(
    nestedSchematicPage({ solvedOp: false }),
    "#how:response/gain",
  );
  const rootNoOp = viewOf(domNoOp.window.document, "a");
  const fixture = pane(rootNoOp).querySelector(
    ".howright .slot > .schematic-view",
  );
  assert.ok(fixture, "fixture view placed");
  fixture._schematicView.openPath(["DUT"]);
  await tick(domNoOp);
  const noOpTags = activeTags(fixture);
  assert.ok(
    noOpTags.some(([t, c]) => t === "schematic" && c === "note value"),
    JSON.stringify(noOpTags),
  );
  assert.ok(
    noOpTags.some(([t, c]) => t === "extracted" && c === "note value strong"),
    JSON.stringify(noOpTags),
  );
  // Also open XSTAGE inside DUT without OP (from current DUT level).
  fixture._schematicView.openPath(["XSTAGE"]);
  await tick(domNoOp);
  const noOpNestedTags = activeTags(fixture);
  assert.equal(
    noOpNestedTags.filter(([t]) => t === "extracted").length,
    2,
    JSON.stringify(noOpNestedTags),
  );
});
