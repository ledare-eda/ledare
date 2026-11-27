// A line's detail in its row: one at a time, its state kept, the animation.
// Of js/detail.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  button,
  cells,
  chosen,
  click,
  drow,
  holds,
  load,
  nextOf,
  pane,
  row,
  specView,
  viewOf,
  wrapOf,
} from "./testing.mjs";

test("a line's detail opens in a row under its own, one at a time: another opened closes it, a click on the open one closes it", async () => {
  const dom = await load(specView("a", "", false));
  const root = viewOf(dom.window.document, "a");
  const detail = root.querySelector(".rdetail");
  const gain = row(root, "response/gain");
  const cell = cells(gain)[0];
  const chevron = gain.querySelector("td.chev svg");
  await click(dom, cell);
  // Under its own row, the same detail moved there; the row the same,
  // marked open and focused, its chevron's state.
  assert.equal(chosen(root), "response/gain");
  assert.ok(holds(root, "response/gain"));
  assert.ok(root.querySelector(".rdetail") === detail, "the same detail");
  assert.ok(row(root, "response/gain") === gain && cells(gain)[0] === cell);
  assert.ok(gain.querySelector("td.chev svg") === chevron);
  assert.equal(gain.getAttribute("aria-expanded"), "true");
  assert.ok(gain.classList.contains("focus"));
  assert.ok(
    gain.nextElementSibling === drow(root, "response/gain") ||
      nextOf(gain) === drow(root, "response/gain"),
    "the row right under it",
  );
  assert.ok(!wrapOf(root, "response/gain").classList.contains("shut"));
  // Another below it: this one closes, that one opens; one open at once.
  await click(dom, cells(row(root, "sweep/level"))[0]);
  assert.equal(chosen(root), "sweep/level");
  assert.equal(pane(root).querySelectorAll("tr.row.open").length, 1);
  assert.ok(holds(root, "sweep/level") && !holds(root, "response/gain"));
  assert.ok(wrapOf(root, "response/gain").classList.contains("shut"));
  assert.equal(gain.getAttribute("aria-expanded"), "false");
  // And one above it.
  await click(dom, cells(gain)[0]);
  assert.equal(chosen(root), "response/gain");
  assert.ok(wrapOf(root, "sweep/level").classList.contains("shut"));
  // A click on the open one closes it: none open, its row still focused,
  // the detail waiting apart.
  await click(dom, cells(gain)[0]);
  assert.equal(chosen(root), null);
  assert.ok(gain.classList.contains("focus"));
  assert.ok(root.querySelector(".dhold > .rdetail") === detail);
  assert.equal(pane(root).querySelectorAll(".frozen").length, 0);
});

test("each line keeps its detail as it was left, closed and opened again, across a stage and a sort", async () => {
  const dom = await load(specView("a", "", false));
  const root = viewOf(dom.window.document, "a");
  const pressed = (set) =>
    pane(root).querySelector(
      `.rdetail [data-set="${set}"][aria-pressed="true"]`,
    ).dataset.v;
  // The chosen condition, as the open row's strip marks it (under How it
  // is measured the detail shows no grid).
  const pick = () =>
    pane(root).querySelector("tr.row.open .strip .dot.pick").dataset.cond;
  await click(dom, cells(row(root, "response/gain"))[0]);
  await click(
    dom,
    pane(root).querySelector('.rdetail .cgrid td[data-cond="2"]'),
  );
  await click(dom, button(root, "tab", "how"));
  assert.equal(pick(), "2");
  assert.equal(pressed("tab"), "how");
  // Another line: its own, from its defaults.
  await click(dom, cells(row(root, "sweep/level"))[0]);
  assert.notEqual(pressed("tab"), "how");
  await click(
    dom,
    pane(root).querySelector('.rdetail .cgrid td[data-cond="1"]'),
  );
  // Back: as left; and the other, as it was left too.
  await click(dom, cells(row(root, "response/gain"))[0]);
  assert.equal(pick(), "2");
  assert.equal(pressed("tab"), "how");
  await click(dom, cells(row(root, "response/gain"))[0]);
  assert.equal(chosen(root), null);
  await click(dom, cells(row(root, "sweep/level"))[0]);
  assert.equal(pick(), "1");
  // The stage and the order are the page's; the open line's state holds.
  await click(dom, button(root, "stage", "s"));
  assert.equal(chosen(root), "sweep/level");
  assert.equal(pick(), "1");
  await click(dom, button(root, "sort", "tight"));
  assert.equal(chosen(root), "sweep/level");
  assert.equal(pick(), "1");
  // Tightest first its detail row still follows its row.
  const level = row(root, "sweep/level");
  assert.ok(
    level.parentElement === drow(root, "sweep/level").parentElement,
    "in its line's body",
  );
  assert.ok(holds(root, "sweep/level"));
});

test("opening and closing animate the rows' heights, and nothing moves where the reader asks for less motion", async () => {
  {
    const dom = await load(specView("a", "", false), "", {
      motion: "no-preference",
    });
    const root = viewOf(dom.window.document, "a");
    const wrap = wrapOf(root, "response/gain");
    const chosenWrap = () => wrap.style.transition;
    // Not at the opening: what opens with the page is drawn at rest.
    assert.equal(chosenWrap(), "");
    await click(dom, cells(row(root, "response/gain"))[0]);
    assert.match(chosenWrap(), /height 180ms ease-out/);
    // The other's closing at once with the same timing.
    await click(dom, cells(row(root, "sweep/level"))[0]);
    assert.match(
      wrapOf(root, "sweep/level").style.transition,
      /height 180ms ease-out/,
    );
    assert.match(wrap.style.transition, /height 180ms ease-out/);
    // While it closes, a copy of what it showed, inert, with no directive.
    const frozen = wrap.querySelector(".frozen");
    assert.ok(frozen && frozen.hasAttribute("inert"));
    assert.equal(
      [frozen, ...frozen.querySelectorAll("*")].filter((n) =>
        Array.from(n.attributes).some((a) => a.name.startsWith("x-")),
      ).length,
      0,
    );
    // At rest, however the transition ended: no height of its own, the
    // closed one shut and its copy gone.
    await new Promise((r) => dom.window.setTimeout(r, 300));
    assert.equal(wrapOf(root, "sweep/level").style.height, "");
    assert.equal(wrapOf(root, "sweep/level").style.transition, "");
    assert.ok(wrap.classList.contains("shut"));
    assert.equal(wrap.querySelectorAll(".frozen").length, 0);
    // A test's facts animate too.
    await click(dom, pane(root).querySelector("button.more"));
    assert.match(
      pane(root).querySelector("tr.facts.open .fwrap").style.transition,
      /180ms/,
    );
  }
  {
    const dom = await load(specView("a", "", false), "", { motion: "reduce" });
    const root = viewOf(dom.window.document, "a");
    await click(dom, cells(row(root, "response/gain"))[0]);
    await click(dom, cells(row(root, "sweep/level"))[0]);
    for (const key of ["response/gain", "sweep/level"]) {
      assert.equal(wrapOf(root, key).style.transition, "");
      assert.equal(wrapOf(root, key).style.height, "");
    }
    assert.equal(pane(root).querySelectorAll(".frozen").length, 0);
    assert.ok(wrapOf(root, "response/gain").classList.contains("shut"));
  }
});
