// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Interactive jsdom + Alpine tests of Rust-rendered Parameters & Requirements
// view pages (`fixture_page.html`, `fixture_fragment.html`, `fixture_plain.html`).

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { JSDOM, VirtualConsole } from "jsdom";

import { followed as schematicFollowed } from "../schematic/js/select.mjs";
import { mountPinRuler } from "./js/component.mjs";

const PAGE_HTML = fs.readFileSync(
  path.join(import.meta.dirname, "fixture_page.html"),
  "utf8",
);
const FRAGMENT_HTML = fs.readFileSync(
  path.join(import.meta.dirname, "fixture_fragment.html"),
  "utf8",
);
const PLAIN_HTML = fs.readFileSync(
  path.join(import.meta.dirname, "fixture_plain.html"),
  "utf8",
);

async function tick(dom) {
  for (let i = 0; i < 3; i++) {
    await new Promise((r) => dom.window.setTimeout(r, 0));
  }
}

async function loadHtml(
  html,
  { runScripts = "dangerously", motion = null } = {},
) {
  const problems = [];
  const virtualConsole = new VirtualConsole();
  virtualConsole.on("jsdomError", (err) => {
    problems.push(`jsdomError: ${err && err.message ? err.message : err}`);
  });
  virtualConsole.on("error", (...args) => {
    problems.push(`console.error: ${args.join(" ")}`);
  });
  virtualConsole.on("warn", (...args) => {
    problems.push(`console.warn: ${args.join(" ")}`);
  });
  const dom = new JSDOM(html, {
    url: "https://example.invalid/parameters.html",
    runScripts,
    virtualConsole,
    beforeParse(window) {
      if (motion !== null) {
        window.matchMedia = (q) => ({
          matches:
            motion === "reduce" && /prefers-reduced-motion:\s*reduce/.test(q),
          media: q,
          addListener() {},
          removeListener() {},
          addEventListener() {},
          removeEventListener() {},
        });
      }
      window.addEventListener("error", (event) => {
        problems.push(
          `window.error: ${event.message || (event.error && event.error.message) || event}`,
        );
      });
    },
  });
  await tick(dom);
  return { dom, problems };
}

function assertCleanConsole(problems) {
  assert.deepEqual(
    problems,
    [],
    `unexpected browser/Alpine console diagnostics:\n${problems.join("\n")}`,
  );
}

function shadowOf(dom, id = "fixture-params") {
  const host = dom.window.document.getElementById(id);
  assert.ok(host, `host #${id} exists`);
  assert.ok(host.shadowRoot, `host #${id} has open shadowRoot`);
  return host.shadowRoot;
}

test("mounts live Alpine view cleanly with zero console errors, zero leaked globals, and all built-in panels", async () => {
  const { dom, problems } = await loadHtml(PAGE_HTML);
  const host = dom.window.document.getElementById("fixture-params");
  assert.equal(
    host.getAttribute("tabindex"),
    null,
    "host omits tabindex so Tab reaches inside Shadow DOM",
  );
  assert.equal(
    host.getAttribute("data-probe-group"),
    "//fixture:fixture_four_tracks@pdkA",
  );
  const sr = shadowOf(dom);
  assertCleanConsole(problems);
  const pvRoot = sr.querySelector(".pv-root");
  assert.ok(pvRoot, "live root mounted");
  assert.equal(
    pvRoot.getAttribute("tabindex"),
    null,
    "root wrapper omits tabindex so Tab does not land on an invisible stop",
  );
  assert.equal(
    sr.querySelector(".bar > .meta > .badge").textContent,
    "fixture_four_tracks \u00b7 pdkA",
  );
  assert.equal(
    sr.querySelector(".bar > .meta > .variant-ref").textContent,
    "variant of fixture",
  );

  // Three tabs: Overview, Diff vs fixture (2), .txtpb with roving tabindex
  // and explicit panel linkage.
  const tabBtns = Array.from(
    sr.querySelectorAll('.bar > .seg.mode button[role="tab"]'),
  );
  assert.equal(tabBtns.length, 3);
  assert.equal(tabBtns[0].id, "pv-tab-overview");
  assert.equal(tabBtns[0].getAttribute("aria-controls"), "pv-panel-overview");
  assert.equal(tabBtns[0].getAttribute("aria-selected"), "true");
  assert.equal(tabBtns[0].getAttribute("tabindex"), "0");
  assert.equal(tabBtns[1].getAttribute("tabindex"), "-1");
  assert.equal(tabBtns[2].getAttribute("tabindex"), "-1");
  assert.ok(tabBtns[1].textContent.includes("Diff vs fixture (2)"));
  assert.equal(tabBtns[2].textContent.trim(), ".txtpb");
  for (const [panelId, labelId] of [
    ["#pv-panel-overview", "pv-tab-overview"],
    ["#pv-panel-diff", "pv-tab-diff"],
    ["#pv-panel-raw", "pv-tab-raw"],
  ]) {
    const panel = sr.querySelector(panelId);
    assert.ok(panel, `${panelId} exists`);
    assert.equal(panel.getAttribute("role"), "tabpanel");
    assert.equal(panel.getAttribute("tabindex"), "0");
    assert.equal(panel.getAttribute("aria-labelledby"), labelId);
  }

  // Section headings include non-prominent role hints for Ledare terminology.
  const hints = Array.from(sr.querySelectorAll(".sec-label .sec-hint")).map(
    (e) => e.textContent,
  );
  assert.deepEqual(hints, [
    "for the block's schematics and layout",
    "used by the specification",
  ]);

  // MOSFET matrix rows inside scrollable wrapper + EdgePin SVG ruler +
  // Lifetime voltages + Quantities 2-col grid + 3-level nested child cards +
  // unset optional disclosure.
  assert.ok(sr.querySelector(".mos-scroll > table.mos"));
  assert.equal(sr.querySelectorAll("table.mos tr.mrow").length, 3);
  assert.ok(
    sr.querySelector("svg.pin-svg"),
    "EdgePin SVG ruler mounted via createElementNS",
  );
  assert.equal(sr.querySelectorAll(".lifetime-panel .scale-chip").length, 3);
  assert.ok(sr.querySelector(".lifetime-panel").textContent.includes("1.8 V"));
  assert.equal(sr.querySelectorAll(".req-grid > .req-cell").length, 3);
  assert.ok(sr.querySelector(".child-card.is-variant"));
  assert.ok(
    sr.querySelector(
      '.kv-row[data-field="param:driver:child:inv_x3:substage:child:mid:leaf:child:leaf:deep_fingers"]',
    ),
    "depth-3 child parameter renders in live view without silent depth cutoff",
  );
  assert.equal(
    sr.querySelector("details.unset-opt summary .count").textContent,
    "1",
  );

  // No leaked globals on window.
  assert.deepEqual(
    Object.keys(dom.window).filter((k) => /ledare|parametersView/i.test(k)),
    [],
  );
  assertCleanConsole(problems);
  dom.window.close();
});

test("inline fold drawers allow only one open at a time, keep HTML focus on the row button, cross-probe root/child/net into schematic selection, and close on Escape", async () => {
  for (const motion of ["no-preference", "reduce"]) {
    const { dom, problems } = await loadHtml(PAGE_HTML, { motion });
    const sr = shadowOf(dom);

    // Receiving schematic view mocks (root and child module) driven through
    // schematic_view's real `followed()` selection matcher.
    const rootSchemHost = dom.window.document.createElement("div");
    rootSchemHost.id = "schem-root";
    rootSchemHost.setAttribute(
      "data-probe-group",
      "//fixture:fixture_four_tracks@pdkA",
    );
    const rootSchemView = {
      root: rootSchemHost,
      data: { parts: ["M1", "M2", "M0"], nets: ["inp", "inn", "vdd"] },
    };
    const childSchemHost = dom.window.document.createElement("div");
    childSchemHost.id = "schem-child";
    childSchemHost.setAttribute("data-probe-group", "//fixture:inv_x3@pdkA");
    const childSchemView = {
      root: childSchemHost,
      data: { parts: ["MN", "MP"], nets: ["a", "y"] },
    };

    const probed = [];
    dom.window.addEventListener("ledare:select", (ev) => {
      probed.push(ev.detail);
    });

    // 1. Open MOSFET row & verify focus + derived metrics + root part cross-probe
    const inputRow = sr.querySelector('tr.mrow[data-field="param:input"]');
    const inputBtn = inputRow.querySelector("button.pv-disc");
    inputRow.click();
    await tick(dom);
    assert.equal(inputBtn.getAttribute("aria-expanded"), "true");
    assert.equal(
      sr.activeElement,
      inputBtn,
      "clicking a row focuses its disclosure button",
    );
    const inputWrap = sr.querySelector('.dwrap[data-field="param:input"]');
    assert.equal(inputWrap.classList.contains("shut"), false);
    assert.ok(inputWrap.textContent.includes("W_finger = 2 \u00b5m"));
    assert.ok(
      inputWrap.textContent.includes("The NMOS input pair, M1 and M2."),
    );
    const partChip = inputWrap.querySelector("button.part-chip");
    assert.ok(partChip, "part chip rendered");
    assert.equal(partChip.textContent, "M1");
    partChip.click();
    await tick(dom);
    assert.equal(probed.length, 1);
    assert.deepEqual(
      schematicFollowed(rootSchemView, probed[0], null),
      { kind: "part", name: "M1" },
      "root schematic selects M1 from MOSFET part chip",
    );
    assert.equal(
      schematicFollowed(childSchemView, probed[0], null),
      null,
      "child schematic ignores root group event",
    );

    // 2. Open EdgePin row & verify port chip emits kind:"net" selected by schematic
    const pinsStrip = sr.querySelector('.pin-strip[data-field="param:pins"]');
    pinsStrip.click();
    await tick(dom);
    const pinsWrap = sr.querySelector('.dwrap[data-field="param:pins"]');
    const inpChip = pinsWrap.querySelector("button.part-chip");
    assert.equal(inpChip.textContent, "inp");
    inpChip.click();
    await tick(dom);
    assert.equal(probed.length, 2);
    assert.equal(probed[1].kind, "net");
    assert.equal(probed[1].name, "inp");
    assert.deepEqual(
      schematicFollowed(rootSchemView, probed[1], null),
      { kind: "net", name: "inp" },
      "root schematic selects port net inp from EdgePin chip",
    );

    // 3. Open Waiver card -> closes previously open drawer (single-open)
    const scBox = sr.querySelector(
      '.waiver-box[data-field="param:single_cuts"]',
    );
    const scBtn = scBox.querySelector("button.pv-disc");
    scBox.click();
    await tick(dom);
    assert.equal(
      inputBtn.getAttribute("aria-expanded"),
      "false",
      "opening a second drawer closes the first",
    );
    assert.equal(scBtn.getAttribute("aria-expanded"), "true");
    assert.equal(sr.activeElement, scBtn);
    assert.equal(
      sr.querySelectorAll('button.pv-disc[aria-expanded="true"]').length,
      1,
    );
    const scWrap = sr.querySelector('.dwrap[data-field="param:single_cuts"]');
    assert.equal(scWrap.querySelectorAll(".via-chip").length, 12 + 1);
    const viasBtn = scWrap.querySelector("button.show-vias");
    assert.equal(viasBtn.textContent, "Show all 16 vias");
    viasBtn.click();
    await tick(dom);
    assert.equal(scWrap.querySelectorAll(".via-chip").length, 16 + 1);
    assert.equal(viasBtn.textContent, "Show first 12");

    // 4. Open right-column Quantity cell via its disclosure button -> closes Waiver
    const loadCell = sr.querySelector('.req-cell[data-field="req:load"]');
    const loadBtn = loadCell.querySelector("button.pv-disc");
    loadBtn.click();
    await tick(dom);
    assert.equal(scBtn.getAttribute("aria-expanded"), "false");
    assert.equal(loadBtn.getAttribute("aria-expanded"), "true");
    assert.equal(sr.activeElement, loadBtn);
    const loadWrap = sr.querySelector('.dwrap[data-field="req:load"]');
    assert.equal(loadWrap.classList.contains("shut"), false);
    assert.ok(loadWrap.textContent.includes("dim: F"));

    // 5. Clicking the same open row again closes it while preserving HTML focus
    loadCell.click();
    await tick(dom);
    assert.equal(loadBtn.getAttribute("aria-expanded"), "false");
    assert.equal(
      sr.activeElement,
      loadBtn,
      "closing a row keeps HTML focus on its disclosure button",
    );

    // 6. Open child block variant field -> chip emits child's OWN probe group
    const childWn = sr.querySelector(
      '.child-card .kv-row[data-field="param:driver:child:inv_x3:wn"]',
    );
    assert.ok(childWn, "child variant field present");
    childWn.click();
    await tick(dom);
    const childWrap = sr.querySelector(
      '.dwrap[data-field="param:driver:child:inv_x3:wn"]',
    );
    assert.equal(childWrap.classList.contains("shut"), false);
    assert.ok(childWrap.textContent.includes("Changed from inv:"));
    const childChip = childWrap.querySelector("button.part-chip");
    assert.equal(childChip.textContent, "MN");
    childChip.click();
    await tick(dom);
    assert.equal(probed.length, 3);
    assert.equal(probed[2].group, "//fixture:inv_x3@pdkA");
    assert.deepEqual(
      schematicFollowed(childSchemView, probed[2], null),
      { kind: "part", name: "MN" },
      "child module schematic selects MN from child-stage chip",
    );
    assert.equal(
      schematicFollowed(rootSchemView, probed[2], null),
      null,
      "root schematic does not hijack child module selection",
    );

    // 7. Open depth-3 child parameter, then press Escape -> closes & keeps focus
    const deepRow = sr.querySelector(
      '.kv-row[data-field="param:driver:child:inv_x3:substage:child:mid:leaf:child:leaf:deep_fingers"]',
    );
    assert.ok(deepRow, "depth-3 child field present");
    const deepBtn = deepRow.querySelector("button.pv-disc");
    deepRow.click();
    await tick(dom);
    const deepWrap = sr.querySelector(
      '.dwrap[data-field="param:driver:child:inv_x3:substage:child:mid:leaf:child:leaf:deep_fingers"]',
    );
    assert.equal(deepWrap.classList.contains("shut"), false);
    assert.ok(deepWrap.textContent.includes("Depth-3 child parameter."));

    sr.querySelector(".pv-root").dispatchEvent(
      new dom.window.KeyboardEvent("keydown", {
        key: "Escape",
        bubbles: true,
        cancelable: true,
      }),
    );
    await tick(dom);
    assert.equal(
      sr.querySelectorAll('[aria-expanded="true"]').length,
      0,
      "Escape immediately clears aria-expanded on the open row",
    );
    assert.equal(
      sr.activeElement,
      deepBtn,
      "Escape returns HTML focus to the closed row's disclosure button",
    );
    if (motion === "no-preference") {
      await new Promise((r) => dom.window.setTimeout(r, 300));
    }
    assert.equal(
      sr.querySelectorAll(".dwrap:not(.shut)").length,
      0,
      "Escape closes the open inline drawer",
    );
    assert.equal(
      sr.querySelectorAll(".frozen").length,
      0,
      "Frozen closing snapshots are cleaned up once shut",
    );

    assertCleanConsole(problems);
    dom.window.close();
  }
});

test("tab switching supports click, roving tabindex, and Arrow/Home/End keyboard navigation", async () => {
  const { dom, problems } = await loadHtml(PAGE_HTML);
  const sr = shadowOf(dom);

  const overview = sr.querySelector("#pv-panel-overview");
  const diff = sr.querySelector("#pv-panel-diff");
  const raw = sr.querySelector("#pv-panel-raw");
  const tabOverview = sr.querySelector("#pv-tab-overview");
  const tabDiff = sr.querySelector("#pv-tab-diff");
  const tabRaw = sr.querySelector("#pv-tab-raw");

  assert.notEqual(overview.style.display, "none");
  assert.equal(diff.style.display, "none");
  assert.equal(raw.style.display, "none");

  // ArrowRight from Overview -> Diff (roving tabindex + focus)
  tabOverview.focus();
  tabOverview.dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "ArrowRight",
      bubbles: true,
      cancelable: true,
    }),
  );
  await tick(dom);
  assert.equal(sr.activeElement, tabDiff);
  assert.equal(tabDiff.getAttribute("tabindex"), "0");
  assert.equal(tabOverview.getAttribute("tabindex"), "-1");
  assert.equal(overview.style.display, "none");
  assert.notEqual(diff.style.display, "none");
  assert.equal(diff.querySelectorAll(".diff-item").length, 2);

  // End -> .txtpb
  tabDiff.dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "End",
      bubbles: true,
      cancelable: true,
    }),
  );
  await tick(dom);
  assert.equal(sr.activeElement, tabRaw);
  assert.notEqual(raw.style.display, "none");
  assert.equal(raw.querySelectorAll(".code-grid").length, 2);
  assert.ok(
    raw.querySelector("a-at"),
    "Arborium syntax-highlighted textproto field names present",
  );
  assert.ok(
    raw.querySelector("a-n"),
    "Arborium syntax-highlighted textproto numbers/enums present",
  );

  // ArrowLeft -> Diff, Home -> Overview
  tabRaw.dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "ArrowLeft",
      bubbles: true,
      cancelable: true,
    }),
  );
  await tick(dom);
  assert.equal(sr.activeElement, tabDiff);
  tabDiff.dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "Home",
      bubbles: true,
      cancelable: true,
    }),
  );
  await tick(dom);
  assert.equal(sr.activeElement, tabOverview);
  assert.notEqual(overview.style.display, "none");

  assertCleanConsole(problems);
  dom.window.close();
});

test("plain NoParameters/NoRequirements block keeps Overview + .txtpb tabs, omits Diff, and renders clean empty notes", async () => {
  const { dom, problems } = await loadHtml(PLAIN_HTML);
  const sr = shadowOf(dom, "fixture-plain");
  assertCleanConsole(problems);
  const tabIds = Array.from(
    sr.querySelectorAll('.bar > .seg.mode button[role="tab"]'),
  ).map((b) => b.dataset.tab);
  assert.deepEqual(tabIds, ["overview", "raw"]);
  const notes = Array.from(sr.querySelectorAll(".empty-note")).map(
    (e) => e.textContent,
  );
  assert.deepEqual(notes, [
    "This block states no parameter fields.",
    "This spec states no requirement fields.",
  ]);
  dom.window.close();
});

test("composable fragment carries Declarative Shadow DOM live template, Arborium highlighting, inline JSON, and no static fallback", async () => {
  const { dom, problems } = await loadHtml(FRAGMENT_HTML, {
    runScripts: "outside-only",
  });
  assertCleanConsole(problems);
  const host = dom.window.document.getElementById("fixture-params");
  const tpl = host.querySelector('template[shadowrootmode="open"]');
  assert.ok(tpl, "declarative shadow root template exists");
  assert.equal(
    tpl.content.querySelector(".static"),
    null,
    "no static fallback container emitted",
  );
  const liveTpl = tpl.content.querySelector("template.live");
  assert.ok(liveTpl, "Alpine live template present");
  assert.ok(
    liveTpl.content.querySelector("#pv-panel-raw a-at"),
    "Arborium-highlighted textproto embedded in raw tab",
  );
  const jsonEl = host.querySelector(':scope > script[type="application/json"]');
  assert.ok(jsonEl, "inline JSON payload present");
  const payload = JSON.parse(jsonEl.textContent);
  assert.equal(payload.parameters.short_name, "FixtureParameters");
  dom.window.close();
});

test("mountPinRuler renders separate labeled SVG rulers when pins span multiple edges", async () => {
  const { dom, problems } = await loadHtml(
    "<!DOCTYPE html><body><div id='slot'></div></body>",
    {
      runScripts: "outside-only",
    },
  );
  const slot = dom.window.document.getElementById("slot");
  mountPinRuler(slot, {
    is_cleared: false,
    rulers: [
      {
        edge_label: "bottom edge (x)",
        aria_label: "bottom edge (x): inp \u2212650 nm",
        zero_x: 160,
        ticks: [{ port: "inp", label: "inp \u2212650 nm", x: 78 }],
      },
      {
        edge_label: "left edge (y)",
        aria_label: "left edge (y): inn +650 nm",
        zero_x: 160,
        ticks: [{ port: "inn", label: "inn +650 nm", x: 242 }],
      },
    ],
  });
  const groups = Array.from(slot.querySelectorAll(".pin-ruler-group"));
  assert.equal(groups.length, 2);
  assert.deepEqual(
    groups.map((g) => g.querySelector(".pin-ruler-edge").textContent),
    ["bottom edge (x)", "left edge (y)"],
  );
  const svgs = Array.from(slot.querySelectorAll("svg.pin-svg"));
  assert.equal(svgs.length, 2);
  assert.equal(
    svgs[0].getAttribute("aria-label"),
    "bottom edge (x): inp \u2212650 nm",
  );
  assert.equal(
    svgs[1].getAttribute("aria-label"),
    "left edge (y): inn +650 nm",
  );
  assertCleanConsole(problems);
  dom.window.close();
});

test("mountPinRuler staggers overlapping labels on the same edge onto separate rows", async () => {
  const { dom, problems } = await loadHtml(
    "<!DOCTYPE html><body><div id='slot'></div></body>",
    {
      runScripts: "outside-only",
    },
  );
  const slot = dom.window.document.getElementById("slot");
  mountPinRuler(slot, {
    is_cleared: false,
    rulers: [
      {
        edge_label: "bottom edge (x)",
        aria_label:
          "bottom edge (x): a +1 \u00b5m, b +2 \u00b5m, far +100 \u00b5m",
        zero_x: 160,
        ticks: [
          { port: "a", label: "a +1 \u00b5m", x: 160.82 },
          { port: "b", label: "b +2 \u00b5m", x: 161.64 },
          { port: "far", label: "far +100 \u00b5m", x: 242.0 },
        ],
      },
    ],
  });
  const svg = slot.querySelector("svg.pin-svg");
  assert.ok(svg, "svg mounted");
  assert.equal(svg.getAttribute("viewBox"), "0 0 320 45");
  const texts = Array.from(svg.querySelectorAll("text"));
  const labelA = texts.find((t) => t.textContent === "a +1 \u00b5m");
  const labelB = texts.find((t) => t.textContent === "b +2 \u00b5m");
  const labelFar = texts.find((t) => t.textContent === "far +100 \u00b5m");
  assert.ok(labelA && labelB && labelFar, "all three labels rendered");
  assert.notEqual(
    labelA.getAttribute("y"),
    labelB.getAttribute("y"),
    "closely spaced labels must sit on distinct rows",
  );
  assert.equal(labelA.getAttribute("y"), "29");
  assert.equal(labelB.getAttribute("y"), "41");
  assert.equal(labelFar.getAttribute("y"), "29");
  assertCleanConsole(problems);
  dom.window.close();
});

test("mountPinRuler packs dense clustered ticks without overlap in O(N log N)", async () => {
  const { dom, problems } = await loadHtml(
    "<!DOCTYPE html><body><div id='slot'></div></body>",
    {
      runScripts: "outside-only",
    },
  );
  const slot = dom.window.document.getElementById("slot");
  const ticks = [];
  for (let i = 0; i < 400; i += 1) {
    ticks.push({
      port: `p${i}`,
      label: `p${i} +${i} nm`,
      x: 160 + (i / 400) * 3,
    });
  }
  ticks.push({ port: "far", label: "far +100 \u00b5m", x: 290 });
  // Also include a wide label slightly right of a narrow label to confirm
  // left-edge sorting prevents leftward overlap on row 0.
  ticks.push({ port: "left_a", label: "a", x: 30 });
  ticks.push({ port: "left_b", label: "very_wide_pin_name_0", x: 60 });

  mountPinRuler(slot, {
    is_cleared: false,
    rulers: [
      {
        edge_label: "bottom edge (x)",
        aria_label: "dense cluster",
        zero_x: 160,
        ticks,
      },
    ],
  });
  const svg = slot.querySelector("svg.pin-svg");
  assert.ok(svg, "svg mounted");
  const texts = Array.from(svg.querySelectorAll("text"));
  assert.equal(texts.length, ticks.length);
  const byRow = new Map();
  for (const el of texts) {
    const y = Number(el.getAttribute("y"));
    const lx = Number(el.getAttribute("x"));
    const halfW = Math.max(18, el.textContent.length * 5.5 + 8) / 2;
    if (!byRow.has(y)) byRow.set(y, []);
    byRow.get(y).push([lx - halfW, lx + halfW, el.textContent]);
  }
  for (const [y, intervals] of byRow.entries()) {
    intervals.sort((a, b) => a[0] - b[0]);
    for (let i = 1; i < intervals.length; i += 1) {
      assert.ok(
        intervals[i - 1][1] <= intervals[i][0] + 1e-6,
        `row y=${y} has overlapping labels ${intervals[i - 1][2]} and ${intervals[i][2]}`,
      );
    }
  }
  assertCleanConsole(problems);
  dom.window.close();
});

test("mountPinRuler ellipsizes overlong labels to fit the 320-unit viewBox with full tooltips", async () => {
  const { dom, problems } = await loadHtml(
    "<!DOCTYPE html><body><div id='slot'></div></body>",
    {
      runScripts: "outside-only",
    },
  );
  const slot = dom.window.document.getElementById("slot");
  const longPort =
    "very_long_descriptive_differential_clock_input_port_name_positive_branch";
  const longWithCoord = `${longPort} +12.5 \u00b5m`;
  const longBare = "x".repeat(90);

  mountPinRuler(slot, {
    is_cleared: false,
    rulers: [
      {
        edge_label: "bottom edge (x)",
        aria_label: "long labels",
        zero_x: 160,
        ticks: [
          {
            port: longPort,
            coord_text: "+12.5 \u00b5m",
            label: longWithCoord,
            x: 242,
          },
          {
            port: "bare",
            label: longBare,
            x: 78,
          },
        ],
      },
    ],
  });
  const svg = slot.querySelector("svg.pin-svg");
  assert.ok(svg, "svg mounted");
  const viewBoxHeight = Number(svg.getAttribute("viewBox").split(" ")[3]);
  const allTexts = Array.from(svg.querySelectorAll("text"));
  const zeroEl = allTexts.find((el) => el.textContent === "0");
  assert.ok(zeroEl, "origin 0 tick label present when pins are away from 0");
  const texts = allTexts.filter((el) => el !== zeroEl);
  assert.equal(texts.length, 2);

  let maxBaselineY = 0;
  for (const el of texts) {
    const rendered = el.textContent;
    const chars = Array.from(rendered);
    assert.ok(
      chars.length <= 50,
      `rendered label should fit <= 50 chars, got ${chars.length}`,
    );
    const lx = Number(el.getAttribute("x"));
    const halfW = Math.max(18, chars.length * 5.5 + 8) / 2;
    assert.ok(lx - halfW >= 4 - 1e-6, `label clips left: ${lx - halfW}`);
    assert.ok(lx + halfW <= 316 + 1e-6, `label clips right: ${lx + halfW}`);
    assert.notEqual(
      el.getAttribute("y"),
      zeroEl.getAttribute("y"),
      "full-width labels spanning zero must sit below the origin 0 label",
    );
    maxBaselineY = Math.max(maxBaselineY, Number(el.getAttribute("y")));
  }
  assert.ok(
    viewBoxHeight - maxBaselineY >= 4,
    `bottom row needs >= 4 px descender clearance, got ${viewBoxHeight - maxBaselineY}`,
  );
  const coordEl = texts.find((el) => el.textContent.endsWith("+12.5 \u00b5m"));
  assert.ok(coordEl, "coordinate suffix preserved after ellipsizing");
  assert.ok(coordEl.textContent.includes("\u2026"), "ellipsis present");
  assert.equal(coordEl.getAttribute("data-tip"), longWithCoord);
  assert.equal(
    coordEl.parentElement.querySelector("title").textContent,
    longWithCoord,
  );
  const bareEl = texts.find((el) => el !== coordEl);
  assert.equal(bareEl.getAttribute("data-tip"), longBare);
  assert.equal(
    bareEl.parentElement.querySelector("title").textContent,
    longBare,
  );
  assert.notEqual(
    coordEl.getAttribute("y"),
    bareEl.getAttribute("y"),
    "two full-width labels stack onto distinct rows without overlap",
  );
  assertCleanConsole(problems);
  dom.window.close();
});
