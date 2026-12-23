// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// End-to-end verification-view test on the real built HTML pages of
// `buffer_stages_extracted` (spliced), `depth_parent_spliced` (3-level nested
// spliced), `buffer_parent` (plain), and `//blocks/buffer` (plain drawn),
// running their embedded script and Alpine in jsdom.
import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";
import { JSDOM } from "jsdom";

async function loadPage(path) {
  const html = fs.readFileSync(path, "utf8");
  const dom = new JSDOM(html, {
    runScripts: "dangerously",
    url: "https://example.test/verification_view.html",
  });
  for (let i = 0; i < 6; i++) {
    await new Promise((resolve) => dom.window.setTimeout(resolve, 0));
  }
  return dom;
}

async function click(dom, el) {
  el.dispatchEvent(
    new dom.window.MouseEvent("click", { bubbles: true, cancelable: true }),
  );
  for (let i = 0; i < 4; i++) {
    await new Promise((resolve) => dom.window.setTimeout(resolve, 0));
  }
}

test("built buffer_stages_extracted verification view renders Children toggle, box, resting lines, and schematic instance badges", async () => {
  const dom = await loadPage(process.env.SPLICED_VIEW_HTML);
  const host = dom.window.document.querySelector(".ledare-view.bench-view");
  assert.ok(host, "bench-view host present");
  const sr = host.shadowRoot;
  const results = sr.querySelector(".results");
  assert.ok(results, "live results pane mounted");

  // Top-row Children toggle shows compact tally and starts closed.
  const toggle = results.querySelector('button[data-children="toggle"]');
  assert.ok(toggle, "Children toggle rendered");
  assert.equal(toggle.getAttribute("aria-expanded"), "false");
  assert.equal(toggle.textContent.trim(), "Children · 2 extracted");

  // Stage label remains "before layout".
  assert.match(
    results.querySelector(".rlegend").textContent,
    /before layout, one condition/,
  );

  // Clicking opens the box in place with both children, LVS pass, and unwired note.
  await click(dom, toggle);
  assert.equal(toggle.getAttribute("aria-expanded"), "true");
  const box = results.querySelector(".children-box");
  assert.ok(box, "children-box opened");
  const text = box.textContent;
  assert.ok(text.includes("first"), text);
  assert.ok(text.includes("//blocks/inverter:inverter"), text);
  assert.ok(text.includes("second"), text);
  assert.ok(text.includes("//blocks/buffer:inverter_x3"), text);
  assert.ok(text.includes("LVS passes"), text);
  assert.ok(
    text.includes("the wiring between buffer's children isn't drawn"),
    text,
  );

  // "What the results rest on" holds the spliced resting lines and counts them.
  const rnotes = results.querySelector("details.rnotes");
  const count = Number(rnotes.querySelector(".count").textContent);
  const noteItems = Array.from(rnotes.querySelectorAll("ul > li")).map(
    (li) => li.textContent,
  );
  assert.ok(count >= 3, `expected >= 3 resting items, got ${count}`);
  assert.ok(
    noteItems.some((n) =>
      n.includes("with first and second as extracted from their layouts"),
    ),
    JSON.stringify(noteItems),
  );
  assert.ok(
    noteItems.some((n) => n.startsWith("first: ")),
    JSON.stringify(noteItems),
  );
  assert.ok(
    noteItems.some((n) => n.startsWith("second: ")),
    JSON.stringify(noteItems),
  );

  // Opening dc_state/dc_output_low -> Schematic tab displays "extracted" badges
  // on both child instances (X1 and X2) in the embedded buffer schematic.
  const opRow = results.querySelector(
    'tr.row[data-line="dc_state/dc_output_low"]',
  );
  assert.ok(opRow, "dc_state/dc_output_low row exists");
  await click(dom, opRow.querySelector("button.disc"));
  const schemBtn = results.querySelector(
    '.rdetail [data-set="tab"][data-v="schem"]',
  );
  assert.ok(schemBtn, "Schematic tab exists");
  await click(dom, schemBtn);
  const block = results.querySelector(".opslot > .schematic-view");
  assert.ok(block, "embedded block schematic placed");
  const allNotes = Array.from(
    block._schematicView.level.notes.querySelectorAll("g.note"),
  ).map((g) => [g.textContent, g.getAttribute("class")]);
  const badges = allNotes.filter(([t]) => t === "extracted");
  assert.equal(
    badges.length,
    2,
    `expected 2 extracted badges (X1 and X2), got ${badges.length}; allNotes=${JSON.stringify(allNotes)}, parts=${JSON.stringify(block._schematicView.data.parts)}`,
  );
  for (const [, cls] of badges) {
    assert.equal(cls, "note value strong");
  }
});

test("built plain buffer_parent verification view renders no Children templates or CSS", async () => {
  const dom = await loadPage(process.env.PLAIN_VIEW_HTML);
  const host = dom.window.document.querySelector(".ledare-view.bench-view");
  assert.ok(host, "bench-view host present");
  // Shadow DOM markup and stylesheet carry no Children templates or CSS rules.
  const shadowHtml = host.shadowRoot.innerHTML;
  assert.equal(shadowHtml.includes("children-seg"), false);
  assert.equal(shadowHtml.includes("children-box"), false);
  assert.equal(shadowHtml.includes("children-panel"), false);
  assert.equal(shadowHtml.includes("fwrap cwrap"), false);

  const results = host.shadowRoot.querySelector(".results");
  assert.ok(results, "live results pane mounted");
  assert.equal(results.querySelector('button[data-children="toggle"]'), null);
  assert.equal(results.querySelector(".cwrap"), null);
});

test("built plain drawn buffer verification view keeps baseline shared-level Schematic tab annotations unchanged", async () => {
  const dom = await loadPage(process.env.PLAIN_DRAWN_VIEW_HTML);
  const host = dom.window.document.querySelector(".ledare-view.bench-view");
  assert.ok(host, "bench-view host present");
  const shadowHtml = host.shadowRoot.innerHTML;
  assert.equal(shadowHtml.includes("children-seg"), false);
  assert.equal(shadowHtml.includes("children-box"), false);
  assert.equal(shadowHtml.includes("children-panel"), false);
  assert.equal(shadowHtml.includes("fwrap cwrap"), false);

  const results = host.shadowRoot.querySelector(".results");
  assert.ok(results, "live results pane mounted");
  assert.equal(results.querySelector('button[data-children="toggle"]'), null);
  assert.equal(results.querySelector(".cwrap"), null);

  // Unconditionally open a solved-OP row and mount the shared-level Schematic tab.
  const opRow = results.querySelector(
    'tr.row[data-line="static_levels/output_low"]',
  );
  assert.ok(opRow, "plain drawn buffer has static_levels/output_low row");
  await click(dom, opRow.querySelector("button.disc"));
  const schemBtn = results.querySelector(
    '.rdetail [data-set="tab"][data-v="schem"]',
  );
  assert.ok(schemBtn, "plain drawn buffer offers Schematic tab");
  await click(dom, schemBtn);
  const block = results.querySelector(".opslot > .schematic-view");
  assert.ok(block, "plain drawn embedded block schematic placed");
  assert.equal(
    block._schematicView.data.level,
    1,
    "plain drawn block mounts shared level 1",
  );
  const notes = Array.from(
    block._schematicView.level.notes.querySelectorAll("g.note"),
  );
  assert.equal(
    notes.length,
    0,
    "plain drawn shared-level Schematic tab keeps 0 baseline root SVG notes",
  );
});

test("built depth_parent_spliced verification view renders nested schematic child, extracted grandchildren, and both undrawn-wiring notes", async () => {
  const dom = await loadPage(process.env.DEPTH_PARENT_VIEW_HTML);
  const host = dom.window.document.querySelector(".ledare-view.bench-view");
  assert.ok(host, "bench-view host present");
  const sr = host.shadowRoot;
  const results = sr.querySelector(".results");
  assert.ok(results, "live results pane mounted");

  // Top-row Children toggle shows mixed tally and starts closed.
  const toggle = results.querySelector('button[data-children="toggle"]');
  assert.ok(toggle, "Children toggle rendered");
  assert.equal(toggle.getAttribute("aria-expanded"), "false");
  assert.equal(
    toggle.textContent.trim(),
    "Children · 1 schematic, 1 extracted",
  );

  // Stage label remains "before layout".
  assert.match(
    results.querySelector(".rlegend").textContent,
    /before layout, one condition/,
  );

  // Clicking opens the recursive Children box with both levels and both unwired notes.
  await click(dom, toggle);
  assert.equal(toggle.getAttribute("aria-expanded"), "true");
  const box = results.querySelector(".children-box");
  assert.ok(box, "children-box opened");

  const topItems = Array.from(
    box.querySelectorAll(":scope > ul.clist > li.citem"),
  );
  assert.equal(topItems.length, 2, "two direct children (buffer and inverter)");

  // Direct schematic child `buffer` with nested extracted grandchildren and unwired note.
  const bufRow = topItems[0].querySelector(":scope > .crow");
  assert.equal(bufRow.querySelector("code.chip").textContent.trim(), "buffer");
  assert.equal(
    bufRow.querySelector(".cform").getAttribute("data-form"),
    "schematic",
  );
  assert.ok(
    bufRow.textContent.includes(
      "//framework_tests/private/child_forms:buffer_stages_extracted",
    ),
    bufRow.textContent,
  );
  const nestedList = topItems[0].querySelector(":scope > ul.clist.nested");
  assert.ok(nestedList, "nested grandchild list rendered under buffer");
  const nestedText = nestedList.textContent;
  assert.ok(nestedText.includes("first"), nestedText);
  assert.ok(nestedText.includes("//blocks/inverter:inverter"), nestedText);
  assert.ok(nestedText.includes("second"), nestedText);
  assert.ok(nestedText.includes("//blocks/buffer:inverter_x3"), nestedText);
  assert.ok(nestedText.includes("LVS passes"), nestedText);
  const nestedUnwired = nestedList.querySelector(":scope > li.cunwired-item");
  assert.ok(nestedUnwired, "nested unwired note rendered under buffer");
  assert.equal(
    nestedUnwired.textContent.trim(),
    "the wiring between buffer's children isn't drawn",
  );

  // Direct extracted sibling `inverter`.
  const invRow = topItems[1].querySelector(":scope > .crow");
  assert.equal(
    invRow.querySelector("code.chip").textContent.trim(),
    "inverter",
  );
  assert.equal(
    invRow.querySelector(".cform").getAttribute("data-form"),
    "extracted",
  );
  assert.ok(
    invRow.textContent.includes("//blocks/inverter:inverter"),
    invRow.textContent,
  );
  assert.ok(invRow.textContent.includes("LVS passes"), invRow.textContent);

  // Top-level undrawn-wiring note for `depth_parent`.
  const topUnwired = box.querySelector(":scope > p.cunwired");
  assert.ok(topUnwired, "top-level unwired note rendered");
  assert.equal(
    topUnwired.textContent.trim(),
    "the wiring between depth_parent's children isn't drawn",
  );

  // "What the results rest on" counts and includes top and nested resting lines.
  const rnotes = results.querySelector("details.rnotes");
  const count = Number(rnotes.querySelector(".count").textContent);
  const noteItems = Array.from(rnotes.querySelectorAll("ul > li")).map(
    (li) => li.textContent,
  );
  assert.ok(count >= 5, `expected >= 5 resting items, got ${count}`);
  assert.ok(
    noteItems.some((n) =>
      n.includes(
        "with inverter as extracted from its layout, and buffer as its schematic with blocks below it extracted",
      ),
    ),
    JSON.stringify(noteItems),
  );
  assert.ok(
    noteItems.some((n) =>
      n.startsWith(
        "buffer: with first and second as extracted from their layouts",
      ),
    ),
    JSON.stringify(noteItems),
  );
  assert.ok(
    noteItems.some((n) => n.startsWith("buffer: first: ")),
    JSON.stringify(noteItems),
  );
  assert.ok(
    noteItems.some((n) => n.startsWith("buffer: second: ")),
    JSON.stringify(noteItems),
  );
  assert.ok(
    noteItems.some((n) => n.startsWith("inverter: ")),
    JSON.stringify(noteItems),
  );
});
