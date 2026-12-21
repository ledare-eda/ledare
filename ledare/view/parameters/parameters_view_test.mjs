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

  // MOSFET matrix rows inside scrollable wrapper + Lifetime voltages +
  // Quantities 2-col grid + 3-level nested child cards + unset optional
  // disclosure.
  assert.ok(sr.querySelector(".mos-scroll > table.mos"));
  assert.equal(sr.querySelectorAll("table.mos tr.mrow").length, 3);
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

    // 2. Open Waiver card -> closes previously open drawer (single-open)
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
    assert.equal(probed.length, 2);
    assert.equal(probed[1].group, "//fixture:inv_x3@pdkA");
    assert.deepEqual(
      schematicFollowed(childSchemView, probed[1], null),
      { kind: "part", name: "MN" },
      "child module schematic selects MN from child-stage chip",
    );
    assert.equal(
      schematicFollowed(rootSchemView, probed[1], null),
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
