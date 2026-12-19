// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Node tests of the schematic view's bundled script (`js/*.mjs`) with Alpine
// in jsdom, on the views that the build writes of the fixture
// ledare/tests/schematic_view_test: the panel mounts once whether Alpine
// starts before or after the fragment's script, and not at all without
// Alpine, where the drawing still zooms; pointing, selecting, pinning an
// intent, the inspector's links and following another view's selection;
// and the zoom's arithmetic, which a trackpad's feel rests on (a real
// pinch can't be scripted). And of views of a scene alone, without Alpine:
// pointing and selecting, telling and following by the names that the
// page's other views know, a host's annotations, copies of a view that a
// host holds once, and a wheel that only Ctrl or ⌘ keeps from the page;
// and of those whose parts open levels that their host holds once,
// descending and going up, the level shown's names, probe group and
// annotations, and a frame of the level's proportion.
import assert from "node:assert/strict";
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import test from "node:test";
import { JSDOM } from "jsdom";

const fixtures = path.join(
  import.meta.dirname,
  "..",
  "..",
  "tests",
  "schematic_view_test",
);
const geomFixtures = path.join(
  import.meta.dirname,
  "..",
  "..",
  "tests",
  "schi_geometry_test",
);
const read = (name) => fs.readFileSync(path.join(fixtures, name), "utf8");
const PAGE = read("latch_sky130A_schematic_view.html");
const FRAGMENT = read("latch_sky130A_schematic_view_fragment.html");
const SHORT = read("latch_short_sky130A_schematic_view_fragment.html");
const SCENE = read("latch_sky130A_scene_view.html");
const SHARED = read("latch_sky130A_scene_views.html");
// Views of a part of every kind that the renderer draws, and of a module
// with rails, whose MOSFETs' bulk is implicit (part_kinds_fixture.rs).
const KINDS = fs.readFileSync(
  path.join(import.meta.dirname, "part_kinds_scene_view.html"),
  "utf8",
);
// The probe group that the scene views' fixture gives them
// (scene_view_fixture.rs).
const GROUP = "latch@sky130A";
const GROUPED = read("grouped_sky130A_schematic_view_fragment.html");
const HIER = read("hier_top_sky130A_schematic_view_fragment.html");
// The hierarchy's levels held once and two views of a scene alone that
// open them (scene_view_fixture.rs, `--levels`).
const LEVELS = read("hier_top_sky130A_scene_levels.html");
const HIER_UNSUPPLIED = read(
  "hier_top_unsupplied_sky130A_schematic_view_fragment.html",
);
const CHAIN = fs.readFileSync(
  path.join(geomFixtures, "chain_sky130A_schematic_view_fragment.html"),
  "utf8",
);
const ALPINE = fs.readFileSync(
  createRequire(import.meta.url).resolve("alpinejs/dist/cdn.min.js"),
  "utf8",
);

// Waits for Alpine: its effects run in microtasks, and `x-show` shows or
// hides an element on the next animation frame.
const tick = async (window) => {
  await new Promise((resolve) => window.setTimeout(resolve, 0));
  await new Promise((resolve) =>
    window.requestAnimationFrame(() => window.requestAnimationFrame(resolve)),
  );
};

function page(body) {
  return new JSDOM(
    `<!DOCTYPE html><html><head></head><body>${body}</body></html>`,
    {
      runScripts: "dangerously",
      pretendToBeVisual: true,
    },
  );
}

// Runs a script's text in the window, as a page's <script> runs it.
function run(window, text, parent = window.document.body) {
  const script = window.document.createElement("script");
  script.textContent = text;
  parent.appendChild(script);
  return script;
}

// Inserts `fragment` into `parent` and runs its scripts, as a host that
// adds a fragment to its page does.
function insert(window, fragment, parent = window.document.body) {
  const holder = window.document.createElement("div");
  holder.innerHTML = fragment;
  const root = holder.firstElementChild;
  const scripts = [...root.querySelectorAll(":scope > script:not([type])")];
  for (const old of scripts) old.remove();
  parent.appendChild(root);
  for (const old of scripts) run(window, old.textContent, root);
  return root;
}

function rootOf(window) {
  return window.document.querySelector(".schematic-view");
}

function sr(root) {
  return root.shadowRoot || root;
}

function shown(root) {
  return [...sr(root).querySelectorAll(".inspector .entry")]
    .filter((entry) => entry.style.display !== "none")
    .map((entry) => `${entry.dataset.kind}:${entry.dataset.name ?? ""}`);
}

function panes(root) {
  return sr(root).querySelectorAll(".body > div.panes");
}

function wire(root, net) {
  return sr(root).querySelector(`svg.schematic .wire[data-net="${net}"]`);
}

function part(root, name) {
  return sr(root).querySelector(`svg.schematic .part[data-part="${name}"]`);
}

// Whether every element of the drawing is drawn at full opacity, as the
// view dims nothing: no rule of its style sets an opacity on the drawing.
function opaque(window, svg) {
  return [
    ...svg.querySelectorAll(".part, .wire, .junction, .label, .flag"),
  ].every((el) => {
    const opacity = window.getComputedStyle(el).opacity;
    return opacity === "" || opacity === "1";
  });
}

function over(window, el) {
  el.dispatchEvent(new window.PointerEvent("pointerover", { bubbles: true }));
}

function click(window, el) {
  el.dispatchEvent(new window.MouseEvent("click", { bubbles: true }));
}

test("a page's Alpine, after the fragment, mounts the panel once", async () => {
  const dom = new JSDOM(PAGE, {
    runScripts: "dangerously",
    pretendToBeVisual: true,
  });
  const { window } = dom;
  await tick(window);
  const root = rootOf(window);
  assert.ok(root.shadowRoot, "fragment attaches open Shadow Root");
  assert.equal(panes(root).length, 1);
  assert.equal(sr(root).querySelector("template.panes"), null);
  assert.ok(panes(root)[0]._x_dataStack, "Alpine initialized the panel");
  assert.deepEqual(shown(root), ["idle:"]);
  // Eight intents, in their groups.
  assert.equal(sr(root).querySelectorAll(".sidebar .row-btn").length, 8);
  dom.window.close();
});

test("a fragment mounts once whether Alpine starts before or after its script", async () => {
  // Alpine first, started, then the fragment.
  {
    const dom = page("");
    const { window } = dom;
    run(window, ALPINE);
    await tick(window);
    assert.ok(window.Alpine);
    const root = insert(window, FRAGMENT);
    await tick(window);
    assert.equal(panes(root).length, 1);
    assert.ok(panes(root)[0]._x_dataStack, "Alpine's observer initialized it");
    assert.deepEqual(shown(root), ["idle:"]);
    window.close();
  }
  // The fragment first, then Alpine.
  {
    const dom = page(FRAGMENT);
    const { window } = dom;
    const root = rootOf(window);
    assert.ok(sr(root).querySelector("template.panes"), "it waits for Alpine");
    assert.equal(panes(root).length, 0);
    run(window, ALPINE);
    await tick(window);
    assert.equal(panes(root).length, 1);
    assert.ok(panes(root)[0]._x_dataStack);
    window.close();
  }
  // Alpine loaded and not yet started, then the fragment, then the start.
  {
    const dom = page("");
    const { window } = dom;
    const unstarted = ALPINE.replace(
      /queueMicrotask\(\(\)=>\{\w+\.start\(\)\}\)/,
      "",
    );
    assert.notEqual(unstarted, ALPINE, "Alpine's build starts itself so");
    run(window, unstarted);
    assert.ok(window.Alpine);
    const root = insert(window, FRAGMENT);
    assert.equal(
      panes(root).length,
      1,
      "mounted at once, where window.Alpine is",
    );
    window.Alpine.start();
    await tick(window);
    assert.ok(panes(root)[0]._x_dataStack);
    assert.deepEqual(shown(root), ["idle:"]);
    window.close();
  }
});

test("a host div display reset cannot collapse the shadow flex shell", async () => {
  const dom = new JSDOM(
    `<!DOCTYPE html><html><head><style>div { display: block !important; }</style></head><body>${FRAGMENT}</body></html>`,
    { runScripts: "dangerously", pretendToBeVisual: true },
  );
  const { window } = dom;
  run(window, ALPINE);
  await tick(window);
  const root = rootOf(window);
  const shell = sr(root).querySelector(".shell");
  assert.ok(shell, "shadow root wraps viewer markup in .shell");
  const shellStyle = window.getComputedStyle(shell);
  assert.equal(shellStyle.display, "flex");
  assert.equal(shellStyle.flexDirection, "column");
  assert.equal(shellStyle.height, "100%");
  window.close();
});

test("without Alpine the drawing stays and its zoom works", async () => {
  const dom = page(FRAGMENT);
  const { window } = dom;
  await tick(window);
  const root = rootOf(window);
  assert.ok(sr(root).querySelector("svg.schematic"));
  assert.ok(sr(root).querySelector("template.panes"));
  assert.ok(root._schematicView.zoom, "the zoom is plain script");
  window.close();
});

test("a fragment in a host's own Alpine component keeps its state its own", async () => {
  const dom = page(
    `<div x-data="{ sel: 'host', hover: 'host' }" id="host"></div>`,
  );
  const { window } = dom;
  run(window, ALPINE);
  await tick(window);
  const host = window.document.getElementById("host");
  const root = insert(window, FRAGMENT, host);
  await tick(window);
  click(
    window,
    sr(root).querySelector('svg.schematic .part[data-part="M1"] .part-hit'),
  );
  await tick(window);
  assert.deepEqual(shown(root), ["part:M1"]);
  const hostData = window.Alpine.$data(host);
  assert.equal(hostData.sel, "host");
  assert.equal(hostData.hover, "host");
  window.close();
});

async function mounted(fragment = FRAGMENT) {
  const dom = page("");
  const { window } = dom;
  run(window, ALPINE);
  await tick(window);
  const root = insert(window, fragment);
  await tick(window);
  return { window, root, svg: sr(root).querySelector("svg.schematic") };
}

test("pointing at a net marks it and shows it; pointing away shows the block", async () => {
  const { window, root, svg } = await mounted();
  over(window, wire(root, "outp"));
  await tick(window);
  assert.deepEqual(shown(root), ["net:outp"]);
  assert.ok(wire(root, "outp").classList.contains("is-hover"));
  assert.ok(
    sr(root)
      .querySelector('.pin-target[data-net="outp"]')
      .classList.contains("is-hover"),
    "its pins too",
  );
  assert.equal(opaque(window, svg), true, "pointing dims nothing");
  // A pin's target names its net.
  over(window, sr(root).querySelector('.pin-target[data-pin="M1.g"] .pin-hit'));
  await tick(window);
  assert.deepEqual(shown(root), ["net:inp"]);
  svg.dispatchEvent(new window.PointerEvent("pointerleave"));
  await tick(window);
  assert.deepEqual(shown(root), ["idle:"]);
  assert.equal(svg.querySelectorAll(".is-hover").length, 0);
  window.close();
});

test("clicking a part selects it, tells the page, and Escape lets it go", async () => {
  const { window, root, svg } = await mounted();
  const told = [];
  // Each detail copied out of the window's realm, as an object of ours.
  window.addEventListener("ledare:select", (event) =>
    told.push({ ...event.detail }),
  );
  click(window, part(root, "M3").querySelector(".part-hit"));
  await tick(window);
  assert.deepEqual(shown(root), ["part:M3"]);
  assert.ok(part(root, "M3").classList.contains("is-sel"));
  // The rest stays as it is drawn, at full opacity.
  assert.ok(!part(root, "R1").classList.contains("is-sel"));
  assert.equal(opaque(window, svg), true);
  assert.deepEqual(told.at(-1), {
    kind: "part",
    name: "M3",
    source: root.id,
    group: "//ledare/tests/schematic_view_test:latch@sky130A",
  });
  // Again, as a double-click's second: it stays selected, and the page
  // is told nothing more.
  const before = told.length;
  click(window, part(root, "M3").querySelector(".part-hit"));
  await tick(window);
  assert.deepEqual(shown(root), ["part:M3"]);
  assert.ok(part(root, "M3").classList.contains("is-sel"));
  assert.equal(told.length, before);
  // A click on nothing lets it go.
  click(window, svg);
  await tick(window);
  assert.deepEqual(shown(root), ["idle:"]);
  assert.equal(svg.querySelectorAll(".is-sel").length, 0);
  assert.deepEqual(told.at(-1), {
    kind: null,
    name: null,
    source: root.id,
    group: "//ledare/tests/schematic_view_test:latch@sky130A",
  });
  // A net, then Escape.
  click(
    window,
    sr(root).querySelector('svg.schematic .wire-hit[data-net="outn"]'),
  );
  await tick(window);
  assert.deepEqual(shown(root), ["net:outn"]);
  root.focus();
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "Escape" }));
  await tick(window);
  assert.deepEqual(shown(root), ["idle:"]);
  assert.equal(svg.querySelectorAll(".is-sel").length, 0);
  window.close();
});

test("a drag pans and selects nothing", async () => {
  const { window, root } = await mounted();
  const target = part(root, "M1").querySelector(".part-hit");
  const scroller = sr(root).querySelector(".scroller");
  scroller.dispatchEvent(
    new window.PointerEvent("pointerdown", {
      bubbles: true,
      pointerType: "mouse",
      button: 0,
      clientX: 100,
      clientY: 100,
    }),
  );
  window.dispatchEvent(
    new window.PointerEvent("pointermove", {
      pointerType: "mouse",
      clientX: 140,
      clientY: 110,
    }),
  );
  window.dispatchEvent(
    new window.PointerEvent("pointerup", { pointerType: "mouse" }),
  );
  click(window, target);
  await tick(window);
  assert.deepEqual(shown(root), ["idle:"], "the drag's click selects nothing");
  click(window, target);
  await tick(window);
  assert.deepEqual(shown(root), ["part:M1"], "the next click does");
  window.close();
});

test("pointing at or pinning an intent marks its parts and nets and shows why", async () => {
  const { window, root, svg } = await mounted();
  const row = (index) =>
    sr(root).querySelector(`.sidebar .row-btn[data-intent="${index}"]`);
  const mark = (index) =>
    sr(root).querySelector(`svg.marks > g[data-intent="${index}"]`);
  row(0).dispatchEvent(new window.MouseEvent("mouseenter"));
  await tick(window);
  assert.deepEqual(shown(root), ["intent:0"]);
  assert.ok(part(root, "M1").classList.contains("is-intent"));
  assert.ok(part(root, "M2").classList.contains("is-intent"));
  assert.ok(mark(0).classList.contains("on"));
  // A box around each part and the pair's axis, each the mark's own, as
  // a page's parser reads them.
  assert.equal(mark(0).querySelectorAll(":scope > rect").length, 2);
  assert.equal(mark(0).querySelectorAll(":scope > line").length, 1);
  // Its parts in the intent's colour, and nothing else dimmed.
  assert.ok(!part(root, "M3").classList.contains("is-intent"));
  assert.equal(opaque(window, svg), true);
  row(0).dispatchEvent(new window.MouseEvent("mouseleave"));
  await tick(window);
  assert.ok(!mark(0).classList.contains("on"));
  assert.deepEqual(shown(root), ["idle:"]);

  // A net's intent marks its wires; a pinned one stays, its row pressed.
  click(window, row(6));
  await tick(window);
  assert.equal(row(6).getAttribute("aria-pressed"), "true");
  assert.ok(row(6).classList.contains("pinned"));
  assert.ok(wire(root, "outn").classList.contains("is-intent"));
  assert.deepEqual(shown(root), ["intent:6"]);
  const why = sr(root).querySelector(
    '.entry[data-kind="intent"][data-name="6"] .why',
  );
  assert.equal(why.textContent, "An output, which the next stage reads.");
  click(window, row(6));
  await tick(window);
  assert.equal(row(6).getAttribute("aria-pressed"), "false");
  window.close();
});

test("a pinned intent's row is scrolled into view in its list, the list alone", async () => {
  const { window, root } = await mounted();
  const panel = sr(root).querySelector(".sidebar > .panel");
  const rows = [...panel.querySelectorAll(".row-btn[data-intent]")];
  assert.ok(rows.length >= 2);
  // jsdom lays nothing out: the list 100 high at the page's top, each row 20
  // high, the first in view and the last 300 down, below the list's foot.
  const box = (top, height, left = 0, width = 200) => ({
    top,
    bottom: top + height,
    left,
    right: left + width,
    width,
    height,
  });
  panel.getBoundingClientRect = () => box(0, 100);
  const first = rows[0];
  const last = rows[rows.length - 1];
  first.getBoundingClientRect = () => box(10, 20);
  last.getBoundingClientRect = () => box(300, 20);
  let scrolledPage = false;
  last.scrollIntoView = () => {
    scrolledPage = true;
  };
  // Pointing at a row doesn't scroll the list.
  last.dispatchEvent(new window.MouseEvent("mouseenter"));
  await tick(window);
  assert.equal(panel.scrollTop, 0);
  last.dispatchEvent(new window.MouseEvent("mouseleave"));
  // Pinning a row that is in view leaves the list where it is.
  click(window, first);
  await tick(window);
  assert.equal(panel.scrollTop, 0);
  // Pinning one below the list's foot scrolls the list down by as much as
  // shows the row whole, with a little room: 300 + 20 + 6 - 100.
  click(window, last);
  await tick(window);
  assert.equal(panel.scrollTop, 226);
  assert.equal(panel.scrollLeft, 0);
  assert.equal(scrolledPage, false);
  // Once: the reader scrolls on freely while it stays pinned.
  panel.scrollTop = 0;
  first.dispatchEvent(new window.MouseEvent("mouseenter"));
  await tick(window);
  assert.equal(panel.scrollTop, 0);
  // Across, in the narrow layout's strip: a row right of the list's end.
  click(window, last);
  await tick(window);
  last.getBoundingClientRect = () => box(10, 20, 500, 60);
  click(window, last);
  await tick(window);
  assert.equal(panel.scrollLeft, 366);
  // In a host that draws the view at half its size, the rectangles are half
  // the list's own pixels, in which its offsets count: a row 220 of the
  // page's pixels below the list's foot is 440 of the list's.
  click(window, last);
  await tick(window);
  panel.scrollTop = 0;
  panel.scrollLeft = 0;
  Object.defineProperty(panel, "offsetWidth", { value: 400 });
  Object.defineProperty(panel, "offsetHeight", { value: 200 });
  last.getBoundingClientRect = () => box(300, 20);
  click(window, last);
  await tick(window);
  assert.equal(panel.scrollTop, 446);
  assert.equal(panel.scrollLeft, 0);
  // A list that isn't laid out, in a host not shown, has no size: nothing
  // is scrolled. Its row is revealed when the list gets its size, which a
  // `ResizeObserver` tells, and not at a later paint: pointing at another
  // row must not move the list under the pointer.
  let resized = null;
  let observed = null;
  window.ResizeObserver = class {
    constructor(callback) {
      resized = callback;
    }
    observe(el) {
      observed = el;
    }
    disconnect() {}
  };
  click(window, last);
  await tick(window);
  panel.scrollTop = 0;
  panel.getBoundingClientRect = () => box(0, 0, 0, 0);
  click(window, last);
  await tick(window);
  assert.equal(panel.scrollTop, 0);
  assert.equal(observed, panel);
  panel.getBoundingClientRect = () => box(0, 100);
  first.dispatchEvent(new window.MouseEvent("mouseenter"));
  await tick(window);
  assert.equal(panel.scrollTop, 0);
  first.dispatchEvent(new window.MouseEvent("mouseleave"));
  await tick(window);
  resized();
  assert.equal(panel.scrollTop, 446);
  // Once: a later change of the list's size leaves it to the reader.
  panel.scrollTop = 0;
  resized();
  assert.equal(panel.scrollTop, 0);
  // A scroll that leaves the row further out of the list, as under a host
  // that turns the view, is undone.
  click(window, last);
  await tick(window);
  panel.scrollTop = 50;
  let calls = 0;
  last.getBoundingClientRect = () => box(calls++ === 0 ? 300 : 900, 20);
  click(window, last);
  await tick(window);
  assert.equal(panel.scrollTop, 50);
  window.close();
});

test("inside an intent's boxes the wires take its colour, clipped there, and a net pointed at keeps its own", async () => {
  const { window, root, svg } = await mounted();
  const row = sr(root).querySelector('.sidebar .row-btn[data-intent="0"]');
  const mark = sr(root).querySelector('svg.marks > g[data-intent="0"]');
  const group = sr(root).querySelector("svg.marks > g.frame-wires");
  // One copy of each of the drawing's wires and junctions, for every intent,
  // in a group clipped to the boxes of the intents that are shown: a clip
  // path's rects, with no group among them, each shown with its intent.
  const originals = svg.querySelectorAll(
    ".wire[data-net], .junction[data-net]",
  );
  assert.ok(originals.length > 0);
  assert.equal(group.children.length, originals.length);
  const clip = sr(root).querySelector("svg.marks > clipPath.inside");
  assert.equal(group.getAttribute("clip-path"), `url(#${clip.id})`);
  assert.equal(clip.querySelectorAll(":scope > *:not(rect)").length, 0);
  const boxes = [...clip.querySelectorAll(':scope > rect[data-intent="0"]')];
  assert.equal(boxes.length, 2);
  const lit = (els) => els.filter((el) => el.classList.contains("on")).length;
  // The drawing's own wires are masked outside the shown intents' boxes, so
  // that a copy isn't drawn over its wire; a copy carries no mask, or it
  // would be hidden with its wire.
  const outside = sr(root).querySelector("svg.marks > mask.outside");
  const hole = outside.querySelector(':scope > g.hole[data-intent="0"]');
  assert.equal(hole.querySelectorAll("rect").length, 2);
  for (const el of originals) {
    assert.equal(el.getAttribute("mask"), `url(#${outside.id})`);
  }
  for (const el of group.children) assert.equal(el.getAttribute("mask"), null);
  // Shown only with its intent: the mark, copies and all, is hidden else,
  // and its boxes are a hole in the mask only then.
  assert.ok(!mark.classList.contains("on"));
  assert.ok(!hole.classList.contains("on"));
  assert.equal(lit([...clip.children]), 0);
  click(window, row);
  await tick(window);
  assert.ok(mark.classList.contains("on"));
  assert.ok(hole.classList.contains("on"));
  assert.equal(lit(boxes), 2);
  assert.equal(lit([...clip.children]), 2);
  // A second intent pointed at beside the pinned one: its boxes join the
  // clip and the mask, and the copies are still one of each wire, so that
  // where the two intents' boxes overlap a wire is drawn once.
  const other = [...clip.children]
    .map((el) => el.dataset.intent)
    .find((index) => index !== "0");
  assert.ok(other, "a second intent with boxes");
  const otherRow = sr(root).querySelector(
    `.sidebar .row-btn[data-intent="${other}"]`,
  );
  const otherBoxes = [
    ...clip.querySelectorAll(`:scope > rect[data-intent="${other}"]`),
  ];
  otherRow.dispatchEvent(new window.MouseEvent("mouseenter"));
  await tick(window);
  assert.equal(lit(boxes), 2);
  assert.equal(lit(otherBoxes), otherBoxes.length);
  assert.ok(
    outside
      .querySelector(`:scope > g.hole[data-intent="${other}"]`)
      .classList.contains("on"),
  );
  assert.equal(group.children.length, originals.length);
  otherRow.dispatchEvent(new window.MouseEvent("mouseleave"));
  await tick(window);
  assert.equal(lit(otherBoxes), 0);
  assert.equal(lit(boxes), 2);
  // Nothing outside the boxes changes: a net that isn't the intent's keeps
  // its wires as drawn.
  assert.ok(!wire(root, "outp").classList.contains("is-intent"));
  // A net pointed at keeps its own colour inside the boxes too: its copies
  // yield, the others stay.
  over(window, wire(root, "outp"));
  await tick(window);
  assert.ok(wire(root, "outp").classList.contains("is-hover"));
  const copies = [...group.children];
  const of = (net) => copies.filter((el) => el.dataset.net === net);
  assert.ok(of("outp").length > 0);
  assert.ok(of("outp").every((el) => el.classList.contains("yields")));
  assert.ok(
    copies
      .filter((el) => el.dataset.net !== "outp")
      .every((el) => !el.classList.contains("yields")),
  );
  // The intent unpinned: its boxes are no hole any more, and the drawing's
  // wires are whole.
  click(window, row);
  svg.dispatchEvent(new window.PointerEvent("pointerleave"));
  await tick(window);
  assert.ok(!mark.classList.contains("on"));
  assert.ok(!hole.classList.contains("on"));
  assert.equal(lit([...clip.children]), 0);
  window.close();
});

test("an intent that the variant lacks marks nothing", async () => {
  const { window, root, svg } = await mounted(SHORT);
  const row = sr(root).querySelector('.sidebar .row-btn[data-intent="7"]');
  assert.ok(row.classList.contains("absent"));
  row.dispatchEvent(new window.MouseEvent("mouseenter"));
  await tick(window);
  assert.deepEqual(shown(root), ["intent:7"]);
  assert.equal(svg.querySelectorAll(".is-intent").length, 0);
  assert.equal(sr(root).querySelectorAll("svg.marks > g.on").length, 0);
  window.close();
});

test("the inspector's links mark the drawing and select, and the inspector stays", async () => {
  const { window, root } = await mounted();
  click(window, part(root, "M1").querySelector(".part-hit"));
  await tick(window);
  const link = sr(root).querySelector(
    '.entry[data-kind="part"][data-name="M1"] .jump[data-net="inp"]',
  );
  link.dispatchEvent(new window.PointerEvent("pointerover", { bubbles: true }));
  await tick(window);
  assert.deepEqual(
    shown(root),
    ["part:M1"],
    "pointing at a link keeps the entry",
  );
  assert.ok(wire(root, "inp").classList.contains("is-hover"));
  link.dispatchEvent(new window.PointerEvent("pointerout", { bubbles: true }));
  click(window, link);
  await tick(window);
  assert.deepEqual(shown(root), ["net:inp"]);
  const intentLink = sr(root).querySelector(
    '.entry[data-kind="net"][data-name="inp"] .jump[data-intent]',
  );
  assert.equal(intentLink, null, "inp is named by no intent");
  click(
    window,
    sr(root).querySelector(
      '.entry[data-kind="net"][data-name="inp"] .jump[data-part="M1"]',
    ),
  );
  await tick(window);
  click(
    window,
    sr(root).querySelector(
      '.entry[data-kind="part"][data-name="M1"] .jump[data-intent="0"]',
    ),
  );
  await tick(window);
  assert.deepEqual(shown(root), ["intent:0"]);
  window.close();
});

test("another view's selection is followed only within the same probe group", async () => {
  const { window, root } = await mounted();
  const group = "//ledare/tests/schematic_view_test:latch@sky130A";
  const tell = (detail) =>
    window.dispatchEvent(new window.CustomEvent("ledare:select", { detail }));
  // Different group or missing group must be ignored.
  tell({
    kind: "net",
    name: "outp",
    source: "layout",
    group: "//other:latch@sky130A",
  });
  tell({ kind: "net", name: "outp", source: "layout" });
  await tick(window);
  assert.deepEqual(shown(root), ["idle:"]);

  // Matching group is followed.
  tell({ kind: "net", name: "outp", source: "layout", group });
  await tick(window);
  assert.deepEqual(shown(root), ["net:outp"]);
  tell({
    kind: "part",
    name: "NOPE",
    source: "layout",
    group,
  });
  await tick(window);
  assert.deepEqual(
    shown(root),
    ["net:outp"],
    "a name that it lacks changes nothing",
  );
  // A clear from another package with the same short name must NOT clear this view.
  tell({
    kind: null,
    name: null,
    source: "layout",
    group: "//other:latch@sky130A",
  });
  await tick(window);
  assert.deepEqual(shown(root), ["net:outp"]);
  // A clear from the matching group clears it.
  tell({ kind: null, name: null, source: "layout", group });
  await tick(window);
  assert.deepEqual(shown(root), ["idle:"]);
  window.close();
});

test("two unrelated schematic fragments on one page never cross-select or clear each other", async () => {
  const dom = page("");
  const { window } = dom;
  run(window, ALPINE);
  await tick(window);
  const latch = insert(window, FRAGMENT);
  const short = insert(window, SHORT);
  await tick(window);
  assert.equal(
    latch.dataset.probeGroup,
    "//ledare/tests/schematic_view_test:latch@sky130A",
  );
  assert.equal(
    short.dataset.probeGroup,
    "//ledare/tests/schematic_view_test:latch_short@sky130A",
  );

  // Select M1 in `short` first; clicking `M1` or clearing in `latch` must not touch `short`.
  click(window, part(short, "M1").querySelector(".part-hit"));
  await tick(window);
  assert.deepEqual(shown(short), ["part:M1"]);
  assert.deepEqual(shown(latch), ["idle:"]);

  click(window, part(latch, "M3").querySelector(".part-hit"));
  await tick(window);
  assert.deepEqual(shown(latch), ["part:M3"]);
  assert.deepEqual(shown(short), ["part:M1"]);

  // Clearing `latch`, by a click on nothing of its drawing, leaves `short`
  // pinned.
  click(window, sr(latch).querySelector("svg.schematic"));
  await tick(window);
  assert.deepEqual(shown(latch), ["idle:"]);
  assert.deepEqual(shown(short), ["part:M1"]);
  window.close();
});

test("a focused viewer inside an outer Shadow Root does not leak keyboard shortcuts to a document schematic", async () => {
  const { window, root } = await mounted();
  const zoom = layOut(window, root, 600, 300);
  click(window, sr(root).querySelector(".zoom-in"));
  assert.equal(zoom.state.fitted, false, "schematic is zoomed in before test");

  // Mount a sibling layout-view host inside a host component's Shadow Root and focus it.
  const hostCard = window.document.createElement("div");
  const cardSr = hostCard.attachShadow({ mode: "open" });
  const nestedLayout = window.document.createElement("div");
  nestedLayout.className = "ledare-view layout-view";
  nestedLayout.tabIndex = -1;
  cardSr.appendChild(nestedLayout);
  window.document.body.appendChild(hostCard);
  nestedLayout.focus();

  // Dispatching `0` from the focused nested viewer (retargeted to `hostCard` on
  // window) must not reset the document schematic's zoom.
  nestedLayout.dispatchEvent(
    new window.KeyboardEvent("keydown", {
      key: "0",
      bubbles: true,
      composed: true,
    }),
  );
  assert.equal(
    zoom.state.fitted,
    false,
    "composed keydown stays in nested view",
  );

  // Synthetic window `0` keydown must also follow `shadowRoot.activeElement`.
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "0" }));
  assert.equal(
    zoom.state.fitted,
    false,
    "window keydown respects focus inside outer Shadow Root",
  );
  window.close();
});

test("activating the second of two fragments in separate Shadow Roots leaves the first inert", async () => {
  const dom = page("");
  const { window } = dom;
  const { document } = window;
  run(window, ALPINE);
  await tick(window);

  const stageInShadow = (html) => {
    const card = document.createElement("div");
    const cardSr = card.attachShadow({ mode: "open" });
    const holder = document.createElement("div");
    holder.innerHTML = html;
    const root = holder.firstElementChild;
    const scripts = [...root.querySelectorAll(":scope > script:not([type])")];
    for (const s of scripts) s.remove();
    cardSr.appendChild(root);
    document.body.appendChild(card);
    return { root, scripts };
  };

  const first = stageInShadow(FRAGMENT);
  const second = stageInShadow(SHORT);

  // Activate ONLY the second fragment's inline script (inside its Shadow Root,
  // where HTML5 sets `document.currentScript === null`).
  for (const old of second.scripts) run(window, old.textContent, second.root);
  await tick(window);

  assert.equal(
    first.root.shadowRoot,
    null,
    "first fragment must stay completely inert",
  );
  assert.equal(first.root._schematicView, undefined);
  assert.ok(second.root.shadowRoot, "second fragment upgraded its Shadow Root");
  assert.ok(second.root._schematicView, "second fragment mounted cleanly");

  // Now activate the first fragment too and verify an outside focused button's
  // `0` keypress does not reset either zoomed-in viewer across separate Shadow Roots.
  for (const old of first.scripts) run(window, old.textContent, first.root);
  await tick(window);
  assert.ok(first.root._schematicView);
  const z1 = layOut(window, first.root, 600, 300);
  const z2 = layOut(window, second.root, 600, 300);
  click(window, sr(first.root).querySelector(".zoom-in"));
  click(window, sr(second.root).querySelector(".zoom-in"));
  assert.equal(z1.state.fitted, false);
  assert.equal(z2.state.fitted, false);

  const outsideBtn = document.createElement("button");
  document.body.appendChild(outsideBtn);
  outsideBtn.focus();
  outsideBtn.dispatchEvent(
    new window.KeyboardEvent("keydown", {
      key: "0",
      bubbles: true,
      composed: true,
    }),
  );
  assert.equal(z1.state.fitted, false, "outside keypress must not reset first");
  assert.equal(
    z2.state.fitted,
    false,
    "outside keypress must not reset second",
  );
  window.close();
});

test("two identical copies of the same generated fragment in separate or shared Shadow Roots never mount the wrong host", async () => {
  for (const sharedShadow of [false, true]) {
    const dom = page("");
    const { window } = dom;
    const { document } = window;
    run(window, ALPINE);
    await tick(window);

    let first;
    let second;
    if (sharedShadow) {
      const card = document.createElement("div");
      const cardSr = card.attachShadow({ mode: "open" });
      cardSr.innerHTML = FRAGMENT + FRAGMENT;
      document.body.appendChild(card);
      [first, second] = cardSr.querySelectorAll(".ledare-view.schematic-view");
    } else {
      const embedInert = () => {
        const card = document.createElement("div");
        const cardSr = card.attachShadow({ mode: "open" });
        cardSr.innerHTML = FRAGMENT;
        document.body.appendChild(card);
        return cardSr.firstElementChild;
      };
      first = embedInert();
      second = embedInert();
    }
    const label = `sharedShadow=${sharedShadow}`;
    assert.equal(first.id, second.id, label);

    // 1. Bare script replacement on `second` alone is ambiguous with duplicate
    //    IDs, so it must NOT mount `first`.
    const oldScript = second.querySelector(":scope > script:not([type])");
    const scriptText = oldScript.textContent;
    const fresh = document.createElement("script");
    fresh.textContent = scriptText;
    oldScript.replaceWith(fresh);
    await tick(window);
    assert.equal(first.shadowRoot, null, label);
    assert.equal(first._schematicView, undefined, label);

    // 2. Host-bound activation (`new Function(text).call(second)`) mounts ONLY
    //    `second` while leaving `first` completely inert.
    new window.Function(scriptText).call(second);
    await tick(window);
    assert.equal(first.shadowRoot, null, label);
    assert.equal(first._schematicView, undefined, label);
    assert.ok(second.shadowRoot, label);
    assert.ok(second._schematicView, label);

    // 3. Repeat activation on already-mounted `second` (host-bound, bare script
    //    replacement, AND `<script type="text/javascript">` replacement) must
    //    never mount `first`.
    const secondView = second._schematicView;
    new window.Function(scriptText).call(second);
    for (const mime of ["", "text/javascript"]) {
      const cur = second.querySelector(
        ':scope > script:not([type="application/json"])',
      );
      const next = document.createElement("script");
      if (mime) next.type = mime;
      next.textContent = scriptText;
      cur.replaceWith(next);
    }
    await tick(window);
    assert.equal(first.shadowRoot, null, label);
    assert.equal(first._schematicView, undefined, label);
    assert.equal(second._schematicView, secondView, label);
    window.close();
  }
});

// The frame's size, its content's and its scroll, as a browser lays them out,
// which jsdom doesn't: `width` × `height` of frame, the scroll held within
// the content's size.
function layOut(window, root, width, height) {
  const scroller = sr(root).querySelector(".scroller");
  const activeContent = () =>
    scroller.querySelector(".content:not([hidden])") ||
    scroller.querySelector(".content");
  if (!scroller._frame) {
    const frame = { width, height, left: 0, top: 0 };
    scroller._frame = frame;
    const px = (value, whole) =>
      value.endsWith("%")
        ? (whole * parseFloat(value)) / 100
        : parseFloat(value) || whole;
    const most = (style, whole) => px(style || "100%", whole) - whole;
    Object.defineProperties(scroller, {
      clientWidth: { configurable: true, get: () => frame.width },
      clientHeight: { configurable: true, get: () => frame.height },
      scrollLeft: {
        configurable: true,
        get: () => frame.left,
        set: (v) => {
          const content = activeContent();
          frame.left = Math.max(
            0,
            Math.min(most(content.style.width, frame.width), v),
          );
        },
      },
      scrollTop: {
        configurable: true,
        get: () => frame.top,
        set: (v) => {
          const content = activeContent();
          frame.top = Math.max(
            0,
            Math.min(most(content.style.height, frame.height), v),
          );
        },
      },
    });
    Object.defineProperty(root, "clientWidth", {
      configurable: true,
      get: () => frame.width + 300,
    });
  }
  scroller._frame.width = width;
  scroller._frame.height = height;
  root._schematicView.zoom.resize();
  return root._schematicView.zoom;
}

const close = (a, b, what) =>
  assert.ok(Math.abs(a - b) < 1e-6, `${what}: ${a} != ${b}`);

test("a Ctrl or ⌘ wheel zooms as the layout view's does, about the pointer", async () => {
  const { window, root } = await mounted();
  const zoom = layOut(window, root, 600, 300);
  const { state } = zoom;
  const scroller = sr(root).querySelector(".scroller");
  assert.ok(state.fitted && state.fitScale > 0);
  const fit = state.fitScale;
  const before = zoom.worldAt(200, 120);
  const wheel = (init) =>
    scroller.dispatchEvent(
      new window.WheelEvent("wheel", {
        bubbles: true,
        cancelable: true,
        ...init,
      }),
    );
  // exp(-deltaY × 0.005): a pinch's deltaY of -100 zooms by e^0.5.
  assert.equal(
    wheel({ ctrlKey: true, deltaY: -100, clientX: 200, clientY: 120 }),
    false,
  );
  close(state.scale, fit * Math.exp(0.5), "scale");
  const after = zoom.worldAt(200, 120);
  close(after[0], before[0], "x under the pointer");
  close(after[1], before[1], "y under the pointer");
  // A line counts 16 pixels; ⌘ zooms as Ctrl does.
  const scale = state.scale;
  wheel({ metaKey: true, deltaY: 1, deltaMode: 1, clientX: 200, clientY: 120 });
  close(state.scale, scale * Math.exp(-16 * 0.005), "a line");
  // A plain wheel is the page's scroll, never a zoom.
  const plain = state.scale;
  assert.equal(wheel({ deltaY: -100 }), true, "not prevented");
  close(state.scale, plain, "plain");
  // Out past the fit is the fit; in past the most is the most.
  wheel({ ctrlKey: true, deltaY: 5000, clientX: 10, clientY: 10 });
  assert.ok(state.fitted);
  close(state.scale, fit, "the fit");
  assert.equal(scroller.scrollLeft, 0);
  wheel({ ctrlKey: true, deltaY: -50000, clientX: 10, clientY: 10 });
  close(state.scale, zoom.maxScale(), "the most");
  assert.ok(sr(root).querySelector(".zoom-in").disabled);
  assert.ok(!sr(root).querySelector(".zoom-out").disabled);
  window.close();
});

test("the buttons, the keys and a pinch zoom; a resize keeps the zoom and its centre", async () => {
  const { window, root } = await mounted();
  const zoom = layOut(window, root, 600, 300);
  const { state } = zoom;
  const fit = state.fitScale;
  assert.ok(sr(root).querySelector(".fit").disabled);
  click(window, sr(root).querySelector(".zoom-in"));
  close(state.scale, fit * 1.35, "the + button");
  root.focus();
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "+" }));
  close(state.scale, fit * 1.35 * 1.35, "the + key");
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "0" }));
  assert.ok(state.fitted);
  // Two fingers: spread by half again about one point, moved by (30, 10).
  const from = zoom.worldAt(250, 150);
  zoom.pinch(1.5, 250, 150, 280, 160);
  close(state.scale, fit * 1.5, "the pinch's scale");
  const to = zoom.worldAt(280, 160);
  close(to[0], from[0], "the pinch's x");
  close(to[1], from[1], "the pinch's y");
  // A narrower frame: the same zoom of its fit, about the same centre.
  const centre = zoom.worldAt(300, 150);
  const ratio = state.scale / state.fitScale;
  layOut(window, root, 400, 300);
  close(state.scale / state.fitScale, ratio, "the zoom of the fit");
  const moved = zoom.worldAt(200, 150);
  close(moved[0], centre[0], "the centre's x");
  close(moved[1], centre[1], "the centre's y");
  assert.ok(root.classList.contains("compact"), "700 px is narrower than 860");
  assert.ok(!root.classList.contains("narrow"));
  window.close();
});

test("Safari GestureEvent trackpad pinch zooms about the pointer without double-zooming touch or wheel", async () => {
  const { window, root } = await mounted();
  const zoom = layOut(window, root, 600, 300);
  const { state } = zoom;
  const scroller = sr(root).querySelector(".scroller");
  const bar = sr(root).querySelector(".bar");
  const fit = state.fitScale;

  const gesture = (target, type, props = {}) => {
    const event = new window.Event(type, {
      bubbles: true,
      cancelable: true,
      composed: true,
    });
    for (const [key, value] of Object.entries(props)) {
      Object.defineProperty(event, key, { value, configurable: true });
    }
    target.dispatchEvent(event);
    return event.defaultPrevented;
  };
  const wheel = (init) =>
    scroller.dispatchEvent(
      new window.WheelEvent("wheel", {
        bubbles: true,
        cancelable: true,
        composed: true,
        ...init,
      }),
    );

  // `.pannable` (overflow: auto) is toggled before `scrollLeft` is written on
  // the first zoom out of Fit.
  const scrollLeftDesc = Object.getOwnPropertyDescriptor(
    scroller,
    "scrollLeft",
  );
  let pannableWhenScrolled = null;
  Object.defineProperty(scroller, "scrollLeft", {
    configurable: true,
    get: scrollLeftDesc.get,
    set(v) {
      if (v > 0 && pannableWhenScrolled === null) {
        pannableWhenScrolled = scroller.classList.contains("pannable");
      }
      scrollLeftDesc.set.call(this, v);
    },
  });

  // Trackpad pinch on Safari: gesturestart -> cumulative gesturechange -> gestureend.
  const before = zoom.worldAt(200, 120);
  assert.equal(
    gesture(scroller, "gesturestart", {
      scale: 1,
      clientX: 200,
      clientY: 120,
    }),
    true,
    "gesturestart prevented",
  );
  assert.equal(
    gesture(scroller, "gesturechange", {
      scale: 1.5,
      clientX: 200,
      clientY: 120,
    }),
    true,
    "gesturechange prevented",
  );
  close(state.scale, fit * 1.5, "first gesture step");
  assert.equal(
    pannableWhenScrolled,
    true,
    ".pannable is set before scrollLeft is assigned",
  );
  assert.ok(scroller.classList.contains("pannable"));
  let after = zoom.worldAt(200, 120);
  close(after[0], before[0], "x under pointer");
  close(after[1], before[1], "y under pointer");

  // Incremental step within the same gesture uses ratio to previous event.scale.
  gesture(scroller, "gesturechange", {
    scale: 2.25,
    clientX: 200,
    clientY: 120,
  });
  close(state.scale, fit * 2.25, "second gesture step");
  after = zoom.worldAt(200, 120);
  close(after[0], before[0], "x stays anchored");
  close(after[1], before[1], "y stays anchored");

  // A synthetic Ctrl-wheel during an active Safari gesture does not double-zoom.
  assert.equal(
    wheel({ ctrlKey: true, deltaY: -100, clientX: 200, clientY: 120 }),
    false,
    "ctrl-wheel still prevented during gesture",
  );
  close(state.scale, fit * 2.25, "no double zoom from ctrl-wheel");

  // Pinching in past fit clamps to fit, and reversing immediately zooms back in.
  gesture(scroller, "gesturechange", {
    scale: 0.4,
    clientX: 200,
    clientY: 120,
  });
  assert.ok(state.fitted, "clamped to fit");
  gesture(scroller, "gesturechange", {
    scale: 0.6,
    clientX: 200,
    clientY: 120,
  });
  close(state.scale, fit * 1.5, "reversing after fit has no dead zone");
  assert.equal(gesture(scroller, "gestureend", { scale: 0.6 }), true);

  // After gestureend, Ctrl-wheel works normally again.
  const preWheel = state.scale;
  wheel({ ctrlKey: true, deltaY: -100, clientX: 200, clientY: 120 });
  close(state.scale, preWheel * Math.exp(0.5), "ctrl-wheel resumes");

  // Switching levels mid-pinch ignores continuation events until a fresh gesturestart.
  zoom.fit();
  const content = scroller.querySelector(".content");
  const svg = sr(root).querySelector("svg.schematic");
  gesture(scroller, "gesturestart", { scale: 1, clientX: 200, clientY: 120 });
  gesture(scroller, "gesturechange", { scale: 2, clientX: 200, clientY: 120 });
  close(state.scale, fit * 2, "zoomed before level switch");
  zoom.setTarget(content, svg);
  assert.ok(state.fitted, "new level starts fitted");
  assert.equal(
    gesture(scroller, "gesturechange", {
      scale: 2.1,
      clientX: 200,
      clientY: 120,
    }),
    true,
    "stray continuation still prevented",
  );
  assert.ok(
    state.fitted,
    "continuation after setTarget does not zoom new level",
  );
  gesture(scroller, "gesturestart", { scale: 1, clientX: 200, clientY: 120 });
  gesture(scroller, "gesturechange", {
    scale: 1.5,
    clientX: 200,
    clientY: 120,
  });
  close(state.scale, fit * 1.5, "fresh gesture after level switch zooms");
  gesture(scroller, "gestureend", { scale: 1.5 });

  // Pinching on chrome outside the scroller prevents page zoom without zooming the drawing.
  const chromeScale = state.scale;
  assert.equal(
    gesture(bar, "gesturestart", { scale: 1, clientX: 20, clientY: 10 }),
    true,
  );
  assert.equal(
    gesture(bar, "gesturechange", { scale: 2, clientX: 20, clientY: 10 }),
    true,
  );
  assert.equal(
    gesture(bar, "gestureend", { scale: 2, clientX: 20, clientY: 10 }),
    true,
  );
  close(state.scale, chromeScale, "chrome pinch does not zoom drawing");

  // Fallback focal point when GestureEvent lacks coordinates: pointer, then pageX/Y, then centre.
  zoom.fit();
  scroller.dispatchEvent(
    new window.MouseEvent("pointermove", {
      bubbles: true,
      composed: true,
      clientX: 150,
      clientY: 90,
    }),
  );
  const pointerWorld = zoom.worldAt(150, 90);
  gesture(scroller, "gesturestart", { scale: 1 });
  gesture(scroller, "gesturechange", { scale: 2 });
  gesture(scroller, "gestureend", { scale: 2 });
  close(state.scale, fit * 2, "fallback pointer scale");
  const afterPointer = zoom.worldAt(150, 90);
  close(afterPointer[0], pointerWorld[0], "fallback pointer x");
  close(afterPointer[1], pointerWorld[1], "fallback pointer y");

  // With no cached pointer, usable pageX/pageY beats a (0, 0) client pair on a scrolled page.
  scroller.dispatchEvent(new window.MouseEvent("pointerleave"));
  zoom.fit();
  Object.defineProperty(window, "scrollX", { value: 40, configurable: true });
  Object.defineProperty(window, "scrollY", { value: 100, configurable: true });
  const pageWorld = zoom.worldAt(180, 110);
  gesture(scroller, "gesturestart", {
    scale: 1,
    clientX: 0,
    clientY: 0,
    pageX: 220,
    pageY: 210,
  });
  gesture(scroller, "gesturechange", {
    scale: 2,
    clientX: 0,
    clientY: 0,
    pageX: 220,
    pageY: 210,
  });
  gesture(scroller, "gestureend", { scale: 2 });
  close(state.scale, fit * 2, "fallback page scale");
  const afterPage = zoom.worldAt(180, 110);
  close(afterPage[0], pageWorld[0], "fallback page x");
  close(afterPage[1], pageWorld[1], "fallback page y");
  Object.defineProperty(window, "scrollX", { value: 0, configurable: true });
  Object.defineProperty(window, "scrollY", { value: 0, configurable: true });

  // With neither pointer nor coordinates, zooms about the frame centre.
  zoom.fit();
  const centreWorld = zoom.worldAt(300, 150);
  gesture(scroller, "gesturestart", { scale: 1 });
  gesture(scroller, "gesturechange", { scale: 2 });
  gesture(scroller, "gestureend", { scale: 2 });
  close(state.scale, fit * 2, "fallback centre scale");
  const afterCentre = zoom.worldAt(300, 150);
  close(afterCentre[0], centreWorld[0], "fallback centre x");
  close(afterCentre[1], centreWorld[1], "fallback centre y");

  // On iOS Safari, TouchEvents and GestureEvents fire together; touch handles the pinch once.
  zoom.fit();
  const touchOn = (target, type, points) => {
    const event = new window.Event(type, {
      bubbles: true,
      cancelable: true,
      composed: true,
    });
    Object.defineProperty(event, "touches", {
      value: points,
      configurable: true,
    });
    target.dispatchEvent(event);
    return event.defaultPrevented;
  };
  touchOn(scroller, "touchstart", [
    { clientX: 200, clientY: 150 },
    { clientX: 300, clientY: 150 },
  ]);
  assert.equal(gesture(scroller, "gesturestart", { scale: 1 }), true);
  assert.equal(
    touchOn(scroller, "touchmove", [
      { clientX: 175, clientY: 150 },
      { clientX: 325, clientY: 150 },
    ]),
    true,
  );
  assert.equal(
    gesture(scroller, "gesturechange", {
      scale: 1.5,
      clientX: 250,
      clientY: 150,
    }),
    true,
  );
  close(state.scale, fit * 1.5, "touch + gesture does not double-zoom");
  touchOn(scroller, "touchend", []);
  gesture(scroller, "gestureend", { scale: 1.5 });

  // Mixed-target touch (one finger outside scroller, one inside): lifting the
  // scroller finger first delivers the final touchend outside, and must not
  // leave stale touch state that disables subsequent GestureEvent pinches.
  zoom.fit();
  touchOn(bar, "touchstart", [{ clientX: 20, clientY: 10 }]);
  touchOn(scroller, "touchstart", [
    { clientX: 20, clientY: 10 },
    { clientX: 200, clientY: 150 },
  ]);
  touchOn(scroller, "touchend", [{ clientX: 20, clientY: 10 }]);
  touchOn(bar, "touchend", []);
  gesture(scroller, "gesturestart", { scale: 1, clientX: 200, clientY: 120 });
  gesture(scroller, "gesturechange", {
    scale: 1.5,
    clientX: 200,
    clientY: 120,
  });
  gesture(scroller, "gestureend", { scale: 1.5 });
  close(state.scale, fit * 1.5, "gesture works after mixed-target touchend");

  // Window blur mid-touch-pinch clears both touch and pinch state.
  zoom.fit();
  touchOn(scroller, "touchstart", [
    { clientX: 200, clientY: 150 },
    { clientX: 300, clientY: 150 },
  ]);
  window.dispatchEvent(new window.Event("blur"));
  gesture(scroller, "gesturestart", { scale: 1, clientX: 200, clientY: 120 });
  gesture(scroller, "gesturechange", {
    scale: 1.5,
    clientX: 200,
    clientY: 120,
  });
  gesture(scroller, "gestureend", { scale: 1.5 });
  close(state.scale, fit * 1.5, "gesture works after blur during touch pinch");

  window.close();
});

// A scene's view as a page holds it, without Alpine: `fragment` with its
// JSON's `outside` set to `outside` where it is given.
function sceneView(outside, fragment = SCENE) {
  const dom = page("");
  const { window } = dom;
  const text = outside
    ? fragment.replace(
        /(<script type="application\/json">\{)/,
        `$1"outside":${JSON.stringify(outside)},`,
      )
    : fragment;
  const root = insert(window, text);
  return { window, root, svg: sr(root).querySelector("svg.schematic") };
}

const told = (window) => {
  const seen = [];
  window.addEventListener("ledare:select", (event) =>
    seen.push(JSON.parse(JSON.stringify(event.detail))),
  );
  return seen;
};

test("a scene's view has no bar and no panel, and marks what is pointed at and selected", () => {
  const { window, root, svg } = sceneView();
  assert.equal(sr(root).querySelector(".bar"), null);
  assert.equal(sr(root).querySelector("template.panes"), null);
  assert.equal(sr(root).querySelector(".inspector"), null);
  assert.equal(
    sr(root).querySelectorAll(".frame > .float > .seg > button").length,
    3,
  );
  const seen = told(window);
  over(window, wire(root, "outp"));
  assert.ok(wire(root, "outp").classList.contains("is-hover"));
  click(window, part(root, "M1"));
  assert.ok(part(root, "M1").classList.contains("is-sel"));
  assert.deepEqual(seen, [
    { kind: "part", name: "M1", source: root.id, group: GROUP },
  ]);
  // A second click on what is selected keeps it selected and tells nothing more.
  click(window, part(root, "M1"));
  assert.ok(part(root, "M1").classList.contains("is-sel"));
  assert.equal(seen.length, 1);
  // A click on nothing clears the selection.
  click(window, svg);
  assert.ok(!part(root, "M1").classList.contains("is-sel"));
  assert.deepEqual(seen[1], {
    kind: null,
    name: null,
    source: root.id,
    group: GROUP,
  });
  // Escape also clears a selection.
  click(window, part(root, "M1"));
  assert.ok(part(root, "M1").classList.contains("is-sel"));
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "Escape" }));
  assert.ok(!part(root, "M1").classList.contains("is-sel"));
  assert.deepEqual(seen.at(-1), {
    kind: null,
    name: null,
    source: root.id,
    group: GROUP,
  });
  // Its buttons zoom it.
  const zoom = layOut(window, root, 600, 300);
  click(window, sr(root).querySelector(".zoom-in"));
  close(zoom.state.scale, zoom.state.fitScale * 1.35, "the + button");
  window.close();
});

test("a scene's view at its fit scrolls nothing, its overflow hidden, and zoomed in pans", () => {
  const { window, root } = sceneView();
  const css = Array.from(sr(root).querySelectorAll("style"))
    .map((s) => s.textContent)
    .join("");
  assert.match(css, /\.scroller:not\(\.pannable\)\s*\{\s*overflow:\s*hidden/);
  const scroller = sr(root).querySelector(".scroller");
  const zoom = layOut(window, root, 600, 300);
  assert.ok(!scroller.classList.contains("pannable"));
  click(window, sr(root).querySelector(".zoom-in"));
  assert.ok(scroller.classList.contains("pannable"));
  click(window, sr(root).querySelector(".fit"));
  assert.ok(!scroller.classList.contains("pannable"));
  assert.ok(zoom.state.fitted);
  window.close();
});

test("a scene's view tells its host what is pointed at and selected, and its host selects", () => {
  const { window, root } = sceneView();
  const view = root._schematicView;
  const pointed = [];
  const chosen = [];
  // Each a plain copy, as the view's objects are of the window's realm.
  view.onPoint = (it) => pointed.push(it && { ...it });
  view.onSelect = (it) => chosen.push(it && { ...it });
  over(window, wire(root, "outp"));
  click(window, part(root, "M1"));
  assert.deepEqual(pointed[0], { kind: "net", name: "outp" });
  assert.deepEqual(chosen, [{ kind: "part", name: "M1" }]);
  // The host's choice is marked and told as a click's is.
  const seen = told(window);
  view.choose({ kind: "part", name: "M2" });
  assert.ok(part(root, "M2").classList.contains("is-sel"));
  assert.ok(!part(root, "M1").classList.contains("is-sel"));
  assert.deepEqual(chosen[1], { kind: "part", name: "M2" });
  assert.deepEqual(seen, [
    { kind: "part", name: "M2", source: root.id, group: GROUP },
  ]);
  // The same choice again changes and tells nothing.
  view.choose({ kind: "part", name: "M2" });
  assert.equal(chosen.length, 2);
  view.choose(null);
  assert.equal(view.selection(), null);
  window.close();
});

test("a scene's view tells and follows a selection by its outside names", () => {
  const { window, root } = sceneView({
    "net:outp": ["net:out", "net:o2"],
    "part:M1": ["part:XDUT"],
  });
  const seen = told(window);
  click(window, wire(root, "outp"));
  assert.deepEqual(seen.at(-1), {
    kind: "net",
    name: "out",
    source: root.id,
    group: GROUP,
    local: { kind: "net", name: "outp" },
  });
  // A net that the page's other views don't know: nothing, and its own.
  click(window, wire(root, "outn"));
  assert.ok(wire(root, "outn").classList.contains("is-sel"));
  assert.deepEqual(seen.at(-1), {
    kind: null,
    name: null,
    source: root.id,
    group: GROUP,
    local: { kind: "net", name: "outn" },
  });
  // Another view's, of its probe group alone.
  const tell = (detail) =>
    window.dispatchEvent(
      new window.CustomEvent("ledare:select", {
        detail: { group: GROUP, ...detail },
      }),
    );
  tell({ kind: "net", name: "o2", source: "block", group: "other@sky130A" });
  assert.ok(!wire(root, "outp").classList.contains("is-sel"));
  tell({ kind: "net", name: "o2", source: "block" });
  assert.ok(wire(root, "outp").classList.contains("is-sel"));
  assert.ok(!wire(root, "outn").classList.contains("is-sel"));
  // Its own names aren't the page's.
  tell({ kind: "net", name: "outn", source: "block" });
  assert.ok(!wire(root, "outn").classList.contains("is-sel"));
  assert.ok(!wire(root, "outp").classList.contains("is-sel"));
  tell({ kind: "part", name: "XDUT", source: "block" });
  assert.ok(part(root, "M1").classList.contains("is-sel"));
  tell({ kind: null, name: null, source: "block" });
  assert.ok(!part(root, "M1").classList.contains("is-sel"));
  window.close();
});

test("a host's annotations stand at their anchors in the drawing and replace each other", () => {
  const { window, root } = sceneView();
  const view = root._schematicView;
  const notes = sr(root).querySelector("svg.notes");
  const anchors = view.data.anchors;
  assert.ok(anchors["net:outp"] && anchors["part:M1"]);
  assert.ok(Object.keys(anchors).some((key) => key.startsWith("pin:M1.")));
  // The notes in the drawing's own coordinates, its viewBox.
  assert.equal(
    notes.getAttribute("viewBox"),
    sr(root).querySelector("svg.schematic").getAttribute("viewBox"),
  );
  const pin = Object.keys(anchors)
    .find((key) => key.startsWith("pin:M1."))
    .slice("pin:M1.".length);
  view.annotate([
    { net: "outp", text: "out", class: "role", mark: true },
    { net: "outp", text: "second" },
    { part: "M1", text: "source", mark: true },
    { part: "M1", pin, text: "a pin" },
    { point: [10, 20], text: "a point" },
    { net: "nowhere", text: "unplaced" },
  ]);
  const tags = [...notes.querySelectorAll(":scope > g.note")];
  assert.equal(tags.length, 5);
  assert.ok(tags[0].classList.contains("role"));
  assert.equal(tags[0].querySelector("text").textContent, "out");
  const [x, y] = anchors["net:outp"];
  assert.equal(Number(tags[0].querySelector("line").getAttribute("x1")), x);
  assert.equal(Number(tags[0].querySelector("line").getAttribute("y1")), y);
  // Each clear of the others, two at one anchor too, and of the drawing's
  // own texts, its net labels and part names, as their place, anchor and
  // length give them where nothing measures them.
  const boxOf = (g) => {
    const r = g.querySelector("rect");
    const [x, y, w, h] = ["x", "y", "width", "height"].map((k) =>
      Number(r.getAttribute(k)),
    );
    return [x, y, x + w, y + h];
  };
  const apart = (a, b) =>
    !(a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]);
  const texts = [...root.querySelectorAll("svg.schematic text")]
    .filter((t) => t.textContent.trim())
    .map((t) => {
      const x = Number(t.getAttribute("x"));
      const y = Number(t.getAttribute("y"));
      const w = t.textContent.length * 12 * 0.6;
      const anchor =
        (t.getAttribute("text-anchor") || "") + t.getAttribute("class");
      const left = /end/.test(anchor)
        ? x - w
        : /middle/.test(anchor)
          ? x - w / 2
          : x;
      return [left, y - 7.8, left + w, y + 4.2];
    });
  tags.forEach((g, i) => {
    for (let j = i + 1; j < tags.length; j++)
      assert.ok(apart(boxOf(g), boxOf(tags[j])), `tags ${i} and ${j}`);
    for (const t of texts) assert.ok(apart(boxOf(g), t), `tag ${i} on a text`);
  });
  assert.equal(Number(tags[4].querySelector("line").getAttribute("x1")), 10);
  assert.ok(wire(root, "outp").classList.contains("is-note"));
  assert.ok(part(root, "M1").classList.contains("is-note"));
  // Annotations aren't a selection: a click still selects.
  click(window, wire(root, "outp"));
  assert.ok(wire(root, "outp").classList.contains("is-sel"));
  view.annotate([]);
  assert.equal(notes.children.length, 0);
  assert.ok(!wire(root, "outp").classList.contains("is-note"));
  assert.ok(!part(root, "M1").classList.contains("is-note"));
  window.close();
});

test("a host that holds the script once places copies of its views, each its own", () => {
  const dom = page("");
  const { window } = dom;
  const host = insert(window, SHARED);
  assert.ok(host.classList.contains("schematic-views"));
  assert.equal(host.querySelectorAll(":scope > script").length, 1);
  // Its views hold no script of their own.
  const template = host.querySelector(":scope > template");
  assert.equal(
    template.content.querySelectorAll("script:not([type])").length,
    0,
  );
  const slots = [1, 2].map(() =>
    window.document.body.appendChild(window.document.createElement("div")),
  );
  const { place } = host.ledareSchematicViews;
  const one = place("scene-b", "copy-one", slots[0]);
  const two = place("scene-b", "copy-two", slots[1]);
  assert.equal(place("scene-x", "copy-three", slots[1]), null);
  assert.equal(place("scene-b", "1bad", slots[1]), null);
  assert.equal(one.root.id, "copy-one");
  assert.equal(two.root.id, "copy-two");
  // Each its own Shadow Root, its style there, its template's gone.
  for (const view of [one, two]) {
    assert.ok(view.root.shadowRoot);
    assert.ok(view.root.shadowRoot.querySelector("style"));
    assert.equal(view.root.querySelector(":scope > template"), null);
  }
  // Each its own selection, told under its own id; the other follows by
  // the names that the page knows, which a fixture view has none of here.
  const seen = told(window);
  click(window, part(one.root, "M1"));
  assert.ok(part(one.root, "M1").classList.contains("is-sel"));
  assert.ok(part(two.root, "M1").classList.contains("is-sel"), "followed");
  assert.equal(seen.length, 1);
  assert.equal(seen[0].source, "copy-one");
  one.annotate([{ net: "outp", text: "a" }]);
  assert.equal(sr(one.root).querySelectorAll("svg.notes > g").length, 1);
  assert.equal(sr(two.root).querySelectorAll("svg.notes > g").length, 0);
  window.close();
});

test("a view placed before it was laid out measures itself at its first zoom", () => {
  const { window, root } = sceneView();
  const zoom = layOut(window, root, 600, 300);
  const fit = zoom.state.fitScale;
  // As a copy placed in a pane not yet in the page: never measured.
  zoom.state.fitScale = 0;
  zoom.state.width = 0;
  const button = sr(root).querySelector(".zoom-in");
  button.disabled = false;
  click(window, button);
  close(zoom.state.fitScale, fit, "its fit, measured");
  close(zoom.state.scale, fit * 1.35, "the + button");
  window.close();
});

test("a tag at a net's label stands clear of it", () => {
  const { window, root } = sceneView();
  const view = root._schematicView;
  // A net that a label names: its anchor is the label's place.
  const label = sr(root).querySelector(
    "svg.schematic .label.net[data-net] text",
  );
  const net = label.closest("[data-net]").dataset.net;
  view.annotate([{ net, text: "a role of some length", class: "role" }]);
  const rect = sr(root).querySelector("svg.notes g.note rect");
  const [x, y, w, h] = ["x", "y", "width", "height"].map((k) =>
    Number(rect.getAttribute(k)),
  );
  const lx = Number(label.getAttribute("x"));
  const ly = Number(label.getAttribute("y"));
  const lw = label.textContent.length * 7.2;
  const anchor =
    (label.getAttribute("text-anchor") || "") + label.getAttribute("class");
  const left = /end/.test(anchor)
    ? lx - lw
    : /middle/.test(anchor)
      ? lx - lw / 2
      : lx;
  assert.ok(
    !(x < left + lw && left < x + w && y < ly + 4.2 && ly - 7.8 < y + h),
    "the tag stands on its net's label",
  );
  window.close();
});

test("only a Ctrl or ⌘ wheel is kept from the page, and nothing contains its scroll", () => {
  for (const fragment of [SCENE, FRAGMENT]) {
    const { window, root } = sceneView(null, fragment);
    for (const style of sr(root).querySelectorAll("style")) {
      assert.ok(
        !/overscroll-behavior:\s*contain/.test(style.textContent),
        "no element keeps a scroll's end from its host",
      );
    }
    layOut(window, root, 600, 300);
    const wheel = (init) =>
      sr(root)
        .querySelector(".scroller")
        .dispatchEvent(
          new window.WheelEvent("wheel", {
            bubbles: true,
            cancelable: true,
            ...init,
          }),
        );
    assert.equal(
      wheel({ deltaY: 100 }),
      true,
      "a plain wheel scrolls the page",
    );
    assert.equal(wheel({ deltaX: 40, shiftKey: true }), true);
    assert.equal(wheel({ ctrlKey: true, deltaY: -10 }), false, "Ctrl zooms");
    assert.equal(wheel({ metaKey: true, deltaY: 10 }), false, "⌘ zooms");
    window.close();
  }
});

// The distance from `p` to the nearest of `segments`.
function distanceTo(segments, p) {
  let best = Infinity;
  for (const [a, b] of segments) {
    const dx = b[0] - a[0];
    const dy = b[1] - a[1];
    const l = dx * dx + dy * dy;
    const t = l
      ? Math.max(0, Math.min(1, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l))
      : 0;
    best = Math.min(
      best,
      Math.hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy),
    );
  }
  return best;
}

test("a part's strokes are its drawn lines, curves and arcs, not its hit areas or texts", async () => {
  const { strokesOf } = await import("./js/notes.mjs");
  const dom = new JSDOM(
    `<svg xmlns="http://www.w3.org/2000/svg"><g class="part" data-part="P">
<rect class="part-hit" x="0" y="0" width="100" height="100"/>
<line class="outline" x1="10" y1="10" x2="30" y2="10"/>
<polyline class="outline" points="10,20 20,30 30,20"/>
<path class="outline" d="M50 50 A10 10 0 0 1 60 60 l0 10 H70 V80 z"/>
<circle class="outline" cx="80" cy="20" r="5"/>
<g class="pin-target"><circle class="pin-hit" cx="0" cy="0" r="4"/></g>
<text x="0" y="0">P</text></g></svg>`,
  );
  const g = dom.window.document.querySelector("g.part");
  const segments = strokesOf([g]);
  // On each drawn shape, and on none of the hit areas.
  for (const p of [
    [20, 10],
    [15, 25],
    // Halfway along the arc about (50, 60).
    [50 + 10 * Math.cos(Math.PI / 4), 60 - 10 * Math.sin(Math.PI / 4)],
    [60, 65],
    [65, 70],
    [70, 75],
    [85, 20],
  ])
    assert.ok(distanceTo(segments, p) < 0.1, String(p));
  for (const p of [
    [0, 0],
    [100, 50],
  ])
    assert.ok(distanceTo(segments, p) > 4, String(p));
});

test("a part's leader ends LEADER_GAP short of its stroke, toward its tag, or isn't drawn", async () => {
  const { leaderEnd, LEADER_GAP, LEADER_MIN } = await import("./js/notes.mjs");
  const pin = [
    [
      [400, 640],
      [400, 656],
    ],
  ];
  // A corner beside the pin, further than the gap: on the way to it.
  assert.deepEqual(leaderEnd(pin, [410, 650]), [400 + LEADER_GAP, 650]);
  // A corner nearer the pin than the gap, as 2 px is: no room, so no
  // leader, which would end past the corner and run back along the tag.
  assert.equal(leaderEnd(pin, [402, 648]), null);
  assert.equal(leaderEnd(pin, [400 + LEADER_GAP, 648]), null);
  assert.equal(leaderEnd([], [402, 648]), null);
  // Just beyond the gap, a leader would be shorter than LEADER_MIN, and
  // its end, written to two decimals, would be its corner: none.
  const near = [
    [
      [409.499, 640],
      [409.499, 656],
    ],
  ];
  assert.equal(leaderEnd(near, [412, 648]), null);
  assert.equal(
    leaderEnd(pin, [400 + LEADER_GAP + LEADER_MIN - 0.001, 648]),
    null,
  );
  // At LEADER_GAP + LEADER_MIN, a leader of LEADER_MIN.
  assert.deepEqual(leaderEnd(pin, [400 + LEADER_GAP + LEADER_MIN, 648]), [
    400 + LEADER_GAP,
    648,
  ]);
});

// The boxes, [x, y, right, bottom], of the tags that `notes` place on the
// fixture's view of every part kind, in their order.
function placedBoxes(notes) {
  const { window, root } = sceneView(
    undefined,
    KINDS.slice(KINDS.indexOf('<div id="kinds"')),
  );
  root._schematicView.annotate(notes);
  const boxes = Array.from(
    sr(root).querySelectorAll("svg.notes g.note rect"),
  ).map((r) => {
    const [x, y, w, h] = ["x", "y", "width", "height"].map((a) =>
      Number(r.getAttribute(a)),
    );
    return [x, y, x + w, y + h];
  });
  window.close();
  return boxes;
}

const EXPECTED_FIVE = [
  [958, 648, 1232, 664],
  [468, 606, 742, 622],
  [438, 546, 712, 562],
  [578, 586, 786, 602],
  [678, 648, 754, 664],
];
const EXPECTED_VCCS_SWITCH = [
  [958, 648, 1232, 664],
  [398, 596, 672, 612],
];
const EXPECTED_SWITCH_VCCS = [
  [398, 596, 672, 612],
  [958, 648, 1232, 664],
];

test("a batch's tags stand where main's placement puts them", () => {
  const x = (n) => "x".repeat(n);
  const cases = [
    [
      [
        { part: "vccs", text: x(40) },
        { point: [460, 650], text: x(40) },
        { point: [430, 570], text: x(40) },
        { point: [570, 670], text: x(30) },
        { part: "vcvs", text: x(10) },
      ],
      EXPECTED_FIVE,
    ],
    [
      [
        { part: "vccs", text: x(40) },
        { part: "switch", text: x(40) },
      ],
      EXPECTED_VCCS_SWITCH,
    ],
    [
      [
        { part: "switch", text: x(40) },
        { part: "vccs", text: x(40) },
      ],
      EXPECTED_SWITCH_VCCS,
    ],
  ];
  for (const [notes, expected] of cases) {
    const boxes = placedBoxes(notes.map((n) => ({ ...n, class: "value" })));
    assert.deepEqual(boxes, expected, JSON.stringify(notes));
  }
});

test("a part's tag's leader ends on its drawn strokes, of every kind that the renderer draws", async () => {
  const { strokesOf, nearestOn, LEADER_GAP, LEADER_MIN } =
    await import("./js/notes.mjs");
  const between = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
  for (const id of ["kinds", "railed"]) {
    const { window, root } = sceneView(
      undefined,
      KINDS.slice(KINDS.indexOf(`<div id="${id}"`)),
    );
    const view = root._schematicView;
    const parts = view.data.parts;
    assert.ok(parts.length >= 3, parts);
    const unled = [];
    for (const part of parts) {
      view.annotate([{ part, text: "10 µA · +200 mV", class: "value" }]);
      const drawn = sr(root).querySelector(`.part[data-part="${part}"]`);
      const segments = strokesOf([drawn]);
      assert.ok(segments.length > 0, part);
      const line = sr(root).querySelector("svg.notes g.note line");
      if (!line) {
        // Without a leader only where the tag's corner, one of its rect's
        // corners 4 in from its side, stands within LEADER_GAP + LEADER_MIN
        // of the part.
        const r = sr(root).querySelector("svg.notes g.note rect");
        const [x, y, w, h] = ["x", "y", "width", "height"].map((a) =>
          Number(r.getAttribute(a)),
        );
        const corners = [
          [x + 4, y],
          [x + 4, y + h],
          [x + w - 4, y],
          [x + w - 4, y + h],
        ];
        assert.ok(
          corners.some(
            (c) => distanceTo(segments, c) < LEADER_GAP + LEADER_MIN,
          ),
          `${part} has no leader, and room for one`,
        );
        unled.push(part);
        continue;
      }
      const end = [
        Number(line.getAttribute("x1")),
        Number(line.getAttribute("y1")),
      ];
      // LEADER_GAP short of a drawn stroke, not at the part's anchor on its
      // box.
      const gap = distanceTo(segments, end);
      assert.ok(Math.abs(gap - LEADER_GAP) < 0.02, `${part}: ${gap}`);
      // On the way from the stroke nearest the tag's corner to the corner,
      // so that it runs toward the part, never back along the tag.
      const corner = [
        Number(line.getAttribute("x2")),
        Number(line.getAttribute("y2")),
      ];
      const touch = nearestOn(segments, corner);
      assert.ok(
        Math.abs(
          between(touch, end) + between(end, corner) - between(touch, corner),
        ) < 0.02,
        `${part}: ${end} isn't between ${touch} and ${corner}`,
      );
      assert.ok(between(end, corner) > 0.5, `${part}: a leader of no length`);
      const anchor = view.data.anchors["part:" + part];
      assert.ok(
        Math.hypot(anchor[0] - end[0], anchor[1] - end[1]) > 0.5,
        `${part} ends at its box's anchor`,
      );
    }
    // The switch's and the vccs's tags, as main places them, stand 2 from
    // their pin `a`'s and `p`'s strokes, within the gap: they have no
    // leader. Every other part has one.
    assert.deepEqual(
      unled,
      id === "kinds" ? ["switch", "vccs"] : [],
      `${id}: ${unled}`,
    );
    // A net's tag keeps its anchor.
    const net = view.data.nets[0];
    view.annotate([{ net, text: "1 V", class: "value" }]);
    const line = sr(root).querySelector("svg.notes g.note line");
    assert.deepEqual(
      [Number(line.getAttribute("x1")), Number(line.getAttribute("y1"))],
      [...view.data.anchors["net:" + net]],
    );
    window.close();
  }
});

function activePane(root) {
  return (
    sr(root).querySelector(".level-pane:not([hidden])") ||
    sr(root).querySelector(".panes")
  );
}

function activeSvg(root) {
  const content = sr(root).querySelector(".scroller > .content:not([hidden])");
  return content && content.querySelector("svg.schematic");
}

function crumbsOf(root) {
  const nav = sr(root).querySelector(".bar > .crumbs");
  if (!nav || nav.hidden) return [];
  return [...nav.querySelectorAll("button.crumb")].map((b) => b.textContent);
}

test("leaf fragment gains no hierarchy controls", async () => {
  const { window, root } = await mounted(FRAGMENT);
  assert.equal(sr(root).querySelector(".bar > .crumbs"), null);
  assert.equal(sr(root).querySelector("template.level-tpl"), null);
  assert.equal(sr(root).querySelector("button.open-btn"), null);
  assert.equal(sr(root).querySelector(".parent-net"), null);
  window.close();
});

test("hierarchy lazily instantiates levels and descends by double-click, Open button, and Enter", async () => {
  const { window, root } = await mounted(HIER);
  layOut(window, root, 600, 300);

  // Child templates stay inert until first visited; breadcrumb hidden at root.
  assert.equal(sr(root).querySelectorAll("template.level-tpl").length, 3);
  assert.equal(sr(root).querySelectorAll(".scroller > .content").length, 1);
  assert.equal(sr(root).querySelectorAll(".level-pane").length, 1);
  assert.deepEqual(crumbsOf(root), []);
  assert.equal(
    sr(root).querySelector(".bar > .meta > .badge").textContent,
    "hier_top \u{00b7} sky130A",
  );

  // 1. Descend into U1 (`sub_mid`) by double-click.
  activeSvg(root)
    .querySelector('.part[data-part="U1"] .part-hit')
    .dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true }));
  await tick(window);
  assert.equal(
    sr(root).querySelectorAll("template.level-tpl").length,
    2,
    "only sub_mid instantiated on first visit",
  );
  assert.deepEqual(crumbsOf(root), ["hier_top", "U1 \u{00b7} sub_mid"]);
  assert.equal(
    sr(root).querySelector(".bar > .meta > .badge").textContent,
    "sub_mid \u{00b7} sky130A",
  );
  assert.deepEqual(shown(root), ["idle:"]);
  assert.equal(
    activePane(root).querySelectorAll(".sidebar .row-btn").length,
    1,
    "sub_mid shows its own intent",
  );
  // Port net inspector shows parent net binding (`vout` is `n1` in hier_top).
  over(window, activeSvg(root).querySelector('.wire[data-net="vout"]'));
  await tick(window);
  assert.deepEqual(shown(root), ["net:vout"]);
  const midPortBinding = activePane(root).querySelector(
    '.entry[data-kind="net"][data-name="vout"] .parent-net',
  );
  assert.ok(midPortBinding && midPortBinding.style.display !== "none");
  assert.equal(
    midPortBinding.querySelector(".binding").textContent.trim(),
    "vout is n1 in hier_top",
  );
  activeSvg(root).dispatchEvent(new window.PointerEvent("pointerleave"));
  await tick(window);

  // 2. Descend into grandchild X2 (`sub_leaf_wide`) via inspector "Open" button.
  click(
    window,
    activeSvg(root).querySelector('.part[data-part="X2"] .part-hit'),
  );
  await tick(window);
  assert.deepEqual(shown(root), ["part:X2"]);
  const openX2 = activePane(root).querySelector(
    '.entry[data-kind="part"][data-name="X2"] button.open-btn[data-open="X2"]',
  );
  assert.ok(openX2, "X2 has an Open button");
  click(window, openX2);
  await tick(window);
  assert.deepEqual(crumbsOf(root), [
    "hier_top",
    "U1 \u{00b7} sub_mid",
    "X2 \u{00b7} sub_leaf_wide",
  ]);
  assert.equal(
    sr(root).querySelector(".bar > .meta > .badge").textContent,
    "sub_leaf_wide \u{00b7} sky130A",
  );
  // Check grandchild's own size (4/0.5 µm for sub_leaf_wide) and parent net.
  click(
    window,
    activeSvg(root).querySelector('.part[data-part="M1"] .part-hit'),
  );
  await tick(window);
  assert.deepEqual(shown(root), ["part:M1"]);
  assert.equal(
    activePane(root)
      .querySelector('.entry[data-kind="part"][data-name="M1"] .size')
      .textContent.trim(),
    "4/0.5 µm",
  );
  // Escape clears selection inside grandchild and does NOT navigate up.
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "Escape" }));
  await tick(window);
  assert.deepEqual(shown(root), ["idle:"]);
  assert.equal(crumbsOf(root).length, 3, "Escape never goes up");

  // Port `vin` in X2 is tied to `mid` in sub_mid.
  click(window, activeSvg(root).querySelector('.wire[data-net="vin"]'));
  await tick(window);
  const wideVinBinding = activePane(root).querySelector(
    '.entry[data-kind="net"][data-name="vin"] .parent-net .binding',
  );
  assert.equal(wideVinBinding.textContent.trim(), "vin is mid in sub_mid");

  // 3. Go up one level with Backspace -> back to sub_mid with X2 selected.
  window.dispatchEvent(
    new window.KeyboardEvent("keydown", { key: "Backspace" }),
  );
  await tick(window);
  assert.deepEqual(crumbsOf(root), ["hier_top", "U1 \u{00b7} sub_mid"]);
  assert.deepEqual(shown(root), ["part:X2"]);

  // 4. Select X1 (`sub_leaf`) and descend with Enter.
  click(
    window,
    activeSvg(root).querySelector('.part[data-part="X1"] .part-hit'),
  );
  await tick(window);
  assert.deepEqual(shown(root), ["part:X1"]);
  // Pressing Enter while focus is on a button (like Fit) does not hijack it.
  const fitBtn = sr(root).querySelector(".bar .fit");
  fitBtn.dispatchEvent(
    new window.KeyboardEvent("keydown", {
      key: "Enter",
      bubbles: true,
      composed: true,
    }),
  );
  await tick(window);
  assert.deepEqual(
    crumbsOf(root),
    ["hier_top", "U1 \u{00b7} sub_mid"],
    "Enter on button stays at sub_mid",
  );
  // Pressing Enter with view focus descends into X1 (`sub_leaf`, 2/0.5 µm).
  root.focus();
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "Enter" }));
  await tick(window);
  assert.deepEqual(crumbsOf(root), [
    "hier_top",
    "U1 \u{00b7} sub_mid",
    "X1 \u{00b7} sub_leaf",
  ]);
  click(
    window,
    activeSvg(root).querySelector('.part[data-part="M1"] .part-hit'),
  );
  await tick(window);
  assert.equal(
    activePane(root)
      .querySelector('.entry[data-kind="part"][data-name="M1"] .size')
      .textContent.trim(),
    "2/0.5 µm",
  );
  assert.equal(
    sr(root).querySelectorAll("template.level-tpl").length,
    0,
    "all three distinct modules now instantiated once",
  );

  // 5. Jump straight to root via breadcrumb click -> selects U1.
  click(
    window,
    sr(root).querySelector('.bar > .crumbs button[data-depth="0"]'),
  );
  await tick(window);
  assert.deepEqual(crumbsOf(root), []);
  assert.deepEqual(shown(root), ["part:U1"]);
  assert.equal(
    sr(root).querySelector(".bar > .meta > .badge").textContent,
    "hier_top \u{00b7} sky130A",
  );
  window.close();
});

test("descending fits the child and ascending restores parent zoom, scroll, and selection", async () => {
  const { window, root } = await mounted(HIER);
  const zoom = layOut(window, root, 600, 300);
  const scroller = sr(root).querySelector(".scroller");

  // Zoom in and scroll at root before descending.
  click(window, sr(root).querySelector(".zoom-in"));
  click(window, sr(root).querySelector(".zoom-in"));
  assert.equal(zoom.state.fitted, false);
  scroller.scrollLeft = 42;
  scroller.scrollTop = 19;
  const savedScale = zoom.state.scale;
  const savedLeft = scroller.scrollLeft;
  const savedTop = scroller.scrollTop;
  assert.ok(savedLeft > 0 || savedTop > 0, "parent has non-zero scroll");

  // Descend into U2 (`sub_leaf`) -> child starts fitted.
  activeSvg(root)
    .querySelector('.part[data-part="U2"] .part-hit')
    .dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true }));
  await tick(window);
  assert.equal(zoom.state.fitted, true, "child drawing starts fitted");
  assert.equal(scroller.scrollLeft, 0);
  assert.equal(scroller.scrollTop, 0);

  // Zoom inside child too, then go back up with Backspace.
  click(window, sr(root).querySelector(".zoom-in"));
  assert.equal(zoom.state.fitted, false);
  window.dispatchEvent(
    new window.KeyboardEvent("keydown", { key: "Backspace" }),
  );
  await tick(window);
  assert.equal(zoom.state.fitted, false, "parent zoom restored");
  close(zoom.state.scale, savedScale, "parent scale restored");
  close(scroller.scrollLeft, savedLeft, "parent scrollLeft restored");
  close(scroller.scrollTop, savedTop, "parent scrollTop restored");
  assert.deepEqual(
    shown(root),
    ["part:U2"],
    "instance descended from selected",
  );
  window.close();
});

test("shared child module updates port parent-net bindings per instance path", async () => {
  const { window, root } = await mounted(CHAIN);
  layOut(window, root, 600, 300);
  assert.equal(sr(root).querySelectorAll("template.level-tpl").length, 1);

  // Visit stage via X1: vout is `mid` in chain.
  activeSvg(root)
    .querySelector('.part[data-part="X1"] .part-hit')
    .dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true }));
  await tick(window);
  click(window, activeSvg(root).querySelector('.wire[data-net="vout"]'));
  await tick(window);
  assert.equal(
    activePane(root)
      .querySelector(
        '.entry[data-kind="net"][data-name="vout"] .parent-net .binding',
      )
      .textContent.trim(),
    "vout is mid in chain",
  );

  // Go up, then visit the SAME stage module via X2: vin is `mid` in chain.
  window.dispatchEvent(
    new window.KeyboardEvent("keydown", { key: "Backspace" }),
  );
  await tick(window);
  assert.deepEqual(shown(root), ["part:X1"]);
  activeSvg(root)
    .querySelector('.part[data-part="X2"] .part-hit')
    .dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true }));
  await tick(window);
  assert.equal(
    sr(root).querySelectorAll(".scroller > .content").length,
    2,
    "shared module DOM reused, not duplicated",
  );
  click(window, activeSvg(root).querySelector('.wire[data-net="vin"]'));
  await tick(window);
  assert.equal(
    activePane(root)
      .querySelector(
        '.entry[data-kind="net"][data-name="vin"] .parent-net .binding',
      )
      .textContent.trim(),
    "vin is mid in chain",
  );
  window.close();
});

test("script child and unsupplied child are not descendable", async () => {
  // Script child (`US` in hier_top): shows reason, no Open button, dblclick/Enter do nothing.
  {
    const { window, root } = await mounted(HIER);
    click(
      window,
      activeSvg(root).querySelector('.part[data-part="US"] .part-hit'),
    );
    await tick(window);
    assert.deepEqual(shown(root), ["part:US"]);
    const entry = activePane(root).querySelector(
      '.entry[data-kind="part"][data-name="US"]',
    );
    assert.equal(entry.querySelector("button.open-btn"), null);
    assert.ok(entry.textContent.includes("script_stub.schi.star"));
    activeSvg(root)
      .querySelector('.part[data-part="US"] .part-hit')
      .dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true }));
    root.focus();
    window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "Enter" }));
    await tick(window);
    assert.deepEqual(crumbsOf(root), []);
    assert.deepEqual(shown(root), ["part:US"]);
    window.close();
  }
  // Unsupplied hierarchy (`hier_top` built with no --child/--module): behaves as leaf.
  {
    const { window, root } = await mounted(HIER_UNSUPPLIED);
    assert.equal(sr(root).querySelector(".bar > .crumbs"), null);
    assert.equal(sr(root).querySelector("template.level-tpl"), null);
    assert.equal(sr(root).querySelector("button.open-btn"), null);
    click(
      window,
      activeSvg(root).querySelector('.part[data-part="U1"] .part-hit'),
    );
    await tick(window);
    assert.deepEqual(shown(root), ["part:U1"]);
    activeSvg(root)
      .querySelector('.part[data-part="U1"] .part-hit')
      .dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true }));
    root.focus();
    window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "Enter" }));
    await tick(window);
    assert.deepEqual(shown(root), ["part:U1"]);
    window.close();
  }
});

test("cross-probing switches probe group at child levels", async () => {
  const { window, root } = await mounted(HIER);
  const topGroup = "//ledare/tests/schematic_view_test:hier_top@sky130A";
  const midGroup = "//ledare/tests/schematic_view_test:sub_mid@sky130A";
  const wideGroup = "//ledare/tests/schematic_view_test:sub_leaf_wide@sky130A";
  const told = [];
  window.addEventListener("ledare:select", (event) =>
    told.push({ ...event.detail }),
  );
  const tell = (detail) =>
    window.dispatchEvent(new window.CustomEvent("ledare:select", { detail }));

  // At root: announces and follows topGroup; ignores midGroup.
  click(
    window,
    activeSvg(root).querySelector('.part[data-part="U1"] .part-hit'),
  );
  await tick(window);
  assert.deepEqual(told.at(-1), {
    kind: "part",
    name: "U1",
    source: root.id,
    group: topGroup,
  });
  tell({ kind: "part", name: "X2", source: "other", group: midGroup });
  await tick(window);
  assert.deepEqual(shown(root), ["part:U1"], "root ignores child probe group");

  // Descend into U1 (`sub_mid`): switches to midGroup; ignores topGroup.
  root.focus();
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "Enter" }));
  await tick(window);
  tell({ kind: "part", name: "U2", source: "other", group: topGroup });
  await tick(window);
  assert.deepEqual(shown(root), ["idle:"], "child ignores parent probe group");
  tell({ kind: "part", name: "X2", source: "other", group: midGroup });
  await tick(window);
  assert.deepEqual(
    shown(root),
    ["part:X2"],
    "child follows its own probe group",
  );
  click(window, activeSvg(root).querySelector('.wire[data-net="mid"]'));
  await tick(window);
  assert.deepEqual(told.at(-1), {
    kind: "net",
    name: "mid",
    source: root.id,
    group: midGroup,
  });

  // Descend into X2 (`sub_leaf_wide`): switches to wideGroup, and tells
  // midGroup that `mid` is selected no more, so that no view that follows
  // this one keeps showing it.
  activeSvg(root)
    .querySelector('.part[data-part="X2"] .part-hit')
    .dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true }));
  await tick(window);
  assert.deepEqual(told.at(-1), {
    kind: null,
    name: null,
    source: root.id,
    group: midGroup,
  });
  click(
    window,
    activeSvg(root).querySelector('.part[data-part="M1"] .part-hit'),
  );
  await tick(window);
  assert.deepEqual(told.at(-1), {
    kind: "part",
    name: "M1",
    source: root.id,
    group: wideGroup,
  });

  // Back to root: clears M1 in wideGroup, then announces U1 in topGroup.
  click(
    window,
    sr(root).querySelector('.bar > .crumbs button[data-depth="0"]'),
  );
  await tick(window);
  assert.deepEqual(told.at(-2), {
    kind: null,
    name: null,
    source: root.id,
    group: wideGroup,
  });
  assert.deepEqual(told.at(-1), {
    kind: "part",
    name: "U1",
    source: root.id,
    group: topGroup,
  });
  window.close();
});

test("a breadcrumb that takes the frame's height leaves the parent's zoom and scroll as they were", async () => {
  const { window, root } = await mounted(HIER);
  // A frame whose height sets the drawing's fit, so that a shorter frame
  // is another fit.
  const zoom = layOut(window, root, 1200, 200);
  const scroller = sr(root).querySelector(".scroller");
  const fit = zoom.state.fitScale;
  // A narrow view's breadcrumb wraps: each crumb takes a line of the
  // frame's height, as a browser lays out the bar above the frame.
  Object.defineProperty(scroller, "clientHeight", {
    configurable: true,
    get: () => scroller._frame.height - 24 * crumbsOf(root).length,
  });
  click(window, sr(root).querySelector(".zoom-in"));
  click(window, sr(root).querySelector(".zoom-in"));
  scroller.scrollLeft = 42;
  scroller.scrollTop = 19;
  const saved = [zoom.state.scale, scroller.scrollLeft, scroller.scrollTop];
  assert.ok(!zoom.state.fitted && (saved[1] > 0 || saved[2] > 0));

  for (const name of ["U1", "X2"]) {
    activeSvg(root)
      .querySelector(`.part[data-part="${name}"] .part-hit`)
      .dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true }));
    await tick(window);
  }
  assert.equal(crumbsOf(root).length, 3);
  assert.equal(scroller.clientHeight, 200 - 72);
  assert.ok(zoom.state.fitScale < fit, "the shorter frame's fit is smaller");
  // In sub_mid's frame, two crumbs high, the child is zoomed and scrolled.
  click(window, sr(root).querySelector(".zoom-in"));
  click(
    window,
    sr(root).querySelector('.bar > .crumbs button[data-depth="0"]'),
  );
  await tick(window);
  assert.deepEqual(crumbsOf(root), []);
  close(zoom.state.scale, saved[0], "the root's scale");
  close(scroller.scrollLeft, saved[1], "the root's scrollLeft");
  close(scroller.scrollTop, saved[2], "the root's scrollTop");
  window.close();
});

test("Backspace goes up from the view or an unfocused page, never from a page's own control", async () => {
  const { window, root } = await mounted(HIER);
  layOut(window, root, 600, 300);
  const descend = async () => {
    activeSvg(root)
      .querySelector('.part[data-part="U1"] .part-hit')
      .dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true }));
    await tick(window);
    assert.equal(crumbsOf(root).length, 2);
  };
  const backspace = (target) => {
    const event = new window.KeyboardEvent("keydown", {
      key: "Backspace",
      bubbles: true,
      composed: true,
      cancelable: true,
    });
    target.dispatchEvent(event);
    return event.defaultPrevented;
  };

  // The page's one view gets every other key from wherever the focus is,
  // but a page's button keeps its Backspace.
  await descend();
  const button = window.document.createElement("button");
  window.document.body.append(button);
  button.focus();
  assert.equal(backspace(button), false, "the page's button's key");
  await tick(window);
  assert.equal(crumbsOf(root).length, 2, "the view stays where it is");

  // Nor does Enter open the selected instance from a page's own control,
  // as a disclosure's summary, which the key is for.
  const summary = window.document
    .createElement("details")
    .appendChild(window.document.createElement("summary"));
  window.document.body.append(summary.parentElement);
  click(
    window,
    activeSvg(root).querySelector('.part[data-part="X1"] .part-hit'),
  );
  await tick(window);
  assert.deepEqual(shown(root), ["part:X1"]);
  const enter = new window.KeyboardEvent("keydown", {
    key: "Enter",
    bubbles: true,
    composed: true,
    cancelable: true,
  });
  summary.dispatchEvent(enter);
  await tick(window);
  assert.equal(enter.defaultPrevented, false, "the page's summary's key");
  assert.equal(crumbsOf(root).length, 2, "the view stays where it is");
  summary.parentElement.remove();

  // With nothing focused the key's target is the body: the view's.
  button.remove();
  assert.equal(backspace(window.document.body), true);
  await tick(window);
  assert.deepEqual(crumbsOf(root), []);

  // On a control of the view's own, as the breadcrumb: the view's.
  await descend();
  const crumb = sr(root).querySelector(".bar > .crumbs button.current");
  assert.equal(backspace(crumb), true);
  await tick(window);
  assert.deepEqual(crumbsOf(root), []);
  window.close();
});

test("a part named as a property that every object has is no child to open", async () => {
  // No hierarchy supplied, and U1 renamed `constructor` throughout: the
  // panel finds no child of that name, where an object's inherited
  // property would be one.
  const renamed = HIER_UNSUPPLIED.replaceAll("U1", "constructor");
  assert.notEqual(renamed, HIER_UNSUPPLIED);
  const { window, root } = await mounted(renamed);
  const hit = activeSvg(root).querySelector(
    '.part[data-part="constructor"] .part-hit',
  );
  assert.ok(hit);
  const panel = window.Alpine.$data(panes(root)[0]);
  assert.equal(panel.childOf("constructor"), null);
  assert.equal(panel.open("constructor"), false);
  click(window, hit);
  hit.dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true }));
  await tick(window);
  assert.deepEqual(shown(root), ["part:constructor"]);
  assert.equal(sr(root).querySelector(".bar > .crumbs"), null);
  window.close();
});

test("without Alpine a hierarchical fragment keeps root zoom and hides navigation", async () => {
  const dom = page(HIER);
  const { window } = dom;
  await tick(window);
  const root = rootOf(window);
  assert.ok(sr(root).querySelector("svg.schematic"));
  assert.ok(sr(root).querySelector("template.panes"));
  assert.equal(sr(root).querySelectorAll("template.level-tpl").length, 3);
  assert.equal(sr(root).querySelector(".bar > .crumbs").hidden, true);
  assert.ok(root._schematicView.zoom, "root zoom still works without Alpine");
  window.close();
});

test("a host's annotations mark the level shown, and each level keeps its own", async () => {
  // A view with a panel has no layer for the annotations' tags, with a
  // hierarchy or without: `mark` marks what an annotation stands at, on
  // the level shown.
  const { window, root } = await mounted(HIER);
  layOut(window, root, 600, 300);
  const view = root._schematicView;
  const rootContent = sr(root).querySelector(".scroller > .content");
  const rootSvg = rootContent.querySelector("svg.schematic");
  const noted = (svg, selector) =>
    svg.querySelector(selector).classList.contains("is-note");

  view.annotate([
    { part: "U1", text: "stage 1", mark: true },
    { net: "vin", text: "input", mark: true },
  ]);
  assert.ok(noted(rootSvg, '.part[data-part="U1"]'));
  assert.ok(noted(rootSvg, '.wire[data-net="vin"]'));

  // Descend into U1 (`sub_mid`, which has a net `vin` too): the child's
  // drawing is marked by no annotation of the root's.
  rootSvg
    .querySelector('.part[data-part="U1"] .part-hit')
    .dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true }));
  await tick(window);
  assert.equal(rootContent.hidden, true);
  const childSvg = activeSvg(root);
  assert.notEqual(childSvg, rootSvg);
  assert.ok(childSvg.querySelector('.wire[data-net="vin"]'));
  assert.equal(childSvg.querySelectorAll(".is-note").length, 0);

  // Annotations given while descended are the child's, and leave the
  // root's as they were.
  view.annotate([{ net: "vin", text: "its input", mark: true }]);
  assert.ok(noted(childSvg, '.wire[data-net="vin"]'));
  assert.ok(noted(rootSvg, '.part[data-part="U1"]'));
  window.dispatchEvent(
    new window.KeyboardEvent("keydown", { key: "Backspace" }),
  );
  await tick(window);
  assert.equal(rootContent.hidden, false);
  assert.ok(noted(rootSvg, '.part[data-part="U1"]'));
  assert.ok(noted(rootSvg, '.wire[data-net="vin"]'));
  // Those of the root replace the root's alone.
  view.annotate([{ part: "U2", text: "updated", mark: true }]);
  assert.ok(!noted(rootSvg, '.part[data-part="U1"]'));
  assert.ok(noted(rootSvg, '.part[data-part="U2"]'));
  assert.ok(noted(childSvg, '.wire[data-net="vin"]'));
  window.close();
});

// The breadcrumb in a view's frame, as its buttons say it; none where it
// is hidden.
function frameCrumbs(root) {
  const nav = sr(root).querySelector(".frame > .crumbs");
  if (!nav || nav.hidden) return [];
  return [...nav.querySelectorAll("button.crumb")].map((b) => b.textContent);
}

// The level's drawing shown in a view.
function levelSvg(root) {
  return sr(root)
    .querySelector(".scroller > .content:not([hidden])")
    .querySelector("svg.schematic");
}

function levelPart(root, name) {
  return levelSvg(root).querySelector(`.part[data-part="${name}"]`);
}

const MID = "//ledare/tests/schematic_view_test:sub_mid@sky130A";

test("views of a scene alone open the levels that their host holds once, and go up", () => {
  const dom = page("");
  const { window } = dom;
  const host = insert(window, LEVELS);
  const templates = () =>
    host.querySelectorAll(":scope > template.level-tpl").length;
  assert.equal(templates(), 4);
  const slots = [1, 2, 3].map(() =>
    window.document.body.appendChild(window.document.createElement("div")),
  );
  const { place } = host.ledareSchematicViews;
  const one = place("scene-h", "copy-one", slots[0]);
  const two = place("scene-h", "copy-two", slots[1]);
  const block = place("scene-l", "copy-block", slots[2]);
  const levels = [];
  one.onLevel = (change) => levels.push(JSON.parse(JSON.stringify(change)));
  const frame = sr(one.root).querySelector(".frame");
  const ownAspect = frame.style.aspectRatio;
  assert.ok(ownAspect);
  // At its root a view shows its own drawing alone, its breadcrumb hidden.
  assert.deepEqual(frameCrumbs(one.root), []);
  assert.equal(sr(one.root).querySelectorAll(".scroller > .content").length, 1);
  assert.deepEqual([...one.path()], []);

  // A double-click on a block opens it: its level's drawing imported from
  // the host's template, which stays for the other views.
  levelPart(one.root, "U1").dispatchEvent(
    new window.MouseEvent("dblclick", { bubbles: true }),
  );
  assert.equal(templates(), 4);
  assert.equal(sr(one.root).querySelectorAll(".scroller > .content").length, 2);
  assert.equal(sr(two.root).querySelectorAll(".scroller > .content").length, 1);
  assert.deepEqual(frameCrumbs(one.root), ["hier_top", "U1 \u{00b7} sub_mid"]);
  assert.deepEqual([...one.path()], ["U1"]);
  // Each crumb whole on hover and its length, by which a long path's names
  // keep a least width (schematic_view.css).
  const buttons = [
    ...sr(one.root).querySelectorAll(".frame > .crumbs > button.crumb"),
  ];
  assert.deepEqual(
    buttons.map((b) => [b.title, b.style.getPropertyValue("--crumb-chars")]),
    [
      ["hier_top", "8"],
      ["U1 \u{00b7} sub_mid", "12"],
    ],
  );
  assert.deepEqual(levels, [{ path: ["U1"], title: "sub_mid" }]);
  assert.ok(levelPart(one.root, "X1"), "sub_mid's drawing is shown");
  assert.deepEqual([...one.data.parts].sort(), ["X1", "X2"]);
  // The frame keeps its whole width and its proportion, the tallest of
  // every level's, at every level.
  assert.equal(frame.style.aspectRatio, ownAspect);
  assert.equal(frame.style.width, "100%");
  const ratios = [...host.querySelectorAll(":scope > template.level-tpl")].map(
    (tpl) => {
      const [, , w, h] = tpl.content
        .querySelector("svg.schematic")
        .getAttribute("viewBox")
        .split(/[\s,]+/)
        .map(Number);
      return h / w;
    },
  );
  const [fw, fh] = ownAspect.split("/").map(Number);
  assert.ok(
    Math.abs(fh / fw - Math.max(...ratios)) < 1e-3,
    `${ownAspect} is the tallest of ${ratios}`,
  );

  // What is selected there is named in its names and told in its group.
  const seen = told(window);
  click(window, levelPart(one.root, "X1"));
  assert.ok(levelPart(one.root, "X1").classList.contains("is-sel"));
  assert.deepEqual(seen.at(-1), {
    kind: "part",
    name: "X1",
    source: "copy-one",
    group: MID,
  });
  // A host's annotations stand on the level shown, at its own anchors.
  one.annotate([{ net: "mid", text: "here" }]);
  const notesOf = (root) =>
    [...sr(root).querySelectorAll(".scroller > .content")].map(
      (c) => c.querySelector("svg.notes").children.length,
    );
  assert.deepEqual(notesOf(one.root), [0, 1]);

  // Enter opens the block that is selected, once the view has the focus.
  one.root.focus();
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "Enter" }));
  assert.deepEqual([...one.path()], ["U1", "X1"]);
  assert.deepEqual(frameCrumbs(one.root), [
    "hier_top",
    "U1 \u{00b7} sub_mid",
    "X1 \u{00b7} sub_leaf",
  ]);
  // Leaving sub_mid let its selection go, in its group.
  assert.deepEqual(seen.at(-1), {
    kind: null,
    name: null,
    source: "copy-one",
    group: MID,
  });

  // Backspace goes up, the block that was open selected again.
  window.dispatchEvent(
    new window.KeyboardEvent("keydown", { key: "Backspace" }),
  );
  assert.deepEqual([...one.path()], ["U1"]);
  assert.ok(levelPart(one.root, "X1").classList.contains("is-sel"));
  // Another view's selection is followed in the level's group alone.
  window.dispatchEvent(
    new window.CustomEvent("ledare:select", {
      detail: { kind: "part", name: "X2", source: "elsewhere", group: MID },
    }),
  );
  assert.ok(levelPart(one.root, "X2").classList.contains("is-sel"));

  // The breadcrumb's first button goes to the root, its names back, its
  // frame as it was.
  click(window, sr(one.root).querySelector(".frame > .crumbs > button.crumb"));
  assert.deepEqual([...one.path()], []);
  assert.deepEqual(frameCrumbs(one.root), []);
  assert.equal(frame.style.aspectRatio, ownAspect);
  assert.ok(levelPart(one.root, "U1").classList.contains("is-sel"));
  assert.ok(one.data.parts.includes("U1"));
  assert.deepEqual(levels.at(-1), { path: [], title: "hier_top" });

  // A host shows again the level that a view showed: as far as it opens.
  assert.equal(two.openPath(["U1", "X2", "nothing"]), 2);
  assert.deepEqual(frameCrumbs(two.root), [
    "hier_top",
    "U1 \u{00b7} sub_mid",
    "X2 \u{00b7} sub_leaf_wide",
  ]);
  // A block of no drawing opens nothing.
  assert.equal(one.open("US"), false);

  // A view whose drawing is the host's level: imported when placed, its
  // parts opening the levels below it.
  assert.ok(levelPart(block.root, "U1"));
  assert.equal(block.data.title, "hier_top");
  assert.ok(block.open("U2"));
  assert.deepEqual(frameCrumbs(block.root), [
    "hier_top",
    "U2 \u{00b7} sub_leaf",
  ]);
  assert.ok(levelPart(block.root, "M1"));
  window.close();
});

test("zero-size resize observations preserve zoom and pan even when browsers zero scroll offsets on hide", async () => {
  const { window, root } = await mounted();
  const scroller = sr(root).querySelector(".frame > .scroller");
  let visibleWidth = 700;
  let visibleHeight = 420;
  let scrollLeft = 0;
  let scrollTop = 0;
  Object.defineProperty(root, "clientWidth", {
    get: () => visibleWidth,
    configurable: true,
  });
  Object.defineProperty(scroller, "clientWidth", {
    get: () => visibleWidth,
    configurable: true,
  });
  Object.defineProperty(scroller, "clientHeight", {
    get: () => visibleHeight,
    configurable: true,
  });
  // Mimic Chromium: `scrollLeft`/`scrollTop` read as 0 and lose their values
  // as soon as an ancestor becomes `display: none`, before ResizeObserver runs.
  Object.defineProperty(scroller, "scrollLeft", {
    get: () => (visibleWidth > 0 ? scrollLeft : 0),
    set: (v) => {
      scrollLeft = visibleWidth > 0 ? Number(v) : 0;
    },
    configurable: true,
  });
  Object.defineProperty(scroller, "scrollTop", {
    get: () => (visibleHeight > 0 ? scrollTop : 0),
    set: (v) => {
      scrollTop = visibleHeight > 0 ? Number(v) : 0;
    },
    configurable: true,
  });
  const zoom = root._schematicView.zoom;
  zoom.resize();
  assert.equal(zoom.state.fitted, true);
  assert.ok(zoom.zoom(3, 350, 210));
  scroller.scrollLeft = 200;
  scroller.scrollTop = 220;
  scroller.dispatchEvent(new window.Event("scroll"));
  const savedScale = zoom.state.scale;
  assert.equal(zoom.state.fitted, false);

  // Hiding the view zeroes both dimensions and browser scroll offsets BEFORE
  // `resize()` is delivered.
  visibleWidth = 0;
  visibleHeight = 0;
  scrollLeft = 0;
  scrollTop = 0;
  zoom.resize();
  // Repeated 0x0 observations while still hidden must not clobber the camera.
  zoom.resize();

  // Showing the panel again at the same size restores exact scale and scroll.
  visibleWidth = 700;
  visibleHeight = 420;
  zoom.resize();
  assert.equal(zoom.state.fitted, false);
  assert.equal(zoom.state.scale, savedScale);
  assert.equal(scroller.scrollLeft, 200);
  assert.equal(scroller.scrollTop, 220);

  // Hiding again and showing at a wider size preserves the zoom ratio and
  // drawing centre rather than resetting to Fit or (0, 0).
  const ratio = zoom.state.scale / zoom.state.fitScale;
  const centreBefore = zoom.worldAt(350, 210);
  visibleWidth = 0;
  visibleHeight = 0;
  scrollLeft = 0;
  scrollTop = 0;
  zoom.resize();
  visibleWidth = 900;
  visibleHeight = 540;
  zoom.resize();
  assert.equal(zoom.state.fitted, false);
  assert.ok(Math.abs(zoom.state.scale / zoom.state.fitScale - ratio) < 1e-6);
  const centreAfter = zoom.worldAt(450, 270);
  assert.ok(Math.abs(centreAfter[0] - centreBefore[0]) < 1e-3);
  assert.ok(Math.abs(centreAfter[1] - centreBefore[1]) < 1e-3);

  // Calling `capture()` without a subsequent zero-size `resize()` (e.g., a
  // same-frame tab switch away and back) must not leave a stale camera that
  // overrides a later pan on the next visible resize or hide/show cycle.
  scroller.scrollLeft = 200;
  scroller.scrollTop = 220;
  zoom.capture();
  scroller.scrollLeft = 540;
  scroller.scrollTop = 350;
  scroller.dispatchEvent(new window.Event("scroll"));
  visibleWidth = 900;
  visibleHeight = 540;
  zoom.resize();
  assert.ok(Math.abs(scroller.scrollLeft - 540) < 1e-6);
  assert.ok(Math.abs(scroller.scrollTop - 350) < 1e-6);
  visibleWidth = 0;
  visibleHeight = 0;
  scrollLeft = 0;
  scrollTop = 0;
  zoom.resize();
  visibleWidth = 900;
  visibleHeight = 540;
  zoom.resize();
  assert.ok(Math.abs(scroller.scrollLeft - 540) < 1e-6);
  assert.ok(Math.abs(scroller.scrollTop - 350) < 1e-6);
  window.close();
});

test("below the root, a level and its annotations are fitted under the breadcrumb's row", async () => {
  const { insetBox, notesExtent } = await import("./js/zoom.mjs");
  // The arithmetic: a 200 x 100 drawing in a 400 x 300 frame whose top 40
  // pixels are kept: fitted at 2 px a unit, its top at 40 + (260 - 200) / 2.
  const box = insetBox([0, 0, 200, 100], null, 400, 300, 40);
  const scale = 400 / box[2];
  assert.equal(scale, 2);
  assert.equal(300 / box[3], 2, "the frame's own proportion");
  assert.equal((0 - box[1]) * scale, 70);
  // Nothing kept: the drawing's own box.
  assert.deepEqual(insetBox([1, 2, 3, 4], null, 400, 300, 0), [1, 2, 3, 4]);
  // A tag past the drawing's top is fitted too.
  const wider = insetBox([0, 0, 200, 100], [-20, -30, 50, 20], 400, 300, 40);
  const s2 = 400 / wider[2];
  assert.ok((-30 - wider[1]) * s2 >= 40 - 1e-9, "the tag below the row");
  assert.ok(
    (-20 - wider[0]) * s2 >= -1e-9 && (200 - wider[0]) * s2 <= 400 + 1e-9,
  );

  // A placed copy, its frame and its breadcrumb laid out by hand.
  const dom = page("");
  const { window } = dom;
  const host = insert(window, LEVELS);
  const slot = window.document.body.appendChild(
    window.document.createElement("div"),
  );
  const view = host.ledareSchematicViews.place("scene-h", "copy-fit", slot);
  const crumbs = sr(view.root).querySelector(".frame > .crumbs");
  Object.defineProperty(crumbs, "offsetTop", { get: () => 6 });
  Object.defineProperty(crumbs, "offsetHeight", { get: () => 24 });
  layOut(window, view.root, 600, 400);
  const rootSvg = levelSvg(view.root);
  const own = rootSvg.getAttribute("viewBox");
  // At the root, where no breadcrumb shows, the drawing's own view box.
  assert.equal(rootSvg.getAttribute("viewBox"), own);
  assert.ok(view.open("U1"));
  const svg = levelSvg(view.root);
  const content = svg.parentElement;
  const framed = svg.getAttribute("viewBox").split(" ").map(Number);
  // The level's layers share the framed view box, of the frame's
  // proportion, its drawing below the row of 6 + 24 + 6 pixels.
  for (const layer of content.querySelectorAll(":scope > svg"))
    assert.equal(layer.getAttribute("viewBox"), framed.join(" "));
  // Within the view box's three decimals.
  assert.ok(Math.abs(framed[2] / framed[3] - 600 / 400) < 1e-3);
  const s = 600 / framed[2];
  const drawn = svg._ownBox.split(" ").map(Number);
  assert.ok((drawn[1] - framed[1]) * s >= 36 - 0.05, "below the row");
  // Annotations past its top are fitted under the row as well.
  view.annotate([{ point: [drawn[0], drawn[1] - 40], text: "a tag above" }]);
  const after = svg.getAttribute("viewBox").split(" ").map(Number);
  const tag = notesExtent(content.querySelector(":scope > svg.notes"));
  assert.ok(tag[1] < drawn[1], "the tag stands above the drawing");
  assert.ok((tag[1] - after[1]) * (600 / after[2]) >= 36 - 0.05);
  // Back at the root: its own view box, untouched.
  view.goTo(0);
  assert.equal(levelSvg(view.root).getAttribute("viewBox"), own);
  window.close();
});

test("Ports tab retains Intents as default, collapses groups, highlights all members, and shows child port groups", async () => {
  // 1. Grouped schematic: Intents is active by default, Ports shows collapsible groups.
  {
    const { window, root } = await mounted(GROUPED);
    const intentsTab = sr(root).querySelector(
      '.sidebar .tab[data-tab="intents"]',
    );
    const portsTab = sr(root).querySelector('.sidebar .tab[data-tab="ports"]');
    assert.equal(intentsTab.getAttribute("aria-selected"), "true");
    assert.equal(portsTab.getAttribute("aria-selected"), "false");
    const intentsPanel = sr(root).querySelector(
      ".sidebar > .panel.intents-panel",
    );
    const portsPanel = sr(root).querySelector(".sidebar > .panel.ports-panel");
    assert.notEqual(intentsPanel.style.display, "none");
    assert.equal(portsPanel.style.display, "none");

    // Record flag transforms/boxes before hovering/selecting the group.
    const svg = sr(root).querySelector("svg.schematic");
    const flagMarkupBefore = [...svg.querySelectorAll(".flag[data-net]")].map(
      (el) => el.getAttribute("transform") || el.innerHTML,
    );

    click(window, portsTab);
    await tick(window);
    assert.equal(portsTab.getAttribute("aria-selected"), "true");
    assert.equal(intentsPanel.style.display, "none");
    assert.notEqual(portsPanel.style.display, "none");

    // Declaration order: group `inputs` (a, b), then ungrouped y, vdd, vss.
    const portOrder = [
      ...portsPanel.querySelectorAll(".port-btn[data-net]"),
    ].map((el) => el.dataset.net);
    assert.deepEqual(portOrder, ["a", "b", "y", "vdd", "vss"]);

    // Hovering the port group highlights all member nets and shows the group inspector.
    const groupBtn = portsPanel.querySelector(
      '.port-group-btn[data-port-group="inputs"]',
    );
    groupBtn.dispatchEvent(new window.MouseEvent("mouseenter"));
    await tick(window);
    assert.deepEqual(shown(root), ["port-group:inputs"]);
    const netMarked = (net) => [
      ...svg.querySelectorAll(
        `.wire[data-net="${net}"], .flag[data-net="${net}"], .pin-target[data-net="${net}"]`,
      ),
    ];
    for (const net of ["a", "b"]) {
      const els = netMarked(net);
      assert.ok(
        els.length > 0 && els.every((el) => el.classList.contains("is-hover")),
      );
    }
    assert.ok(netMarked("y").every((el) => !el.classList.contains("is-hover")));
    groupBtn.dispatchEvent(new window.MouseEvent("mouseleave"));
    await tick(window);

    // Pinning the port group selects all members without moving flags.
    click(window, groupBtn);
    await tick(window);
    assert.equal(groupBtn.getAttribute("aria-pressed"), "true");
    assert.deepEqual(shown(root), ["port-group:inputs"]);
    for (const net of ["a", "b"]) {
      const els = netMarked(net);
      assert.ok(
        els.length > 0 && els.every((el) => el.classList.contains("is-sel")),
      );
    }
    const flagMarkupAfter = [...svg.querySelectorAll(".flag[data-net]")].map(
      (el) => el.getAttribute("transform") || el.innerHTML,
    );
    assert.deepEqual(flagMarkupAfter, flagMarkupBefore);

    // Collapsing and expanding the group hides/shows its member list.
    const toggleBtn = portsPanel.querySelector(
      '.port-group-toggle[data-toggle-group="inputs"]',
    );
    const membersList = portsPanel.querySelector(
      '.port-group-members[data-group-members="inputs"]',
    );
    assert.equal(toggleBtn.getAttribute("aria-expanded"), "true");
    assert.notEqual(membersList.style.display, "none");
    click(window, toggleBtn);
    await tick(window);
    assert.equal(toggleBtn.getAttribute("aria-expanded"), "false");
    assert.equal(membersList.style.display, "none");
    click(window, toggleBtn);
    await tick(window);
    assert.equal(toggleBtn.getAttribute("aria-expanded"), "true");
    assert.notEqual(membersList.style.display, "none");

    // Clicking a member selects its net, shows file:line and clickable group chip.
    const memberBtn = portsPanel.querySelector('.port-btn[data-net="a"]');
    click(window, memberBtn);
    await tick(window);
    assert.deepEqual(shown(root), ["net:a"]);
    const netEntry = sr(root).querySelector(
      '.entry[data-kind="net"][data-name="a"]',
    );
    assert.ok(netEntry.textContent.includes("grouped.schi:"));
    const groupJump = netEntry.querySelector(
      'button.jump[data-port-group="inputs"]',
    );
    assert.ok(groupJump);
    click(window, groupJump);
    await tick(window);
    assert.deepEqual(shown(root), ["port-group:inputs"]);
    window.close();
  }

  // 2. Ungrouped schematic (`latch`): Ports tab shows flat declaration order.
  {
    const { window, root } = await mounted(FRAGMENT);
    const intentsTab = sr(root).querySelector(
      '.sidebar .tab[data-tab="intents"]',
    );
    const portsTab = sr(root).querySelector('.sidebar .tab[data-tab="ports"]');
    assert.equal(intentsTab.getAttribute("aria-selected"), "true");
    click(window, portsTab);
    await tick(window);
    const portsPanel = sr(root).querySelector(".sidebar > .panel.ports-panel");
    assert.equal(portsPanel.querySelectorAll(".port-group").length, 0);
    const portOrder = [
      ...portsPanel.querySelectorAll(".port-btn[data-net]"),
    ].map((el) => el.dataset.net);
    assert.deepEqual(portOrder, [
      "inp",
      "inn",
      "outp",
      "outn",
      "vb",
      "clk",
      "clkb",
      "vdd",
      "vss",
    ]);
    window.close();
  }

  // 3. Hierarchical schematic (`hier_top`): undrawn script child `US` shows its port group.
  {
    const { window, root } = await mounted(HIER);
    const svg = activeSvg(root);
    click(window, svg.querySelector('.part[data-part="US"] .part-hit'));
    await tick(window);
    assert.deepEqual(shown(root), ["part:US"]);
    const usEntry = activePane(root).querySelector(
      '.entry[data-kind="part"][data-name="US"]',
    );
    const pgRow = usEntry.querySelector(
      '.part-port-group[data-child-port-group="io"]',
    );
    assert.ok(pgRow, "undrawn child US exposes its declared port group");
    assert.ok(pgRow.textContent.includes("io (2)"));
    const jumpN2 = pgRow.querySelector('button.jump[data-net="n2"]');
    assert.ok(jumpN2);
    click(window, jumpN2);
    await tick(window);
    assert.deepEqual(shown(root), ["net:n2"]);
    window.close();
  }
});
