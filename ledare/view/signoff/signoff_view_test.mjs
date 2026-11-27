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
      .textContent.includes("What a foundry's sign-off asks of"),
  );

  // No top legend panel row at rest; instead the Legend button sits in `.bar`
  // immediately to the right of the order toggle, starts closed with no legend
  // box or strips mounted, toggles in place between `.bar` and `.tframe`, keeps
  // `aria-expanded` and `.active` in sync, draws all 5 shared strip marks when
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
  assert.equal(legendStrips.length, 5, "legend renders 5 shared strip marks");
  assert.equal(
    legendStrips[4].querySelector(".bcount").textContent,
    "2",
    "beyond legend mark draws count",
  );

  legendBtn.click();
  await tick(dom);
  assert.equal(legendBtn.getAttribute("aria-expanded"), "false");
  assert.equal(legendBtn.classList.contains("active"), false);
  assert.equal(legendWrap.classList.contains("shut"), true);
  assert.equal(sr.querySelector(".legend-box"), null);

  // Bottom drawer holds both left-out entries (with count) and "Not listed".
  const leftOut = sr.querySelector("details.left-out.inspector");
  assert.ok(leftOut);
  assert.equal(leftOut.querySelector("summary .count").textContent, "2");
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
  assert.equal(vStrip.querySelectorAll(".dot").length, 10);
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
    "Gaps held equal",
    "Drops",
    "Poly currents",
    "Narrow poly",
    "Voltages: transients",
    "Voltages: junctions",
    "Tap distance",
    "Resistor currents",
    "DRC",
    "Matching",
    "Route end pads",
    "Contact coverage",
    "The guideline deck's other outputs",
  ]);

  tableBtn.click();
  await tick(dom);
  assert.deepEqual(rowNames(sr), [
    "DRC",
    "Matching",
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
    "The guideline deck's other outputs",
    "Route end pads",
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
  assert.ok(crossingReadout.includes("place: drawing first"), crossingReadout);
  assert.ok(crossingReadout.includes("shielded return"), crossingReadout);

  // 0c. Drops (opted out): empty `Line.by` with non-empty `CheckedBy.groups`
  //     renders "What checked it" with group chips carrying their levels.
  sr.querySelector('tr.row[data-row="rule:drops"]').click();
  await tick(dom);
  detail = openDetail(sr);
  const dropChips = Array.from(detail.querySelectorAll(".cb-chips .chip")).map(
    (el) => el.textContent,
  );
  assert.deepEqual(dropChips, ["M1/M2 (precise)", "M3/M4 (moderate)"]);
  assert.ok(
    Array.from(detail.querySelectorAll("h5"))
      .map((h) => h.textContent)
      .includes("What checked it"),
  );

  // 1. Voltages: gate and channel — estimates list, unfinishing banner,
  //    worst 8 / all 10, item pick with accepted_as, places, and reason.
  sr.querySelector('tr.row[data-row="rule:voltages:gate and channel"]').click();
  await tick(dom);
  detail = openDetail(sr);
  assert.ok(detail.textContent.includes("estimated_gate_body_voltage"));
  assert.ok(detail.textContent.includes("Ledare's: core: nmos = 1.95 V"));
  assert.ok(detail.querySelector(".unfin"), "unfinishing banner rendered");
  assert.ok(detail.textContent.includes("marks the block unfinished"));
  assert.equal(detail.querySelectorAll("table.items tbody tr").length, 8);

  detail.querySelector('button[data-toggle="all"]').click();
  await tick(dom);
  assert.equal(
    openDetail(sr).querySelectorAll("table.items tbody tr").length,
    10,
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
  assert.ok(tip.textContent.includes("Ledare"));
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
  const matchBtn = sr.querySelector(
    'tr.row[data-row="rule:matching"] button.disc',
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
    matchBtn,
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
    'tr.row[data-row="rule:matching"] button.disc',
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
    assert.equal(vWrap.querySelectorAll("table.items tbody tr").length, 10);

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
  assert.equal(dots.length, 10);

  // Visual stacking order places the lowest-share item (`M10: V_GS`, item index 9)
  // first and the worst item (`M1: V_GB`, item index 0) last.
  assert.ok(dots[0].getAttribute("data-tip").includes("M10: V_GS"));
  assert.ok(dots[9].getAttribute("data-tip").includes("M1: V_GB"));
  assert.ok(dots[9].classList.contains("w"));

  // Clicking dot 0 (item index 9, beyond the initial 8) opens the row, expands
  // all 10 items, marks dot 0 with `.pick`, and shows M10's readout.
  dots[0].click();
  await tick(dom);
  assert.ok(vRow.classList.contains("open"), "dot click opens row");
  assert.ok(!wrapOf(sr, vRowId).classList.contains("shut"));
  assert.ok(dots[0].classList.contains("pick"), "setPick marks clicked dot");
  const detail = openDetail(sr);
  const itemRows = detail.querySelectorAll("table.items tbody tr.item-row");
  assert.equal(itemRows.length, 10, "all 10 items expanded for index >= 8");
  assert.ok(itemRows[9].classList.contains("pick"));
  assert.equal(
    itemRows[9].querySelectorAll("td.it-strip .lv-strip .dot").length,
    1,
    "each held item row draws its single-dot strip",
  );
  assert.ok(
    detail.querySelector(".item-readout").textContent.includes("M10: V_GS"),
  );

  // Clicking another dot (dot 9, worst item M1) while the row is ALREADY open
  // switches the pick WITHOUT toggling the row closed (`isPickClick`).
  dots[9].click();
  await tick(dom);
  assert.ok(
    vRow.classList.contains("open"),
    "dot click does not close open row",
  );
  assert.ok(!dots[0].classList.contains("pick"));
  assert.ok(dots[9].classList.contains("pick"));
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
    // Click dot 0 (`M10: V_GS`, item index 9) while the row is closed.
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
    assert.equal(scrollCalls[0].idx, "9");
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
  for (const expected of [
    "Legend",
    "DRC",
    "KLayout's sky130A_mr.drc",
    "Tap distance",
    "Rests on: V_GB against Ledare's rough estimate; transients against the block's own figure",
    "Voltages: gate and channel",
    "Diff spacing",
    "The DRC package's guideline deck (DF.1b); for manufacturing yield",
    "Poly spacing",
    "Left out of checks that pass",
    "Not listed",
  ]) {
    assert.ok(
      text.includes(expected),
      `missing ${expected} in static fallback`,
    );
  }
  dom.window.close();
});
