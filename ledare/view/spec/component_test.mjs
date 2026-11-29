// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The component's keys: the arrows, Enter, Space and Escape.
// Of js/component.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  chosen,
  load,
  pane,
  specView,
  tick,
  view,
  viewOf,
} from "./testing.mjs";

test("the arrows move the focus, Enter or Space opens or closes, Escape closes; a cell is named by its condition's words", async () => {
  const dom = await load(specView("a", "", true), "#response/gain@ss,125");
  const root = viewOf(dom.window.document, "a");
  const press = async (key) => {
    pane(root).dispatchEvent(
      new dom.window.KeyboardEvent("keydown", { key, bubbles: true }),
    );
    await tick(dom);
  };
  const focused = () => {
    const f = pane(root).querySelectorAll("tr.row.focus");
    return f.length === 1 ? f[0].dataset.line : f.length;
  };
  // The hash opens its line at its condition, the focus on it.
  assert.equal(dom.window.location.hash, "#result:response/gain@3");
  assert.equal(chosen(root), "response/gain");
  assert.equal(focused(), "response/gain");
  assert.equal(pane(root).querySelector(".cgrid td.pick").dataset.cond, "3");
  // The arrows move the focus alone, over the lines' rows.
  await press("ArrowDown");
  assert.equal(focused(), "response/high");
  assert.equal(chosen(root), "response/gain");
  await press("ArrowDown");
  await press("ArrowUp");
  assert.equal(focused(), "response/high");
  // Enter opens the focused line, closing the other.
  await press("Enter");
  assert.equal(chosen(root), "response/high");
  assert.equal(pane(root).querySelectorAll("tr.row.open").length, 1);
  assert.equal(dom.window.location.hash, "#result:response/high");
  // A limit by condition is said to be one.
  assert.ok(
    pane(root)
      .querySelector(".rdetail")
      .textContent.includes("The limit differs between conditions"),
  );
  // Space closes it, where it is the open one; and opens it again.
  await press(" ");
  assert.equal(chosen(root), null);
  await press(" ");
  assert.equal(chosen(root), "response/high");
  // Escape closes it; the focus stays.
  await press("Escape");
  assert.equal(chosen(root), null);
  assert.equal(focused(), "response/high");
  // On a button, Enter is the button's.
  const more = pane(root).querySelector("button.more");
  more.dispatchEvent(
    new dom.window.KeyboardEvent("keydown", { key: "Enter", bubbles: true }),
  );
  await tick(dom);
  assert.equal(chosen(root), null);
});

test("the arrows move the browser's focus to each row's disclosure, which says whether its detail is open", async () => {
  const dom = await load(specView("a", "", false));
  const root = viewOf(dom.window.document, "a");
  const disc = (line) =>
    Array.from(pane(root).querySelectorAll("tr.row"))
      .find((tr) => tr.dataset.line === line)
      .querySelector("button.disc");
  const press = async (key) => {
    const at = root.activeElement || pane(root);
    at.dispatchEvent(
      new dom.window.KeyboardEvent("keydown", { key, bubbles: true }),
    );
    await tick(dom);
  };
  await press("ArrowDown");
  const first = root.activeElement;
  assert.ok(
    first && first.matches("button.disc"),
    "a disclosure has the focus",
  );
  assert.equal(first.getAttribute("aria-expanded"), "false");
  assert.equal(first.getAttribute("tabindex"), "0");
  await press("ArrowDown");
  assert.notEqual(root.activeElement, first);
  assert.equal(first.getAttribute("tabindex"), "-1");
  // Its own click opens the line: Enter on a button is the button's.
  const line = root.activeElement.closest("tr.row").dataset.line;
  root.activeElement.click();
  await tick(dom);
  assert.equal(chosen(root), line);
  assert.equal(disc(line).getAttribute("aria-expanded"), "true");
});

test("row strips are entered from their row's disclosure via ArrowRight rather than by Tab, support arrows/Enter/Escape/Left-exit/Up/Down/Home/End/Tab, and keep the table one roving row stop", async () => {
  const dom = await load(specView("a", "", false));
  const root = viewOf(dom.window.document, "a");
  const allRows = Array.from(pane(root).querySelectorAll("tr.row"));
  const row = allRows.find((tr) => tr.dataset.line === "response/gain");
  const disc = row.querySelector("button.disc");
  const stripEl = row.querySelector("td.stripcell .lv-strip");
  assert.ok(stripEl, "spec row has .lv-strip");
  assert.equal(
    stripEl.getAttribute("tabindex"),
    "-1",
    "row strip is script-focusable only, not its own tab stop",
  );
  assert.equal(stripEl.getAttribute("role"), "listbox");
  assert.equal(stripEl.querySelectorAll("[tabindex]").length, 0);
  // Before any key or click, the table's rows have exactly one roving tab stop
  // on the first row's disclosure, and zero strip tab stops.
  const rowStops = Array.from(
    pane(root).querySelectorAll('tr.row button.disc[tabindex="0"]'),
  );
  assert.equal(rowStops.length, 1);
  assert.equal(rowStops[0], allRows[0].querySelector("button.disc"));
  assert.equal(
    pane(root).querySelectorAll('table.lines .lv-strip[tabindex="0"]').length,
    0,
  );
  assert.equal(
    disc.getAttribute("aria-description"),
    "Right arrow enters the strip",
  );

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
  const tipEl = () => pane(root).querySelector(":scope > .tip");

  // Home and End on row disclosures jump to first and last rows.
  allRows[0].querySelector("button.disc").focus();
  await tick(dom);
  await press(root.activeElement, "End");
  assert.equal(
    root.activeElement,
    allRows[allRows.length - 1].querySelector("button.disc"),
  );
  await press(root.activeElement, "Home");
  assert.equal(root.activeElement, allRows[0].querySelector("button.disc"));

  // ArrowRight on response/gain's disclosure enters its strip and shows .tip.
  disc.focus();
  await tick(dom);
  await press(disc, "ArrowRight");
  assert.equal(root.activeElement, stripEl);
  assert.equal(tipEl().style.display, "block");
  const firstTip = tipEl().textContent;
  assert.ok(firstTip.length > 0);

  // ArrowLeft at the first stop returns focus to button.disc and hides .tip.
  await press(stripEl, "ArrowLeft");
  assert.equal(root.activeElement, disc);
  assert.equal(stripEl.getAttribute("aria-activedescendant"), null);
  assert.equal(tipEl().style.display, "none");

  // Re-enter via ArrowRight, step right, and Enter picks the dot without
  // leaving the strip.
  await press(disc, "ArrowRight");
  await press(stripEl, "ArrowRight");
  const secondTip = tipEl().textContent;
  assert.equal(tipEl().style.display, "block");
  assert.notEqual(secondTip, firstTip);
  assert.equal(chosen(root), null, "arrows inside strip do not open row");

  await press(stripEl, "Enter");
  assert.equal(chosen(root), "response/gain");
  assert.equal(
    root.activeElement,
    stripEl,
    "keyboard pick keeps focus on the strip",
  );
  assert.equal(tipEl().style.display, "none");

  // Escape returns focus to button.disc without closing the opened line;
  // re-entering via ArrowRight lands back on the picked dot; a second Escape
  // on button.disc closes the line.
  await press(stripEl, "Escape");
  assert.equal(stripEl.getAttribute("aria-activedescendant"), null);
  assert.equal(root.activeElement, disc);
  assert.equal(chosen(root), "response/gain");
  await press(disc, "ArrowRight");
  assert.equal(root.activeElement, stripEl);
  assert.equal(tipEl().textContent, secondTip);
  await press(stripEl, "Escape");
  assert.equal(root.activeElement, disc);
  await press(disc, "Escape");
  assert.equal(chosen(root), null);

  // Tab / Shift+Tab from inside the strip move focus to button.disc without
  // preventing default so browser Tab order advances from the row's disclosure.
  await press(disc, "ArrowRight");
  assert.equal(root.activeElement, stripEl);
  const tabEv = await press(stripEl, "Tab", { shiftKey: true });
  assert.equal(tabEv.defaultPrevented, false);
  assert.equal(root.activeElement, disc);
  assert.equal(tipEl().style.display, "none");

  // ArrowDown / ArrowUp from inside the strip move to the next / previous row's
  // disclosure.
  await press(disc, "ArrowRight");
  assert.equal(root.activeElement, stripEl);
  await press(stripEl, "ArrowDown");
  assert.ok(
    root.activeElement && root.activeElement.matches("button.disc"),
    "ArrowDown from strip moves to next row disclosure",
  );
  assert.notEqual(
    root.activeElement.closest("tr.row").dataset.line,
    "response/gain",
  );
  assert.equal(tipEl().style.display, "none");

  // An unsimulated row with no strip carries no aria-description and ignores
  // ArrowRight.
  const domNoStrip = await load(view("b", "", false));
  const rootNoStrip = viewOf(domNoStrip.window.document, "b");
  const plainRow = pane(rootNoStrip).querySelector("tr.row");
  const plainDisc = plainRow.querySelector("button.disc");
  assert.equal(plainDisc.hasAttribute("aria-description"), false);
  plainDisc.focus();
  await tick(domNoStrip);
  const ev = new domNoStrip.window.KeyboardEvent("keydown", {
    key: "ArrowRight",
    bubbles: true,
    cancelable: true,
  });
  plainDisc.dispatchEvent(ev);
  await tick(domNoStrip);
  assert.equal(ev.defaultPrevented, false);
  assert.equal(rootNoStrip.activeElement, plainDisc);
});
