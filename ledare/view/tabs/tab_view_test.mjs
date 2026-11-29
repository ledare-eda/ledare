// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Node tests of the tab view's bundled script (`js/main.mjs`) in jsdom,
// including composing real Ledare schematic, layout, and bench/spec fragments
// with Alpine, dynamic `innerHTML` & outer-Shadow-Root activation, repeated
// fragment cross-probing, WAI-ARIA tab-panel linkage, and camera preservation.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import process from "node:process";
import test from "node:test";
import { DOMMatrix, createCanvas } from "@napi-rs/canvas";
import { JSDOM, VirtualConsole } from "jsdom";

const TAB_VIEW_BIN = path.join(import.meta.dirname, "tab_view");
const PARAMETERS_FRAG = path.join(
  import.meta.dirname,
  "..",
  "..",
  "tests",
  "schematic_view_test",
  "latch_sky130A_parameters_view_fragment.html",
);
const SCHEMATIC_FRAG = path.join(
  import.meta.dirname,
  "..",
  "..",
  "tests",
  "schematic_view_test",
  "latch_sky130A_schematic_view_fragment.html",
);
const BENCH_FRAG = path.join(
  import.meta.dirname,
  "..",
  "..",
  "tests",
  "turned_passives_test",
  "turned_rc_drawn_sky130A_bench_view_fragment.html",
);
const LAYOUT_FRAG = path.join(
  import.meta.dirname,
  "..",
  "layout",
  "square_fragment.html",
);
const UNFINISHED_LAYOUT_FRAG = path.join(
  import.meta.dirname,
  "..",
  "..",
  "tests",
  "known_failure_test",
  "unfinished_gf180mcuD_view_fragment.html",
);
const SIGNOFF_FRAG = path.join(
  import.meta.dirname,
  "..",
  "..",
  "tests",
  "known_failure_test",
  "unfinished_gf180mcuD_signoff_view_fragment.html",
);
const ALPINE = fs.readFileSync(
  createRequire(import.meta.url).resolve("alpinejs/dist/cdn.min.js"),
  "utf8",
);

function renderCli(args) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "tab-view-test-"));
  const out = path.join(dir, "out.html");
  try {
    execFileSync(TAB_VIEW_BIN, [...args, `--output=${out}`], {
      env: { ...process.env, BUILD_WORKING_DIRECTORY: "" },
    });
    return fs.readFileSync(out, "utf8");
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

function attachJsdomCanvas(window) {
  window.DOMMatrix = DOMMatrix;
  window.devicePixelRatio = 1;
  const origCreate = window.document.createElement.bind(window.document);
  const patchCanvas = (el) => {
    const backing = createCanvas(300, 150);
    el._backing = backing;
    Object.defineProperty(el, "width", {
      get: () => backing.width,
      set: (v) => {
        backing.width = Math.max(1, Number(v) || 1);
      },
      configurable: true,
    });
    Object.defineProperty(el, "height", {
      get: () => backing.height,
      set: (v) => {
        backing.height = Math.max(1, Number(v) || 1);
      },
      configurable: true,
    });
    el.getContext = (type, opts) => {
      if (type !== "2d") return null;
      const ctx = backing.getContext("2d", opts);
      if (!ctx._wrappedCreatePattern) {
        const raw = ctx.createPattern.bind(ctx);
        ctx.createPattern = (img, rep) =>
          raw(img && img._backing ? img._backing : img, rep);
        ctx._wrappedCreatePattern = true;
      }
      return ctx;
    };
    return el;
  };
  window.document.createElement = (tag, options) => {
    const el = origCreate(tag, options);
    if (String(tag).toLowerCase() === "canvas") patchCanvas(el);
    return el;
  };
  const proto = window.HTMLCanvasElement && window.HTMLCanvasElement.prototype;
  if (proto) {
    proto.getContext = function getContext(type, opts) {
      if (!this._backing) patchCanvas(this);
      return this.getContext(type, opts);
    };
  }
}

function openPage(html) {
  return new JSDOM(html, {
    runScripts: "dangerously",
    pretendToBeVisual: true,
    beforeParse(window) {
      attachJsdomCanvas(window);
    },
  });
}

const tick = async (window) => {
  await new Promise((resolve) => window.setTimeout(resolve, 0));
  await new Promise((resolve) =>
    window.requestAnimationFrame(() => window.requestAnimationFrame(resolve)),
  );
};

function sr(host) {
  return host.shadowRoot || host;
}

function tabsOf(host) {
  return [...sr(host).querySelectorAll('.tab-bar > button.tab[role="tab"]')];
}

function panelsOf(host) {
  return [
    ...sr(host).querySelectorAll('.tab-stage > .tab-panel[role="tabpanel"]'),
  ];
}

function panesOf(host) {
  return [...host.querySelectorAll(':scope > .tab-pane[slot^="panel-"]')];
}

test("clicking tabs switches panels, links ARIA controls/labelledby, gives static panels a tab stop, and fires resize", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "tab-view-basic-"));
  const f1 = path.join(dir, "f1.html");
  const f2 = path.join(dir, "f2.html");
  const f3 = path.join(dir, "f3.html");
  fs.writeFileSync(f1, "<p>One</p>");
  fs.writeFileSync(f2, "<p>Two</p>");
  fs.writeFileSync(f3, "<p>Three</p>");
  let html;
  try {
    html = renderCli([
      `--tab=First=${f1}`,
      `--tab=Second=${f2}`,
      `--tab=Third=${f3}`,
      "--active=1",
    ]);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }

  const dom = openPage(html);
  const { window } = dom;
  const host = window.document.querySelector(".tab-view");
  assert.ok(host?._tabView, "tab view mounted");
  assert.equal(host._tabView.active, 1);

  const tabs = tabsOf(host);
  const panels = panelsOf(host);
  const panes = panesOf(host);
  assert.equal(tabs.length, 3);
  assert.equal(panels.length, 3);
  assert.equal(panes.length, 3);

  // Every tab and panel share the same shadow root and link via aria-controls
  // and aria-labelledby, and every panel has tabindex="0" for static content.
  for (let i = 0; i < 3; i++) {
    assert.equal(tabs[i].id, `tab-${i}`);
    assert.equal(tabs[i].getAttribute("aria-controls"), `panel-${i}`);
    assert.equal(panels[i].id, `panel-${i}`);
    assert.equal(panels[i].getAttribute("aria-labelledby"), `tab-${i}`);
    assert.equal(panels[i].getAttribute("tabindex"), "0");
    assert.equal(
      panels[i].querySelector("slot")?.getAttribute("name"),
      `panel-${i}`,
    );
    assert.equal(panes[i].getAttribute("slot"), `panel-${i}`);
  }

  assert.deepEqual(
    tabs.map((t) => t.getAttribute("aria-selected")),
    ["false", "true", "false"],
  );
  assert.deepEqual(
    tabs.map((t) => t.tabIndex),
    [-1, 0, -1],
  );
  assert.deepEqual(
    panels.map((p) => p.hidden),
    [true, false, true],
  );
  assert.deepEqual(
    panes.map((p) => p.hidden),
    [true, false, true],
  );

  let resizes = 0;
  window.addEventListener("resize", () => {
    resizes += 1;
  });

  // Clicking the already active tab does not dispatch a redundant resize.
  tabs[1].click();
  assert.equal(resizes, 0);

  // Clicking another tab switches panel and pane and notifies resize listeners.
  tabs[2].click();
  assert.equal(host._tabView.active, 2);
  assert.equal(resizes, 1);
  assert.deepEqual(
    tabs.map((t) => t.getAttribute("aria-selected")),
    ["false", "false", "true"],
  );
  assert.deepEqual(
    panels.map((p) => p.hidden),
    [true, true, false],
  );
  assert.deepEqual(
    panes.map((p) => p.hidden),
    [true, true, false],
  );
  dom.window.close();
});

test("keyboard navigation follows WAI-ARIA tabs pattern with wrap-around", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "tab-view-keys-"));
  const f1 = path.join(dir, "f1.html");
  const f2 = path.join(dir, "f2.html");
  const f3 = path.join(dir, "f3.html");
  fs.writeFileSync(f1, "<p>A</p>");
  fs.writeFileSync(f2, "<p>B</p>");
  fs.writeFileSync(f3, "<p>C</p>");
  let html;
  try {
    html = renderCli([
      `--tab=Alpha=${f1}`,
      `--tab=Beta=${f2}`,
      `--tab=Gamma=${f3}`,
    ]);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }

  const dom = openPage(html);
  const { window } = dom;
  const host = window.document.querySelector(".tab-view");
  const tabs = tabsOf(host);

  const press = (tab, key, extra = {}) => {
    const ev = new window.KeyboardEvent("keydown", {
      key,
      bubbles: true,
      cancelable: true,
      ...extra,
    });
    tab.dispatchEvent(ev);
    return ev;
  };

  // Modifier keys are ignored.
  const ignored = press(tabs[0], "ArrowRight", { ctrlKey: true });
  assert.equal(ignored.defaultPrevented, false);
  assert.equal(host._tabView.active, 0);

  // ArrowLeft wraps from 0 -> 2.
  const left = press(tabs[0], "ArrowLeft");
  assert.equal(left.defaultPrevented, true);
  assert.equal(host._tabView.active, 2);

  // ArrowRight wraps from 2 -> 0.
  press(tabs[2], "ArrowRight");
  assert.equal(host._tabView.active, 0);

  // End -> last, Home -> first.
  press(tabs[0], "End");
  assert.equal(host._tabView.active, 2);
  press(tabs[2], "Home");
  assert.equal(host._tabView.active, 0);

  // destroy detaches listeners and handle.
  host._tabView.destroy();
  assert.equal(host._tabView, undefined);
  tabs[1].click();
  assert.equal(panelsOf(host)[0].hidden, false);
  dom.window.close();
});

test("multiple tab views on one page stay independent with zero globals", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "tab-view-multi-"));
  const f1 = path.join(dir, "f1.html");
  const f2 = path.join(dir, "f2.html");
  fs.writeFileSync(f1, "<div>1</div>");
  fs.writeFileSync(f2, "<div>2</div>");
  let fragA;
  let fragB;
  try {
    fragA = renderCli([
      `--tab=A1=${f1}`,
      `--tab=A2=${f2}`,
      "--fragment",
      "--id=tv-a",
    ]);
    fragB = renderCli([
      `--tab=B1=${f1}`,
      `--tab=B2=${f2}`,
      "--fragment",
      "--id=tv-b",
    ]);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }

  const dom = openPage(
    `<!DOCTYPE html><html><body>${fragA}${fragB}</body></html>`,
  );
  const { window } = dom;
  const a = window.document.getElementById("tv-a");
  const b = window.document.getElementById("tv-b");
  assert.ok(a._tabView && b._tabView);

  tabsOf(a)[1].click();
  assert.equal(a._tabView.active, 1);
  assert.equal(b._tabView.active, 0);
  assert.equal(panelsOf(b)[0].hidden, false);
  assert.equal(panelsOf(b)[1].hidden, true);
  dom.window.close();
});

test("real schematic, layout, and bench fragments mount with Alpine, preserve zoom across tab round trips, and cross-probe repeated copies", async () => {
  const html = renderCli([
    `--tab=Schematic A=${SCHEMATIC_FRAG}`,
    `--tab=Schematic B=${SCHEMATIC_FRAG}`,
    `--tab=Layout=${LAYOUT_FRAG}`,
    `--tab=Bench=${BENCH_FRAG}`,
    "--title=Combined views",
  ]);
  const dom = openPage(html);
  const { window } = dom;
  await tick(window);

  const tabView = window.document.querySelector(".tab-view");
  const [schemA, schemB] = window.document.querySelectorAll(".schematic-view");
  const layout = window.document.querySelector(".layout-view");
  const bench = window.document.querySelector(".bench-view");
  assert.ok(tabView?._tabView, "tab view mounted");
  assert.ok(schemA?._schematicView, "first schematic fragment mounted");
  assert.ok(schemB?._schematicView, "second schematic fragment mounted");
  assert.ok(layout?._layoutView, "layout fragment mounted");
  assert.ok(bench?._benchView, "bench fragment mounted");
  assert.ok(window.Alpine, "Alpine supplied by standalone page");
  assert.equal(schemA.id, schemB.id, "repeated copies share the same id");

  // Zoom and pan Schematic A, switch away (where browsers immediately zero
  // both dimensions and scroll offsets on `display: none`), and return: both
  // zoom and pan stay intact even without an intervening `scroll` event.
  const scroller = sr(schemA).querySelector(".frame > .scroller");
  const pane0 = panesOf(tabView)[0];
  let backingLeft = 0;
  let backingTop = 0;
  Object.defineProperty(schemA, "clientWidth", {
    get: () => (pane0.hidden ? 0 : 700),
    configurable: true,
  });
  Object.defineProperty(scroller, "clientWidth", {
    get: () => (pane0.hidden ? 0 : 700),
    configurable: true,
  });
  Object.defineProperty(scroller, "clientHeight", {
    get: () => (pane0.hidden ? 0 : 420),
    configurable: true,
  });
  Object.defineProperty(scroller, "scrollLeft", {
    get: () => (pane0.hidden ? 0 : backingLeft),
    set: (v) => {
      backingLeft = pane0.hidden ? 0 : Number(v);
    },
    configurable: true,
  });
  Object.defineProperty(scroller, "scrollTop", {
    get: () => (pane0.hidden ? 0 : backingTop),
    set: (v) => {
      backingTop = pane0.hidden ? 0 : Number(v);
    },
    configurable: true,
  });
  schemA._schematicView.zoom.resize();
  assert.ok(schemA._schematicView.zoom.zoom(3, 350, 210));
  scroller.scrollLeft = 200;
  scroller.scrollTop = 220;
  const zoomedScale = schemA._schematicView.zoom.state.scale;

  tabsOf(tabView)[2].click();
  // Simulate Chromium clearing scroll offsets on `display: none` before RO.
  backingLeft = 0;
  backingTop = 0;
  schemA._schematicView.zoom.resize();
  await tick(window);
  assert.equal(panelsOf(tabView)[0].hidden, true);
  assert.equal(panelsOf(tabView)[2].hidden, false);

  tabsOf(tabView)[0].click();
  await tick(window);
  assert.equal(schemA._schematicView.zoom.state.fitted, false);
  assert.equal(schemA._schematicView.zoom.state.scale, zoomedScale);
  assert.ok(Math.abs(scroller.scrollLeft - 200) < 1e-6);
  assert.ok(Math.abs(scroller.scrollTop - 220) < 1e-6);

  // Same-frame tab round trip (`select(2)` then `select(0)` without a zero-size
  // ResizeObserver) must not leave a stale snapshot that overrides a later pan.
  tabView._tabView.select(2);
  tabView._tabView.select(0);
  scroller.scrollLeft = 540;
  scroller.scrollTop = 350;
  tabsOf(tabView)[2].click();
  backingLeft = 0;
  backingTop = 0;
  schemA._schematicView.zoom.resize();
  tabsOf(tabView)[0].click();
  await tick(window);
  assert.ok(Math.abs(scroller.scrollLeft - 540) < 1e-6);
  assert.ok(Math.abs(scroller.scrollTop - 350) < 1e-6);

  // Real cross-probing payload: clicking a part in Schematic A emits a real
  // `ledare:select` event with string `source: schemA.id` + per-instance
  // origin, so identical-id copy Schematic B follows it without echoing back.
  const emitted = [];
  window.addEventListener("ledare:select", (event) => {
    emitted.push(event.detail);
  });
  const partHit = sr(schemA).querySelector(".part[data-part] .part-hit");
  const partName = partHit.closest(".part[data-part]").dataset.part;
  partHit.dispatchEvent(
    new window.MouseEvent("click", { bubbles: true, composed: true }),
  );
  await tick(window);
  assert.equal(emitted.length, 1, "one real probe event emitted, no echo loop");
  assert.equal(typeof emitted[0].source, "string");
  assert.equal(emitted[0].source, schemA.id);
  assert.equal(
    sr(schemB).querySelector(".inspector .title")?.textContent,
    partName,
    "identical-id sibling copy followed real ledare:select event",
  );
  dom.window.close();
});

async function assertDynamicMountOpensFixture(mode) {
  const frag = renderCli([
    `--tab=Schematic=${SCHEMATIC_FRAG}`,
    `--tab=Parameters & Requirements=${PARAMETERS_FRAG}`,
    `--tab=Layout=${LAYOUT_FRAG}`,
    `--tab=Bench=${BENCH_FRAG}`,
    `--tab=Signoff=${SIGNOFF_FRAG}`,
    "--fragment",
    "--id=dyn-tv",
  ]);
  const dom = openPage(
    `<!DOCTYPE html><html><body><div id="mount"></div><script>${ALPINE}</script></body></html>`,
  );
  const { window } = dom;
  await tick(window);

  const mountEl = window.document.getElementById("mount");
  let container;
  if (mode === "light") {
    mountEl.innerHTML = frag;
    container = mountEl;
  } else {
    container = mountEl.attachShadow({ mode: "open" });
    container.innerHTML = frag;
  }

  const host = container.querySelector(".tab-view");
  if (mode === "shadow-all") {
    for (const script of [
      ...container.querySelectorAll("script:not([type])"),
    ]) {
      new window.Function(script.textContent).call(script.parentElement);
    }
  } else {
    // Activating only the tab host's own script recursively upgrades and
    // mounts every embedded Ledare fragment inside its panels (including
    // parameters-view, signoff-view, and signoff-view's embedded layout-view).
    const hostScript = host.querySelector(":scope > script:not([type])");
    new window.Function(hostScript.textContent).call(host);
  }
  await tick(window);

  const params = host.querySelector(".parameters-view");
  const schem = host.querySelector(".schematic-view");
  const layout = panesOf(host)[2].querySelector(".layout-view");
  const bench = host.querySelector(".bench-view");
  const signoff = host.querySelector(".signoff-view");
  const signoffEmbeddedLayout = signoff.querySelector(
    ":scope > .layout-embed .layout-view",
  );
  assert.ok(host._tabView, `${mode}: tab view mounted`);
  assert.ok(
    params?.shadowRoot && params._parametersView,
    `${mode}: parameters mounted`,
  );
  assert.ok(
    schem?.shadowRoot && schem._schematicView,
    `${mode}: schematic mounted`,
  );
  assert.ok(
    layout?.shadowRoot && layout._layoutView,
    `${mode}: layout mounted`,
  );
  assert.ok(bench?.shadowRoot && bench._benchView, `${mode}: bench mounted`);
  assert.ok(
    signoff?.shadowRoot && signoff._signoffView,
    `${mode}: signoff mounted`,
  );
  assert.ok(
    signoffEmbeddedLayout?.shadowRoot && signoffEmbeddedLayout._layoutView,
    `${mode}: signoff embedded layout mounted`,
  );

  // Switch to Bench tab and open a line to confirm `.schematic-views` placed a
  // real fixture schematic inside the spec/bench view's detail row.
  tabsOf(host)[3].click();
  await tick(window);
  assert.equal(
    sr(bench).querySelector(".static"),
    null,
    `${mode}: bench view replaced static fallback with live Alpine component`,
  );
  const lineRow = sr(bench).querySelector("tr.row");
  assert.ok(lineRow, `${mode}: bench view rendered live table rows`);
  lineRow.click();
  await tick(window);
  const placedFixture = sr(bench).querySelector(
    ".rdetail .slot[data-pic] > .schematic-view",
  );
  assert.ok(
    placedFixture?._schematicView &&
      placedFixture.shadowRoot?.querySelector("svg.schematic"),
    `${mode}: bench fixture placer mounted a real fixture schematic`,
  );

  // Switch to Signoff tab, verify live Lines mounted, then open Signoff's
  // nested "On the layout" tab and verify the embedded layout moves into
  // `.layout-slot` cleanly.
  tabsOf(host)[4].click();
  await tick(window);
  assert.equal(
    sr(signoff).querySelector(".static"),
    null,
    `${mode}: signoff view replaced static fallback with live Alpine component`,
  );
  const onLayoutBtn = sr(signoff).querySelector('button[data-tab="layout"]');
  assert.ok(onLayoutBtn, `${mode}: signoff has On the layout tab button`);
  onLayoutBtn.click();
  await tick(window);
  const placedLayout = sr(signoff).querySelector(".layout-slot > .layout-view");
  assert.equal(
    placedLayout,
    signoffEmbeddedLayout,
    `${mode}: signoff moved embedded layout into .layout-slot`,
  );
  dom.window.close();
}

test("all five real view fragments (schematic, parameters, layout, bench, signoff) compose cleanly, cross-probe, and drive Signoff's On the layout tab", async () => {
  const html = renderCli([
    `--tab=Schematic=${SCHEMATIC_FRAG}`,
    `--tab=Parameters & Requirements=${PARAMETERS_FRAG}`,
    `--tab=Layout=${UNFINISHED_LAYOUT_FRAG}`,
    `--tab=Bench=${BENCH_FRAG}`,
    `--tab=Signoff=${SIGNOFF_FRAG}`,
    "--title=Full five-tab composition",
  ]);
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
    runScripts: "dangerously",
    pretendToBeVisual: true,
    virtualConsole,
    beforeParse(window) {
      attachJsdomCanvas(window);
      window.addEventListener("error", (event) => {
        problems.push(
          `window.error: ${event.message || (event.error && event.error.message) || event}`,
        );
      });
    },
  });
  const { window } = dom;
  await tick(window);

  const tabView = window.document.querySelector(".tab-view");
  const panes = panesOf(tabView);
  const schem = panes[0].querySelector(".schematic-view");
  const params = panes[1].querySelector(".parameters-view");
  const layout = panes[2].querySelector(".layout-view");
  const bench = panes[3].querySelector(".bench-view");
  const signoff = panes[4].querySelector(".signoff-view");
  const signoffLayout = signoff.querySelector(
    ":scope > .layout-embed .layout-view",
  );
  assert.ok(tabView?._tabView);
  assert.equal(
    tabView._tabView.active,
    0,
    "Schematic tab is active by default",
  );
  assert.equal(tabsOf(tabView)[0].getAttribute("aria-selected"), "true");
  assert.ok(schem?._schematicView);
  assert.ok(params?._parametersView);
  assert.ok(layout?._layoutView);
  assert.ok(bench?._benchView);
  assert.ok(signoff?._signoffView);
  assert.ok(signoffLayout?._layoutView);

  // 1. Cross-probing from Tab 1 (Parameters & Requirements) -> Tab 0 (Schematic)
  //    for `latch@sky130A`: switch to Parameters & Requirements, open a
  //    parameter row with a MOSFET probe chip, and click it, verifying the
  //    Schematic tab's drawing marks that part `.is-sel` and shows its entry.
  assert.equal(
    sr(schem).querySelectorAll("svg.schematic .is-sel").length,
    0,
    "schematic starts with nothing selected",
  );
  tabsOf(tabView)[1].click();
  await tick(window);
  let clickedPart = null;
  for (const row of sr(params).querySelectorAll("tr[data-field]:not(.drow)")) {
    row.click();
    await tick(window);
    const chip = sr(params).querySelector(".dbox-parts button.part-chip");
    if (chip) {
      clickedPart = chip.textContent.trim();
      chip.click();
      await tick(window);
      break;
    }
  }
  assert.ok(clickedPart, "parameters view exposes at least one probe chip");
  assert.equal(
    sr(schem)
      .querySelector(`svg.schematic .part[data-part="${clickedPart}"]`)
      ?.classList.contains("is-sel"),
    true,
    "schematic view highlighted the probed part with .is-sel",
  );
  const shownTitles = [...sr(schem).querySelectorAll(".inspector .entry")]
    .filter((entry) => entry.style.display !== "none")
    .map((entry) => entry.querySelector(".title")?.textContent);
  assert.deepEqual(
    shownTitles,
    [clickedPart],
    "schematic inspector shows only the probed part entry",
  );

  // 2. Switch to Tab 4 (Signoff for unfinished@gf180mcuD): verify live Lines
  //    tab mounted, then switch to Signoff's inner "On the layout" tab and
  //    pick a placed finding to focus the embedded Mask layout view.
  tabsOf(tabView)[4].click();
  await tick(window);
  assert.equal(sr(signoff).querySelector(".static"), null);
  assert.ok(sr(signoff).querySelector("table.lines tr.row"));

  const layoutTabBtn = sr(signoff).querySelector('button[data-tab="layout"]');
  assert.ok(layoutTabBtn);
  layoutTabBtn.click();
  await tick(window);
  assert.equal(
    sr(signoff).querySelector(".layout-slot > .layout-view"),
    signoffLayout,
    "embedded layout view moved into signoff .layout-slot",
  );
  assert.equal(signoffLayout._layoutView.view.hostOptions.hideTitle, true);
  assert.equal(signoffLayout._layoutView.view.hostOptions.slimInspector, true);

  const findingBtn = sr(signoff).querySelector("button.f-btn");
  assert.ok(findingBtn, "unfinished gf180mcuD has placed findings");
  findingBtn.click();
  await tick(window);
  assert.equal(findingBtn.getAttribute("aria-pressed"), "true");
  assert.equal(signoffLayout._layoutView.view.pinned?.kind, "set");

  // 3. Round-trip away to outer Tab 0 and back to outer Tab 4: Signoff stays
  //    on "On the layout" with its picked finding intact.
  tabsOf(tabView)[0].click();
  await tick(window);
  tabsOf(tabView)[4].click();
  await tick(window);
  assert.equal(
    layoutTabBtn.getAttribute("aria-selected"),
    "true",
    "inner On the layout tab stays selected across outer tab round trip",
  );
  assert.equal(findingBtn.getAttribute("aria-pressed"), "true");

  // 4. Cross-probing from Signoff's embedded Mask layout -> Tab 2 (Layout) for
  //    `unfinished@gf180mcuD`: selecting a device in Signoff's embedded layout
  //    sidebar updates the sibling Layout tab AND clears Signoff's picked
  //    finding via `ledare:focus`.
  const devicesTab = sr(signoffLayout).querySelector(
    'button[data-tab="devices"]',
  );
  assert.ok(devicesTab, "embedded layout view has Devices sidebar tab");
  devicesTab.click();
  await tick(window);
  const firstDeviceBtn = sr(signoffLayout).querySelector(
    'button.row-btn[data-kind="device"]',
  );
  assert.ok(firstDeviceBtn, "embedded layout view lists at least one device");
  firstDeviceBtn.click();
  await tick(window);
  assert.equal(
    layout._layoutView.view.pinned?.kind,
    "device",
    "sibling Layout tab followed Signoff embedded layout's ledare:select",
  );
  assert.equal(
    findingBtn.getAttribute("aria-pressed"),
    "false",
    "Signoff cleared pickedFinding after embedded layout ended host focus",
  );

  assert.deepEqual(
    problems,
    [],
    `unexpected browser/Alpine console diagnostics:\n${problems.join("\n")}`,
  );
  dom.window.close();
});

test("dynamic light-DOM innerHTML activation mounts all child views and spec fixture placer", async () => {
  await assertDynamicMountOpensFixture("light");
});

test("dynamic outer Shadow Root activation (host-only and all-scripts) mounts all child views and spec fixture placer", async () => {
  await assertDynamicMountOpensFixture("shadow-host");
  await assertDynamicMountOpensFixture("shadow-all");
});
