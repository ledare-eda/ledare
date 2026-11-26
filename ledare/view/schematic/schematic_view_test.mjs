// Node tests of the schematic view's bundled script (`js/*.mjs`) with Alpine
// in jsdom, on the views that the build writes of the fixture
// ledare/tests/schematic_view_test: the panel mounts once whether Alpine
// starts before or after the fragment's script, and not at all without
// Alpine, where the drawing still zooms; pointing, selecting, pinning an
// intent, the inspector's links and following another view's selection;
// and the zoom's arithmetic, which a trackpad's feel rests on (a real
// pinch can't be scripted).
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
const read = (name) => fs.readFileSync(path.join(fixtures, name), "utf8");
const PAGE = read("latch_sky130A_schematic_view.html");
const FRAGMENT = read("latch_sky130A_schematic_view_fragment.html");
const SHORT = read("latch_short_sky130A_schematic_view_fragment.html");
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
  // Again, nothing.
  click(window, part(root, "M3").querySelector(".part-hit"));
  await tick(window);
  assert.deepEqual(shown(root), ["idle:"]);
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

  // Clearing `latch` leaves `short` pinned.
  click(window, part(latch, "M3").querySelector(".part-hit"));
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
  const content = scroller.querySelector(".content");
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
