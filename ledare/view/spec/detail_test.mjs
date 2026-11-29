// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// A line's detail in its row: one at a time, its state kept, the animation.
// Of js/detail.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import { pickOf as stripPickOf } from "../common/strip/js/strip.mjs";
import {
  FIGURES,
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

test("a caption's intended close survives a tab change and cannot close another line's caption", async () => {
  const dom = await load(specView("a", "response/gain", false, FIGURES), "", {
    motion: "no-preference",
  });
  const root = viewOf(dom.window.document, "a");
  const caption = () =>
    pane(root).querySelector(".rdetail:not(.frozen) .howread");
  const summary = () => caption().querySelector("summary");
  const line = (key) => row(root, key).querySelector(".disc");
  const gain = line("response/gain");
  const high = line("response/high");
  await click(dom, summary());
  await click(dom, summary());
  const closing = caption();
  assert.ok(closing.classList.contains("closing"));
  assert.equal(closing.parentElement.ledareFigure.open, false);
  await click(dom, button(root, "tab", "how"));
  assert.ok(!closing.isConnected);
  assert.equal(closing.style.height, "");
  await click(dom, button(root, "tab", "curve"));
  assert.ok(!caption().open);

  await click(dom, high);
  await click(dom, summary());
  await click(dom, gain);
  assert.ok(!caption().open);
  await click(dom, summary());
  await click(dom, summary());
  const old = caption();
  await click(dom, high);
  const next = caption();
  assert.notEqual(next, old);
  assert.ok(!old.open && next.open);
  assert.equal(old.style.transition, "");
});

test("moving the live detail snaps more to the next line's saved state", async () => {
  const dom = await load(specView("a", "sweep/level", false), "", {
    motion: "no-preference",
  });
  const root = viewOf(dom.window.document, "a");
  const more = () => pane(root).querySelector(".rdetail:not(.frozen) .moreb");
  const wrap = () =>
    pane(root).querySelector(".rdetail:not(.frozen) .dmore").parentElement;
  await click(dom, more());
  assert.match(wrap().style.transition, /180ms/);
  await click(dom, row(root, "response/gain").querySelector(".disc"));
  assert.equal(more().getAttribute("aria-expanded"), "false");
  assert.ok(wrap().classList.contains("shut"));
  assert.equal(wrap().style.height, "");
  await click(dom, row(root, "sweep/level").querySelector(".disc"));
  assert.equal(more().getAttribute("aria-expanded"), "true");
  assert.ok(!wrap().classList.contains("shut"));
  assert.equal(wrap().style.transition, "");
});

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
  // The click gave the row's disclosure the browser's focus, which its
  // marker shows by; taken away, as by a click elsewhere, the row keeps
  // no marker's state of its own to show.
  const disc = gain.querySelector("button.disc");
  assert.ok(root.activeElement === disc);
  disc.blur();
  assert.equal(root.activeElement, null);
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
    String(stripPickOf(pane(root).querySelector("tr.row.open .lv-strip")));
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
    // And the open detail's "more".
    await click(dom, pane(root).querySelector(".rdetail button.moreb"));
    assert.match(
      pane(root).querySelector(".rdetail .dmore").parentElement.style
        .transition,
      /180ms/,
    );
    // A disclosure of the page opens before its height grows, and stays
    // open while it shrinks, closed only once it has.
    const rest = pane(root).querySelector("details.rnotes");
    const summary = rest.querySelector("summary");
    const settled = () => new Promise((r) => dom.window.setTimeout(r, 300));
    assert.ok(!rest.open);
    await click(dom, summary);
    assert.ok(rest.open);
    assert.match(rest.style.transition, /height 180ms ease-out/);
    await settled();
    assert.ok(rest.open);
    assert.equal(rest.style.height, "");
    assert.equal(rest.style.transition, "");
    await click(dom, summary);
    assert.ok(rest.open && rest.classList.contains("closing"));
    assert.match(rest.style.transition, /height 180ms ease-out/);
    await settled();
    assert.ok(!rest.open && !rest.classList.contains("closing"));
    assert.equal(rest.style.height, "");
    // A click while it closes turns it round: open at the end.
    await click(dom, summary);
    await settled();
    await click(dom, summary);
    await click(dom, summary);
    await settled();
    assert.ok(rest.open && !rest.classList.contains("closing"));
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
    // A disclosure is the browser's own there, at once.
    const rest = pane(root).querySelector("details.rnotes");
    await click(dom, rest.querySelector("summary"));
    assert.ok(rest.open);
    assert.equal(rest.style.transition, "");
    assert.equal(rest.style.height, "");
  }
});
