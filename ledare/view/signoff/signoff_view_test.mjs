// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Interactive jsdom + Alpine tests of the Rust-rendered sign-off view pages
// (`fixture_page.html`, `fixture_fragment.html`, and `fixture_two_tabs.html`),
// driving every `x-if` branch in `live()` true at least once: initial mount
// with zero console errors, no focus bar at load, two-tab switcher, order
// toggle, closed legend and left-out disclosures, Worst `"+N"` tooltip, row
// details (`unfinishing`, `unjoined_result`, `estimates`, fallback
// `checked_by.chips` on opted-out `Drops`, counted acceptances,
// `at_most` + `accepted_as`, folded deck member details, mixed and unheld-only
// item tables including an unheld crossing item with `note_text` alone),
// keyboard navigation including native controls (`<summary>`, buttons) and
// keyboard item picking, `openRow` scroll-into-view, tooltips, shared fold
// animations, and static no-JS fallback.

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { JSDOM, VirtualConsole } from "jsdom";

const PAGE_HTML = fs.readFileSync(
  path.join(import.meta.dirname, "fixture_page.html"),
  "utf8",
);
const FRAGMENT_HTML = fs.readFileSync(
  path.join(import.meta.dirname, "fixture_fragment.html"),
  "utf8",
);
const TWO_TABS_HTML = fs.readFileSync(
  path.join(import.meta.dirname, "fixture_two_tabs.html"),
  "utf8",
);
const NO_SHORTFALLS_HTML = fs.readFileSync(
  path.join(import.meta.dirname, "fixture_no_shortfalls.html"),
  "utf8",
);
const NO_SHORTFALLS_UNPLACED_HTML = fs.readFileSync(
  path.join(import.meta.dirname, "fixture_no_shortfalls_unplaced.html"),
  "utf8",
);
const POSTLAYOUT_SUBSET_HTML = fs.readFileSync(
  path.join(import.meta.dirname, "fixture_postlayout_subset.html"),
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
    url: "https://example.invalid/signoff.html",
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

function shadowOf(dom, id = "fixture-signoff") {
  const host = dom.window.document.getElementById(id);
  assert.ok(host, `host #${id} exists`);
  assert.ok(host.shadowRoot, `host #${id} has open shadowRoot`);
  return host.shadowRoot;
}

function rowNames(sr) {
  return Array.from(
    sr.querySelectorAll("table.lines tr.row td.check .cname"),
  ).map((el) => el.textContent);
}

function wrapOf(sr, rowId) {
  for (const tr of sr.querySelectorAll("tr.drow")) {
    if (tr.dataset.row === rowId) return tr.querySelector(".dwrap");
  }
  return null;
}

function openDetail(sr) {
  return sr.querySelector("tr.drow .dwrap:not(.shut) .dbox");
}

test("mounts live Alpine view with zero errors, tab-reachable host, no focus bar at load, closed disclosures, and shortfall/past-1/words summaries", async () => {
  const { dom, problems } = await loadHtml(PAGE_HTML);
  const host = dom.window.document.getElementById("fixture-signoff");
  assert.equal(
    host.getAttribute("tabindex"),
    null,
    "shadow host omits tabindex so Tab reaches inside the shadow tree",
  );
  const sr = shadowOf(dom);
  assertCleanConsole(problems);
  assert.equal(sr.querySelector(".static"), null, "static fallback removed");
  assert.ok(sr.querySelector(".signoff"), "live root mounted");
  assert.equal(
    sr.querySelector(".bar > .seg.mode"),
    null,
    "single-tab view does not render mode switcher",
  );
  assert.equal(
    sr.querySelector("tr.row.focus"),
    null,
    "no row has a focus bar at initial load",
  );
  assert.equal(
    sr.querySelector(".bar > .meta > .badge").textContent,
    "fixture · sky130A",
  );

  // SignoffTable.introduction prose is not rendered on the page.
  assert.ok(
    !sr
      .querySelector(".signoff")
      .textContent.includes("A line per check that a foundry's sign-off asks"),
  );

  // No top legend panel row at rest; instead the Legend button sits in `.bar`
  // immediately to the right of the order toggle, starts closed with no legend
  // box or strips mounted, toggles in place between `.bar` and `.tframe`, keeps
  // `aria-expanded` and `.active` in sync, draws all 6 shared strip marks when
  // open, and omits "Not listed" (which lives in the bottom drawer).
  assert.equal(
    sr.querySelector("details.legend-panel"),
    null,
    "live view has no top legend <details> panel row",
  );
  const orderSeg = sr
    .querySelector('button[data-order="table"]')
    .closest(".seg");
  const legendSeg = sr.querySelector(".bar > .seg.legend-seg");
  assert.ok(legendSeg, "top bar has .seg.legend-seg");
  assert.equal(
    orderSeg.nextElementSibling,
    legendSeg,
    "Legend button sits immediately to the right of the order toggle",
  );
  const legendBtn = legendSeg.querySelector('button[data-legend="toggle"]');
  assert.ok(legendBtn);
  assert.equal(legendBtn.textContent.trim(), "Legend");
  assert.equal(legendBtn.getAttribute("aria-expanded"), "false");
  assert.equal(legendBtn.classList.contains("active"), false);
  const legendWrap = sr.querySelector(".lwrap");
  assert.ok(legendWrap && legendWrap.classList.contains("shut"));
  assert.equal(
    legendWrap.nextElementSibling,
    sr.querySelector(".frame.tframe"),
    "legend opens directly above the table",
  );
  assert.equal(sr.querySelector(".legend-box"), null, "no legend box at rest");
  assert.equal(
    sr.querySelectorAll(".legend-strip .lv-strip").length,
    0,
    "no legend strips mounted at rest",
  );

  legendBtn.click();
  await tick(dom);
  assert.equal(legendBtn.getAttribute("aria-expanded"), "true");
  assert.equal(legendBtn.classList.contains("active"), true);
  assert.equal(legendWrap.classList.contains("shut"), false);
  const legendBox = sr.querySelector(".legend-box.inspector");
  assert.ok(legendBox, "legend box mounts when opened");
  assert.ok(
    legendBox.textContent.includes("for a least, figure against value"),
  );
  assert.ok(legendBox.textContent.includes("spec-held guideline"));
  assert.ok(legendBox.textContent.includes("Own transients"));
  assert.ok(!legendBox.textContent.includes("Not listed"));
  const legendStrips = legendBox.querySelectorAll(".legend-strip .lv-strip");
  assert.equal(legendStrips.length, 6, "legend renders 6 shared strip marks");
  assert.ok(
    legendBox.textContent.includes("Accepted bound"),
    "legend names the accepted bound mark",
  );
  assert.ok(
    legendBox.textContent.includes(
      "how far past its figure the block accepts an item",
    ),
    "legend explains the accepted bound mark",
  );
  assert.equal(
    legendStrips[1].querySelectorAll(".mark").length,
    1,
    "accepted bound legend strip draws a .mark",
  );
  assert.equal(
    legendStrips[5].querySelector(".bcount").textContent,
    "2",
    "beyond legend mark draws count",
  );

  legendBtn.click();
  await tick(dom);
  assert.equal(legendBtn.getAttribute("aria-expanded"), "false");
  assert.equal(legendBtn.classList.contains("active"), false);
  assert.equal(legendWrap.classList.contains("shut"), true);
  assert.equal(sr.querySelector(".legend-box"), null);

  // Bottom drawer holds left-out entries (with count), "Unchecked by the PDK",
  // and "Not listed".
  const leftOut = sr.querySelector("details.left-out.inspector");
  assert.ok(leftOut);
  assert.equal(leftOut.open, false);
  assert.equal(leftOut.querySelector("summary .count").textContent, "2");
  const uncheckedPdk = leftOut.querySelector(".unchecked-pdk");
  assert.ok(uncheckedPdk);
  assert.equal(
    uncheckedPdk.querySelector("h5").textContent,
    "Unchecked by the PDK",
  );
  const uncheckedItems = Array.from(
    uncheckedPdk.querySelectorAll(".rest-item"),
  ).map((el) => ({
    check: el.querySelector("dt").textContent,
    reason: el.querySelector("dd").textContent,
    codes: Array.from(el.querySelectorAll("dd code")).map((c) => c.textContent),
  }));
  assert.deepEqual(uncheckedItems, [
    {
      check: "Aging",
      reason: "SkyWater gives no figure for hot carriers, BTI or TDDB",
      codes: ["BTI", "TDDB"],
    },
    {
      check: "Self-heating",
      reason: "SkyWater gives no thermal resistances",
      codes: [],
    },
  ]);
  // Unimplemented entries never appear as rows among findings.
  const tableChecks = Array.from(sr.querySelectorAll("tr.row .cname")).map(
    (el) => el.textContent,
  );
  assert.ok(!tableChecks.includes("Aging"));
  assert.ok(!tableChecks.includes("Self-heating"));
  assert.ok(
    leftOut.querySelector(".not-listed h5").textContent === "Not listed",
  );
  assert.ok(
    leftOut
      .querySelector(".not-listed p")
      .textContent.includes("pads, ESD, I/O latch-up"),
  );

  // Share cell of every held row draws a `.lv-strip` on the shared scale;
  // shortfall rows show shortfall + acceptance subline (omitting "(none/not accepted)"
  // when no item of the line is accepted); OK rows with dots past 1 explain them
  // in a muted caption; unheld rows show `sentences[0].words` regardless of
  // sentence kind (keeping the shortfall prefix where over > 0).
  const supShare = sr.querySelector(
    'tr.row[data-row="rule:voltages:supply"] td.sharecell',
  );
  assert.ok(
    supShare.querySelector(".lv-strip"),
    "Voltages: supply draws .lv-strip",
  );
  assert.equal(
    supShare.querySelector(".share-sub").textContent.trim(),
    "1 falls short",
    "unaccepted shortfall on a line with no accepted item omits '(not accepted)'",
  );
  const vShare = sr.querySelector(
    'tr.row[data-row="rule:voltages:gate and channel"] td.sharecell',
  );
  const vStrip = vShare.querySelector(".lv-strip");
  assert.ok(vStrip, "Voltages draws shared .lv-strip");
  assert.equal(vStrip.querySelectorAll(".dot").length, 11);
  const vMarks = Array.from(vStrip.querySelectorAll(".mark"));
  assert.equal(
    vMarks.length,
    2,
    "Voltages row strip draws a .mark for each distinct RATIO bound (1.2 and 1.3)",
  );
  assert.equal(vMarks[0].getAttribute("data-tip"), "M2: V_GS: at most 1.2");
  assert.equal(vMarks[1].getAttribute("data-tip"), "M1: V_GB: at most 1.3");
  assert.ok(
    vShare.textContent.includes("2 fall short (all accepted)"),
    vShare.textContent,
  );
  const tapHeld = sr.querySelector(
    'tr.row[data-row="rule:tap_distance"] td.held .held-clamp',
  );
  assert.ok(tapHeld, "non-empty Held to uses .held-clamp");
  assert.equal(tapHeld.getAttribute("data-tip"), "\u2264 6 \u00b5m");
  const tapMore = sr.querySelector(
    'tr.row[data-row="rule:tap_distance"] td.worst span.dim',
  );
  assert.ok(tapMore, "Tap distance Worst column renders +1 from Worst.items");
  assert.equal(tapMore.textContent, "+1");
  assert.equal(
    tapMore.getAttribute("data-tip"),
    "1 other item at table worst 0.88: M7",
  );
  const trShare = sr.querySelector(
    'tr.row[data-row="rule:voltages:transients"] td.sharecell',
  );
  assert.ok(
    trShare.textContent.includes("2 past 1 (block's transient figure)"),
    trShare.textContent,
  );
  assert.ok(trShare.querySelector(".share-sub .dim"));
  const jShare = sr.querySelector(
    'tr.row[data-row="rule:voltages:junctions"] td.sharecell',
  );
  assert.ok(
    jShare.textContent.includes("1 past 1 (within tolerance)"),
    jShare.textContent,
  );
  assert.ok(jShare.querySelector(".share-sub .dim"));
  const resShare = sr.querySelector(
    'tr.row[data-row="rule:resistor_currents"] td.sharecell',
  );
  const resStrip = resShare.querySelector(".lv-strip");
  assert.ok(resStrip, "Resistor currents draws shared .lv-strip");
  assert.equal(resStrip.querySelectorAll(".dot").length, 1);
  assert.ok(
    resStrip.getAttribute("data-tip").includes("1 held of 2"),
    resStrip.getAttribute("data-tip"),
  );
  const drcShare = sr.querySelector('tr.row[data-row="rule:drc"] td.sharecell');
  assert.equal(drcShare.querySelector(".lv-strip"), null);
  assert.ok(
    drcShare.textContent.includes("No violations"),
    drcShare.textContent,
  );
  const npShare = sr.querySelector(
    'tr.row[data-row="rule:narrow_poly"] td.sharecell',
  );
  assert.equal(npShare.querySelector(".lv-strip"), null);
  assert.ok(
    npShare.textContent.includes(
      "Over the activity cycling, unchecked: holds DC states alone",
    ),
    npShare.textContent,
  );
  const padsShare = sr.querySelector(
    'tr.row[data-row="guideline:DMF.5"] td.sharecell',
  );
  assert.equal(padsShare.querySelector(".lv-strip"), null);
  assert.ok(
    padsShare.textContent.includes("2 fall short (all accepted)"),
    padsShare.textContent,
  );
  assert.ok(
    padsShare.textContent.includes(
      "2 on generated landings left without a pad: poly-to-diffusion spacing",
    ),
    padsShare.textContent,
  );

  // No leaked globals on window.
  assert.deepEqual(
    Object.keys(dom.window).filter((k) => /ledare|signoff/i.test(k)),
    [],
  );
  assertCleanConsole(problems);
  dom.window.close();
});

test("two-tab payload renders mode switcher and switches tabs cleanly without Alpine errors", async () => {
  const { dom, problems } = await loadHtml(TWO_TABS_HTML);
  const sr = shadowOf(dom);
  assertCleanConsole(problems);

  const tabBtns = Array.from(
    sr.querySelectorAll('.bar > .seg.mode button[role="tab"]'),
  );
  assert.equal(tabBtns.length, 2);
  assert.equal(tabBtns[0].getAttribute("aria-selected"), "true");
  assert.equal(tabBtns[1].getAttribute("aria-selected"), "false");

  tabBtns[1].click();
  await tick(dom);
  assert.equal(tabBtns[0].getAttribute("aria-selected"), "false");
  assert.equal(tabBtns[1].getAttribute("aria-selected"), "true");
  assert.equal(sr.querySelector(".tab-panel").style.display, "none");
  assert.equal(
    sr.querySelector(".bar > .seg.legend-seg").style.display,
    "none",
    "Legend button hides off the Lines tab",
  );

  tabBtns[0].click();
  await tick(dom);
  assert.equal(tabBtns[0].getAttribute("aria-selected"), "true");
  assert.notEqual(sr.querySelector(".tab-panel").style.display, "none");
  assert.notEqual(
    sr.querySelector(".bar > .seg.legend-seg").style.display,
    "none",
    "Legend button shows again on the Lines tab",
  );
  assertCleanConsole(problems);
  dom.window.close();
});

test("order toggle switches between Table order and Attention first without errors", async () => {
  const { dom, problems } = await loadHtml(PAGE_HTML);
  const sr = shadowOf(dom);
  const tableBtn = sr.querySelector('button[data-order="table"]');
  const attnBtn = sr.querySelector('button[data-order="attention"]');
  assert.equal(tableBtn.getAttribute("aria-pressed"), "true");

  attnBtn.click();
  await tick(dom);
  assert.equal(attnBtn.getAttribute("aria-pressed"), "true");
  assert.deepEqual(rowNames(sr), [
    "Voltages: gate and channel",
    "Voltages: supply",
    "Antenna",
    "Gaps held equal",
    "Drops",
    "Poly currents",
    "Narrow poly",
    "Voltages: transients",
    "Voltages: junctions",
    "Tap distance",
    "Symmetry",
    "Resistor currents",
    "DRC",
    "Matching",
    "Redundant cuts",
    "Route end pads",
    "Child metal width",
    "Contact coverage",
    "The guideline deck's other outputs",
  ]);

  tableBtn.click();
  await tick(dom);
  assert.deepEqual(rowNames(sr), [
    "DRC",
    "Antenna",
    "Matching",
    "Symmetry",
    "Drops",
    "Tap distance",
    "Voltages: supply",
    "Voltages: gate and channel",
    "Voltages: junctions",
    "Voltages: transients",
    "Resistor currents",
    "Gaps held equal",
    "Poly currents",
    "Narrow poly",
    "Contact coverage",
    "Redundant cuts",
    "The guideline deck's other outputs",
    "Route end pads",
    "Child metal width",
  ]);
  assertCleanConsole(problems);
  dom.window.close();
});

test("opening rows exercises estimates, unfinishing, unjoined_result, counted acceptances, at_most/accepted_as, mixed & unheld item tables, folded deck, and hover tooltip", async () => {
  const { dom, problems } = await loadHtml(PAGE_HTML);
  const sr = shadowOf(dom);

  // 0. Voltages: supply — failing unlisted line exercises `.failbox`.
  sr.querySelector('tr.row[data-row="rule:voltages:supply"]').click();
  await tick(dom);
  let detail = openDetail(sr);
  assert.ok(detail.querySelector(".failbox"), "failure box rendered");

  // 0b. Matching: unheld crossing item (`held: false`, no `whole`/`unchecked`/
  //     `detail`, `note_text` = "27.68 %") exercises the note_text-only readout
  //     branch and `Place.drawing`.
  sr.querySelector('tr.row[data-row="rule:matching"]').click();
  await tick(dom);
  detail = openDetail(sr);
  const matchRows = detail.querySelectorAll("table.items tbody tr");
  assert.equal(matchRows.length, 2);
  matchRows[1].click();
  await tick(dom);
  const crossingReadout =
    openDetail(sr).querySelector(".item-readout").textContent;
  assert.ok(crossingReadout.includes("27.68 %"), crossingReadout);
  assert.ok(crossingReadout.includes("kind: crossing"), crossingReadout);
  assert.ok(
    crossingReadout.includes("place: devices M1, M2, drawing first"),
    crossingReadout,
  );
  assert.ok(crossingReadout.includes("shielded return"), crossingReadout);

  // 0c. Drops (opted out): empty `Line.by` with non-empty `CheckedBy.groups`
  //     renders "What checked it" with group chips carrying their levels.
  sr.querySelector('tr.row[data-row="rule:drops"]').click();
  await tick(dom);
  detail = openDetail(sr);
  const dropChips = Array.from(detail.querySelectorAll(".cb-chips .chip")).map(
    (el) => el.textContent,
  );
  assert.deepEqual(dropChips, ["M1+M2 (precise)", "M3+M4 (moderate)"]);
  assert.ok(
    Array.from(detail.querySelectorAll("h5"))
      .map((h) => h.textContent)
      .includes("What checked it"),
  );

  // 1. Voltages: gate and channel — estimates list, unfinishing banner,
  //    worst 8 / all 11, item pick with accepted_as, places, and reason.
  sr.querySelector('tr.row[data-row="rule:voltages:gate and channel"]').click();
  await tick(dom);
  detail = openDetail(sr);
  assert.ok(detail.textContent.includes("estimated_gate_body_voltage"));
  assert.ok(detail.textContent.includes("PDK package's: core: nmos = 1.95 V"));
  assert.ok(detail.querySelector(".unfin"), "unfinishing banner rendered");
  assert.ok(detail.textContent.includes("marks the block unfinished"));
  assert.equal(detail.querySelectorAll("table.items tbody tr").length, 8);

  detail.querySelector('button[data-toggle="all"]').click();
  await tick(dom);
  assert.equal(
    openDetail(sr).querySelectorAll("table.items tbody tr").length,
    11,
  );

  // Keyboard Enter on focused item row picks it and shows quantity, places, accepted_as, and reason;
  // item rows show only name + acceptance chip (no repeated quantity/role tag), with state under name.
  const firstItem = openDetail(sr).querySelector("table.items tbody tr");
  assert.equal(firstItem.getAttribute("tabindex"), "0");
  assert.equal(firstItem.querySelector(".it-tag"), null);
  assert.equal(
    firstItem.querySelector("td.it-name .it-head code").textContent,
    "M1: V_GB",
  );
  const firstItemMarks = firstItem.querySelectorAll(
    "td.it-strip .lv-strip .mark",
  );
  assert.equal(
    firstItemMarks.length,
    1,
    "RATIO-bounded item draws its own .mark on its strip",
  );
  assert.equal(
    firstItemMarks[0].getAttribute("data-tip"),
    "M1: V_GB: at most 1.3",
  );
  const allItemRows = openDetail(sr).querySelectorAll("table.items tbody tr");
  assert.equal(
    allItemRows[1].querySelectorAll("td.it-strip .lv-strip .mark").length,
    1,
    "second RATIO-bounded item draws its own .mark",
  );
  assert.equal(
    allItemRows[1]
      .querySelector("td.it-strip .lv-strip .mark")
      .getAttribute("data-tip"),
    "M2: V_GS: at most 1.2",
  );
  assert.equal(
    allItemRows[2].querySelectorAll("td.it-strip .lv-strip .mark").length,
    0,
    "unbounded item draws no .mark on its strip",
  );
  assert.equal(
    firstItem.querySelector("td.it-name .it-where").textContent,
    "idle \u00b7 ff, 125 \u00b0C",
  );
  assert.equal(
    firstItem.querySelector("td.it-name .it-where").getAttribute("data-tip"),
    "idle \u00b7 ff, 125 \u00b0C",
  );
  assert.equal(openDetail(sr).querySelector("th.th-where"), null);
  firstItem.dispatchEvent(
    new dom.window.KeyboardEvent("keydown", { key: "Enter", bubbles: true }),
  );
  await tick(dom);
  const readout = openDetail(sr).querySelector(".item-readout");
  assert.ok(readout, "item readout opened via keyboard Enter");
  assert.ok(
    readout.textContent.includes("quantity: V_GB"),
    readout.textContent,
  );
  assert.ok(
    readout.textContent.includes("place: device M1, net inn"),
    readout.textContent,
  );
  assert.ok(
    readout.textContent.includes("known violation"),
    readout.textContent,
  );
  assert.ok(
    readout.textContent.includes("inn: overshoot"),
    readout.textContent,
  );
  assert.equal(
    readout.querySelector(".ir-bound").textContent,
    "at most 1.3",
    "item readout shows bound_words beside what accepts it",
  );
  assert.ok(
    readout.textContent.includes("start-up transient"),
    readout.textContent,
  );

  // 2. Voltages: transients — rests_on.len() > 1 ("What it rests on" section, OK, no unfinishing).
  sr.querySelector('tr.row[data-row="rule:voltages:transients"]').click();
  await tick(dom);
  detail = openDetail(sr);
  const h5s = Array.from(detail.querySelectorAll("h5")).map(
    (h) => h.textContent,
  );
  assert.ok(h5s.includes("What it rests on"));
  assert.equal(detail.querySelector(".unfin"), null);

  // 3. Resistor currents: mixed held + unheld items keep prose out of numeric td.it-val.
  sr.querySelector('tr.row[data-row="rule:resistor_currents"]').click();
  await tick(dom);
  detail = openDetail(sr);
  assert.ok(
    Array.from(detail.querySelectorAll("h5"))
      .map((h) => h.textContent)
      .includes("Items (2; 1 held)"),
  );
  const itRows = detail.querySelectorAll("table.items tbody tr");
  assert.equal(itRows.length, 2);
  assert.ok(
    itRows[0].querySelector("td.it-strip .lv-strip"),
    "held item row draws single-dot .lv-strip",
  );
  assert.equal(
    itRows[0].querySelectorAll("td.it-strip .lv-strip .dot").length,
    1,
  );
  assert.equal(
    itRows[1].querySelector("td.it-strip .lv-strip"),
    null,
    "unheld item row draws no strip",
  );
  assert.ok(
    itRows[0].querySelector("td.it-val"),
    "held item uses numeric td.it-val",
  );
  assert.equal(
    itRows[1].querySelector("td.it-val"),
    null,
    "unheld item prose never enters numeric td.it-val",
  );
  const unheldNote = itRows[1].querySelector("td.it-note");
  assert.ok(
    unheldNote &&
      unheldNote.textContent.includes("no figure holds activity peaks"),
  );
  // Picking an item with `role` shows `kind: ...` in the readout box; picking
  // an unheld peak with both `unchecked` and `detail` shows BOTH in the readout.
  itRows[0].click();
  await tick(dom);
  assert.ok(
    openDetail(sr)
      .querySelector(".item-readout")
      .textContent.includes("kind: DC state"),
  );
  itRows[1].click();
  await tick(dom);
  const peakReadout = openDetail(sr).querySelector(".item-readout").textContent;
  assert.ok(peakReadout.includes("kind: activity peak"), peakReadout);
  assert.ok(
    peakReadout.includes("unchecked: no figure holds activity peaks"),
    peakReadout,
  );
  assert.ok(peakReadout.includes("1.05 µm wide"), peakReadout);

  // 3b. Gaps held equal: statement header excluded from counts/rows, exact
  //     int64 `whole` values shown in table and readout with statement context,
  //     and shortfall caption omits "(none accepted)" when no item is accepted.
  const gapsShare = sr.querySelector(
    'tr.row[data-row="rule:gaps_alike"] td.sharecell',
  );
  assert.ok(
    gapsShare.textContent.includes("2 fall short"),
    gapsShare.textContent,
  );
  assert.ok(
    !gapsShare.textContent.includes("none accepted"),
    gapsShare.textContent,
  );
  sr.querySelector('tr.row[data-row="rule:gaps_alike"]').click();
  await tick(dom);
  detail = openDetail(sr);
  assert.ok(
    Array.from(detail.querySelectorAll("h5"))
      .map((h) => h.textContent)
      .includes("Items (2)"),
  );
  const gapRows = detail.querySelectorAll("table.items tbody tr");
  assert.equal(gapRows.length, 2, "statement header not counted as a gap row");
  assert.equal(
    gapRows[0].querySelector("td.it-name .it-where").textContent,
    "X1",
  );
  assert.ok(
    gapRows[0].textContent.includes("9007199254740992 nm"),
    gapRows[0].textContent,
  );
  assert.ok(
    gapRows[1].textContent.includes("9007199254740993 nm"),
    gapRows[1].textContent,
  );
  gapRows[1].click();
  await tick(dom);
  const gapReadout = openDetail(sr).querySelector(".item-readout").textContent;
  assert.ok(gapReadout.includes("9007199254740993 nm"), gapReadout);
  assert.ok(gapReadout.includes("X1"), gapReadout);
  assert.ok(gapReadout.includes("kind: gap"), gapReadout);
  assert.ok(gapReadout.includes("symmetric"), gapReadout);

  // 4. Poly currents: unjoined_result rendered cleanly.
  sr.querySelector('tr.row[data-row="rule:poly_currents"]').click();
  await tick(dom);
  detail = openDetail(sr);
  assert.ok(
    detail.textContent.includes("Unchecked, as its exceptions file lists:"),
  );

  // 5. Contact coverage: package-reading purpose chip in detail claim.
  sr.querySelector('tr.row[data-row="guideline:contact_coverage"]').click();
  await tick(dom);
  detail = openDetail(sr);
  assert.ok(
    detail.textContent.includes("for reliability (DRC package's reading)"),
  );

  // 5b. Route end pads: counted acceptance renders its sentence, unheld-only
  //     2-col items table, and picking a finding shows its `box_nm` place.
  sr.querySelector('tr.row[data-row="guideline:DMF.5"]').click();
  await tick(dom);
  detail = openDetail(sr);
  const counted = detail.querySelector(".acc-counted");
  assert.ok(counted, "counted acceptance rendered as prose");
  assert.ok(
    counted.textContent.includes(
      "2 on generated landings left without a pad: poly-to-diffusion spacing",
    ),
  );
  assert.ok(detail.querySelector("table.items.unheld-only"));
  assert.equal(detail.querySelector("table.items th.th-share"), null);
  detail.querySelector("table.items tbody tr").click();
  await tick(dom);
  assert.ok(
    openDetail(sr)
      .querySelector(".item-readout")
      .textContent.includes("place: (1000, 2000) to (1260, 2260) nm"),
  );

  // 6. Folded guideline deck: shows notes and `by` without duplicating purpose chips when `by` is present.
  sr.querySelector('tr.row[data-folded="1"]').click();
  await tick(dom);
  detail = openDetail(sr);
  const members = detail.querySelectorAll(".deck-member");
  assert.equal(members.length, 2);
  assert.ok(members[0].textContent.includes("DF.1b"));
  assert.ok(members[0].textContent.includes("for manufacturing yield"));
  assert.ok(members[0].textContent.includes("No findings"));
  assert.equal(
    members[0].querySelectorAll(".chip").length,
    0,
    "purpose chips omitted when dl.by already states the purpose",
  );
  assert.ok(members[1].textContent.includes("for reliability"));
  assert.equal(members[1].querySelectorAll(".chip").length, 0);

  // 7. Tooltip hover / unhover via shared tip.mjs: first frame lands at
  //    clientX + 12 (never 4 px), never leaves a measurement clone behind.
  const est = sr.querySelector(
    'tr.row[data-row="rule:voltages:transients"] span.est',
  );
  est.dispatchEvent(
    new dom.window.MouseEvent("mousemove", {
      bubbles: true,
      clientX: 100,
      clientY: 120,
    }),
  );
  await tick(dom);
  assert.equal(sr.querySelectorAll(".tip").length, 1);
  const tip = sr.querySelector(".tip");
  assert.equal(tip.style.display, "block");
  assert.equal(tip.style.left, "112px");
  assert.ok(tip.textContent.includes("PDK package's"));
  // Hovering a strip mark shows its tip's words.
  const boundMark = sr.querySelector(
    'tr.row[data-row="rule:voltages:gate and channel"] .lv-strip .mark',
  );
  boundMark.dispatchEvent(
    new dom.window.MouseEvent("mousemove", {
      bubbles: true,
      clientX: 120,
      clientY: 140,
    }),
  );
  await tick(dom);
  assert.equal(tip.style.display, "block");
  assert.equal(tip.textContent, "M2: V_GS: at most 1.2");

  sr.querySelector(".signoff").dispatchEvent(
    new dom.window.MouseEvent("mouseleave", { bubbles: false }),
  );
  await tick(dom);
  assert.equal(tip.style.display, "none");

  assertCleanConsole(problems);
  dom.window.close();
});

test("native controls (<summary>, buttons) keep Enter and Space without toggling table rows, and openRow scrolls into view", async () => {
  for (const motion of ["no-preference", "reduce"]) {
    const { dom, problems } = await loadHtml(PAGE_HTML, { motion });
    const sr = shadowOf(dom);

    // Move row focus first so `this.focus` is set.
    const root = sr.querySelector(".signoff");
    root.dispatchEvent(
      new dom.window.KeyboardEvent("keydown", {
        key: "ArrowDown",
        bubbles: true,
      }),
    );
    await tick(dom);

    // Tab order puts the Legend button right after the order toggle buttons.
    const barButtons = Array.from(sr.querySelectorAll(".bar button")).map(
      (b) => b.dataset.order || b.dataset.legend,
    );
    assert.deepEqual(barButtons, ["table", "attention", "toggle"]);

    // Enter and Space on the Legend button, left-out <summary>, and order
    // button must NOT be prevented and must NOT open any table row.
    for (const sel of [
      'button[data-legend="toggle"]',
      "details.left-out > summary",
      'button[data-order="attention"]',
    ]) {
      const target = sr.querySelector(sel);
      assert.ok(target, `control ${sel} exists`);
      for (const k of ["Enter", " "]) {
        const ev = new dom.window.KeyboardEvent("keydown", {
          key: k,
          bubbles: true,
          cancelable: true,
        });
        target.dispatchEvent(ev);
        await tick(dom);
        assert.equal(
          ev.defaultPrevented,
          false,
          `${k} on ${sel} must not be swallowed`,
        );
        assert.equal(
          sr.querySelectorAll("tr.drow .dwrap:not(.shut)").length,
          0,
          `${k} on ${sel} must not toggle any row`,
        );
      }
    }

    // Escape with focus inside the open legend (or on its button) closes the
    // legend and returns focus to the Legend button without closing an open
    // table row.
    const drcRowForEsc = sr.querySelector('tr.row[data-row="rule:drc"]');
    drcRowForEsc.click();
    await tick(dom);
    const legendBtn = sr.querySelector('button[data-legend="toggle"]');
    legendBtn.click();
    await tick(dom);
    assert.equal(legendBtn.getAttribute("aria-expanded"), "true");
    const legendBox = sr.querySelector(".legend-box");
    assert.ok(legendBox);
    legendBox.focus();
    assert.equal(sr.activeElement, legendBox);
    legendBox.dispatchEvent(
      new dom.window.KeyboardEvent("keydown", {
        key: "Escape",
        bubbles: true,
        cancelable: true,
      }),
    );
    await tick(dom);
    assert.equal(legendBtn.getAttribute("aria-expanded"), "false");
    assert.equal(
      sr.activeElement,
      legendBtn,
      "Escape inside legend returns focus to Legend button",
    );
    assert.ok(
      !wrapOf(sr, "rule:drc").classList.contains("shut"),
      "Escape in legend leaves unrelated open table row open",
    );
    // Also reopen and press Escape directly on the Legend button.
    legendBtn.click();
    await tick(dom);
    assert.equal(legendBtn.getAttribute("aria-expanded"), "true");
    legendBtn.focus();
    legendBtn.dispatchEvent(
      new dom.window.KeyboardEvent("keydown", {
        key: "Escape",
        bubbles: true,
        cancelable: true,
      }),
    );
    await tick(dom);
    assert.equal(legendBtn.getAttribute("aria-expanded"), "false");
    assert.equal(sr.activeElement, legendBtn);
    // Close DRC row cleanly before checking openRow scroll below.
    drcRowForEsc.click();
    await tick(dom);

    // Clicking a Left-out button opens its row and scrolls it into view with
    // the shared reduced-motion setting.
    const drcRow = sr.querySelector('tr.row[data-row="rule:drc"]');
    const scrollCalls = [];
    drcRow.scrollIntoView = (opts) => scrollCalls.push(opts);
    sr.querySelector("details.left-out button.go-row").click();
    await tick(dom);
    assert.ok(!wrapOf(sr, "rule:drc").classList.contains("shut"));
    assert.equal(scrollCalls.length, 1);
    assert.equal(
      scrollCalls[0].behavior,
      motion === "reduce" ? "auto" : "smooth",
    );

    assertCleanConsole(problems);
    dom.window.close();
  }
});

test("row left bar follows real DOM focus on closed rows and stays while open", async () => {
  const { dom, problems } = await loadHtml(PAGE_HTML);
  const sr = shadowOf(dom);
  const root = sr.querySelector(".signoff");
  const drcRow = sr.querySelector('tr.row[data-row="rule:drc"]');
  const drcBtn = drcRow.querySelector("button.disc");
  const orderBtn = sr.querySelector('button[data-order="table"]');

  // The CSS bar uses `.open` and `:focus-within`, never a remembered `.focus` class.
  const styleText = sr.querySelector("style").textContent;
  assert.match(
    styleText,
    /tr\.row\.open\s*>\s*td\.chev/,
    "open row bar rule present",
  );
  assert.match(
    styleText,
    /tr\.row:focus-within\s*>\s*td\.chev/,
    "focus-within bar rule present",
  );
  assert.doesNotMatch(
    styleText,
    /tr\.row\.focus\s*>\s*td\.chev/,
    "no remembered .focus bar rule",
  );

  // 1. At load: no row is open and no row holds focus.
  assert.equal(sr.querySelector("tr.row.open"), null);
  assert.equal(sr.activeElement, null);

  // 2. Open a row, then blur it by focusing another control: `.open` stays.
  drcRow.click();
  await tick(dom);
  assert.ok(drcRow.classList.contains("open"));
  assert.equal(sr.activeElement, drcBtn);
  orderBtn.focus();
  await tick(dom);
  assert.equal(sr.activeElement, orderBtn);
  assert.ok(
    drcRow.classList.contains("open"),
    "open row keeps its left bar when blurred",
  );

  // 3. Close the row by clicking it: row stays focused until clicking elsewhere.
  drcRow.click();
  await tick(dom);
  assert.ok(!drcRow.classList.contains("open"));
  assert.equal(
    sr.activeElement,
    drcBtn,
    "closing a row by clicking leaves it focused",
  );
  root.focus();
  await tick(dom);
  assert.equal(
    sr.activeElement,
    root,
    "clicking/focusing elsewhere removes focus from the closed row",
  );

  // 4. Focus a closed row (as Tab does), verify the VERY FIRST ArrowDown
  //    advances to the second row (not staying on row 0), then blur away.
  const antennaBtn = sr.querySelector(
    'tr.row[data-row="rule:antenna"] button.disc',
  );
  drcBtn.focus();
  await tick(dom);
  assert.equal(sr.activeElement, drcBtn);
  drcBtn.dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "ArrowDown",
      bubbles: true,
      cancelable: true,
    }),
  );
  await tick(dom);
  assert.equal(
    sr.activeElement,
    antennaBtn,
    "first ArrowDown after tabbing onto row 0 moves to row 1",
  );
  orderBtn.focus();
  await tick(dom);
  assert.equal(sr.activeElement, orderBtn);
  assert.ok(!drcRow.classList.contains("open"));

  assertCleanConsole(problems);
  dom.window.close();
});

test("first ArrowDown right after tabbing onto row 0 at load moves immediately to row 1", async () => {
  const { dom, problems } = await loadHtml(PAGE_HTML);
  const sr = shadowOf(dom);
  const row0Btn = sr.querySelector('tr.row[data-row="rule:drc"] button.disc');
  const row1Btn = sr.querySelector(
    'tr.row[data-row="rule:antenna"] button.disc',
  );
  assert.equal(row0Btn.getAttribute("tabindex"), "0");
  // Tab onto row 0 directly from initial load (`this.focus` starts null).
  row0Btn.focus();
  await tick(dom);
  assert.equal(sr.activeElement, row0Btn);
  row0Btn.dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "ArrowDown",
      bubbles: true,
      cancelable: true,
    }),
  );
  await tick(dom);
  assert.equal(sr.activeElement, row1Btn);
  assertCleanConsole(problems);
  dom.window.close();
});

test("row details, disclosure panels, and all-items toggle animate with shared timing and stop under reduced motion", async () => {
  {
    const { dom, problems } = await loadHtml(PAGE_HTML, {
      motion: "no-preference",
    });
    const sr = shadowOf(dom);
    const settled = () => new Promise((r) => dom.window.setTimeout(r, 300));
    const vId = "rule:voltages:gate and channel";
    const tId = "rule:tap_distance";
    const vWrap = wrapOf(sr, vId);
    const tWrap = wrapOf(sr, tId);

    assert.equal(vWrap.style.transition, "");
    assert.ok(vWrap.classList.contains("shut"));

    sr.querySelector(`tr.row[data-row="${vId}"]`).click();
    await tick(dom);
    assert.match(vWrap.style.transition, /height 180ms ease-out/);
    await settled();
    assert.equal(vWrap.style.transition, "");
    assert.ok(!vWrap.classList.contains("shut"));

    const itemsWrap = vWrap.querySelector(".items-wrap");
    vWrap.querySelector('button[data-toggle="all"]').click();
    await tick(dom);
    assert.match(itemsWrap.style.transition, /height 180ms ease-out/);
    await settled();
    assert.equal(vWrap.querySelectorAll("table.items tbody tr").length, 11);

    sr.querySelector(`tr.row[data-row="${tId}"]`).click();
    await tick(dom);
    assert.match(vWrap.style.transition, /height 180ms ease-out/);
    assert.match(tWrap.style.transition, /height 180ms ease-out/);
    const frozen = vWrap.querySelector(".frozen");
    assert.ok(frozen && frozen.hasAttribute("inert"));
    await settled();
    assert.ok(vWrap.classList.contains("shut"));
    assert.equal(vWrap.querySelectorAll(".frozen").length, 0);

    // Top-bar Legend button animates `.lwrap` with the shared fold timing and
    // freezes `.legend-box` while sliding shut.
    const legendBtn = sr.querySelector('button[data-legend="toggle"]');
    const legendWrap = sr.querySelector(".lwrap");
    assert.equal(legendWrap.style.transition, "");
    assert.ok(legendWrap.classList.contains("shut"));
    legendBtn.click();
    await tick(dom);
    assert.match(legendWrap.style.transition, /height 180ms ease-out/);
    await settled();
    assert.equal(legendWrap.style.transition, "");
    assert.ok(!legendWrap.classList.contains("shut"));
    legendBtn.click();
    await tick(dom);
    assert.match(legendWrap.style.transition, /height 180ms ease-out/);
    const frozenLegend = legendWrap.querySelector(".frozen");
    assert.ok(frozenLegend && frozenLegend.hasAttribute("inert"));
    await settled();
    assert.ok(legendWrap.classList.contains("shut"));
    assert.equal(legendWrap.querySelectorAll(".frozen").length, 0);

    const det = sr.querySelector("details.left-out.inspector");
    det.querySelector("summary").click();
    await tick(dom);
    assert.match(det.style.transition, /height 180ms ease-out/);
    await settled();
    det.querySelector("summary").click();
    await tick(dom);
    assert.ok(det.classList.contains("closing"));
    assert.match(det.style.transition, /height 180ms ease-out/);
    await settled();
    assert.equal(det.open, false);
    assertCleanConsole(problems);
    dom.window.close();
  }

  {
    const { dom, problems } = await loadHtml(PAGE_HTML, { motion: "reduce" });
    const sr = shadowOf(dom);
    const vId = "rule:voltages:gate and channel";
    sr.querySelector(`tr.row[data-row="${vId}"]`).click();
    await tick(dom);
    const vWrap = wrapOf(sr, vId);
    assert.equal(vWrap.style.transition, "");
    assert.ok(!vWrap.classList.contains("shut"));
    const legendBtn = sr.querySelector('button[data-legend="toggle"]');
    const legendWrap = sr.querySelector(".lwrap");
    legendBtn.click();
    await tick(dom);
    assert.equal(legendWrap.style.transition, "");
    assert.ok(!legendWrap.classList.contains("shut"));
    legendBtn.click();
    await tick(dom);
    assert.equal(legendWrap.style.transition, "");
    assert.ok(legendWrap.classList.contains("shut"));
    assert.equal(sr.querySelectorAll(".frozen").length, 0);
    assertCleanConsole(problems);
    dom.window.close();
  }
});

test("clicking a strip dot opens the row without toggling, expands all items when past 8, marks the dot via setPick, and table picks mark the strip dot", async () => {
  const { dom, problems } = await loadHtml(PAGE_HTML);
  const sr = shadowOf(dom);
  const vRowId = "rule:voltages:gate and channel";
  const vRow = sr.querySelector(`tr.row[data-row="${vRowId}"]`);
  const vStrip = vRow.querySelector("td.sharecell .lv-strip");
  assert.ok(vStrip, "Voltages row has shared .lv-strip");
  const dots = Array.from(vStrip.querySelectorAll(".dot"));
  assert.equal(dots.length, 11);

  // Visual stacking order places the lowest-share item (`M11: V_GS`, item index 10)
  // first and the worst item (`M1: V_GB`, item index 0) last.
  assert.ok(dots[0].getAttribute("data-tip").includes("M11: V_GS"));
  assert.ok(dots[10].getAttribute("data-tip").includes("M1: V_GB"));
  assert.ok(dots[10].classList.contains("w"));

  // Clicking dot 0 (item index 10, beyond the initial 8) opens the row, expands
  // all 11 items, marks dot 0 with `.pick`, and shows M11's readout.
  dots[0].click();
  await tick(dom);
  assert.ok(vRow.classList.contains("open"), "dot click opens row");
  assert.ok(!wrapOf(sr, vRowId).classList.contains("shut"));
  assert.ok(dots[0].classList.contains("pick"), "setPick marks clicked dot");
  const detail = openDetail(sr);
  const itemRows = detail.querySelectorAll("table.items tbody tr.item-row");
  assert.equal(itemRows.length, 11, "all 11 items expanded for index >= 8");
  assert.ok(itemRows[10].classList.contains("pick"));
  assert.equal(
    itemRows[10].querySelectorAll("td.it-strip .lv-strip .dot").length,
    1,
    "each held item row draws its single-dot strip",
  );
  assert.ok(
    detail.querySelector(".item-readout").textContent.includes("M11: V_GS"),
  );

  // Clicking another dot (dot 10, worst item M1) while the row is ALREADY open
  // switches the pick WITHOUT toggling the row closed (`isPickClick`).
  dots[10].click();
  await tick(dom);
  assert.ok(
    vRow.classList.contains("open"),
    "dot click does not close open row",
  );
  assert.ok(!dots[0].classList.contains("pick"));
  assert.ok(dots[10].classList.contains("pick"));
  assert.ok(
    openDetail(sr)
      .querySelector(".item-readout")
      .textContent.includes("M1: V_GB"),
  );

  // Picking a different item in the table (index 1, `M2: V_GS`) updates the dot
  // pick mark on the row's strip via `setPick`.
  const tableRows = openDetail(sr).querySelectorAll(
    "table.items tbody tr.item-row",
  );
  tableRows[1].click();
  await tick(dom);
  const pickedDot = vStrip.querySelector(".dot.pick");
  assert.ok(pickedDot, "table pick marks dot on row strip");
  assert.ok(pickedDot.getAttribute("data-tip").includes("M2: V_GS"));

  assertCleanConsole(problems);
  dom.window.close();
});

test("clicking a deep dot in a closed row scrolls to its item only after the opening fold finishes", async () => {
  const scrollCalls = [];
  for (const motion of ["no-preference", "reduce"]) {
    scrollCalls.length = 0;
    const { dom, problems } = await loadHtml(PAGE_HTML, { motion });
    const sr = shadowOf(dom);
    const vRowId = "rule:voltages:gate and channel";
    const vWrap = wrapOf(sr, vRowId);
    const origScroll = dom.window.HTMLElement.prototype.scrollIntoView;
    dom.window.HTMLElement.prototype.scrollIntoView = function (opts) {
      scrollCalls.push({
        tag: this.tagName,
        idx: this.dataset ? this.dataset.itemIndex : null,
        opts,
      });
    };
    const dots = Array.from(
      sr.querySelectorAll(`tr.row[data-row="${vRowId}"] .lv-strip .dot`),
    );
    // Click dot 0 (`M11: V_GS`, item index 10) while the row is closed.
    dots[0].click();
    await tick(dom);
    if (motion === "no-preference") {
      // Fold is still mid-transition; item reveal must wait until it finishes.
      assert.match(vWrap.style.transition, /height 180ms ease-out/);
      assert.equal(
        scrollCalls.length,
        0,
        "item must not scrollIntoView while detail wrapper is still sliding open",
      );
      await new Promise((r) => dom.window.setTimeout(r, 300));
      assert.equal(vWrap.style.transition, "");
    }
    assert.equal(scrollCalls.length, 1, `scrollIntoView fired (${motion})`);
    assert.equal(scrollCalls[0].idx, "10");
    assert.equal(
      scrollCalls[0].opts.behavior,
      motion === "reduce" ? "auto" : "smooth",
    );
    assert.equal(scrollCalls[0].opts.block, "center");
    dom.window.HTMLElement.prototype.scrollIntoView = origScroll;
    assertCleanConsole(problems);
    dom.window.close();
  }
});

test("bottom drawer stays present for Not listed with no count badge when no passing check leaves anything out", async () => {
  const marker = '<script type="application/json">';
  const start = PAGE_HTML.indexOf(marker) + marker.length;
  const end = PAGE_HTML.indexOf("</script>", start);
  const parsed = JSON.parse(PAGE_HTML.slice(start, end));
  assert.ok(parsed.left_out_ok.length > 0);
  parsed.left_out_ok = [];
  parsed.unimplemented = [];
  const emptyLoHtml =
    PAGE_HTML.slice(0, start) + JSON.stringify(parsed) + PAGE_HTML.slice(end);
  const { dom, problems } = await loadHtml(emptyLoHtml);
  const sr = shadowOf(dom);
  assertCleanConsole(problems);
  assert.equal(sr.querySelector(".static"), null, "live Alpine mounted");
  const leftOut = sr.querySelector("details.left-out.inspector");
  assert.ok(leftOut, "bottom drawer still rendered when left_out_ok is empty");
  assert.equal(
    leftOut.querySelector("summary .count"),
    null,
    "no 0 count badge when left_out_ok is empty",
  );
  assert.equal(leftOut.querySelector("dl.rest"), null);
  assert.equal(leftOut.querySelector(".unchecked-pdk"), null);
  assert.equal(
    leftOut.querySelector(".not-listed h5").textContent,
    "Not listed",
  );
  dom.window.close();
});

test("without Alpine, fragment retains readable static fallback holding Check, Result, What checked it, Rating, and inline resting", async () => {
  const { dom, problems } = await loadHtml(
    `<!DOCTYPE html><html><body>${FRAGMENT_HTML}</body></html>`,
  );
  const sr = shadowOf(dom);
  assertCleanConsole(problems);
  assert.equal(sr.querySelector(".signoff"), null);
  const fallback = sr.querySelector(".static");
  assert.ok(fallback);
  assert.ok(
    fallback.querySelector("details.legend-panel.inspector"),
    "static fallback keeps closed legend <details> above table",
  );
  assert.equal(
    fallback.querySelector('button[data-legend="toggle"]'),
    null,
    "static fallback omits JS Legend button",
  );
  assert.equal(
    fallback.querySelector(".lv-strip"),
    null,
    "static fallback carries words alone, no strips",
  );
  const headers = Array.from(
    fallback.querySelectorAll("table.static-lines thead th"),
  ).map((th) => th.textContent);
  assert.deepEqual(headers, ["Check", "Result", "What checked it", "Rating"]);
  const text = fallback.textContent;
  assert.ok(
    !text.includes("Accepted bound"),
    "the static page draws no strip, so its legend has no line for a mark",
  );
  for (const expected of [
    "Legend",
    "DRC",
    "KLayout's sky130A_mr.drc",
    "Tap distance",
    "Rests on: V_GB against the PDK package's rough estimate; transients against the block's own figure",
    "Voltages: gate and channel",
    "Diff spacing",
    "The DRC package's guideline deck (DF.1b); for manufacturing yield",
    "Poly spacing",
    "Left out of checks that pass",
    "Unchecked by the PDK",
    "Aging",
    "SkyWater gives no figure for hot carriers, BTI or TDDB",
    "Not listed",
  ]) {
    assert.ok(
      text.includes(expected),
      `missing ${expected} in static fallback`,
    );
  }
  dom.window.close();
});

test("On the layout tab shows one placed-items list (shortfalls first), truncates groups past 8 with fold control, summarizes unplaced findings once, focuses model specs, reports missing in reader words, clears on re-pick/Escape/ledare:focus, supports roving keyboard nav, and jumps cleanly across tabs", async () => {
  const { dom, problems } = await loadHtml(TWO_TABS_HTML);
  const host = dom.window.document.getElementById("fixture-signoff");
  const sr = shadowOf(dom);
  assertCleanConsole(problems);

  // 1. Before switching to On the layout, the layout view stays in light DOM
  //    `.layout-embed` (deferred mount), no filter toggle exists in the bar,
  //    and the list is not rendered until first visit.
  const layoutHost = host.querySelector(":scope > .layout-embed .layout-view");
  assert.ok(layoutHost, "layout fragment starts in light DOM .layout-embed");
  assert.ok(layoutHost._layoutView, "stub layout view mounted");
  assert.equal(
    sr.querySelector(".layout-slot .layout-view"),
    null,
    "layout view is not moved into .layout-slot before Layout tab opens",
  );
  assert.equal(
    sr.querySelector(".bar > .seg.layout-filter"),
    null,
    "Findings | All items with a place toggle is gone",
  );
  assert.equal(
    sr.querySelectorAll("button.f-btn").length,
    0,
    "layout list DOM deferred until first Layout tab visit",
  );

  // 2. Switch to On the layout tab: bar shows ONLY the tab switch and badge
  //    (Legend and order toggle hidden), and layout view moves into `.layout-slot`.
  const tabBtns = Array.from(
    sr.querySelectorAll('.bar > .seg.mode button[role="tab"]'),
  );
  tabBtns[1].click();
  await tick(dom);
  assert.equal(
    sr.querySelector(".bar > .seg.legend-seg").style.display,
    "none",
    "Legend button belongs to Lines tab only",
  );
  const visibleBarSegs = Array.from(sr.querySelectorAll(".bar > .seg")).filter(
    (seg) => seg.style.display !== "none",
  );
  assert.equal(
    visibleBarSegs.length,
    1,
    "Layout tab top bar holds the tab switch alone (beside badge)",
  );
  assert.equal(
    sr.querySelector(".layout-slot > .layout-view"),
    layoutHost,
    "layout view moved into .layout-slot on first visit to On the layout",
  );
  assert.equal(layoutHost.style.height, "100%");
  assert.deepEqual(
    JSON.parse(JSON.stringify(layoutHost._layoutView.configureCalls)),
    [{ hideTitle: true, slimInspector: true }],
    "sign-off view opts embedded layout view into hideTitle and slimInspector via its host API",
  );

  // 3. Layout list splits into two sections:
  //    - Section 1 (shortfalls, open first): Rules before Guidelines in attention
  //      order (`Voltages: gate and channel`, then `Route end pads`).
  //    - Unplaced findings summary directly underneath section 1.
  //    - Section 3 ("The rest", closed by default behind a shared
  //      `details.f-within.inspector` disclosure with its item count).
  //    JSON stores pointer refs into `parts` rather than copying item fields.
  const dataEl = host.querySelector(':scope > script[type="application/json"]');
  const pageData = JSON.parse(dataEl.textContent);
  const rowOf = (g) => pageData.parts[g.part_index].rows[g.row_index];
  assert.equal(
    pageData.layout_groups.shortfalls[0].items[0].focus,
    undefined,
    "layout_groups.shortfalls stores pointer refs into parts, not copied item objects",
  );
  assert.equal(
    pageData.layout_groups.within[0].items[0].focus,
    undefined,
    "layout_groups.within stores pointer refs into parts, not copied item objects",
  );

  // Top line counts all placed items across both sections and shortfalls with
  // acceptance wording composed in the model (same function as the Lines tab):
  // 2 accepted in Voltages: gate and channel + 1 unaccepted in Antenna +
  // 2 unaccepted in Gaps held equal + 3 accepted in Redundant cuts +
  // 2 accepted in Route end pads + 2 unaccepted in Child metal width =
  // 12 fall short (7 accepted), plus 39 items in "The rest" = 51 items.
  assert.equal(
    sr.querySelector(".fp-count").textContent,
    "51 items \u00b7 12 fall short (7 accepted)",
  );

  const shortfallGroupEls = Array.from(
    sr.querySelectorAll('.f-group[data-section="shortfalls"]'),
  );
  const shortfallTitles = shortfallGroupEls.map(
    (g) => g.querySelector(".f-gcheck").textContent,
  );
  assert.deepEqual(
    shortfallTitles,
    pageData.layout_groups.shortfalls.map((g) => rowOf(g).check),
  );
  assert.deepEqual(shortfallTitles, [
    "Voltages: gate and channel",
    "Antenna",
    "Gaps held equal",
    "Redundant cuts",
    "Route end pads",
    "Child metal width",
  ]);
  assert.ok(
    !shortfallTitles.includes("Voltages: supply"),
    "line with no placed item has no group",
  );
  assert.equal(
    sr.querySelector(".f-noplace"),
    null,
    "no per-row 'no place' entries remain",
  );
  assert.equal(
    sr.querySelector(".fp-none-short"),
    null,
    "quiet no-shortfalls line absent when placed shortfalls exist",
  );

  // Section 3 disclosure starts closed with the exact count of passing placed items
  // and sits AFTER the unplaced findings summary in DOM order.
  const unplacedBox = sr.querySelector(".f-unplaced");
  const withinDet = sr.querySelector("details.f-within.inspector");
  assert.ok(unplacedBox, "unplaced findings summary block rendered");
  assert.ok(withinDet, "The rest disclosure rendered");
  assert.equal(withinDet.open, false, "The rest starts closed");
  assert.equal(
    withinDet.querySelector("summary .title").textContent,
    "The rest",
  );
  assert.equal(withinDet.querySelector("summary .count").textContent, "39");
  assert.ok(
    (unplacedBox.compareDocumentPosition(withinDet) &
      dom.window.Node.DOCUMENT_POSITION_FOLLOWING) !==
      0,
    "unplaced summary comes directly under shortfalls, before The rest",
  );
  const withinGroupEls = Array.from(
    withinDet.querySelectorAll('.f-group[data-section="within"]'),
  );
  const withinTitles = withinGroupEls.map(
    (g) => g.querySelector(".f-gcheck").textContent,
  );
  assert.deepEqual(
    withinTitles,
    pageData.layout_groups.within.map((g) => rowOf(g).check),
  );
  assert.ok(
    withinTitles.includes("Voltages: gate and channel"),
    "line with both shortfalls and passing items appears in both sections",
  );
  assert.ok(withinTitles.includes("Tap distance"));
  assert.ok(withinTitles.includes("Contact coverage"));

  // Entries with the same name in one group (`Route end pads`: two
  // `DMF.5_Via1_Metal1` cuts at different boxes) are told apart in the list.
  const padsGroup = sr.querySelector(
    '.f-group[data-section="shortfalls"][data-row="guideline:DMF.5"]',
  );
  assert.ok(padsGroup, "Route end pads shortfall group rendered");
  assert.equal(
    padsGroup.querySelector(".f-gshort").textContent,
    "2 of 2 fall short (all accepted)",
  );
  const gapsGroup = shortfallGroupEls.find(
    (g) => g.querySelector(".f-gcheck").textContent === "Gaps held equal",
  );
  assert.ok(gapsGroup, "Gaps held equal shortfall group rendered");
  assert.equal(
    gapsGroup.querySelector(".f-gshort").textContent,
    "2 of 2 fall short (none accepted)",
  );
  const padsTexts = Array.from(padsGroup.querySelectorAll("button.f-btn")).map(
    (b) => b.textContent.trim(),
  );
  assert.equal(padsTexts.length, 2);
  assert.notEqual(
    padsTexts[0],
    padsTexts[1],
    "same-name entries with distinct boxes must not read identically",
  );
  assert.ok(padsTexts[0].includes("1000"), padsTexts[0]);
  assert.ok(padsTexts[1].includes("3000"), padsTexts[1]);

  // `Voltages: gate and channel` has 11 placed items (2 accepted shortfalls in
  // section 1 + 9 passing items in section 3): section 1 header reports
  // "2 of 11 fall short (all accepted)" with `.warn` ink, keeps its failing
  // `.rate.notok` rating colour, and shows only its 2 shortfalls; section 3
  // group has no shortfall text, shows its rating in quiet ink (`.rate.quiet`,
  // not `.notok`/`.notf`), and truncates at 8 with "all 9".
  const gcRowId = "rule:voltages:gate and channel";
  const gcShortGroup = sr.querySelector(
    `.f-group[data-section="shortfalls"][data-row="${gcRowId}"]`,
  );
  assert.ok(
    gcShortGroup,
    "Voltages: gate and channel shortfall group rendered",
  );
  assert.equal(
    gcShortGroup.querySelector(".f-gshort").textContent,
    "2 of 11 fall short (all accepted)",
  );
  assert.ok(gcShortGroup.querySelector(".f-gshort").classList.contains("warn"));
  const gcShortRate = gcShortGroup.querySelector(".f-gtop > .rate");
  assert.ok(gcShortRate && gcShortRate.classList.contains("notok"));
  assert.equal(gcShortRate.textContent, "Not OK");
  const gcShortEntries = Array.from(gcShortGroup.querySelectorAll(".f-entry"));
  assert.equal(gcShortEntries.length, 2);
  assert.ok(gcShortEntries[0].classList.contains("over-warn"));
  const gcChip0 = gcShortEntries[0].querySelector(".acc-chip");
  assert.ok(gcChip0);
  assert.equal(gcChip0.textContent, "known violation");
  assert.ok(
    gcChip0.getAttribute("data-tip").includes("at most 1.3"),
    gcChip0.getAttribute("data-tip"),
  );
  assert.ok(
    !gcShortEntries[0].textContent.includes("at most 1.3"),
    "bound words appear only in the layout chip tip, nowhere else in the entry",
  );
  assert.ok(gcShortEntries[1].classList.contains("over-warn"));

  const gcWithinGroup = withinDet.querySelector(
    `.f-group[data-section="within"][data-row="${gcRowId}"]`,
  );
  assert.ok(gcWithinGroup, "Voltages: gate and channel within group rendered");
  const gcWithinRate = gcWithinGroup.querySelector(".f-gtop > .rate");
  assert.ok(
    gcWithinRate &&
      gcWithinRate.classList.contains("quiet") &&
      !gcWithinRate.classList.contains("notok") &&
      !gcWithinRate.classList.contains("notf"),
    "The rest group header renders the line's rating in quiet ink",
  );
  assert.equal(gcWithinRate.textContent, "Not OK");
  assert.equal(
    gcWithinGroup.querySelector(".f-gshort"),
    null,
    "within group header omits shortfall text",
  );
  assert.equal(
    gcWithinGroup.querySelectorAll("button.f-btn").length,
    8,
    "within group with > 8 items initially shows first 8",
  );
  const gcWithinEntries = Array.from(
    gcWithinGroup.querySelectorAll(".f-entry"),
  );
  assert.ok(!gcWithinEntries[0].classList.contains("over-bad"));
  assert.ok(!gcWithinEntries[0].classList.contains("over-warn"));
  assert.equal(gcWithinEntries[0].querySelector(".acc-chip"), null);

  // While section 3 is closed, roving tabindex puts `tabindex="0"` ONLY on the
  // first visible shortfall entry; every hidden entry inside `details.f-within`
  // has `tabindex="-1"`, and `<summary>` is natively tab-reachable.
  const allBtnsClosed = Array.from(sr.querySelectorAll("button.f-btn"));
  const shortBtns = Array.from(
    sr.querySelectorAll('.f-group[data-section="shortfalls"] button.f-btn'),
  );
  const withinBtnsClosed = Array.from(
    withinDet.querySelectorAll("button.f-btn"),
  );
  assert.equal(shortBtns.length, 12);
  assert.equal(
    allBtnsClosed.filter((b) => b.getAttribute("tabindex") === "0").length,
    1,
    "layout list is a single roving-tabindex tab stop",
  );
  assert.equal(shortBtns[0].getAttribute("tabindex"), "0");
  assert.ok(
    withinBtnsClosed.every((b) => b.getAttribute("tabindex") === "-1"),
    "hidden entries inside closed section are never tab stops",
  );
  const withinSummary = withinDet.querySelector("summary");
  assert.equal(
    withinSummary.getAttribute("tabindex"),
    null,
    "disclosure summary stays natively tab-reachable",
  );

  // Enter and Space on `<summary>` are not swallowed by `onKey` and do not pick
  // any finding.
  for (const k of ["Enter", " "]) {
    const ev = new dom.window.KeyboardEvent("keydown", {
      key: k,
      bubbles: true,
      cancelable: true,
    });
    withinSummary.dispatchEvent(ev);
    await tick(dom);
    assert.equal(
      ev.defaultPrevented,
      false,
      `${k} on The rest summary must not be swallowed`,
    );
  }

  // Unplaced findings summary content & link.
  assert.ok(
    unplacedBox.textContent.includes("1 finding has no place in the data"),
    unplacedBox.textContent,
  );
  const unplacedLink = unplacedBox.querySelector(
    'button[data-action="open-unplaced-line"]',
  );
  assert.ok(unplacedLink);
  assert.equal(unplacedLink.textContent, "Voltages: supply");

  // 5. Picking an item calls `focus(spec)` with the exact model spec, driven
  //    against the REAL `applyFocus` from `ledare/view/layout/js/focus.mjs`.
  const { applyFocus } = await import("../layout/js/focus.mjs");
  const noopCtx = new Proxy(
    { measureText: () => ({ width: 0 }) },
    { get: (t, k) => (k in t ? t[k] : () => {}) },
  );
  const makeRealFocusView = ({
    devices = [],
    nets = [],
    instances = [],
    maskPolys = [],
    structures = [{ name: "top", references: [] }],
  } = {}) => ({
    destroyed: false,
    mode: "mask",
    modeT: 1,
    ratio: 1,
    x: 0,
    y: 0,
    scale: 1,
    canvas: { width: 0, height: 0, clientWidth: 0, clientHeight: 0 },
    context: noopCtx,
    chrome: null,
    hover: null,
    pinned: null,
    pendingReveal: null,
    data: {
      topCell: "top",
      unit: 1e-3,
      layers: [{ name: "m1", visible: true }],
      layerIndices: { m1: [0] },
      devices,
      nets,
      entities: [],
      instances,
      mask: {
        unit: 1e-3,
        extent: [0, 0, 10000, 10000],
        style: {
          background: "#000000",
          lineWidth: () => 1,
          snap: (v) => v,
          middle: () => 0.5,
          before: () => 0,
          fill: () => {},
          stroke: () => {},
        },
        layers: [],
        structures,
        tops: [0],
      },
      maskPolys,
      pMerged: [],
      lMerged: [],
      hasMaskGeometry: true,
      bounds: [0, 0, 10000, 10000],
    },
  });

  const gcShortModel = pageData.layout_groups.shortfalls.find(
    (g) => rowOf(g).id === gcRowId,
  );
  const gcRow = rowOf(gcShortModel);
  const m1Ref = gcShortModel.items[0];
  const m2Ref = gcShortModel.items[1];
  const m1Item = gcRow.items[m1Ref.item_index];
  assert.equal(m1Item.item, "M1: V_GB");
  const m1Btn = sr.querySelector(
    `button.f-btn[data-finding-id="${gcRowId}:${m1Ref.item_index}"]`,
  );
  const m2Btn = sr.querySelector(
    `button.f-btn[data-finding-id="${gcRowId}:${m2Ref.item_index}"]`,
  );

  // 5a. Real `applyFocus` where `M1` exists in the scene but `inn` is absent.
  const partialView = makeRealFocusView({
    devices: [{ name: "M1", kind: "NMOS" }],
    nets: [],
    maskPolys: [
      {
        device: 0,
        net: null,
        layer: 0,
        loops: [[0, 0, 100, 0, 100, 100, 0, 100]],
      },
    ],
  });
  layoutHost._layoutView.onFocus = (spec) => applyFocus(partialView, spec);
  const plain = (v) => JSON.parse(JSON.stringify(v));
  // "Clear" is in the list's head before a pick, hidden and disabled, so
  // that a pick doesn't wrap the count and move the list under the pointer.
  const clearBtn = sr.querySelector(".fp-head button.fp-clear");
  assert.ok(clearBtn, "Clear is in the head before any pick");
  assert.equal(clearBtn.classList.contains("idle"), true);
  assert.equal(clearBtn.disabled, true);
  assert.match(
    PAGE_HTML,
    /button\.fp-clear\.idle\s*\{\s*visibility:\s*hidden;?\s*\}/,
    "an idle Clear keeps its place, hidden",
  );
  m1Btn.click();
  await tick(dom);
  assert.equal(clearBtn.isConnected, true, "the same button, not a new one");
  assert.equal(clearBtn.classList.contains("idle"), false);
  assert.equal(clearBtn.disabled, false);
  assert.equal(layoutHost._layoutView.calls.length, 1);
  assert.deepEqual(plain(layoutHost._layoutView.calls[0]), m1Item.focus);
  assert.equal(m1Btn.getAttribute("aria-pressed"), "true");
  let missingEl = sr.querySelector(".f-missing");
  assert.ok(missingEl);
  assert.equal(missingEl.textContent, "net inn isn't in the layout");

  // 5b. Real `applyFocus` where `M2` is absent from the scene.
  m2Btn.click();
  await tick(dom);
  missingEl = sr.querySelector(".f-missing");
  assert.equal(missingEl.textContent, "device M2 isn't in the layout");

  // 5c. Picking the same item again clears the pick and calls `focus(null)`.
  layoutHost._layoutView.onFocus = null;
  const callsBeforeUnpick = layoutHost._layoutView.calls.length;
  m2Btn.click();
  await tick(dom);
  assert.equal(m2Btn.getAttribute("aria-pressed"), "false");
  assert.equal(clearBtn.classList.contains("idle"), true);
  assert.equal(clearBtn.disabled, true);
  assert.equal(layoutHost._layoutView.calls.length, callsBeforeUnpick + 1);
  assert.equal(layoutHost._layoutView.calls[callsBeforeUnpick], null);

  // 6a. Keyboard navigation with section 3 CLOSED stays within section 1's 4
  //     shortfall entries (`End` stops at the last shortfall, never enters the
  //     closed disclosure).
  shortBtns[0].focus();
  await tick(dom);
  shortBtns[0].dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "ArrowDown",
      bubbles: true,
      cancelable: true,
    }),
  );
  await tick(dom);
  assert.equal(sr.activeElement, shortBtns[1]);
  assert.equal(shortBtns[1].getAttribute("tabindex"), "0");
  assert.equal(shortBtns[0].getAttribute("tabindex"), "-1");
  shortBtns[1].dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "Enter",
      bubbles: true,
      cancelable: true,
    }),
  );
  await tick(dom);
  assert.equal(shortBtns[1].getAttribute("aria-pressed"), "true");
  const callsBeforeEsc = layoutHost._layoutView.calls.length;
  shortBtns[1].dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "Escape",
      bubbles: true,
      cancelable: true,
    }),
  );
  await tick(dom);
  assert.equal(shortBtns[1].getAttribute("aria-pressed"), "false");
  assert.equal(sr.activeElement, shortBtns[1]);
  assert.equal(layoutHost._layoutView.calls.length, callsBeforeEsc + 1);
  assert.equal(layoutHost._layoutView.calls[callsBeforeEsc], null);

  shortBtns[1].dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "End",
      bubbles: true,
      cancelable: true,
    }),
  );
  await tick(dom);
  assert.equal(sr.activeElement, shortBtns[shortBtns.length - 1]);

  // 6b. Open section 3 disclosure: per-group "all 9" / "first 8" expands and
  //     collapses inside section 3, keyboard navigation runs across BOTH
  //     sections, and closing section 3 while one of its entries is picked
  //     clears the pick, calls `focus(null)`, and restores the roving tab stop
  //     to section 1 (never leaving a hidden entry as a tab stop).
  withinSummary.click();
  await tick(dom);
  assert.equal(withinDet.open, true);

  const moreBtn = gcWithinGroup.querySelector(
    'button[data-toggle="group-all"]',
  );
  assert.ok(
    moreBtn,
    "per-group truncation button shown for > 8 items in within",
  );
  assert.equal(moreBtn.textContent, "all 9");
  moreBtn.click();
  await tick(dom);
  assert.equal(gcWithinGroup.querySelectorAll("button.f-btn").length, 9);
  assert.equal(moreBtn.textContent, "first 8");
  moreBtn.click();
  await tick(dom);
  assert.equal(gcWithinGroup.querySelectorAll("button.f-btn").length, 8);
  assert.equal(moreBtn.textContent, "all 9");

  const visibleBtnsOpen = Array.from(sr.querySelectorAll("button.f-btn"));
  assert.ok(visibleBtnsOpen.length > shortBtns.length);
  // ArrowDown from the last shortfall entry crosses directly into the first
  // within-figures entry; End jumps to the last visible entry in section 3;
  // Home jumps back to section 1's first entry.
  shortBtns[shortBtns.length - 1].focus();
  await tick(dom);
  shortBtns[shortBtns.length - 1].dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "ArrowDown",
      bubbles: true,
      cancelable: true,
    }),
  );
  await tick(dom);
  const firstWithinBtn = withinDet.querySelector("button.f-btn");
  assert.equal(sr.activeElement, firstWithinBtn);
  assert.equal(firstWithinBtn.getAttribute("tabindex"), "0");
  assert.equal(
    visibleBtnsOpen.filter((b) => b.getAttribute("tabindex") === "0").length,
    1,
    "single roving tab stop across both open sections",
  );
  firstWithinBtn.dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "ArrowUp",
      bubbles: true,
      cancelable: true,
    }),
  );
  await tick(dom);
  assert.equal(sr.activeElement, shortBtns[shortBtns.length - 1]);

  shortBtns[shortBtns.length - 1].dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "End",
      bubbles: true,
      cancelable: true,
    }),
  );
  await tick(dom);
  const lastVisibleBtn = visibleBtnsOpen[visibleBtnsOpen.length - 1];
  assert.equal(sr.activeElement, lastVisibleBtn);
  lastVisibleBtn.dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: " ",
      bubbles: true,
      cancelable: true,
    }),
  );
  await tick(dom);
  assert.equal(lastVisibleBtn.getAttribute("aria-pressed"), "true");

  // Closing the disclosure while `lastVisibleBtn` (in section 3) is picked
  // clears the pick, calls `focus(null)`, and moves `tabindex="0"` back to
  // section 1.
  const callsBeforeCloseWithin = layoutHost._layoutView.calls.length;
  withinSummary.click();
  await tick(dom);
  assert.equal(withinDet.open, false);
  assert.equal(lastVisibleBtn.getAttribute("aria-pressed"), "false");
  assert.equal(
    layoutHost._layoutView.calls.length,
    callsBeforeCloseWithin + 1,
    "closing section 3 calls focus(null)",
  );
  assert.equal(layoutHost._layoutView.calls[callsBeforeCloseWithin], null);
  assert.equal(shortBtns[0].getAttribute("tabindex"), "0");
  assert.ok(
    Array.from(withinDet.querySelectorAll("button.f-btn")).every(
      (b) => b.getAttribute("tabindex") === "-1",
    ),
    "no hidden entry in closed section retains tabindex=0",
  );

  // Closing section 3 while an entry in section 1 is picked leaves section 1's
  // pick intact.
  m1Btn.click();
  await tick(dom);
  assert.equal(m1Btn.getAttribute("aria-pressed"), "true");
  withinSummary.click();
  await tick(dom);
  assert.equal(withinDet.open, true);
  withinSummary.click();
  await tick(dom);
  assert.equal(withinDet.open, false);
  assert.equal(
    m1Btn.getAttribute("aria-pressed"),
    "true",
    "closing section 3 keeps section 1 pick active",
  );

  // "Open its line" works from section 1 (`M1: V_GB`).
  const openShortLineBtn = sr.querySelector('button[data-action="open-line"]');
  assert.ok(openShortLineBtn);
  openShortLineBtn.click();
  await tick(dom);
  assert.equal(tabBtns[0].getAttribute("aria-selected"), "true");
  assert.ok(
    sr
      .querySelector(`tr.row[data-row="${gcRowId}"]`)
      .classList.contains("open"),
  );
  assert.ok(
    sr
      .querySelector('tr.item-row[data-item-index="0"]')
      .classList.contains("pick"),
    "Open its line from section 1 picks M1: V_GB on Lines tab",
  );

  // Return to Layout tab, pick last shortfall, and verify `ledare:focus(null)`.
  tabBtns[1].click();
  await tick(dom);
  shortBtns[shortBtns.length - 1].click();
  await tick(dom);
  assert.equal(
    shortBtns[shortBtns.length - 1].getAttribute("aria-pressed"),
    "true",
  );

  // 7. `ledare:focus` with `detail: null` from the layout view clears the list
  //    pick WITHOUT calling `focus(null)` back.
  const callsBeforeEvent = layoutHost._layoutView.calls.length;
  layoutHost.dispatchEvent(
    new dom.window.CustomEvent("ledare:focus", {
      detail: null,
      bubbles: true,
      composed: true,
    }),
  );
  await tick(dom);
  assert.equal(
    shortBtns[shortBtns.length - 1].getAttribute("aria-pressed"),
    "false",
  );
  assert.equal(
    layoutHost._layoutView.calls.length,
    callsBeforeEvent,
    "ledare:focus(null) clears pick without calling focus(null) back",
  );

  // 8. Unplaced summary line link opens that line on the Lines tab.
  unplacedLink.click();
  await tick(dom);
  assert.equal(tabBtns[0].getAttribute("aria-selected"), "true");
  assert.ok(
    sr
      .querySelector('tr.row[data-row="rule:voltages:supply"]')
      .classList.contains("open"),
    "unplaced summary link opens Voltages: supply on Lines tab",
  );

  // 9. Cross-tab navigation into the CLOSED section 3 for an item past index 8
  //    in its group: open `Voltages: gate and channel` on Lines tab, show all
  //    11 items, pick item index 10 (`M11: V_GS`, position 8 in section 3's
  //    `Voltages: gate and channel` group), and click "Show on the layout" ->
  //    opens `details.f-within`, expands the group to all 9, picks `M11: V_GS`,
  //    and focuses it.
  assert.equal(withinDet.open, false);
  sr.querySelector(`tr.row[data-row="${gcRowId}"]`).click();
  await tick(dom);
  sr.querySelector('button[data-toggle="all"]').click();
  await tick(dom);
  sr.querySelector('tr.item-row[data-item-index="10"]').click();
  await tick(dom);
  const showOnLayoutBtn = sr.querySelector(
    'button[data-action="show-on-layout"]',
  );
  assert.ok(
    showOnLayoutBtn,
    "Show on the layout button shown in Lines item readout for placed item",
  );
  const callsBeforeJump = layoutHost._layoutView.calls.length;
  showOnLayoutBtn.click();
  await tick(dom);
  assert.equal(tabBtns[1].getAttribute("aria-selected"), "true");
  assert.equal(
    withinDet.open,
    true,
    "Show on the layout opens closed The rest disclosure",
  );
  assert.equal(
    gcWithinGroup.querySelectorAll("button.f-btn").length,
    9,
    "Show on the layout automatically expands truncated group for item past 8",
  );
  assert.equal(layoutHost._layoutView.calls.length, callsBeforeJump + 1);
  assert.deepEqual(
    plain(layoutHost._layoutView.calls[callsBeforeJump].devices),
    ["M11"],
  );

  // 10. "Open its line" works from section 3 and jumps back to Lines tab with
  //     that line open and item 10 picked.
  const openLineBtn = sr.querySelector('button[data-action="open-line"]');
  assert.ok(openLineBtn, "Open its line button shown on picked item in within");
  openLineBtn.click();
  await tick(dom);
  assert.equal(tabBtns[0].getAttribute("aria-selected"), "true");
  assert.ok(
    sr
      .querySelector(`tr.row[data-row="${gcRowId}"]`)
      .classList.contains("open"),
  );
  assert.ok(
    sr
      .querySelector('tr.item-row[data-item-index="10"]')
      .classList.contains("pick"),
    "Open its line from section 3 picks the matching item past 8 on Lines tab",
  );

  assertCleanConsole(problems);
  dom.window.close();
});

test("layout tab The rest disclosure and per-group 'all N' fold animate with shared timing and stop under reduced motion", async () => {
  const gcRowId = "rule:voltages:gate and channel";
  {
    const { dom, problems } = await loadHtml(TWO_TABS_HTML, {
      motion: "no-preference",
    });
    const sr = shadowOf(dom);
    const settled = () => new Promise((r) => dom.window.setTimeout(r, 300));
    sr.querySelector('button[data-tab="layout"]').click();
    await tick(dom);
    const det = sr.querySelector("details.f-within.inspector");
    const summary = det.querySelector("summary");
    summary.click();
    await tick(dom);
    assert.match(det.style.transition, /height 180ms ease-out/);
    await settled();
    assert.equal(det.style.transition, "");
    assert.equal(det.open, true);

    const grp = det.querySelector(
      `.f-group[data-section="within"][data-row="${gcRowId}"]`,
    );
    const wrap = grp.querySelector(".f-list-wrap");
    const moreBtn = grp.querySelector('button[data-toggle="group-all"]');
    moreBtn.click();
    await tick(dom);
    assert.match(wrap.style.transition, /height 180ms ease-out/);
    await settled();
    assert.equal(wrap.style.transition, "");
    assert.equal(grp.querySelectorAll("button.f-btn").length, 9);
    moreBtn.click();
    await tick(dom);
    assert.match(wrap.style.transition, /height 180ms ease-out/);
    await settled();
    assert.equal(wrap.style.transition, "");
    assert.equal(grp.querySelectorAll("button.f-btn").length, 8);

    summary.click();
    await tick(dom);
    assert.ok(det.classList.contains("closing"));
    assert.match(det.style.transition, /height 180ms ease-out/);
    await settled();
    assert.equal(det.open, false);
    assertCleanConsole(problems);
    dom.window.close();
  }
  {
    const { dom, problems } = await loadHtml(TWO_TABS_HTML, {
      motion: "reduce",
    });
    const sr = shadowOf(dom);
    sr.querySelector('button[data-tab="layout"]').click();
    await tick(dom);
    const det = sr.querySelector("details.f-within.inspector");
    const summary = det.querySelector("summary");
    summary.click();
    await tick(dom);
    assert.equal(det.style.transition, "");
    assert.equal(det.open, true);

    const grp = det.querySelector(
      `.f-group[data-section="within"][data-row="${gcRowId}"]`,
    );
    const wrap = grp.querySelector(".f-list-wrap");
    const moreBtn = grp.querySelector('button[data-toggle="group-all"]');
    moreBtn.click();
    await tick(dom);
    assert.equal(wrap.style.transition, "");
    assert.equal(grp.querySelectorAll("button.f-btn").length, 9);
    moreBtn.click();
    await tick(dom);
    assert.equal(wrap.style.transition, "");
    assert.equal(grp.querySelectorAll("button.f-btn").length, 8);

    summary.click();
    await tick(dom);
    assert.equal(det.style.transition, "");
    assert.equal(det.open, false);
    assertCleanConsole(problems);
    dom.window.close();
  }
});

test("Show on the layout from Lines tab on first visit mounts layout, opens closed The rest section, expands truncated group past 8, focuses, and scrolls item into view", async () => {
  const { dom, problems } = await loadHtml(TWO_TABS_HTML, {
    motion: "no-preference",
  });
  const sr = shadowOf(dom);
  const gcRowId = "rule:voltages:gate and channel";
  // Never visited Layout tab yet.
  assert.equal(sr.querySelectorAll("button.f-btn").length, 0);
  sr.querySelector(`tr.row[data-row="${gcRowId}"]`).click();
  await tick(dom);
  sr.querySelector('button[data-toggle="all"]').click();
  await tick(dom);
  await new Promise((r) => dom.window.setTimeout(r, 260));
  sr.querySelector('tr.item-row[data-item-index="10"]').click();
  await tick(dom);
  const scrollCalls = [];
  const origScroll = dom.window.Element.prototype.scrollIntoView;
  dom.window.Element.prototype.scrollIntoView = function (opts) {
    scrollCalls.push({
      tag: this.tagName,
      cls: this.className,
      btnId:
        this.querySelector && this.querySelector("button.f-btn")
          ? this.querySelector("button.f-btn").dataset.findingId
          : this.dataset && this.dataset.findingId,
      opts,
    });
  };
  try {
    sr.querySelector('button[data-action="show-on-layout"]').click();
    await tick(dom);
  } finally {
    dom.window.Element.prototype.scrollIntoView = origScroll;
  }
  const withinDet = sr.querySelector("details.f-within.inspector");
  assert.ok(
    withinDet && withinDet.open,
    "closed section opened on first visit",
  );
  const expectedId = `${gcRowId}:10`;
  const m11Btn = sr.querySelector(
    `button.f-btn[data-finding-id="${expectedId}"]`,
  );
  assert.ok(m11Btn, "deep passing item button mounted on first visit");
  assert.equal(m11Btn.getAttribute("aria-pressed"), "true");
  assert.equal(sr.activeElement, m11Btn);
  assert.ok(
    scrollCalls.some(
      (c) =>
        c.cls.includes("f-entry") &&
        c.btnId === expectedId &&
        c.opts &&
        c.opts.block === "center" &&
        c.opts.behavior === "auto",
    ),
    `expected instant center scroll of whole .f-entry for ${expectedId}, got ${JSON.stringify(scrollCalls)}`,
  );

  // Closing the section from elsewhere than its summary (a reader's
  // activation, a browser that doesn't focus a clicked summary) while the
  // focus is on one of its entries: the focus goes to the summary, not to
  // the page, and the pick is cleared.
  const withinSummary = withinDet.querySelector(":scope > summary");
  assert.notEqual(sr.activeElement, withinSummary);
  withinSummary.click();
  await tick(dom);
  assert.equal(
    sr.activeElement,
    withinSummary,
    "focus moves to the summary when the section closes around it",
  );
  assert.equal(m11Btn.getAttribute("aria-pressed"), "false");
  assertCleanConsole(problems);
  dom.window.close();
});

test("layout tab with zero placed shortfalls shows quiet line, keeps The rest closed, and manages roving tabindex and pick clearing", async () => {
  const { dom, problems } = await loadHtml(NO_SHORTFALLS_HTML, {
    motion: "reduce",
  });
  const sr = shadowOf(dom);
  const host = dom.window.document.getElementById("fixture-signoff");
  const layoutHost = host.querySelector(":scope > .layout-embed .layout-view");

  sr.querySelector('button[data-tab="layout"]').click();
  await tick(dom);

  assert.equal(sr.querySelector(".fp-count").textContent, "3 items");
  const quiet = sr.querySelector(".fp-none-short");
  assert.ok(quiet, "quiet no-shortfalls line rendered");
  assert.equal(quiet.textContent, "No placed item falls short.");
  assert.equal(
    sr.querySelectorAll('.f-group[data-section="shortfalls"]').length,
    0,
  );
  const withinDet = sr.querySelector("details.f-within.inspector");
  assert.ok(withinDet);
  assert.equal(withinDet.open, false);
  assert.equal(withinDet.querySelector("summary .count").textContent, "3");

  // While closed and section 1 is empty, NO hidden entry is a tab stop.
  const withinBtns = Array.from(withinDet.querySelectorAll("button.f-btn"));
  assert.equal(withinBtns.length, 3);
  assert.ok(
    withinBtns.every((b) => b.getAttribute("tabindex") === "-1"),
    "no hidden entry has tabindex=0 when shortfalls section is empty",
  );

  // Open the disclosure: first entry becomes the single tab stop and arrow keys
  // + Enter work across its groups.
  withinDet.querySelector("summary").click();
  await tick(dom);
  assert.equal(withinDet.open, true);
  assert.equal(withinBtns[0].getAttribute("tabindex"), "0");
  assert.equal(
    withinBtns.filter((b) => b.getAttribute("tabindex") === "0").length,
    1,
  );
  withinBtns[0].focus();
  await tick(dom);
  withinBtns[0].dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "End",
      bubbles: true,
      cancelable: true,
    }),
  );
  await tick(dom);
  assert.equal(sr.activeElement, withinBtns[2]);
  withinBtns[2].dispatchEvent(
    new dom.window.KeyboardEvent("keydown", {
      key: "Enter",
      bubbles: true,
      cancelable: true,
    }),
  );
  await tick(dom);
  assert.equal(withinBtns[2].getAttribute("aria-pressed"), "true");

  // Closing clears the pick, calls focus(null), and drops all tab stops again.
  const callsBeforeClose = layoutHost._layoutView.calls.length;
  withinDet.querySelector("summary").click();
  await tick(dom);
  assert.equal(withinDet.open, false);
  assert.equal(withinBtns[2].getAttribute("aria-pressed"), "false");
  assert.equal(layoutHost._layoutView.calls[callsBeforeClose], null);
  assert.ok(withinBtns.every((b) => b.getAttribute("tabindex") === "-1"));

  assertCleanConsole(problems);
  dom.window.close();
});

test("layout tab with zero placed shortfalls and unplaced findings joins both into one sentence with working links", async () => {
  const { dom, problems } = await loadHtml(NO_SHORTFALLS_UNPLACED_HTML, {
    motion: "reduce",
  });
  const sr = shadowOf(dom);
  const tabBtns = Array.from(sr.querySelectorAll('button[role="tab"]'));

  sr.querySelector('button[data-tab="layout"]').click();
  await tick(dom);

  assert.equal(sr.querySelector(".fp-count").textContent, "3 items");
  assert.equal(
    sr.querySelector(".fp-none-short"),
    null,
    "separate quiet no-shortfalls line omitted when unplaced findings exist",
  );
  const unplacedBox = sr.querySelector(".f-unplaced");
  assert.ok(unplacedBox, "joined unplaced summary rendered");
  assert.equal(
    unplacedBox.querySelector(".f-unplaced-head").textContent,
    "No placed item falls short; 1 finding has no place in the data: ",
  );
  const link = unplacedBox.querySelector(
    'button[data-action="open-unplaced-line"]',
  );
  assert.ok(link);
  assert.equal(link.textContent, "Voltages: supply");

  const withinDet = sr.querySelector("details.f-within.inspector");
  assert.ok(withinDet);
  assert.equal(withinDet.open, false);
  assert.equal(
    withinDet.querySelector("summary .title").textContent,
    "The rest",
  );
  assert.equal(withinDet.querySelector("summary .count").textContent, "3");

  // Clicking the line link inside the joined sentence jumps to that line on
  // the Lines tab.
  link.click();
  await tick(dom);
  assert.equal(tabBtns[0].getAttribute("aria-selected"), "true");
  assert.ok(
    sr
      .querySelector('tr.row[data-row="rule:voltages:supply"]')
      .classList.contains("open"),
  );

  assertCleanConsole(problems);
  dom.window.close();
});

test("describeMissing translates real applyFocus replies accurately across all missing shapes", async () => {
  const { applyFocus } = await import("../layout/js/focus.mjs");
  const { describeMissing } = await import("./js/layout.mjs");
  const noopCtx = new Proxy(
    { measureText: () => ({ width: 0 }) },
    { get: (t, k) => (k in t ? t[k] : () => {}) },
  );
  const makeView = ({
    devices = [
      { name: "X1", kind: "CELL" },
      { name: "M1", kind: "NMOS" },
    ],
    nets = [{ name: "inn" }, { name: "vdd" }],
    instances = [
      { path: "X1", cell: "inv", x: 0, y: 0, rotation: 0, mirror: false },
    ],
    maskPolys = [
      {
        device: 0,
        net: null,
        layer: 0,
        loops: [[0, 0, 500, 0, 500, 500, 0, 500]],
      },
      {
        device: 1,
        net: null,
        layer: 0,
        loops: [[600, 0, 900, 0, 900, 500, 600, 500]],
      },
      {
        device: null,
        net: 1,
        layer: 0,
        loops: [[0, 0, 1000, 0, 1000, 100, 0, 100]],
      },
    ],
    structures = [
      {
        name: "top",
        references: [
          {
            structure: 1,
            matrix: [1, 0, 0, 1, 0, 0],
            lattice: { columns: 40, rows: 40, column: [10, 0], row: [0, 10] },
          },
        ],
      },
      { name: "unit", references: [] },
    ],
  } = {}) => ({
    destroyed: false,
    mode: "mask",
    modeT: 1,
    ratio: 1,
    x: 0,
    y: 0,
    scale: 1,
    canvas: { width: 0, height: 0, clientWidth: 0, clientHeight: 0 },
    context: noopCtx,
    chrome: null,
    hover: null,
    pinned: null,
    pendingReveal: null,
    data: {
      topCell: "top",
      unit: 1e-3,
      layers: [{ name: "m1", visible: true }],
      layerIndices: { m1: [0] },
      devices,
      nets,
      entities: [],
      instances,
      mask: {
        unit: 1e-3,
        extent: [0, 0, 10000, 10000],
        style: {
          background: "#000000",
          lineWidth: () => 1,
          snap: (v) => v,
          middle: () => 0.5,
          before: () => 0,
          fill: () => {},
          stroke: () => {},
        },
        layers: [],
        structures,
        tops: [0],
      },
      maskPolys,
      pMerged: [],
      lMerged: [],
      hasMaskGeometry: true,
      bounds: [0, 0, 10000, 10000],
    },
  });

  // 1. Child device inside top-level instance X1 -> real reply has shown.devices=["X1"], missing.devices=["X1/M3"].
  {
    const spec = { devices: ["X1/M3"], reveal: true };
    const reply = applyFocus(makeView(), spec);
    assert.deepEqual(reply.shown.devices, ["X1"]);
    assert.deepEqual(reply.missing.devices, ["X1/M3"]);
    assert.equal(
      describeMissing(reply, { focus: spec }),
      "its device is inside X1: X1 is shown",
    );
  }

  // 1b. Two levels down a placed block's device is inside its outermost
  //     instance too; the former spelling, at one level down or two, names
  //     no instance: it is only missing.
  {
    const spec = { devices: ["X1/X3/M3"], reveal: true };
    const reply = applyFocus(makeView(), spec);
    assert.deepEqual(reply.shown.devices, ["X1"]);
    assert.deepEqual(reply.missing.devices, ["X1/X3/M3"]);
    assert.equal(
      describeMissing(reply, { focus: spec }),
      "its device is inside X1: X1 is shown",
    );
  }
  for (const former of ["X1:M3", "X1/X3:M3"]) {
    const spec = { devices: [former], reveal: true };
    const reply = applyFocus(makeView(), spec);
    assert.deepEqual(reply.shown.devices, [], former);
    assert.deepEqual(reply.missing.devices, [former], former);
    assert.equal(
      describeMissing(reply, { focus: spec }),
      `device ${former} isn't in the layout`,
    );
  }

  // 2. Net `inn` on layer `m1` where `inn` has no `m1` polys -> real reply moves `m1` to `missing.layer`.
  {
    const spec = { nets: ["inn"], layer: "m1", reveal: true };
    const reply = applyFocus(makeView(), spec);
    assert.equal(reply.shown.layer, null);
    assert.equal(reply.missing.layer, "m1");
    assert.deepEqual(reply.missing.nets, ["inn"]);
    assert.equal(
      describeMissing(reply, { focus: spec }),
      "its net can't be highlighted on layer m1",
    );
  }

  // 3. Well layer (`nwell`) that the layout API cannot highlight -> "can't be highlighted".
  {
    const spec = { layer: "nwell", reveal: true };
    const reply = applyFocus(makeView(), spec);
    assert.equal(reply.shown.layer, null);
    assert.equal(reply.missing.layer, "nwell");
    assert.equal(
      describeMissing(reply, { focus: spec }),
      "layer nwell can't be highlighted",
    );
  }

  // 4. Device + layer (no nets): devices stay shown in full, layer in missing.
  {
    const spec = { devices: ["M1"], layer: "m1", reveal: true };
    const reply = applyFocus(makeView(), spec);
    assert.deepEqual(reply.shown.devices, ["M1"]);
    assert.equal(reply.missing.layer, "m1");
    assert.equal(
      describeMissing(reply, { focus: spec }),
      "layer m1 doesn't filter devices (shown in full)",
    );
  }

  // 5. Missing cell + out-of-bounds point (`truncated` stays false!).
  {
    const spec = {
      cellBoxes: [{ cell: "subcell", boxes: [[0, 0, 100, 100]] }],
      points: [[50000, 50000]],
      reveal: true,
    };
    const reply = applyFocus(makeView(), spec);
    assert.equal(reply.shown.truncated, false);
    assert.deepEqual(reply.missing.cells, ["subcell"]);
    assert.deepEqual(reply.missing.points, [[50000, 50000]]);
    assert.equal(
      describeMissing(reply, { focus: spec }),
      "cell subcell isn't placed in the layout; its point lies outside the layout",
    );
  }

  // 6. Truncated AREF (`unit` placed 40x40 = 1600 times > 1024 cap): real `shown.truncated === true`.
  {
    const spec = {
      cellBoxes: [{ cell: "unit", boxes: [[0, 0, 50, 50]] }],
      reveal: true,
    };
    const reply = applyFocus(makeView(), spec);
    assert.equal(reply.shown.truncated, true);
    assert.deepEqual(reply.shown.cells, ["unit"]);
    assert.equal(
      describeMissing(reply, { focus: spec }),
      "more than 1024 cell placements (truncated)",
    );
  }
});

test("layout.mjs groupMoreLabel names the group's count, or its first eight", async () => {
  const { groupMoreLabel } = await import("./js/layout.mjs");
  // A group is of one kind: every item falls short, or none does.
  const makeItems = (total, over) =>
    Array.from({ length: total }, (_, i) => ({ id: `r:${i}`, over }));
  assert.equal(
    groupMoreLabel({ row_id: "r", items: makeItems(12, false) }, false, 8),
    "all 12",
  );
  assert.equal(
    groupMoreLabel({ row_id: "r", items: makeItems(36, true) }, false, 8),
    "all 36",
  );
  assert.equal(
    groupMoreLabel({ row_id: "r", items: makeItems(36, true) }, true, 8),
    "first 8",
  );
});

test("item readout folds places only when >= 2 would be hidden (5+), puts toggle on its own row before the rest, tracks aria-expanded, forgets state on pick change, omits button for <= 4, animates with shared fold, and highlights every place on layout", async () => {
  // 1. Default (reduced motion) interaction on PAGE_HTML: 5, 4, and 3 places.
  {
    const { dom, problems } = await loadHtml(PAGE_HTML);
    const sr = shadowOf(dom);
    sr.querySelector('tr.row[data-row="guideline:redundant_cuts"]').click();
    await tick(dom);
    const detail = openDetail(sr);
    const rows = detail.querySelectorAll("table.items tbody tr.item-row");
    assert.equal(rows.length, 3);

    // 5-place item (`vss: via1`): shows first 3 places, then `"and 2 more"` on
    // its own row directly under `.ir-places-head`, ahead of `.ir-places-wrap`.
    rows[0].click();
    await tick(dom);
    const readout = () => openDetail(sr).querySelector(".item-readout");
    const placesBlock = () => readout().querySelector(".ir-places");
    const placesHead = () => readout().querySelector(".ir-places-head");
    const moreRow = () => readout().querySelector(".ir-places-more-row");
    const placesWrap = () => readout().querySelector(".ir-places-wrap");
    const toggleBtn = () =>
      readout().querySelector('button[data-toggle="places-all"]');

    assert.ok(placesBlock(), "places block rendered");
    assert.equal(
      placesHead().textContent,
      "places: (1000, 2000) to (1200, 2200) nm; (1500, 2000) to (1700, 2200) nm; (2000, 2000) to (2200, 2200) nm",
    );
    assert.ok(moreRow(), "toggle sits on its own row under shown places");
    assert.equal(moreRow().parentElement, placesBlock());
    assert.equal(toggleBtn().parentElement, moreRow());
    assert.ok(
      moreRow().compareDocumentPosition(placesWrap()) &
        dom.window.Node.DOCUMENT_POSITION_FOLLOWING,
      "rest slides open below the control row so control top never moves",
    );
    assert.ok(
      !placesBlock().textContent.includes("(2500, 2000)"),
      "4th place hidden while closed",
    );
    assert.ok(
      !placesBlock().textContent.includes("(3000, 2000)"),
      "5th place hidden while closed",
    );
    assert.ok(
      toggleBtn().classList.contains("f-more"),
      "reuses f-more button style",
    );
    assert.equal(toggleBtn().textContent, "and 2 more");
    assert.equal(toggleBtn().getAttribute("aria-expanded"), "false");

    // Enter and Space on the button are not swallowed by `onKey` and do not
    // collapse the open table row.
    for (const key of ["Enter", " "]) {
      const ev = new dom.window.KeyboardEvent("keydown", {
        key,
        bubbles: true,
        cancelable: true,
      });
      toggleBtn().dispatchEvent(ev);
      await tick(dom);
      assert.equal(ev.defaultPrevented, false, `${key} not swallowed`);
      assert.ok(openDetail(sr), `row stays open on ${key}`);
    }

    // Clicking opens remaining 2 places inside `.ir-places-wrap` below the
    // control row and flips button + aria-expanded.
    toggleBtn().click();
    await tick(dom);
    assert.equal(toggleBtn().getAttribute("aria-expanded"), "true");
    assert.equal(toggleBtn().textContent, "the first 3");
    assert.equal(
      placesWrap().querySelector(".ir-places-rest").textContent,
      "(2500, 2000) to (2700, 2200) nm; (3000, 2000) to (3200, 2200) nm",
    );

    // Clicking again closes back to the first 3 places.
    toggleBtn().click();
    await tick(dom);
    assert.equal(toggleBtn().getAttribute("aria-expanded"), "false");
    assert.equal(toggleBtn().textContent, "and 2 more");
    assert.equal(placesWrap().querySelector(".ir-places-rest"), null);

    // Open again, then pick the 4-place item (`nb: via1`): shows all 4 places
    // verbatim with NO toggle button (hiding 1 is never folded), and picking
    // back the 5-place item resets expanded state.
    toggleBtn().click();
    await tick(dom);
    assert.equal(toggleBtn().getAttribute("aria-expanded"), "true");
    rows[1].click();
    await tick(dom);
    assert.equal(toggleBtn(), null, "4-place item shows no toggle button");
    assert.equal(moreRow(), null, "4-place item omits control row");
    assert.equal(
      placesHead().textContent,
      "places: (1000, 2000) to (1200, 2200) nm; (1500, 2000) to (1700, 2200) nm; (2000, 2000) to (2200, 2200) nm; (2500, 2000) to (2700, 2200) nm",
    );

    // Switching back to the 5-place item starts closed again.
    rows[0].click();
    await tick(dom);
    assert.equal(toggleBtn().getAttribute("aria-expanded"), "false");
    assert.equal(toggleBtn().textContent, "and 2 more");

    // Unpicking and re-picking the 5-place item also forgets open state.
    toggleBtn().click();
    await tick(dom);
    assert.equal(toggleBtn().getAttribute("aria-expanded"), "true");
    rows[0].click();
    await tick(dom);
    assert.equal(readout(), null);
    rows[0].click();
    await tick(dom);
    assert.equal(toggleBtn().getAttribute("aria-expanded"), "false");
    assert.equal(toggleBtn().textContent, "and 2 more");

    // 3-place item (`clk: via1`): shows all 3 places verbatim, no toggle button.
    rows[2].click();
    await tick(dom);
    assert.equal(toggleBtn(), null, "item with 3 places shows no button");
    assert.equal(
      placesHead().textContent,
      "places: (1000, 2000) to (1200, 2200) nm; (1500, 2000) to (1700, 2200) nm; (2000, 2000) to (2200, 2200) nm",
    );

    assertCleanConsole(problems);
    dom.window.close();
  }

  // 2. Shared fold animation (`motion: "no-preference"`) and snap under `"reduce"`.
  {
    const { dom, problems } = await loadHtml(PAGE_HTML, {
      motion: "no-preference",
    });
    const sr = shadowOf(dom);
    const settled = () => new Promise((r) => dom.window.setTimeout(r, 300));
    sr.querySelector('tr.row[data-row="guideline:redundant_cuts"]').click();
    await tick(dom);
    await settled();
    openDetail(sr).querySelector("table.items tbody tr.item-row").click();
    await tick(dom);

    const block = openDetail(sr).querySelector(".item-readout .ir-places");
    const wrap = block.querySelector(":scope > .ir-places-wrap");
    const btn = block.querySelector('button[data-toggle="places-all"]');
    btn.click();
    await tick(dom);
    assert.equal(btn.getAttribute("aria-expanded"), "true");
    assert.match(wrap.style.transition, /height 180ms ease-out/);
    await settled();
    assert.equal(wrap.style.transition, "");
    assert.ok(wrap.querySelector(".ir-places-rest"));

    // Closing animates with the shared fold while keeping `.ir-places-rest`
    // mounted until settled, then unmounts it.
    btn.click();
    await tick(dom);
    assert.equal(btn.getAttribute("aria-expanded"), "false");
    assert.match(wrap.style.transition, /height 180ms ease-out/);
    assert.ok(wrap.querySelector(".ir-places-rest"));
    await settled();
    assert.equal(wrap.style.transition, "");
    assert.equal(wrap.querySelector(".ir-places-rest"), null);

    // Mid-close click reverses cleanly back to open.
    btn.click();
    await tick(dom);
    await settled();
    btn.click();
    await tick(dom);
    assert.match(wrap.style.transition, /height 180ms ease-out/);
    btn.click();
    await tick(dom);
    assert.equal(btn.getAttribute("aria-expanded"), "true");
    await settled();
    assert.equal(wrap.style.transition, "");
    assert.ok(wrap.querySelector(".ir-places-rest"));

    assertCleanConsole(problems);
    dom.window.close();
  }
  {
    const { dom, problems } = await loadHtml(PAGE_HTML, { motion: "reduce" });
    const sr = shadowOf(dom);
    sr.querySelector('tr.row[data-row="guideline:redundant_cuts"]').click();
    await tick(dom);
    openDetail(sr).querySelector("table.items tbody tr.item-row").click();
    await tick(dom);
    const block = openDetail(sr).querySelector(".item-readout .ir-places");
    const wrap = block.querySelector(":scope > .ir-places-wrap");
    const btn = block.querySelector('button[data-toggle="places-all"]');
    btn.click();
    await tick(dom);
    assert.equal(wrap.style.transition, "");
    assert.ok(wrap.querySelector(".ir-places-rest"));
    btn.click();
    await tick(dom);
    assert.equal(wrap.style.transition, "");
    assert.equal(wrap.querySelector(".ir-places-rest"), null);
    assertCleanConsole(problems);
    dom.window.close();
  }

  // 3. "Show on the layout" from the closed 5-place item highlights every box.
  {
    const { dom, problems } = await loadHtml(TWO_TABS_HTML, {
      motion: "reduce",
    });
    const host = dom.window.document.getElementById("fixture-signoff");
    const layoutHost = host.querySelector(
      ":scope > .layout-embed .layout-view",
    );
    const sr = shadowOf(dom);
    sr.querySelector('tr.row[data-row="guideline:redundant_cuts"]').click();
    await tick(dom);
    openDetail(sr).querySelector("table.items tbody tr.item-row").click();
    await tick(dom);
    const btn = openDetail(sr).querySelector(
      '.item-readout button[data-toggle="places-all"]',
    );
    assert.equal(btn.getAttribute("aria-expanded"), "false");
    openDetail(sr)
      .querySelector('button[data-action="show-on-layout"]')
      .click();
    await tick(dom);
    assert.equal(layoutHost._layoutView.calls.length, 1);
    assert.equal(
      layoutHost._layoutView.calls[0].boxes.length,
      5,
      "Show on the layout passes all 5 boxes while the readout places are folded",
    );
    assertCleanConsole(problems);
    dom.window.close();
  }
});

test("layout tab The rest folds like entries by place: openable multi-place and mixed folds, non-openable one-place folds, deep Show on the layout, Open its line, keyboard order, and collapse cleanup", async () => {
  const { dom, problems } = await loadHtml(TWO_TABS_HTML, {
    motion: "reduce",
  });
  const host = dom.window.document.getElementById("fixture-signoff");
  const layoutHost = host.querySelector(":scope > .layout-embed .layout-view");
  const sr = shadowOf(dom);
  const plain = (v) => JSON.parse(JSON.stringify(v));

  sr.querySelector('button[data-tab="layout"]').click();
  await tick(dom);

  // Shortfalls ("Route end pads") never fold even though both entries share name.
  const padsGroup = sr.querySelector(
    '.f-group[data-section="shortfalls"][data-row="guideline:DMF.5"]',
  );
  assert.equal(padsGroup.querySelectorAll(".f-entry.f-folded").length, 0);
  assert.equal(padsGroup.querySelectorAll("button.f-btn").length, 2);

  // Open "The rest" -> Symmetry shows "16 items in 10 rows", first 8 rows, and "all 10 rows".
  const withinDet = sr.querySelector("details.f-within.inspector");
  withinDet.querySelector("summary").click();
  await tick(dom);

  const symGrp = withinDet.querySelector(
    '.f-group[data-section="within"][data-row="rule:symmetry"]',
  );
  assert.ok(symGrp, "Symmetry group rendered in The rest");
  assert.equal(
    symGrp.querySelector(".f-gshort.dim").textContent,
    "16 items in 10 rows",
  );
  const symTopEntries = () =>
    Array.from(symGrp.querySelectorAll(".f-list > .f-entry"));
  assert.equal(symTopEntries().length, 8, "first 8 counts folded rows");
  const symMoreBtn = symGrp.querySelector('button[data-toggle="group-all"]');
  assert.equal(symMoreBtn.textContent, "all 10 rows");

  // Row 0 is the mixed multi-place fold (3 entries across 2 places -> "show 2 places").
  const fold0 = symTopEntries()[0];
  assert.ok(fold0.classList.contains("f-folded"));
  const countSpan = fold0.querySelector(".f-fold-count");
  assert.equal(countSpan.textContent, "\u00d7 3");
  assert.equal(countSpan.getAttribute("data-tip"), "3 entries that read alike");
  assert.equal(fold0.querySelector(".f-share").textContent, "0.80");
  const foldBtn = fold0.querySelector(":scope > button.f-btn");
  const toggleBtn = fold0.querySelector('button[data-toggle="fold-items"]');
  assert.equal(toggleBtn.textContent, "show 2 places");
  assert.equal(toggleBtn.getAttribute("aria-expanded"), "false");
  assert.equal(fold0.querySelectorAll(".f-fold-child").length, 0);

  // Row 1 is a one-place fold with differing shares (0.70, 0.42, 0.18): NO toggle
  // control, NO `.f-fold-wrap`, count "× 3", largest share "0.70", truthful tip.
  const onePlaceFold = symTopEntries()[1];
  assert.ok(onePlaceFold.classList.contains("f-folded"));
  assert.equal(
    onePlaceFold.querySelector('button[data-toggle="fold-items"]'),
    null,
    "one-place fold renders no open control",
  );
  assert.equal(
    onePlaceFold.querySelector(".f-fold-wrap"),
    null,
    "one-place fold renders no fold wrap",
  );
  const oneCount = onePlaceFold.querySelector(".f-fold-count");
  assert.equal(oneCount.textContent, "\u00d7 3");
  assert.equal(
    oneCount.getAttribute("data-tip"),
    "3 entries at one place, largest share shown",
  );
  assert.equal(onePlaceFold.querySelector(".f-share").textContent, "0.70");

  // Picking the non-openable one-place fold highlights its single place.
  const onePlaceBtn = onePlaceFold.querySelector(":scope > button.f-btn");
  onePlaceBtn.click();
  await tick(dom);
  assert.equal(onePlaceBtn.getAttribute("aria-pressed"), "true");
  assert.deepEqual(plain(layoutHost._layoutView.calls.at(-1).devices), [
    "M5",
    "M6",
  ]);
  assert.deepEqual(plain(layoutHost._layoutView.calls.at(-1).nets), [
    "n_same",
    "p_same",
  ]);

  // "Open its line" from the non-openable fold opens the representative (0.70, index 1).
  onePlaceFold.querySelector('button[data-action="open-line"]').click();
  await tick(dom);
  const repRow = sr.querySelector('tr.item-row[data-item-index="1"]');
  assert.ok(
    repRow && repRow.classList.contains("pick"),
    "Open its line picks the representative (largest share) of the one-place fold",
  );

  // "Show on the layout" from a lower-share member of the one-place fold
  // (0.18, item index 11, past the Lines tab's first 8) opens "The rest" and
  // picks the fold's row (without trying to expand it) and lights that place.
  sr.querySelector('button[data-toggle="all"]').click();
  await tick(dom);
  sr.querySelector('tr.item-row[data-item-index="11"]').click();
  await tick(dom);
  sr.querySelector('button[data-action="show-on-layout"]').click();
  await tick(dom);
  assert.equal(withinDet.open, true);
  assert.equal(onePlaceBtn.getAttribute("aria-pressed"), "true");
  assert.equal(sr.activeElement, onePlaceBtn);
  assert.deepEqual(plain(layoutHost._layoutView.calls.at(-1).nets), [
    "n_same",
    "p_same",
  ]);

  // Picking the mixed multi-place fold (Row 0) highlights the union of both places.
  foldBtn.click();
  await tick(dom);
  assert.equal(foldBtn.getAttribute("aria-pressed"), "true");
  assert.deepEqual(plain(layoutHost._layoutView.calls.at(-1).devices), [
    "M1",
    "M3",
    "M2",
    "M4",
    "M6",
  ]);
  assert.deepEqual(plain(layoutHost._layoutView.calls.at(-1).nets), [
    "f1",
    "f2",
    "f3",
  ]);

  // Opening the mixed fold in place mounts its 2 place rows: place 0 merges 2
  // entries ("× 2", largest share 0.80), place 1 is a single entry (0.50, no count).
  toggleBtn.click();
  await tick(dom);
  assert.equal(toggleBtn.getAttribute("aria-expanded"), "true");
  assert.equal(toggleBtn.textContent, "hide");
  const children = Array.from(fold0.querySelectorAll(".f-fold-child"));
  assert.equal(children.length, 2, "mixed fold opens to 2 distinct places");
  assert.equal(children[0].querySelector(".f-share").textContent, "0.80");
  const c0Count = children[0].querySelector(".f-fold-count");
  assert.ok(c0Count, "merged place row carries its count badge");
  assert.equal(c0Count.textContent, "\u00d7 2");
  assert.equal(
    c0Count.getAttribute("data-tip"),
    "2 entries at one place, largest share shown",
  );
  assert.equal(children[1].querySelector(".f-share").textContent, "0.50");
  assert.equal(
    children[1].querySelector(".f-fold-count"),
    null,
    "single-member place row carries no count badge",
  );
  assert.ok(
    children[1].querySelector(".f-where").textContent.includes("M6"),
    "member with distinct place carries place_tag",
  );

  // Keyboard ArrowDown steps from folded entry -> place 0 -> place 1 -> Row 1 (one-place fold) -> Row 2.
  foldBtn.focus();
  await tick(dom);
  const press = (el, key) => {
    el.dispatchEvent(
      new dom.window.KeyboardEvent("keydown", {
        key,
        bubbles: true,
        cancelable: true,
      }),
    );
  };
  press(foldBtn, "ArrowDown");
  await tick(dom);
  const c0Btn = children[0].querySelector("button.f-btn");
  assert.equal(sr.activeElement, c0Btn);
  press(c0Btn, "ArrowDown");
  await tick(dom);
  const c1Btn = children[1].querySelector("button.f-btn");
  assert.equal(sr.activeElement, c1Btn);
  press(c1Btn, "ArrowDown");
  await tick(dom);
  assert.equal(
    sr.activeElement,
    onePlaceBtn,
    "ArrowDown moves from last place child directly to the next top-level row (one-place fold)",
  );
  press(onePlaceBtn, "ArrowDown");
  await tick(dom);
  assert.equal(
    sr.activeElement,
    symTopEntries()[2].querySelector(":scope > button.f-btn"),
    "ArrowDown skips straight past non-openable one-place fold to Row 2",
  );

  // Pick place 1, check individual focus, and clear with Escape.
  c1Btn.focus();
  await tick(dom);
  press(c1Btn, "Enter");
  await tick(dom);
  assert.equal(c1Btn.getAttribute("aria-pressed"), "true");
  assert.deepEqual(plain(layoutHost._layoutView.calls.at(-1).devices), [
    "M1",
    "M3",
    "M2",
    "M6",
  ]);
  assert.deepEqual(plain(layoutHost._layoutView.calls.at(-1).nets), [
    "f1",
    "f3",
  ]);
  press(c1Btn, "Escape");
  await tick(dom);
  assert.equal(c1Btn.getAttribute("aria-pressed"), "false");
  assert.equal(sr.activeElement, c1Btn);

  // Expand group to "all 10 rows", verify Row 8 ("show 2 entries") and Row 9
  // (one-place identical-share fold with no control), then collapse back to
  // "first 8 rows": open folded entry closes automatically.
  symMoreBtn.click();
  await tick(dom);
  assert.equal(symTopEntries().length, 10);
  assert.equal(symMoreBtn.textContent, "first 8 rows");
  const row8 = symTopEntries()[8];
  assert.equal(
    row8.querySelector('button[data-toggle="fold-items"]').textContent,
    "show 2 entries",
  );
  const row9 = symTopEntries()[9];
  assert.equal(row9.querySelector('button[data-toggle="fold-items"]'), null);
  assert.equal(
    row9.querySelector(".f-fold-count").getAttribute("data-tip"),
    "2 entries that read alike, at one place",
  );
  symMoreBtn.click();
  await tick(dom);
  assert.equal(symTopEntries().length, 8);
  assert.equal(toggleBtn.getAttribute("aria-expanded"), "false");
  assert.equal(fold0.querySelectorAll(".f-fold-child").length, 0);

  // Closing "The rest" also closes any open folded entry inside it.
  toggleBtn.click();
  await tick(dom);
  assert.equal(fold0.querySelectorAll(".f-fold-child").length, 2);
  withinDet.querySelector("summary").click();
  await tick(dom);
  assert.equal(withinDet.open, false);
  withinDet.querySelector("summary").click();
  await tick(dom);
  assert.equal(toggleBtn.getAttribute("aria-expanded"), "false");
  assert.equal(fold0.querySelectorAll(".f-fold-child").length, 0);

  // Deep "Show on the layout" #1: from a lower-share member of a merged place
  // inside Row 0 (item index 10, share 0.20 at f1/f2), opens Row 0 and picks
  // place 0 (rule:symmetry:0, representative 0.80).
  withinDet.querySelector("summary").click();
  await tick(dom);
  sr.querySelector('button[data-tab="lines"]').click();
  await tick(dom);
  sr.querySelector('tr.item-row[data-item-index="10"]').click();
  await tick(dom);
  sr.querySelector('button[data-action="show-on-layout"]').click();
  await tick(dom);
  assert.equal(withinDet.open, true);
  const mergedPlaceBtn = symGrp.querySelector(
    'button.f-btn[data-finding-id="rule:symmetry:0"]',
  );
  assert.ok(mergedPlaceBtn, "merged place row mounted and picked");
  assert.equal(mergedPlaceBtn.getAttribute("aria-pressed"), "true");
  assert.equal(sr.activeElement, mergedPlaceBtn);
  // "Open its line" from that merged place row opens item 0 (largest share 0.80).
  symGrp.querySelector('button[data-action="open-line"]').click();
  await tick(dom);
  assert.ok(
    sr
      .querySelector('tr.item-row[data-item-index="0"]')
      .classList.contains("pick"),
    "Open its line from a merged place row opens its largest-share representative",
  );

  // Deep "Show on the layout" #2: item index 13 (2nd place of Row 8 past the
  // first 8 in Symmetry): opens "The rest", expands Symmetry to all 10 rows,
  // opens Row 8's folded entry, picks child 13, and focuses it.
  sr.querySelector('button[data-tab="layout"]').click();
  await tick(dom);
  withinDet.querySelector("summary").click();
  await tick(dom);
  sr.querySelector('button[data-tab="lines"]').click();
  await tick(dom);
  sr.querySelector('tr.item-row[data-item-index="13"]').click();
  await tick(dom);
  sr.querySelector('button[data-action="show-on-layout"]').click();
  await tick(dom);
  assert.equal(withinDet.open, true);
  assert.equal(symTopEntries().length, 10);
  const deepBtn = symGrp.querySelector(
    'button.f-btn[data-finding-id="rule:symmetry:13"]',
  );
  assert.ok(deepBtn, "child inside folded entry past 8 mounted and picked");
  assert.equal(deepBtn.getAttribute("aria-pressed"), "true");
  assert.equal(sr.activeElement, deepBtn);
  assert.deepEqual(plain(layoutHost._layoutView.calls.at(-1).nets), [
    "tail",
    "tail_b",
  ]);

  // "Open its line" from inside the opened folded entry jumps back to item 13.
  symGrp.querySelector('button[data-action="open-line"]').click();
  await tick(dom);
  assert.ok(
    sr
      .querySelector('tr.item-row[data-item-index="13"]')
      .classList.contains("pick"),
  );

  // Deep "Show on the layout" #3: item index 15 (2nd member of Row 9, a
  // non-openable one-place fold past the first 8): opens "The rest", expands
  // Symmetry to 10 rows, picks Row 9's fold row (fold:rule:symmetry:14), and
  // "Open its line" opens its representative (item 14).
  sr.querySelector('button[data-tab="layout"]').click();
  await tick(dom);
  symMoreBtn.click();
  await tick(dom);
  withinDet.querySelector("summary").click();
  await tick(dom);
  sr.querySelector('button[data-tab="lines"]').click();
  await tick(dom);
  sr.querySelector('tr.item-row[data-item-index="15"]').click();
  await tick(dom);
  sr.querySelector('button[data-action="show-on-layout"]').click();
  await tick(dom);
  assert.equal(withinDet.open, true);
  assert.equal(symTopEntries().length, 10);
  const deepOneBtn = symGrp.querySelector(
    'button.f-btn[data-finding-id="fold:rule:symmetry:14"]',
  );
  assert.ok(deepOneBtn, "one-place fold past 8 mounted and picked");
  assert.equal(deepOneBtn.getAttribute("aria-pressed"), "true");
  assert.equal(sr.activeElement, deepOneBtn);
  assert.deepEqual(plain(layoutHost._layoutView.calls.at(-1).nets), [
    "n_eq",
    "p_eq",
  ]);
  symGrp.querySelector('button[data-action="open-line"]').click();
  await tick(dom);
  assert.ok(
    sr
      .querySelector('tr.item-row[data-item-index="14"]')
      .classList.contains("pick"),
  );

  // Folded entry (and merged place row with count > 1) `describeMissing` words
  // missing targets for the whole ("their").
  const { describeMissing } = await import("./js/layout.mjs");

  // A placed block's nets, one level down and two, are inside their
  // outermost instance; the former spelling's names no instance, and isn't
  // in the layout.
  const nested = (nets) => ({
    shown: { devices: [], nets: [], points: 0, boxes: 0 },
    missing: { devices: [], nets, cells: [], boxes: [], points: [] },
  });
  assert.equal(
    describeMissing(nested(["X1/mid", "X1/X3/mid"]), {
      focus: { nets: ["X1/mid", "X1/X3/mid"] },
    }),
    "its nets (X1/mid, X1/X3/mid) are inside X1: child nets aren't addressable",
  );
  assert.equal(
    describeMissing(nested(["X1:mid", "X1/X3:mid"]), {
      focus: { nets: ["X1:mid", "X1/X3:mid"] },
    }),
    "nets X1:mid, X1/X3:mid aren't in the layout",
  );
  const missingPayload = {
    shown: { devices: ["X1"], nets: ["f1"], points: 1, boxes: 0 },
    missing: {
      devices: ["X1/M3"],
      nets: ["f2"],
      layer: "m1",
      cells: [],
      boxes: [],
      points: [[50000, 50000]],
    },
  };
  const expectedMissing =
    "their device (X1/M3) is inside X1: X1 is shown; net f2 can't be highlighted on layer m1; 1 point lies outside the layout";
  assert.equal(
    describeMissing(missingPayload, {
      folded: true,
      focus: { devices: ["X1/M3"], nets: ["f1", "f2"], layer: "m1" },
    }),
    expectedMissing,
  );
  assert.equal(
    describeMissing(missingPayload, {
      folded: false,
      count: 2,
      focus: { devices: ["X1/M3"], nets: ["f1", "f2"], layer: "m1" },
    }),
    expectedMissing,
  );

  assertCleanConsole(problems);
  dom.window.close();
});

test("inline JSON omits unread fields and empty defaults across both pages without breaking live rendering", async () => {
  const extract = (html) => {
    const marker = '<script type="application/json">';
    const start = html.indexOf(marker) + marker.length;
    const end = html.indexOf("</script>", start);
    return JSON.parse(html.slice(start, end));
  };
  for (const [label, html] of [
    ["single-tab", PAGE_HTML],
    ["two-tab", TWO_TABS_HTML],
  ]) {
    const data = extract(html);
    for (const k of ["block", "block_label", "pdk", "probe_group"]) {
      assert.equal(data[k], undefined, `${label}: PageModel.${k} omitted`);
    }
    if (data.layout_unplaced) {
      assert.equal(
        data.layout_unplaced.total,
        undefined,
        `${label}: UnplacedSummaryModel.total omitted`,
      );
    }
    for (const sec of ["shortfalls", "within"]) {
      for (const grp of (data.layout_groups && data.layout_groups[sec]) || []) {
        for (const k of [
          "over_count",
          "over_accepted_count",
          "over_unaccepted_count",
        ]) {
          assert.equal(
            grp[k],
            undefined,
            `${label}: LayoutGroupModel.${k} omitted`,
          );
        }
      }
    }
    for (const part of data.parts) {
      for (const row of part.rows) {
        for (const k of ["rating_class", "resting"]) {
          assert.equal(row[k], undefined, `${label}: RowModel.${k} omitted`);
        }
        if (row.share) {
          for (const k of [
            "max_share",
            "infinite",
            "max_share_text",
            "held_count",
            "items_text",
            "over_count",
            "over_accepted_count",
            "over_unaccepted_count",
            "over_text",
            "past_one_text",
            "accepted_count",
            "item_count",
          ]) {
            assert.equal(
              row.share[k],
              undefined,
              `${label}: ShareSummary.${k} omitted`,
            );
          }
        }
        if (row.worst) {
          assert.equal(row.worst.items, undefined);
        }
        for (const r of row.rests_on || []) {
          for (const k of ["kind", "holds", "estimate"]) {
            assert.equal(r[k], undefined);
          }
        }
        for (const a of row.acceptances || []) {
          assert.equal(a.statement, undefined);
          assert.equal(a.count, undefined);
          for (const it of a.items || []) {
            for (const k of ["bound_words", "detail", "cuts", "path", "why"]) {
              assert.equal(it[k], undefined);
            }
          }
        }
        for (const lo of row.left_out || []) {
          assert.equal(lo.what, undefined);
          assert.equal(lo.why, undefined);
        }
        if (row.checked_by) {
          assert.equal(row.checked_by.inventory, undefined);
          for (const p of row.checked_by.purposes || []) {
            assert.equal(p.words, undefined);
            assert.equal(p.package_reading, undefined);
          }
          for (const e of row.checked_by.estimates || []) {
            for (const k of [
              "holds",
              "taken",
              "firmness",
              "basis",
              "source",
              "missing",
              "why",
              "figures_text",
            ]) {
              assert.equal(e[k], undefined);
            }
          }
        }
        for (const it of row.items || []) {
          for (const k of [
            "places",
            "quantity",
            "role",
            "least",
            "share",
            "infinite",
            "accepted_by",
            "bound",
            "at_most",
            "counts",
            "estimate",
          ]) {
            assert.equal(it[k], undefined, `${label}: ItemModel.${k} omitted`);
          }
          if (!it.held) {
            assert.equal(it.share_text, undefined);
            assert.equal(it.value_limit_text, undefined);
          }
        }
      }
    }
  }

  // Resolved layout entries no longer carry dead `places`, `basis`, `over_*`, or `total`.
  const { resolveLayoutSections, resolveLayoutUnplaced } =
    await import("./js/layout.mjs");
  const two = extract(TWO_TABS_HTML);
  const resolved = resolveLayoutSections(two.parts, two.layout_groups);
  const g0 = resolved.shortfalls[0];
  assert.equal("basis" in g0, false);
  assert.equal("over_count" in g0, false);
  assert.equal("places" in g0.items[0], false);
  const unp = resolveLayoutUnplaced(two.parts, two.layout_unplaced);
  assert.equal("total" in unp, false);
});

test("capped places_in_all item names the first 100 of 1,234 places in the item readout (closed and opened) and on the layout tab entry", async () => {
  const { dom, problems } = await loadHtml(TWO_TABS_HTML, {
    motion: "reduce",
  });
  const host = dom.window.document.getElementById("fixture-signoff");
  const layoutHost = host.querySelector(":scope > .layout-embed .layout-view");
  const sr = shadowOf(dom);

  // 1. Lines tab: open Antenna -> pick `.met1.1` (100 of 1,234 places).
  sr.querySelector('tr.row[data-row="rule:antenna"]').click();
  await tick(dom);
  const detail = openDetail(sr);
  detail.querySelector("table.items tbody tr.item-row").click();
  await tick(dom);
  const readout = () => openDetail(sr).querySelector(".item-readout");
  const btn = () => readout().querySelector('button[data-toggle="places-all"]');
  const cap = () => readout().querySelector(".ir-places-cap");
  assert.equal(btn().textContent, "and 97 more");
  assert.equal(btn().getAttribute("aria-expanded"), "false");
  assert.equal(
    cap().textContent,
    "the data carries only the first 100 of 1,234 places",
  );
  assert.equal(readout().querySelector(".ir-places-rest"), null);

  // Open the 97 remaining carried places: button flips to `"the first 3"` and
  // all 100 carried boxes appear ahead of the cap note.
  btn().click();
  await tick(dom);
  assert.equal(btn().textContent, "the first 3");
  assert.equal(btn().getAttribute("aria-expanded"), "true");
  const rest = readout().querySelector(".ir-places-rest");
  assert.ok(rest && rest.textContent.includes("(9900, 0) to (9950, 50) nm"));
  assert.ok(
    rest.compareDocumentPosition(cap()) &
      dom.window.Node.DOCUMENT_POSITION_FOLLOWING,
    "cap note sits directly after the opened 100 places",
  );
  assert.equal(
    cap().textContent,
    "the data carries only the first 100 of 1,234 places",
  );

  // 2. Layout tab: Antenna shortfall group header says `(not accepted)` on the
  //    mixed page, its entry shows `"lights the first 100 of 1,234 places"`,
  //    and picking it passes all 100 carried boxes to layoutView.focus.
  sr.querySelector('button[data-tab="layout"]').click();
  await tick(dom);
  const antGrp = sr.querySelector(
    '.f-group[data-section="shortfalls"][data-row="rule:antenna"]',
  );
  assert.ok(antGrp, "Antenna shortfall group rendered");
  assert.equal(
    antGrp.querySelector(".f-gshort").textContent,
    "1 of 1 falls short (not accepted)",
  );
  const antCap = antGrp.querySelector(".f-cap");
  assert.ok(antCap, "layout entry renders capped-places note");
  assert.equal(antCap.textContent, "lights the first 100 of 1,234 places");
  assert.equal(
    antCap.getAttribute("data-tip"),
    "the data carries only the first 100 of 1,234 places",
  );
  assert.equal(
    antGrp.querySelector(".f-variant"),
    null,
    "non-variant layout entry omits variant note",
  );
  antGrp.querySelector("button.f-btn").click();
  await tick(dom);
  assert.equal(layoutHost._layoutView.calls.at(-1).boxes.length, 100);

  assertCleanConsole(problems);
  dom.window.close();
});

test("variant places render qualifier and item sentence on the Lines tab, short note on the Layout tab, and focus the top-cell boxes", async () => {
  const { dom, problems } = await loadHtml(TWO_TABS_HTML, {
    motion: "reduce",
  });
  const host = dom.window.document.getElementById("fixture-signoff");
  const layoutHost = host.querySelector(":scope > .layout-embed .layout-view");
  const sr = shadowOf(dom);

  // 1. Lines tab: open Child metal width (`guideline:G1`), which holds G1_M1
  //    (1 variant box) and G1_M2 (2 variant boxes + 1 plain top-cell box).
  sr.querySelector('tr.row[data-row="guideline:G1"]').click();
  await tick(dom);
  const detail = openDetail(sr);
  const itemRows = Array.from(
    detail.querySelectorAll("table.items tbody tr.item-row"),
  );
  assert.equal(itemRows.length, 2);

  // Pick G1_M1 (1 of 1 box is a variant placement).
  itemRows[0].click();
  await tick(dom);
  let readout = openDetail(sr).querySelector(".item-readout");
  assert.equal(
    readout.querySelector(".ir-places-head").textContent,
    "place: (17000, 2000) to (19000, 2100) nm, at one placement of CHILD's variant m90",
  );
  assert.equal(readout.querySelector(".ir-places-cap"), null);
  assert.equal(
    readout.querySelector(".ir-places-variant").textContent,
    "this box is at one placement of a cell's variant; the marker is at every placement of the variant, which may be placed elsewhere too",
  );

  // Pick G1_M2 (2 of 3 boxes are variant placements, 1 is a plain top-cell box).
  itemRows[1].click();
  await tick(dom);
  readout = openDetail(sr).querySelector(".item-readout");
  assert.equal(
    readout.querySelector(".ir-places-head").textContent,
    "places: (1000, 2000) to (3000, 2100) nm, at one placement of CHILD's variant r0; (17000, 2000) to (19000, 2100) nm, at one placement of CHILD's variant m90; (5000, 2000) to (6000, 2100) nm",
  );
  assert.equal(
    readout.querySelector(".ir-places-variant").textContent,
    "2 of these 3 boxes are each at one placement of a cell's variant; a box's marker is at every placement of its variant, which may be placed elsewhere too",
  );

  // 2. Layout tab: Child metal width shortfall entries show the short variant
  //    wording with the full sentence as tooltip, and picking each focuses its
  //    top-cell box(es) unchanged.
  sr.querySelector('button[data-tab="layout"]').click();
  await tick(dom);
  const g1Grp = sr.querySelector(
    '.f-group[data-section="shortfalls"][data-row="guideline:G1"]',
  );
  assert.ok(g1Grp, "Child metal width shortfall group rendered");
  const entries = Array.from(g1Grp.querySelectorAll(".f-entry"));
  assert.equal(entries.length, 2);

  const v0 = entries[0].querySelector(".f-variant");
  assert.ok(v0, "single-variant entry renders .f-variant");
  assert.equal(
    v0.textContent,
    "its box is at one placement of a cell's variant",
  );
  assert.equal(
    v0.getAttribute("data-tip"),
    "this box is at one placement of a cell's variant; the marker is at every placement of the variant, which may be placed elsewhere too",
  );
  entries[0].querySelector("button.f-btn").click();
  await tick(dom);
  assert.deepEqual(
    JSON.parse(JSON.stringify(layoutHost._layoutView.calls.at(-1))),
    {
      boxes: [[17000, 2000, 19000, 2100]],
      reveal: true,
    },
  );

  const v1 = entries[1].querySelector(".f-variant");
  assert.ok(v1, "multi-variant entry renders .f-variant");
  assert.equal(
    v1.textContent,
    "2 of 3 boxes are each at one placement of a cell's variant",
  );
  assert.equal(
    v1.getAttribute("data-tip"),
    "2 of these 3 boxes are each at one placement of a cell's variant; a box's marker is at every placement of its variant, which may be placed elsewhere too",
  );
  entries[1].querySelector("button.f-btn").click();
  await tick(dom);
  assert.deepEqual(
    JSON.parse(JSON.stringify(layoutHost._layoutView.calls.at(-1))),
    {
      boxes: [
        [1000, 2000, 3000, 2100],
        [17000, 2000, 19000, 2100],
        [5000, 2000, 6000, 2100],
      ],
      reveal: true,
    },
  );

  assertCleanConsole(problems);
  dom.window.close();
});

test("row strips are entered from their row's disclosure via ArrowRight rather than by Tab, support arrows/Enter/Escape/Left-exit/Up/Down/Tab, and keep legend and item strips non-interactive", async () => {
  const { dom, problems } = await loadHtml(PAGE_HTML, { motion: "reduce" });
  const sr = shadowOf(dom);
  const vRowId = "rule:voltages:gate and channel";
  const vRow = sr.querySelector(`tr.row[data-row="${vRowId}"]`);
  const disc = vRow.querySelector("button.disc");
  const vStrip = vRow.querySelector("td.sharecell .lv-strip");
  assert.ok(vStrip, "Voltages row has .lv-strip");
  assert.equal(
    vStrip.getAttribute("tabindex"),
    "-1",
    "row strip is script-focusable only, not its own tab stop",
  );
  assert.equal(vStrip.getAttribute("role"), "listbox");
  assert.equal(
    vStrip.querySelectorAll("[tabindex]").length,
    0,
    "no inner tab stops inside a row strip",
  );
  // The table itself keeps a single roving tab stop (one button.disc) and zero
  // strip tab stops.
  const tableTabStops = Array.from(
    sr.querySelectorAll('table.lines [tabindex="0"]'),
  );
  assert.equal(tableTabStops.length, 1);
  assert.ok(tableTabStops[0].matches("button.disc"));
  assert.equal(
    sr.querySelectorAll('table.lines .lv-strip[tabindex="0"]').length,
    0,
  );
  assert.equal(
    disc.getAttribute("aria-description"),
    "Right arrow enters the strip",
  );

  // A row without a strip has no aria-description and ignores ArrowRight.
  const noStripRow = Array.from(sr.querySelectorAll("tr.row")).find(
    (tr) => !tr.querySelector("td.sharecell .lv-strip"),
  );
  assert.ok(noStripRow, "fixture has a row without a strip");
  const noStripDisc = noStripRow.querySelector("button.disc");
  assert.equal(noStripDisc.hasAttribute("aria-description"), false);

  // Legend strips and per-item strips inside a row detail carry no tabindex.
  sr.querySelector('button[data-legend="toggle"]').click();
  await tick(dom);
  const legendStrips = Array.from(sr.querySelectorAll(".legend-box .lv-strip"));
  assert.ok(legendStrips.length > 0, "legend renders example strips");
  assert.ok(
    legendStrips.every((s) => !s.hasAttribute("tabindex")),
    "legend example strips carry no tabindex",
  );
  sr.querySelector('button[data-legend="toggle"]').click();
  await tick(dom);

  const press = async (target, key, extra = {}) => {
    const ev = new dom.window.KeyboardEvent("keydown", {
      key,
      bubbles: true,
      cancelable: true,
      ...extra,
    });
    target.dispatchEvent(ev);
    await tick(dom);
    return ev;
  };
  const tipEl = () => sr.querySelector(".signoff > .tip");

  // ArrowRight on a row with no strip does nothing.
  noStripDisc.focus();
  await tick(dom);
  const rightNoStrip = await press(noStripDisc, "ArrowRight");
  assert.equal(rightNoStrip.defaultPrevented, false);
  assert.equal(sr.activeElement, noStripDisc);

  // ArrowRight on Voltages's disclosure enters its strip at its first stop and
  // shows its tip in .tip.
  disc.focus();
  await tick(dom);
  await press(disc, "ArrowRight");
  assert.equal(sr.activeElement, vStrip);
  assert.ok(vStrip.getAttribute("aria-activedescendant"));
  assert.equal(tipEl().style.display, "block");
  const firstTip = tipEl().textContent;
  assert.ok(firstTip.length > 0, "entering strip shows active item tip");

  // ArrowLeft at the first stop returns focus to button.disc and hides .tip.
  await press(vStrip, "ArrowLeft");
  assert.equal(sr.activeElement, disc);
  assert.equal(vStrip.getAttribute("aria-activedescendant"), null);
  assert.equal(tipEl().style.display, "none");

  // Re-enter via ArrowRight and walk through dots and both accepted bound marks
  // (1.2 and 1.3), updating .tip without moving table row focus.
  await press(disc, "ArrowRight");
  assert.equal(sr.activeElement, vStrip);
  const markTips = [];
  for (let i = 0; i < 20; i++) {
    await press(vStrip, "ArrowRight");
    const activeId = vStrip.getAttribute("aria-activedescendant");
    const activeEl = activeId ? sr.getElementById(activeId) : null;
    if (activeEl && activeEl.classList.contains("mark")) {
      const tipText =
        tipEl().style.display === "block" ? tipEl().textContent : "";
      if (!markTips.includes(tipText)) markTips.push(tipText);
      // Enter and Space on a mark do nothing and do NOT open the row.
      await press(vStrip, "Enter");
      await press(vStrip, " ");
      assert.equal(
        vRow.classList.contains("open"),
        false,
        "Enter/Space on a mark must not open the row",
      );
    }
  }
  assert.deepEqual(
    markTips,
    ["M2: V_GS: at most 1.2", "M1: V_GB: at most 1.3"],
    "ArrowRight reaches both accepted bound marks and shows each tip via .tip",
  );
  assert.equal(
    sr.activeElement,
    vStrip,
    "arrows and mark activation keep focus on the strip",
  );

  // Home moves back to the first dot, step right once, and Enter picks it,
  // opening the row and its item readout box, hiding the tip, and keeping focus
  // on the strip.
  await press(vStrip, "Home");
  await press(vStrip, "ArrowRight");
  const pickedTip = tipEl().textContent;
  assert.equal(tipEl().style.display, "block");
  await press(vStrip, "Enter");
  assert.equal(vRow.classList.contains("open"), true, "Enter on dot opens row");
  assert.equal(
    sr.activeElement,
    vStrip,
    "keyboard pick keeps focus on the strip so arrows continue naturally",
  );
  assert.equal(
    tipEl().style.display,
    "none",
    "tip hides after Enter opens the detail box",
  );
  const detail = openDetail(sr);
  assert.ok(detail.querySelector(".item-readout"), "item readout box opened");
  const perItemStrips = Array.from(
    detail.querySelectorAll("td.it-strip .lv-strip"),
  );
  assert.ok(perItemStrips.length > 0);
  assert.ok(
    perItemStrips.every((s) => !s.hasAttribute("tabindex")),
    "per-item strips inside an open row carry no tabindex",
  );

  // Escape from inside the strip returns focus to button.disc (row stays open),
  // and re-entering with ArrowRight lands on the picked dot.
  await press(vStrip, "Escape");
  assert.equal(vStrip.getAttribute("aria-activedescendant"), null);
  assert.equal(sr.activeElement, disc);
  assert.equal(vRow.classList.contains("open"), true);
  await press(disc, "ArrowRight");
  assert.equal(sr.activeElement, vStrip);
  assert.equal(tipEl().textContent, pickedTip);

  // Escape back to disc, then second Escape on disc closes the open row.
  await press(vStrip, "Escape");
  assert.equal(sr.activeElement, disc);
  await press(disc, "Escape");
  assert.equal(vRow.classList.contains("open"), false);
  assert.equal(sr.activeElement, disc);

  // Tab / Shift+Tab from inside the strip move focus to button.disc without
  // preventing default so browser Tab order advances from the row's disclosure.
  await press(disc, "ArrowRight");
  assert.equal(sr.activeElement, vStrip);
  const tabEv = await press(vStrip, "Tab", { shiftKey: true });
  assert.equal(tabEv.defaultPrevented, false);
  assert.equal(sr.activeElement, disc);
  assert.equal(tipEl().style.display, "none");

  // ArrowDown / ArrowUp from inside the strip move to the next / previous row's
  // disclosure and hide the tip.
  await press(disc, "ArrowRight");
  assert.equal(sr.activeElement, vStrip);
  await press(vStrip, "ArrowDown");
  assert.ok(sr.activeElement && sr.activeElement.matches("button.disc"));
  assert.notEqual(sr.activeElement, disc);
  assert.equal(tipEl().style.display, "none");
  await press(sr.activeElement, "ArrowUp");
  assert.equal(sr.activeElement, disc);

  assertCleanConsole(problems);
  dom.window.close();
});

test("collapsed rows show post-layout subset clause beside rating and qualified Spec lead", async () => {
  const { dom, problems } = await loadHtml(POSTLAYOUT_SUBSET_HTML);
  const sr = shadowOf(dom);

  const rows = Array.from(sr.querySelectorAll("table.lines tr.row"));
  const rowByCheck = (name) =>
    rows.find(
      (tr) => tr.querySelector("td.check .cname")?.textContent === name,
    );

  const specRow = rowByCheck("Spec");
  assert.ok(specRow, "Spec row rendered");
  assert.equal(
    specRow.classList.contains("open"),
    false,
    "Spec row starts collapsed",
  );
  assert.equal(specRow.querySelector("td.rate-cell .rate")?.textContent, "OK");
  assert.equal(
    specRow.querySelector("td.rate-cell .rate-sub")?.textContent,
    "after layout, 2 of 15 conditions",
  );
  assert.equal(
    specRow.querySelector("td.sharecell .words-line")?.textContent.trim(),
    "Its expectation met before layout, and after it on the conditions checked",
  );

  const wiringRow = rowByCheck("Top metal for supply and ground");
  assert.ok(wiringRow, "Top metal for supply and ground row rendered");
  assert.equal(
    wiringRow.classList.contains("open"),
    false,
    "guideline row starts collapsed",
  );
  assert.equal(
    wiringRow.querySelector("td.rate-cell .rate")?.textContent,
    "OK",
  );
  assert.equal(
    wiringRow.querySelector("td.rate-cell .rate-sub")?.textContent,
    "after layout, 2 of 15 conditions",
  );

  assertCleanConsole(problems);
  dom.window.close();
});
