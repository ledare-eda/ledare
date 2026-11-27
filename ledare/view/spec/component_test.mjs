// The component's keys: the arrows, Enter, Space and Escape.
// Of js/component.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import { chosen, load, pane, specView, tick, viewOf } from "./testing.mjs";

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
