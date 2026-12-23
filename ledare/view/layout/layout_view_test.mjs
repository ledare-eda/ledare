// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Node unit tests for `layout_view.bundle.js` under jsdom + @napi-rs/canvas:
// verifies Canvas 2D KLayout rendering, Logical <-> Proportional morphing,
// screen-space label collision repulsion, zoom/pinch/scroll/readout, responsive
// compact mode, and 4-tab hover/pin interactions.
import assert from "node:assert/strict";
import { Buffer } from "node:buffer";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import process from "node:process";
import test from "node:test";
import { createCanvas, DOMMatrix } from "@napi-rs/canvas";
import { JSDOM } from "jsdom";

const scriptPath = path.join(import.meta.dirname, "layout_view.bundle.js");
const scriptSource = fs.readFileSync(scriptPath, "utf8");
const ALPINE = fs.readFileSync(
  createRequire(import.meta.url).resolve("alpinejs/dist/cdn.min.js"),
  "utf8",
);
// Extract the production Rust-generated Shadow DOM `<style>` + `.shell`
// (including `<template class="chrome">`) directly from `square.html` so these
// tests exercise the real template instead of a hand-maintained copy.
const squarePageHtml = fs.readFileSync(
  path.join(import.meta.dirname, "square.html"),
  "utf8",
);
const squareDom = new JSDOM(squarePageHtml);
const squareShadowTpl = squareDom.window.document.querySelector(
  'template[shadowrootmode="open"]',
);
assert.ok(
  squareShadowTpl,
  "square.html exposes the production Declarative Shadow DOM template",
);
const PROD_SHADOW_INNER = squareShadowTpl.innerHTML;
const PROD_SHELL_HTML =
  squareShadowTpl.content.querySelector(".shell").outerHTML;
squareDom.window.close();

const tick = (window) =>
  new Promise((resolve) => window.setTimeout(resolve, 0));

function sampleSceneData() {
  return {
    title: "ota",
    pdk: "demo",
    hasProp: true,
    unit: 0.001,
    lExtent: [-120, -20, 120, 120],
    pExtent: [-4000, -1000, 4000, 4000],
    cellL: [-100, 0, 100, 100],
    cellP: [-3000, 0, 3000, 3000],
    layers: [
      [65, 20, "diff", "#3ea853", "#6de084", 1, 0, 1, "", 0, 0, null, [0], 0],
      [68, 20, "m1", "#3b82f6", "#7cb2ff", 1, 0, 1, "", 1, 0, null, [1], 1],
      [
        69,
        20,
        "m2",
        "#ec4899",
        "#f9a8d4",
        1,
        null,
        2,
        "*.*",
        0,
        1,
        null,
        [2],
        2,
      ],
    ],
    stipples: [["*.", ".*"]],
    groups: [],
    frames: [
      {
        name: "core",
        l: [-100, 0, 100, 100],
        p: [-3000, 0, 3000, 3000],
        lAxis: 0,
        pAxis: 0,
      },
    ],
    rowGroups: [
      {
        l: [-90, 5, 90, 95],
        p: [-2800, 200, 2800, 2900],
      },
    ],
    axes: [{ l: [0, -5, 0, 105], p: [0, -100, 0, 3100] }],
    colHeaders: [
      {
        entity: 2,
        name: "x_col",
        pin: true,
        freedom: "free",
        lx: -55,
        px: -1350,
        ly0: 50,
        ly1: 90,
        py0: 1500,
        py1: 2600,
        net: 0,
        layer: 1,
      },
    ],
    trackHeaders: [
      {
        entity: 1,
        name: "t_x",
        pin: false,
        lx: -60,
        ly: 90,
        px: -1500,
        py: 2650,
        frameLx: -100,
        framePx: -3000,
        net: 0,
      },
    ],
    rowHeaders: [
      {
        entity: 0,
        name: "pair",
        pin: false,
        badge: "N",
        badgeKind: "nmos",
        lx: 100,
        ly: 30,
        px: 3000,
        py: 900,
      },
    ],
    gapLabels: [],
    vias: [
      {
        entity: 2,
        kind: "via",
        freeX: true,
        colVia: true,
        way: "x",
        noEndPad: false,
        lx: -55,
        ly: 90,
        px: -1350,
        py: 2650,
        net: 0,
      },
    ],
    morph: [
      [0, -80, 10, 80, 50, -2500, 300, 2500, 1500, null, 0, 0],
      [1, -60, 50, -50, 90, -1500, 1500, -1200, 2600, 0, null, 1],
      [2, -60, 85, 60, 95, -1500, 2500, 1500, 2800, 0, null, 1],
    ],
    lPolys: [
      [0, [[-80, 10, 80, 10, 80, 50, -80, 50]], null, 0, 0],
      [1, [[-60, 50, -50, 50, -50, 90, -60, 90]], 0, null, 1],
      [2, [[-60, 85, 60, 85, 60, 95, -60, 95]], 0, null, 1],
    ],
    pPolys: [
      [0, [[-2500, 300, 2500, 300, 2500, 1500, -2500, 1500]], null, 0, 0],
      [1, [[-1500, 1500, -1200, 1500, -1200, 2600, -1500, 2600]], 0, null, 1],
      [2, [[-1500, 2500, 1500, 2500, 1500, 2800, -1500, 2800]], 0, null, 1],
    ],
    devices: [
      {
        name: "M1",
        kind: "NMOS",
        summary: "W=2.00 L=0.50 nf=2",
        row: "pair",
        nets: ["x", "inp", "tail", "vss"],
        mate: "M2",
        matched: true,
        lBox: [-80, 10, 80, 50],
        pBox: [-2500, 300, 2500, 1500],
        detail: "NMOS M1 in pair.",
      },
    ],
    nets: [
      {
        name: "x",
        role: "INT",
        dir: "",
        color: "#f59e0b",
        mate: "out",
        rules: ["single_cuts"],
        devices: ["M1"],
      },
    ],
    statements: [
      {
        id: "sym-0",
        kind: "symmetry",
        badge: "SYM",
        title: "mirror_x",
        source: "ota.stk:69",
        why: "",
        detail: "mirror_x correspondence.",
        nets: [0],
        devices: [],
        entities: [1],
        overlays: [
          {
            k: "axis",
            l: [0, 0, 0, 100],
            p: [0, 0, 0, 3000],
            label: "mirror_x axis",
          },
        ],
      },
    ],
    entities: [
      {
        name: "pair",
        kind: "transistor row",
        title: "transistor row `pair`",
        source: "ota.stk:23",
        net: null,
        device: null,
        layer: 0,
        anchored: true,
        lBox: [-80, 10, 80, 50],
        pBox: [-2500, 300, 2500, 1500],
        detail: "Input pair row.",
        statements: [],
        overlays: [],
      },
      {
        name: "t_x",
        kind: "track",
        title: "Track `t_x` (x)",
        source: "ota.stk:26",
        net: 0,
        device: null,
        layer: 2,
        anchored: false,
        freedom: "free",
        lBox: [-60, 85, 60, 95],
        pBox: [-1500, 2500, 1500, 2800],
        detail: "Horizontal wire on m2.",
        heldBy: ["Row-owned above `pair`."],
        leftOpen: ["Y chosen by lowering."],
        propNote: "Lowered Y = 2.650 µm.",
        mates: [],
        nbrs: [],
        unord: [],
        statements: [0],
        overlays: [],
      },
      {
        name: "x_col",
        kind: "column",
        title: "Column `x_col` (x on m1)",
        source: "ota.stk:31",
        net: 0,
        device: null,
        layer: 1,
        anchored: false,
        freedom: "free",
        lBox: [-60, 50, -50, 90],
        pBox: [-1500, 1500, -1200, 2600],
        detail: "Free column x_col.",
        heldBy: ["Within `pair` ends."],
        leftOpen: [
          "X chosen by the lowering. Nearest limit on the left, hard limit: must stay right of `pair left end`, whose x is known before the lowering; on the right, open to the cell's right edge.",
        ],
        propNote: "Lowered X = -1.350 µm.",
        mates: [],
        nbrs: [],
        unord: [],
        statements: [],
        overlays: [
          {
            k: "range",
            l: [-100, 45, 0, 95],
            p: [-3000, 1400, 0, 2700],
          },
          {
            k: "wall",
            l: [-100, 45, -100, 95],
            p: [-3000, 1400, -3000, 2700],
            label: "hard limit: pair left end",
            horiz: false,
            side: -1,
          },
        ],
      },
    ],
    labels: [
      ["M1", "device", 0, 30, 0, 900, "#ffffff", 0, null, 0, 0, 7],
      ["t_x", "track", -68, 90, -1700, 2650, "#94a3b8", 2, 0, null, 1, 5],
    ],
    mask: {
      style: "klayout",
      tops: [0],
      unit: 0.001,
      extent: [-4000, -1000, 4000, 4000],
      layers: [
        [
          68,
          20,
          "met1.drawing",
          "#3b82f6",
          "#7cb2ff",
          1,
          0,
          1,
          "",
          1,
          0,
          null,
          [0],
          0,
        ],
      ],
      stipples: [["*.", ".*"]],
      groups: [],
      structures: [
        [
          "ota",
          [-2500, 300, 2500, 1500, 0],
          [0],
          0,
          [[0, [-2500, 300, 5000, 1200], [], []]],
          [],
          [],
        ],
      ],
    },
  };
}

function defaultProbeGroup(data) {
  const hasCircuit =
    data.hasLogical !== false ||
    (Array.isArray(data.devices) && data.devices.length > 0) ||
    (Array.isArray(data.nets) && data.nets.length > 0);
  if (!hasCircuit || !data.title) return "";
  return data.pdk ? `${data.title}@${data.pdk}` : data.title;
}

function viewerMarkup(
  id,
  data,
  { shadow = false, probeGroup = defaultProbeGroup(data), height = 600 } = {},
) {
  const groupAttr = probeGroup ? ` data-probe-group="${probeGroup}"` : "";
  return `<div id="${id}" class="ledare-view layout-view" style="display:block;height:${height}px"${groupAttr}>
      ${shadow ? `<template shadowrootmode="open">${PROD_SHADOW_INNER}</template>` : PROD_SHELL_HTML}
      <script type="application/json">${JSON.stringify(data)}</script>
    </div>`;
}

function attachCanvas(el, w, h, clientW = w, clientH = h) {
  const backing = createCanvas(w, h);
  el._backing = backing;
  Object.defineProperty(el, "width", {
    get: () => backing.width,
    set: (v) => {
      backing.width = v;
    },
  });
  Object.defineProperty(el, "height", {
    get: () => backing.height,
    set: (v) => {
      backing.height = v;
    },
  });
  el.getContext = (kind, opts) => {
    const ctx = backing.getContext(kind, opts);
    if (!ctx._wrappedCreatePattern) {
      const rawCreatePattern = ctx.createPattern.bind(ctx);
      ctx.createPattern = (img, repetition) =>
        rawCreatePattern(img && img._backing ? img._backing : img, repetition);
      ctx._wrappedCreatePattern = true;
      // A morph between Interface and Logical dissolves one canvas over
      // another: the backing canvas stands for the element there too.
      const rawDrawImage = ctx.drawImage.bind(ctx);
      ctx.drawImage = (img, ...rest) =>
        rawDrawImage(img && img._backing ? img._backing : img, ...rest);
    }
    return ctx;
  };
  Object.defineProperty(el, "clientWidth", {
    value: clientW,
    configurable: true,
  });
  Object.defineProperty(el, "clientHeight", {
    value: clientH,
    configurable: true,
  });
  el.getBoundingClientRect = () => ({
    left: 0,
    top: 0,
    width: clientW,
    height: clientH,
    right: clientW,
    bottom: clientH,
  });
}

async function mountFixture(
  width = 1000,
  height = 600,
  customData = null,
  { alpine = true, shadow = false, probeGroup } = {},
) {
  const data = customData || sampleSceneData();
  const html = `<!doctype html><html><body>
    ${viewerMarkup("rv-test", data, { shadow, probeGroup, height })}
  </body></html>`;
  const dom = new JSDOM(html, { runScripts: "outside-only" });
  const { window } = dom;
  const { document } = window;
  window.DOMMatrix = DOMMatrix;

  // Back every HTMLCanvasElement with @napi-rs/canvas so real pixels draw.
  const origCreate = document.createElement.bind(document);
  document.createElement = (tag) => {
    const el = origCreate(tag);
    if (String(tag).toLowerCase() === "canvas") {
      attachCanvas(el, width, height, width - 280, height - 130);
    }
    return el;
  };
  const root = document.getElementById("rv-test");
  Object.defineProperty(root, "clientWidth", {
    value: width,
    configurable: true,
  });
  const tpl = root.querySelector(":scope > template[shadowrootmode]");
  const canvas = tpl
    ? tpl.content.querySelector("canvas")
    : root.querySelector("canvas");
  attachCanvas(canvas, width, height, width - 280, height - 130);

  // Run the inline script as last child of root.
  const script = document.createElement("script");
  script.textContent = scriptSource;
  root.appendChild(script);
  window.eval(
    `(function(){ Object.defineProperty(document, "currentScript", { value: document.querySelector("#rv-test > script:last-of-type"), configurable: true }); ${scriptSource} })()`,
  );
  if (alpine) {
    window.eval(ALPINE);
    await tick(window);
  }
  return { dom, window, document, root, sr: root.shadowRoot || root };
}

test("mounts cleanly, renders pixels, and switches across all 4 tabs and Logical/Proportional", async () => {
  const { window, root } = await mountFixture(1000, 600);
  const api = root._layoutView;
  assert.ok(api, "routing view mounted");

  const canvas = root.querySelector("canvas");
  const ctx = canvas.getContext("2d");
  const logicalPixels = ctx.getImageData(
    0,
    0,
    canvas.width,
    canvas.height,
  ).data;
  const nonBlack = logicalPixels.some((v, idx) => idx % 4 !== 3 && v > 0);
  assert.ok(nonBlack, "logical canvas drew non-black geometry");

  // Layers tab has 3 patterned SVG swatches.
  assert.equal(root.querySelectorAll(".panel .swatch svg").length, 3);
  assert.ok(!root.classList.contains("compact"), "wide view is not compact");

  // Switch tabs: Devices, Nets, Statements.
  for (const [tab, expectedCount] of [
    ["devices", 1],
    ["nets", 1],
    ["statements", 1],
  ]) {
    root.querySelector(`.tabs button[data-tab="${tab}"]`).click();
    await tick(window);
    assert.equal(
      root.querySelectorAll(".panel .row-btn").length,
      expectedCount,
      `tab ${tab} rendered items`,
    );
  }

  // Toggle to Proportional mode (instant) and verify state updates.
  api.setMode("prop", true);
  await tick(window);
  assert.equal(api.view.modeT, 1);
  assert.ok(root.querySelector(".mode-prop").classList.contains("active"));
  // The bar doesn't repeat the mode's name, which its buttons say: the
  // readout is empty while the pointer is off the drawing, and it stands
  // before the title, which stays at the bar's end.
  const readout = root.querySelector(".readout");
  assert.equal(readout.textContent, "");
  assert.equal(readout.nextElementSibling, root.querySelector(".title-badge"));
  assert.equal(
    root.querySelector(".bar > .meta").lastElementChild.className,
    "badge title-badge",
  );
});

test("compact mode engages below 860px and zoom controls cap cleanly", async () => {
  const { root } = await mountFixture(700, 560);
  assert.ok(root.classList.contains("compact"), "narrow view toggles .compact");

  const zoomOut = root.querySelector(".zoom-out");
  const zoomIn = root.querySelector(".zoom-in");
  const fitBtn = root.querySelector(".fit");
  assert.equal(zoomOut.disabled, true, "zoom-out disabled at Fit");
  assert.equal(fitBtn.disabled, true, "Fit disabled at Fit");

  // Zoom all the way to the finite cap.
  for (let i = 0; i < 40; i++) {
    if (zoomIn.disabled) break;
    zoomIn.click();
  }
  assert.equal(zoomIn.disabled, true, "zoom-in disables at finite max cap");
  assert.ok(Number.isFinite(root._layoutView.view.scale));

  // Fit restores cleanly.
  fitBtn.click();
  assert.equal(zoomOut.disabled, true);
  assert.equal(zoomIn.disabled, false);
});

test("screen-space label repulsion eliminates overlaps on clustered via badges", async () => {
  const { root } = await mountFixture(1000, 600);
  const { repelLabels } = root._layoutView;
  // Five labels stacked on the exact same pixel!
  const clustered = Array.from({ length: 5 }, (_, i) => ({
    text: `via_${i}`,
    ax: 200,
    ay: 200,
    w: 50,
    h: 16,
    priority: 5,
  }));
  const placed = repelLabels(clustered, 700, 460, 1);
  for (let i = 0; i < placed.length; i++) {
    for (let j = i + 1; j < placed.length; j++) {
      const a = placed[i];
      const b = placed[j];
      const overlapX = (a.w + b.w) * 0.5 - Math.abs(a.x - b.x);
      const overlapY = (a.h + b.h) * 0.5 - Math.abs(a.y - b.y);
      assert.ok(
        overlapX <= 0.5 || overlapY <= 0.5,
        `labels ${i} and ${j} still overlap: overlapX=${overlapX}, overlapY=${overlapY}`,
      );
    }
  }
});

test("Mask draws no label of the file where the view lists its nets, and says nothing while idle", async () => {
  // The file's pin label, PINLABEL, on a layer of its own that holds
  // nothing else, beside the mask's layer of shapes.
  const labelled = (nets) => {
    const data = sampleSceneData();
    const labels = [...data.mask.layers[0]];
    labels[1] = 5;
    labels[2] = "met1.label";
    labels[12] = [1];
    data.mask.layers.push(labels);
    const structure = data.mask.structures[0];
    structure[3] = 1;
    structure[6] = [[1, 0, 900, "PINLABEL", 0, 0]];
    if (!nets) data.nets = [];
    return data;
  };
  const drawn = async (data) => {
    const { window, root } = await mountFixture(1000, 600, data);
    const api = root._layoutView;
    const ctx = root.querySelector("canvas").getContext("2d");
    const texts = [];
    const fillText = ctx.fillText.bind(ctx);
    ctx.fillText = (text, ...rest) => {
      texts.push(String(text));
      return fillText(text, ...rest);
    };
    api.setMode("mask", true);
    await tick(window);
    return { window, root, api, texts };
  };

  // A view that lists the nets: the label isn't drawn, as it would lie over
  // the shapes and its neighbours, and the Nets tab names the pins.
  const withNets = await drawn(labelled(true));
  assert.ok(withNets.api.view.data.nets.length > 0);
  assert.equal(withNets.texts.includes("PINLABEL"), false);
  // Its layer, which holds the label alone, shows nothing there: empty, as
  // the layers' list says of any layer that can't be shown.
  const layerOf = (view) =>
    view.data.mask.layers.find((layer) => layer.name === "met1.label");
  assert.equal(layerOf(withNets.api.view).empty, true);
  assert.equal(layerOf(withNets.api.view).visible, false);
  // Idle, Mask says nothing below its title, and counts only what its tabs
  // list: the hint and the counts of frames, columns and tracks are of what
  // Logical and Proportional draw.
  const inspector = (root) => root.querySelector(".inspector");
  const desc = (root) => root.querySelector(".inspector .desc");
  assert.equal(desc(withNets.root), null);
  assert.match(inspector(withNets.root).textContent, /devices/);
  assert.match(inspector(withNets.root).textContent, /nets/);
  assert.doesNotMatch(
    inspector(withNets.root).textContent,
    /cols|tracks|frame/,
  );
  withNets.api.setMode("logical", true);
  await tick(withNets.window);
  assert.match(desc(withNets.root).textContent, /column header/);
  assert.match(inspector(withNets.root).textContent, /cols/);

  // A view with no nets has no other names for the file's pins: drawn, on a
  // layer that isn't empty.
  const bare = await drawn(labelled(false));
  assert.equal(bare.api.view.data.nets.length, 0);
  assert.equal(bare.texts.includes("PINLABEL"), true);
  assert.equal(layerOf(bare.api.view).empty, false);
});

test("Mask mode renders GDS layers, preserves Proportional camera, and supports keyboard shortcuts", async () => {
  const { window, root } = await mountFixture(1000, 600);
  const api = root._layoutView;
  const canvas = root.querySelector("canvas");
  const ctx = canvas.getContext("2d");

  // Switch to Proportional, zoom in twice, record camera.
  api.setMode("prop", true);
  root.querySelector(".zoom-in").click();
  root.querySelector(".zoom-in").click();
  const propScale = api.view.scale;
  const propX = api.view.x;
  const propY = api.view.y;
  assert.equal(api.view.fitted, false);

  // Toggle to Mask mode: exact camera preserved, mask layer list shown, pixels drawn.
  api.setMode("mask", true);
  await tick(window);
  assert.equal(api.view.mode, "mask");
  assert.ok(root.querySelector(".mode-mask").classList.contains("active"));
  assert.equal(api.view.scale, propScale);
  assert.equal(api.view.x, propX);
  assert.equal(api.view.y, propY);
  assert.equal(root.querySelectorAll(".panel .swatch svg").length, 1);
  assert.equal(root.querySelector(".readout").textContent, "");

  const maskPixels = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
  const hasMaskColor = maskPixels.some((v, idx) => idx % 4 !== 3 && v > 0);
  assert.ok(hasMaskColor, "mask mode drew non-black GDS polygons");

  // Toggle Mask layer visibility off -> canvas clears to pure black.
  const cb = root.querySelector(".panel input[type=checkbox]");
  cb.checked = false;
  cb.dispatchEvent(new window.Event("change"));
  const clearedPixels = ctx.getImageData(
    0,
    0,
    canvas.width,
    canvas.height,
  ).data;
  const anyLit = clearedPixels.some((v, idx) => idx % 4 !== 3 && v > 0);
  assert.equal(anyLit, false, "hiding sole mask layer clears canvas");

  // Toggle back to Proportional via keyboard shortcut '2' -> camera still preserved!
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "2" }));
  assert.equal(api.view.mode, "prop");
  assert.equal(api.view.scale, propScale);

  // Fit via keyboard '0' and Logical via '1'.
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "0" }));
  assert.equal(api.view.fitted, true);
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "1" }));
  assert.equal(api.view.mode, "logical");
});

test("pinning a free column renders constraint overlays and 2-column Held by / Left open inspector", async () => {
  const { window, root } = await mountFixture(1000, 600);
  const api = root._layoutView;
  assert.ok(
    api.view.hitTargets.length >= 3,
    "rails and vias register hit targets",
  );

  // Pin free column entity #2.
  api.pin({ kind: "entity", index: 2 });
  await tick(window);
  const inspector = root.querySelector(".inspector");
  const headings = [...inspector.querySelectorAll(".col-k")].map(
    (n) => n.textContent,
  );
  assert.deepEqual(headings, ["Held by", "Left open"]);
  assert.match(inspector.textContent, /Within pair ends/);
  assert.match(inspector.textContent, /Unpin/);

  // Switching to Proportional appends lowered silicon coordinates to Left open.
  api.setMode("prop", true);
  await tick(window);
  assert.match(inspector.textContent, /Lowered X = -1\.350/);
});

test("in-diagram row/column/track bodies are not hover targets; only headers, docked icons, and vias hit", async () => {
  const { root } = await mountFixture(1000, 600);
  const api = root._layoutView;
  const v = api.view;

  // World point (0, 30) lies squarely inside transistor row `pair` (lBox [-80, 10, 80, 50])
  // and far from any via or margin header -> must NOT hit the row body!
  const rowBodyX = 0 * v.scale + v.x;
  const rowBodyY = v.y - 30 * v.scale;
  assert.equal(
    api.hitTest(rowBodyX, rowBodyY),
    null,
    "row body inside diagram is not hoverable",
  );

  // World point (-55, 65) lies squarely on column `x_col` wire, well below the via at (-55, 90)
  // and well below the top header -> must NOT hit the column body!
  const colBodyX = -55 * v.scale + v.x;
  const colBodyY = v.y - 65 * v.scale;
  assert.equal(
    api.hitTest(colBodyX, colBodyY),
    null,
    "column body inside diagram is not hoverable",
  );

  // The via at (-55, 90) IS hoverable inside the diagram.
  const viaX = -55 * v.scale + v.x;
  const viaY = v.y - 90 * v.scale;
  assert.deepEqual(
    { ...api.hitTest(viaX, viaY) },
    { kind: "entity", index: 2 },
  );

  // Margin headers (row/track/column) remain hoverable.
  const rowTarget = v.hitTargets.find((ht) => ht.index === 0);
  assert.ok(rowTarget, "row margin header registered");
  assert.deepEqual(
    {
      ...api.hitTest(
        (rowTarget.x0 + rowTarget.x1) * 0.5,
        (rowTarget.y0 + rowTarget.y1) * 0.5,
      ),
    },
    { kind: "entity", index: 0 },
  );
});

test("zooming in lets off-screen columns overflow and docks only compact edge icons; narrow viewport enables horizontal scroll", async () => {
  // Build a dense 20-column scene like StrongARM.
  const dense = sampleSceneData();
  dense.colHeaders = Array.from({ length: 20 }, (_, i) => ({
    entity: 2,
    name: `col_${String(i).padStart(2, "0")}`,
    pin: i % 5 === 0,
    freedom: i % 3 === 0 ? "anchored" : i % 3 === 1 ? "slot" : "free",
    lx: -95 + i * 10,
    px: -2850 + i * 300,
    ly0: 0,
    ly1: 95,
    py0: 0,
    py1: 2850,
    net: 0,
    layer: 1,
  }));

  // Narrow viewport (600px total -> 320px canvas).
  const { root } = await mountFixture(600, 520, dense);
  const api = root._layoutView;
  const bFit = api.panBounds();
  assert.ok(
    bFit.rangeX > 0,
    `20 angled columns on 320px canvas must overflow into horizontal pan/scroll (got rangeX=${bFit.rangeX})`,
  );

  // Zoom in 6x around the cell center so cell top/left/right margins scroll
  // past canvas edges: off-screen columns overflow out of view and visible
  // columns/rows/tracks dock as compact edge icons (`priority === 11`).
  const canvas = root.querySelector("canvas");
  const cellCenterX = 0 * api.view.scale + api.view.x;
  const cellCenterY = api.view.y - 50 * api.view.scale;
  api.zoom(6, cellCenterX, cellCenterY);
  const dockedCols = api.view.hitTargets.filter(
    (ht) => ht.priority === 11 && ht.y0 === 0 && ht.y1 <= 24,
  );
  assert.ok(dockedCols.length > 0, "visible columns dock along top edge");
  assert.ok(
    dockedCols.length < 20,
    `off-screen columns overflow out of viewport instead of clamping (docked=${dockedCols.length})`,
  );
  const dockedRows = api.view.hitTargets.filter(
    (ht) => ht.priority === 11 && ht.x1 === canvas.width,
  );
  assert.ok(dockedRows.length > 0, "visible rows dock as right-edge badges");
  const dockedTracks = api.view.hitTargets.filter(
    (ht) => ht.priority === 11 && ht.x0 === 0 && ht.x1 <= 20,
  );
  assert.ok(dockedTracks.length > 0, "visible tracks dock as left-edge ticks");
});

test("no default device/contact text labels draw over the diagram; device focus draws only one label", async () => {
  const { root } = await mountFixture(1000, 600);
  const canvas = root.querySelector("canvas");
  const ctx = canvas.getContext("2d");
  const drawn = [];
  const origFillText = ctx.fillText.bind(ctx);
  ctx.fillText = (text, ...rest) => {
    drawn.push(String(text));
    return origFillText(text, ...rest);
  };

  // Redraw idle state via Fit/mode switch: must NOT draw `M1` device label.
  root._layoutView.setMode("prop", true);
  assert.equal(
    drawn.includes("M1"),
    false,
    `idle diagram must not draw device labels (saw: ${drawn.join(", ")})`,
  );

  // Pin device `M1`: must draw `M1` exactly once (never duplicated!).
  drawn.length = 0;
  root._layoutView.pin({ kind: "device", index: 0 });
  const m1Count = drawn.filter((t) => t === "M1").length;
  assert.equal(
    m1Count,
    1,
    `focused device must draw exactly one label (got ${m1Count})`,
  );

  // Pin net `x`: must NOT draw bare net label `x` over the diagram.
  drawn.length = 0;
  root._layoutView.pin({ kind: "net", index: 0 });
  assert.equal(
    drawn.includes("x"),
    false,
    `focused net must not draw net label over diagram (saw: ${drawn.join(", ")})`,
  );
});

test("column headers hide consistently when below or above viewport; docked icons preserve white/yellow focus lines", async () => {
  const scene = sampleSceneData();
  // Add one top-only column and one bottom-only column, plus a track neighbour that is an order-only limit.
  scene.colHeaders = [
    {
      entity: 2,
      name: "top_only",
      pin: false,
      freedom: "free",
      lx: -30,
      px: -900,
      ly0: 82,
      ly1: 96,
      py0: 2400,
      py1: 2900,
      net: 0,
      layer: 1,
    },
    {
      entity: 2,
      name: "bot_only",
      pin: false,
      freedom: "anchored",
      lx: 30,
      px: 900,
      ly0: 2,
      ly1: 16,
      py0: 60,
      py1: 480,
      net: 0,
      layer: 1,
    },
  ];
  scene.trackHeaders = [
    {
      entity: 1,
      name: "t_mid",
      pin: false,
      lx: 20,
      ly: 50,
      px: 600,
      py: 1500,
      frameLx: -100,
      framePx: -3000,
      net: 0,
    },
    {
      entity: 2,
      name: "t_nbr",
      pin: false,
      lx: 20,
      ly: 62,
      px: 600,
      py: 1860,
      frameLx: -100,
      framePx: -3000,
      net: 0,
    },
  ];
  scene.entities[1].nbrs = [2];
  scene.entities[1].lBox = [20, 48, 80, 52];
  scene.entities[1].pBox = [600, 1440, 2400, 1560];

  const { root } = await mountFixture(1000, 600, scene);
  const api = root._layoutView;
  const canvas = root.querySelector("canvas");

  // Zoom into the TOP half (`y ≈ 90`): `top_only` is visible, `bot_only` is
  // completely below the viewport -> `bot_only` must be hidden even if not docked!
  const topAnchorX = 0 * api.view.scale + api.view.x;
  const topAnchorY = api.view.y - 90 * api.view.scale;
  api.zoom(5, topAnchorX, topAnchorY);
  const topCols = api.view.hitTargets.filter(
    (ht) => ht.priority === 9 || (ht.priority === 11 && ht.y0 === 0),
  );
  assert.equal(
    topCols.length,
    1,
    `only top_only should appear when bot_only is below viewport (got ${topCols.length})`,
  );

  // Reset to Fit, then zoom into the BOTTOM half (`y ≈ 10`): `bot_only` is
  // visible, `top_only` is completely above the viewport -> `top_only` hidden!
  root.querySelector(".fit").click();
  const botAnchorX = 0 * api.view.scale + api.view.x;
  const botAnchorY = api.view.y - 10 * api.view.scale;
  api.zoom(5, botAnchorX, botAnchorY);
  const botCols = api.view.hitTargets.filter(
    (ht) => ht.priority === 9 || (ht.priority === 11 && ht.y0 === 0),
  );
  assert.equal(
    botCols.length,
    1,
    `only bot_only should appear when top_only is above viewport (got ${botCols.length})`,
  );

  // Zoom into center-right so `t_mid` docks on the left while its wire starts
  // well to the right of the docked tick; pinning `t_mid` must stroke both a
  // solid white (`#ffffff`) and amber neighbor (`#fde68a`) leader line!
  root.querySelector(".fit").click();
  const midX = 10 * api.view.scale + api.view.x;
  const midY = api.view.y - 55 * api.view.scale;
  api.zoom(4, midX, midY);
  const ctx = canvas.getContext("2d");
  const strokes = [];
  const origStroke = ctx.stroke.bind(ctx);
  ctx.stroke = () => {
    strokes.push(String(ctx.strokeStyle).toLowerCase());
    return origStroke();
  };
  api.pin({ kind: "entity", index: 1 });
  assert.ok(
    strokes.includes("#ffffff"),
    `docked focused track must draw white leader line (saw: ${strokes.join(", ")})`,
  );
  assert.ok(
    strokes.includes("#fde68a"),
    `docked order-only limit track must draw yellow leader line (saw: ${strokes.join(", ")})`,
  );
});

test("Logical marks a focused net in Mask's gold, and a focused track in white beside its amber order-only limits", async () => {
  const scene = sampleSceneData();
  scene.entities[1].nbrs = [2];
  const { root } = await mountFixture(1000, 600, scene);
  const api = root._layoutView;
  const ctx = root.querySelector("canvas").getContext("2d");
  const strokes = [];
  const origStroke = ctx.stroke.bind(ctx);
  ctx.stroke = (...args) => {
    strokes.push(String(ctx.strokeStyle).toLowerCase());
    return origStroke(...args);
  };

  // A net: its shapes and its tracks' leaders in gold, as Mask strokes them.
  api.pin({ kind: "net", index: 0 });
  assert.ok(
    strokes.includes("#facc15"),
    `a focused net is stroked in gold (saw: ${strokes.join(", ")})`,
  );

  // A track: white, so that its amber order-only limit stays apart from it.
  strokes.length = 0;
  api.pin({ kind: "entity", index: 1 });
  assert.ok(
    strokes.includes("#ffffff") && strokes.includes("#fde68a"),
    `a focused track is white and its order-only limit amber (saw: ${strokes.join(", ")})`,
  );
  assert.ok(
    !strokes.includes("#facc15"),
    `nothing is gold beside an amber limit (saw: ${strokes.join(", ")})`,
  );

  // Each glyph and label, not only some stroke: the net's via outlined in
  // gold at full opacity and its track's and column's labels gold; a
  // focused track's label white and its order-only column's amber.
  const rec = recordCanvas(root);
  api.pin({ kind: "net", index: 0 });
  assert.ok(
    rec.rects.some((r) => r.style === "#facc15" && r.alpha === 1),
    "the net's via is gold",
  );
  for (const name of ["t_x", "x_col"]) {
    const label = rec.texts.find((t) => t.text.startsWith(name));
    assert.equal(label?.style, "#facc15", `${name}'s label is gold`);
  }
  rec.clear();
  api.pin({ kind: "entity", index: 1 });
  assert.equal(
    rec.texts.find((t) => t.text.startsWith("t_x"))?.style,
    "#ffffff",
    "the focused track's label is white",
  );
  assert.equal(
    rec.texts.find((t) => t.text.startsWith("x_col"))?.style,
    "#fde68a",
    "its order-only column's label is amber",
  );
  assert.ok(
    !rec.texts.some((t) => t.style === "#facc15") &&
      !rec.rects.some((r) => r.style === "#facc15"),
    "no glyph or label is gold",
  );
});

test("the row margin labels a row only where the row is in the viewport, or where it is the focus", async () => {
  const { root } = await mountFixture(1000, 600, sampleSceneData());
  const api = root._layoutView;
  const rowLabels = () =>
    api.view.hitTargets.filter(
      (ht) => ht.kind === "entity" && ht.index === 0 && ht.priority !== 10,
    );
  assert.ok(rowLabels().length > 0, "at Fit, row `pair` is labelled");

  // Zoom in on track `t_x` (y = 90), above row `pair` (y 10 to 50).
  api.zoom(8, api.view.x, api.view.y - 92 * api.view.scale);
  const rowTopPx = api.view.y - 50 * api.view.scale;
  assert.ok(rowTopPx > api.view.canvas.height, "row `pair` is out of view");
  assert.equal(rowLabels().length, 0, "a row out of view draws no label");

  // Two rows a few pixels above the viewport, so close that spreading their
  // labels would push one into it: neither is labelled. Row `t_x`'s track
  // (y 85 to 95) is in view and keeps its own label.
  const d = api.view.data;
  const unit = 1 / api.view.scale;
  const topY = api.view.y * unit;
  const added = [];
  for (const [name, y] of [
    ["above_a", topY + 9 * unit],
    ["above_b", topY + 8.5 * unit],
  ]) {
    const entity = d.entities.length;
    d.entities.push({
      ...d.entities[0],
      name,
      lBox: [-80, y - 2 * unit, 80, y + 2 * unit],
      pBox: [-80, y - 2 * unit, 80, y + 2 * unit],
    });
    d.rowHeaders.push({
      entity,
      name,
      pin: false,
      badge: "T",
      badgeKind: "tap",
      lx: 100,
      ly: y,
      px: 100,
      py: y,
    });
    added.push(entity);
  }
  api.pin(null);
  const labelled = new Set(
    api.view.hitTargets
      .filter((ht) => ht.kind === "entity")
      .map((ht) => ht.index),
  );
  for (const entity of added) {
    assert.ok(
      !labelled.has(entity),
      `row ${d.entities[entity].name}, above the viewport, draws no label`,
    );
  }

  // The focus keeps its label, as a column's does.
  api.pin({ kind: "entity", index: 0 });
  assert.ok(
    rowLabels().length > 0,
    "a focused row out of view keeps its label",
  );

  // So does an order-only limit of the focus, as a column's does.
  api.view.data.entities[1].nbrs = [0];
  api.pin({ kind: "entity", index: 1 });
  assert.ok(
    rowLabels().length > 0,
    "a focus's order-only limit out of view keeps its label",
  );
  api.view.data.entities[1].nbrs = [];
  api.pin({ kind: "entity", index: 1 });
  assert.equal(
    rowLabels().length,
    0,
    "a row that is neither in view nor related draws none",
  );
});

// Records what the view draws on its canvas: each strokeRect's and stroke's
// colour with its opacity, each text with its colour, and each moveTo.
function recordCanvas(root) {
  const ctx = root.querySelector("canvas").getContext("2d");
  const rec = { rects: [], strokes: [], texts: [], moves: [] };
  const wrap = (name, f) => {
    const orig = ctx[name].bind(ctx);
    ctx[name] = (...args) => {
      f(...args);
      return orig(...args);
    };
  };
  const style = (v) => String(v).toLowerCase();
  wrap("strokeRect", () =>
    rec.rects.push({ style: style(ctx.strokeStyle), alpha: ctx.globalAlpha }),
  );
  wrap("stroke", () =>
    rec.strokes.push({ style: style(ctx.strokeStyle), alpha: ctx.globalAlpha }),
  );
  wrap("fillText", (text) =>
    rec.texts.push({ text: String(text), style: style(ctx.fillStyle) }),
  );
  wrap("moveTo", (x, y) => rec.moves.push([x, y]));
  rec.clear = () => {
    rec.rects.length = 0;
    rec.strokes.length = 0;
    rec.texts.length = 0;
    rec.moves.length = 0;
  };
  return rec;
}

const GOLD = "#facc15";

test("a statement's nets give its vias and rail labels the focus's gold, as they give its shapes", async () => {
  const scene = sampleSceneData();
  // A statement of net 0 alone, no entity named: column `x_col` and its via
  // are on net 0.
  scene.statements.push({
    ...scene.statements[0],
    id: "stmt-nets",
    title: "single_cuts([x])",
    nets: [0],
    entities: [],
    overlays: [],
  });
  const { root } = await mountFixture(1000, 600, scene);
  const api = root._layoutView;
  const rec = recordCanvas(root);
  api.pin({ kind: "statement", index: scene.statements.length - 1 });
  assert.ok(
    rec.rects.some((r) => r.style === GOLD && r.alpha === 1),
    `the statement's via is outlined in gold at full opacity (saw ${JSON.stringify(rec.rects)})`,
  );
  const colLabel = rec.texts.find((t) => t.text.startsWith("x_col"));
  assert.equal(colLabel?.style, GOLD, "its column's label is gold");
});

test("a focused device's box and name take the focus's gold in Logical and in Mask", async () => {
  const { root } = await mountFixture(1000, 600, sampleSceneData());
  const api = root._layoutView;
  const rec = recordCanvas(root);
  for (const mode of ["logical", "mask"]) {
    api.setMode(mode, true);
    rec.clear();
    api.pin({ kind: "device", index: 0 });
    const name = rec.texts.filter((t) => t.text === "M1");
    assert.ok(name.length > 0, `${mode}: M1's tag is drawn`);
    for (const t of name) {
      assert.equal(t.style, GOLD, `${mode}: M1's tag is gold, not green`);
    }
    assert.ok(
      rec.rects.some((r) => r.style === GOLD),
      `${mode}: M1's box is gold (saw ${JSON.stringify(rec.rects)})`,
    );
    assert.ok(
      !rec.rects.some((r) => r.style === "#ffffff"),
      `${mode}: no white box beside the gold`,
    );
  }
});

test("Mask's box for a focus without polygons takes the focus colour: white for a routing item", async () => {
  const { root } = await mountFixture(1000, 600, sampleSceneData());
  const api = root._layoutView;
  api.setMode("mask", true);
  const rec = recordCanvas(root);
  // The via entity has no polygon of its own, so Mask boxes it.
  api.pin({ kind: "entity", index: 2 });
  assert.ok(
    rec.rects.some((r) => r.style === "#ffffff"),
    `the via's box is white (saw ${JSON.stringify(rec.rects)})`,
  );
  assert.ok(
    !rec.rects.some((r) => r.style === GOLD),
    "no gold beside a routing item's amber limits",
  );
});

test("docked rail names take the focus colour", async () => {
  const { root } = await mountFixture(1000, 600, sampleSceneData());
  const api = root._layoutView;
  // Zoom in on the column `x_col` (x = -55) so that the rails dock.
  api.zoom(
    6,
    -55 * api.view.scale + api.view.x,
    api.view.y - 70 * api.view.scale,
  );
  const rec = recordCanvas(root);
  api.pin({ kind: "net", index: 0 });
  const names = rec.texts.filter(
    (t) => t.text.startsWith("x_col") || t.text.startsWith("t_x"),
  );
  assert.ok(names.length > 0, "the net's docked rail names are drawn");
  for (const t of names) {
    assert.equal(t.style, GOLD, `${t.text} is gold`);
  }
});

test("a docked row of an inner frame is led to from its frame's edge, focused or not", async () => {
  const scene = sampleSceneData();
  scene.frames = [
    {
      name: "core",
      l: [-100, 0, 0, 100],
      p: [-3000, 0, 0, 3000],
      lAxis: 0,
      pAxis: 0,
    },
    {
      name: "comp",
      l: [0, 0, 100, 100],
      p: [0, 0, 3000, 3000],
      lAxis: 0,
      pAxis: 0,
    },
  ];
  const inner = scene.entities.length;
  scene.entities.push({
    ...scene.entities[0],
    name: "inner_row",
    lBox: [-90, 60, -10, 70],
    pBox: [-2700, 1800, -300, 2100],
    mates: [],
    nbrs: [],
    unord: [],
  });
  scene.rowHeaders.push({
    entity: inner,
    name: "inner_row",
    pin: false,
    badge: "P",
    badgeKind: "pmos",
    lx: 0,
    ly: 65,
    px: 0,
    py: 1950,
  });
  const { root } = await mountFixture(1000, 600, scene);
  const api = root._layoutView;
  // Zoom in left of the frames' boundary (x = 0) so that the margin docks
  // while the inner frame's edge stays in view.
  api.zoom(
    6,
    -5 * api.view.scale + api.view.x,
    api.view.y - 65 * api.view.scale,
  );
  const v = api.view;
  const r = v.ratio;
  const edgeX = 0 * v.scale + v.x + 2 * r;
  const rowY = v.y - 65 * v.scale;
  assert.ok(
    edgeX > 0 && edgeX < v.canvas.width - 40 * r,
    "the frame's edge is in view",
  );
  assert.ok(100 * v.scale + v.x > v.canvas.width, "the margin is docked");
  const rec = recordCanvas(root);
  const ledFromEdge = () =>
    rec.moves.some(
      ([x, y]) => Math.abs(x - edgeX) < 0.5 && Math.abs(y - rowY) < 0.5,
    );
  api.pin(null);
  assert.ok(ledFromEdge(), "the inner frame's row has its leader, docked");
  rec.clear();
  api.pin({ kind: "entity", index: inner });
  assert.ok(
    ledFromEdge(),
    "focused, its leader still starts at the frame's edge",
  );
  const rowEdgeX = -10 * v.scale + v.x + 3 * r;
  assert.ok(
    !rec.moves.some(
      ([x, y]) => Math.abs(x - rowEdgeX) < 0.5 && Math.abs(y - rowY) < 0.5,
    ),
    "not at the row's own edge",
  );
});

test("a range is drawn where the item may stand: a capped strip for one direction, one outlined rectangle for both", async () => {
  const scene = sampleSceneData();
  const { root } = await mountFixture(1000, 600, scene);
  const api = root._layoutView;
  const v = api.view;
  const r = v.ratio;
  const ctx = root.querySelector("canvas").getContext("2d");
  const fills = [];
  const outlines = [];
  const caps = [];
  const isRange = (style) => /rgba\(255, ?255, ?255, ?0\.09\)/.test(style);
  const origFill = ctx.fillRect.bind(ctx);
  ctx.fillRect = (x, y, w, h) => {
    if (isRange(String(ctx.fillStyle))) fills.push([x, y, w, h]);
    return origFill(x, y, w, h);
  };
  const origStrokeRect = ctx.strokeRect.bind(ctx);
  ctx.strokeRect = (x, y, w, h) => {
    if (/rgba\(255, ?255, ?255, ?0\.32\)/.test(String(ctx.strokeStyle))) {
      outlines.push([x, y, w, h]);
    }
    return origStrokeRect(x, y, w, h);
  };
  const origStroke = ctx.stroke.bind(ctx);
  ctx.stroke = (...args) => {
    if (/rgba\(255, ?255, ?255, ?0\.7\)/.test(String(ctx.strokeStyle))) {
      caps.push(1);
    }
    return origStroke(...args);
  };
  const ent = v.data.entities[2];

  // Free up and down only: one strip, as wide as the item (or its glyph),
  // capped at its limits, never an arbitrary pad across.
  ent.overlays = [
    {
      k: "range",
      axes: "y",
      l: [-60, 20, -50, 80],
      p: [-1500, 600, -1200, 2400],
    },
  ];
  api.pin({ kind: "entity", index: 2 });
  assert.equal(fills.length, 1, `one strip (saw ${JSON.stringify(fills)})`);
  const width = Math.max(10 * v.scale, 8 * r);
  assert.ok(
    Math.abs(fills[0][2] - width) < 0.5,
    `the strip is as wide as the item: ${fills[0][2]} vs ${width}`,
  );
  assert.ok(
    Math.abs(fills[0][3] - 60 * v.scale) < 0.5,
    "and as tall as its range",
  );
  assert.equal(caps.length, 1, "its two caps, in one path");
  assert.equal(outlines.length, 0, "no outline on a strip");

  // Free both ways: one rectangle, its edges the four limits, outlined.
  fills.length = 0;
  caps.length = 0;
  ent.overlays = [
    {
      k: "range",
      axes: "xy",
      l: [-80, 20, 40, 80],
      p: [-2400, 600, 1200, 2400],
    },
  ];
  api.pin(null);
  api.pin({ kind: "entity", index: 2 });
  assert.equal(fills.length, 1, "one rectangle, never two crossing bands");
  const [x, y, w, h] = fills[0];
  assert.ok(Math.abs(x - (-80 * v.scale + v.x)) < 0.5, "its left edge");
  assert.ok(Math.abs(w - 120 * v.scale) < 0.5, "its right edge");
  assert.ok(Math.abs(y - (v.y - 80 * v.scale)) < 0.5, "its top edge");
  assert.ok(Math.abs(h - 60 * v.scale) < 0.5, "its bottom edge");
  assert.equal(outlines.length, 1, "outlined, so that it reads on black");
  assert.equal(caps.length, 0, "no caps on a rectangle");
});

test("a via near the viewport's edge keeps both arrows and their labels, though its strip is narrow", async () => {
  // The review's case: a via free up and down only, its strip as wide as
  // itself, its arrows beside it; zoomed in and panned until the via's
  // centre stands 16 px from the left edge, so that its upper arrow falls
  // off the screen unless the view keeps it there.
  const { root } = await mountFixture(1000, 600, sampleSceneData());
  const api = root._layoutView;
  const v = api.view;
  const r = v.ratio;
  const via = v.data.entities[2];
  via.lBox = [-60, 85, -50, 95];
  via.overlays = [
    {
      k: "range",
      axes: "y",
      l: [-60, 80, -50, 100],
      p: [-1500, 2400, -1200, 2900],
    },
    {
      k: "arrow",
      l: [-61, 90, -61, 100],
      p: [-1380, 2650, -1380, 2900],
      label: "↑ row upper (order only)",
    },
    {
      k: "arrow",
      l: [-49, 90, -49, 80],
      p: [-1320, 2650, -1320, 2400],
      label: "↓ row lower (order only)",
    },
  ];
  // 5 px a unit, as in the review: the 10-unit strip is 50 px wide, too
  // narrow to hold an arrow 6 units beside the via's centre.
  api.zoom((5 * r) / v.scale, -55 * v.scale + v.x, v.y - 90 * v.scale);
  api.translate(16 * r - (-55 * v.scale + v.x), 0);
  const centre = -55 * v.scale + v.x;
  assert.ok(Math.abs(centre - 16 * r) < 1, `the via at 16 px (${centre})`);
  assert.ok(-61 * v.scale + v.x < 0, "its upper arrow off the screen");
  // Where each arrow is drawn: its dashed line's start, in the arrows'
  // amber.
  const ctx = v.canvas.getContext("2d");
  const starts = [];
  const origMove = ctx.moveTo.bind(ctx);
  ctx.moveTo = (x, y) => {
    if (String(ctx.strokeStyle).toLowerCase() === "#fde68a") starts.push(x);
    return origMove(x, y);
  };
  api.pin({ kind: "entity", index: 2 });
  assert.ok(starts.length >= 2, `both arrows drawn (${starts})`);
  for (const x of starts) {
    assert.ok(x >= 0 && x <= v.canvas.width, `an arrow on the screen (${x})`);
  }
  const labels = v.lastOverlayTags.map((tag) => tag.text);
  for (const label of [
    "↑ row upper (order only)",
    "↓ row lower (order only)",
  ]) {
    assert.ok(labels.includes(label), `${label} is drawn (saw ${labels})`);
  }
  for (const tag of v.lastOverlayTags) {
    assert.ok(
      tag.x >= 0 && tag.x <= v.canvas.width,
      `${tag.text} on the screen`,
    );
  }
});

test("an ordered list of the focus is one line with a tick at each item, and no label more", async () => {
  const at = (x, y) => [
    [x, y, x, y],
    [x * 30, y * 30, x * 30, y * 30],
  ];
  // Five things from the top down, in two columns, the third the focus, whose
  // limit below is the fourth, and three left to right, the last the focus.
  const down = {
    k: "list",
    things: [
      [-55, 90],
      [-55, 88],
      [-55, 70],
      [-40, 40],
      [-40, 20],
    ].map(([x, y]) => ({ places: [at(x, y)] })),
    at: [2],
    across: false,
  };
  const across = {
    k: "list",
    things: [
      { places: [at(20, 60)] },
      { contacts: true, places: [at(-10, 65), at(0, 65)] },
      { places: [at(-55, 70)] },
    ],
    at: [2],
    across: true,
  };
  const limits = (listed) => [
    {
      k: "arrow",
      l: [-55, 70, -55, 40],
      p: [-1650, 2100, -1650, 1200],
      label: "↓ t_next (order only)",
      listed,
    },
    {
      k: "wall",
      l: [-50, 60, -50, 80],
      p: [-1500, 1800, -1500, 2400],
      label: "hard limit: pair left end",
      horiz: false,
      side: 1,
    },
    {
      k: "badge",
      l: [-55, 70],
      p: [-1650, 2100],
      label: "end_room(m3)",
      tone: "warn",
    },
  ];
  // What a draw of the focus shows: its tags, and the strokes of its lists,
  // from one place to another, by their colour and width.
  const shown = async (overlays, mode) => {
    const scene = sampleSceneData();
    scene.entities[2].overlays = overlays;
    const { root } = await mountFixture(728, 600, scene);
    const api = root._layoutView;
    api.setMode(mode, true);
    const ctx = api.view.canvas.getContext("2d");
    const strokes = [];
    let from = null;
    let to = null;
    const wrap = (name, note) => {
      const own = ctx[name].bind(ctx);
      ctx[name] = (...args) => {
        note(...args);
        return own(...args);
      };
    };
    wrap("beginPath", () => {
      from = null;
      to = null;
    });
    wrap("moveTo", (x, y) => {
      from = [x, y];
    });
    wrap("lineTo", (x, y) => {
      to = [x, y];
    });
    wrap("stroke", () => {
      if (!from || !to || ctx.lineCap !== "round") return;
      const color = String(ctx.strokeStyle).toLowerCase();
      strokes.push({ from, to, color, width: ctx.lineWidth });
    });
    api.pin({ kind: "entity", index: 2 });
    const r = api.view.ratio;
    const at = (x, y) => {
      const v = api.view;
      const u = mode === "logical" ? 1 : 30;
      return [x * u * v.scale + v.x, v.y - y * u * v.scale];
    };
    return { tags: api.view.lastOverlayTags, strokes, r, at };
  };
  const texts = ({ tags }) => Array.from(tags, (t) => t.text).sort();
  const length = (s) => Math.hypot(s.to[0] - s.from[0], s.to[1] - s.from[1]);
  const lies = (s) => Math.abs(s.to[1] - s.from[1]) < 1e-6;
  for (const mode of ["logical", "prop"]) {
    const before = await shown(limits(false), mode);
    assert.equal(before.strokes.length, 0);
    const one = await shown([...limits(true), down], mode);
    // One label less, and nothing written of the list.
    assert.deepEqual(
      texts(one),
      texts(before).filter((t) => !t.includes("t_next")),
    );
    const { r } = one;
    const lit = one.strokes.filter((s) => s.color !== "#000000");
    // Each has a dark edge under it.
    assert.equal(one.strokes.length, 2 * lit.length);
    const [line] = lit.filter((s) => !lies(s));
    const ticks = lit.filter(lies);
    assert.equal(lit.length, 6, mode);
    assert.equal(ticks.length, 5, mode);
    // The line runs from the first tick to the last, beside every item.
    const ys = ticks.map((s) => s.from[1]);
    assert.ok(
      Math.abs(Math.min(...ys) - Math.min(line.from[1], line.to[1])) < 1,
    );
    assert.ok(
      Math.abs(Math.max(...ys) - Math.max(line.from[1], line.to[1])) < 1,
    );
    // The focus's tick alone is white, thicker, and passes the line.
    const own = ticks.filter((s) => s.color === "#ffffff");
    assert.equal(own.length, 1, mode);
    for (const tick of ticks) {
      const past = Math.abs(tick.to[0] - line.from[0]);
      if (tick === own[0]) {
        assert.ok(tick.width > line.width && past > 5 * r, mode);
      } else {
        assert.equal(tick.color, "#fde68a");
        assert.ok(past < 1e-6, mode);
      }
    }
    // Longer ticks from the column further away.
    const others = ticks.filter((s) => s !== own[0]).map(length);
    assert.ok(Math.max(...others) > Math.min(...others) + 5 * r, mode);
    // The labels that stay are clear of the line and its ticks.
    for (const tag of one.tags) {
      for (const s of lit) {
        const apart =
          Math.max(s.from[0], s.to[0]) <= tag.x - tag.w / 2 ||
          Math.min(s.from[0], s.to[0]) >= tag.x + tag.w / 2 ||
          Math.max(s.from[1], s.to[1]) <= tag.y - tag.h / 2 ||
          Math.min(s.from[1], s.to[1]) >= tag.y + tag.h / 2;
        assert.ok(apart, `${mode}: ${tag.text}`);
      }
    }

    // Two lists: a line each, and of two in one direction side by side.
    const both = await shown([...limits(true), down, across], mode);
    assert.deepEqual(texts(both), texts(one));
    assert.equal(both.strokes.length, 2 * (6 + 5), mode);
    const twice = await shown([...limits(true), down, down], mode);
    const xs = twice.strokes
      .filter((s) => s.color !== "#000000" && !lies(s))
      .map((s) => s.from[0]);
    assert.equal(xs.length, 2);
    assert.ok(Math.abs(xs[0] - xs[1]) >= 5 * r, `${mode}: ${xs}`);
  }
  // Mask shows no single via: no line, and the limits as without the list.
  const plain = await shown(limits(false), "mask");
  const mask = await shown([...limits(true), down], "mask");
  assert.deepEqual(texts(mask), texts(plain));
  assert.equal(mask.strokes.length, 0);

  // A list's contact, high as it is, is outlined and the labels are placed clear
  // of it, and it has a tick that can be seen where the line has little room.
  const tall = (top) => ({
    k: "list",
    things: [
      {
        places: [
          [
            [-40, 2, -40, top],
            [-1200, 60, -1200, top * 30],
          ],
        ],
      },
      {
        contacts: true,
        places: [
          [
            [-12, 30, -8, 78],
            [-360, 900, -240, 2340],
          ],
        ],
      },
    ],
    at: [0],
    across: true,
  });
  const badge = {
    k: "badge",
    l: [-10, 50],
    p: [-300, 1500],
    label: "mirror_x",
    tone: "warn",
  };
  for (const mode of ["logical", "prop"]) {
    for (const top of [80, 29]) {
      const drawn = await shown([badge, tall(top)], mode);
      const { tags, strokes, r, at: place } = drawn;
      const [x0, y1] = place(-12, 30);
      const [x1, y0] = place(-8, 78);
      const [tag] = tags;
      assert.ok(
        tag.x + tag.w / 2 <= x0 ||
          tag.x - tag.w / 2 >= x1 ||
          tag.y + tag.h / 2 <= y0 ||
          tag.y - tag.h / 2 >= y1,
        `${mode}: ${JSON.stringify(tag)}`,
      );
      const ticks = strokes.filter((s) => s.color !== "#000000" && !lies(s));
      assert.equal(ticks.length, 2);
      for (const s of ticks) assert.ok(length(s) >= 4.9 * r, `${length(s)}`);
    }
  }
});

test("in Mask a limit that a list's line stands for lights, and a pinned point is marked", async () => {
  const outlined = async (change) => {
    const scene = sampleSceneData();
    change(scene.entities[2]);
    // The focus itself has no metal.
    scene.pPolys = scene.pPolys.filter((p) => p[4] !== 2);
    const { root } = await mountFixture(728, 600, scene);
    const api = root._layoutView;
    api.setMode("mask", true);
    const rec = recordCanvas(root);
    api.pin({ kind: "entity", index: 2 });
    return {
      lit: rec.strokes.some((s) => s.style === "#fde68a"),
      marked: rec.rects.some((s) => s.style === "#ffffff"),
    };
  };
  const plain = await outlined((e) => {
    e.overlays = [];
  });
  assert.deepEqual(plain, { lit: false, marked: true });
  // Another item of its list has metal and stays dim, and the mark stays.
  const listed = await outlined((e) => {
    e.overlays = [];
    e.listed = [1];
  });
  assert.deepEqual(listed, plain);
  // The same, whose track is its nearest limit.
  const limit = await outlined((e) => {
    e.overlays = [];
    e.listed = [1];
    e.maskNbrs = [1];
  });
  assert.equal(limit.lit, true);
});

// Two frames side by side, `core` and `comp`, the first the sample's left half.
function twoFrames() {
  const scene = sampleSceneData();
  const frame = (name, x0, x1) => ({
    name,
    l: [x0, 0, x1, 100],
    p: [x0 * 30, 0, x1 * 30, 3000],
    lAxis: 0,
    pAxis: 0,
  });
  scene.frames = [frame("core", -100, 0), frame("comp", 0, 100)];
  // A track of `comp`, whose wire starts right of its frame's edge.
  const inner = scene.entities.length;
  scene.entities.push({ ...scene.entities[1], name: "t_in", mates: [] });
  scene.trackHeaders.push({
    ...scene.trackHeaders[0],
    entity: inner,
    name: "t_in",
    lx: 20,
    ly: 40,
    px: 600,
    py: 1200,
    frameLx: 0,
    framePx: 0,
  });
  return { scene, inner };
}

test("every frame's tracks are named in the left margin, and no name stands in the drawing", async () => {
  const { scene } = twoFrames();
  for (const mode of ["logical", "prop"]) {
    const { root } = await mountFixture(1000, 600, scene);
    const api = root._layoutView;
    api.setMode(mode, true);
    const v = api.view;
    const r = v.ratio;
    const u = mode === "logical" ? 1 : 30;
    const at = (x, y) => [x * u * v.scale + v.x, v.y - y * u * v.scale];
    const ctx = v.canvas.getContext("2d");
    const texts = [];
    const fillText = ctx.fillText.bind(ctx);
    ctx.fillText = (text, x, y) => {
      texts.push({ text, x, y, align: ctx.textAlign });
      return fillText(text, x, y);
    };
    const rec = recordCanvas(root);
    api.pin(null);
    const [left, top] = at(-100, 100);
    const [right, bottom] = at(100, 0);
    const names = texts.filter((t) => ["t_x", "t_in"].includes(t.text));
    assert.equal(names.length, 2, mode);
    for (const { x, align } of names) {
      assert.equal(align, "right");
      assert.ok(x < left, `${mode}: ${x} ${left}`);
    }
    const inside = texts.filter(
      (t) => t.x > left && t.x < right && t.y > top && t.y < bottom,
    );
    assert.deepEqual(inside, [], mode);
    // The other frame's track is led to from its frame's edge, at its height.
    const [edge, y] = at(0, 40);
    assert.ok(
      rec.moves.some(
        (p) =>
          Math.abs(p[0] - (edge - 2 * r)) < 0.5 && Math.abs(p[1] - y) < 0.5,
      ),
      mode,
    );
  }
});

test("a track is led to from its frame's edge, and lit from its wire, dotted", async () => {
  // `t_in`'s wire starts at 20, right of its frame's edge at 0, and in the second
  // case at -30, left of it.
  for (const start of [20, -30]) {
    const { scene, inner } = twoFrames();
    Object.assign(scene.trackHeaders[1], { lx: start, px: start * 30 });
    const { root } = await mountFixture(1000, 600, scene);
    const api = root._layoutView;
    const v = api.view;
    const ctx = v.canvas.getContext("2d");
    let strokes = [];
    let from = null;
    let dash = [];
    const wrap = (name, note) => {
      const own = ctx[name].bind(ctx);
      ctx[name] = (...args) => {
        note(...args);
        return own(...args);
      };
    };
    wrap("beginPath", () => {
      from = null;
    });
    wrap("moveTo", (...at) => {
      from ??= at;
    });
    wrap("setLineDash", (d) => {
      dash = d;
    });
    wrap("stroke", () => {
      const color = String(ctx.strokeStyle).toLowerCase();
      if (from) strokes.push({ from, color, dotted: dash.length > 0 });
    });
    const r = v.ratio;
    // At the fitted zoom, and docked, zoomed in about the frames' boundary.
    for (const zoom of [1, 6]) {
      api.zoom(zoom, -5 * v.scale + v.x, v.y - 40 * v.scale);
      assert.equal(-100 * v.scale + v.x < 0, zoom === 6);
      const y = v.y - 40 * v.scale;
      const x = (at) => at * v.scale + v.x;
      const leaders = (focus) => {
        strokes = [];
        api.pin(focus);
        return strokes.filter((s) => Math.abs(s.from[1] - y) < 0.5);
      };
      const near = (s, at) => Math.abs(s.from[0] - at) < 0.5;
      const idle = leaders(null);
      // One faint dotted line and no halo.
      assert.equal(idle.length, 1, `${start} ${zoom}`);
      assert.ok(idle[0].dotted);
      assert.ok(near(idle[0], x(Math.min(0, start)) - 2 * r));
      for (const [focus, color] of [
        [{ kind: "entity", index: inner }, "#ffffff"],
        [{ kind: "net", index: 0 }, GOLD],
      ]) {
        const lit = leaders(focus).filter((s) => near(s, x(start) - 3 * r));
        assert.equal(lit.length, 2, `${start} ${zoom} ${color}`);
        assert.equal(lit[0].dotted, false);
        assert.deepEqual([lit[1].color, lit[1].dotted], [color, true]);
      }
      // Dimmed where something else is in focus.
      const [dim] = leaders({ kind: "entity", index: 0 });
      assert.notEqual(dim.color, idle[0].color);
    }

    // The same of a lit track of the leftmost frame, and with the frame's edge
    // off the screen.
    const lit = (index, start, ly) => {
      const [x, y] = [start * v.scale + v.x - 3 * r, v.y - ly * v.scale];
      strokes = [];
      api.pin({ kind: "entity", index });
      return strokes
        .filter(
          (s) => Math.abs(s.from[0] - x) < 0.5 && Math.abs(s.from[1] - y) < 0.5,
        )
        .map((s) => s.dotted);
    };
    if (start > 0) {
      root.querySelector(".fit").click();
      api.zoom(4, 20 * v.scale + v.x, v.y - 40 * v.scale);
      api.translate(-(v.x + 5 * r), 0);
      const wire = 20 * v.scale + v.x;
      assert.ok(v.x < 0 && wire > 30 * r && wire < v.canvas.width);
      assert.deepEqual(lit(inner, 20, 40), [false, true]);
    }
    root.querySelector(".fit").click();
    assert.deepEqual(lit(1, -60, 90), [false, true]);
  }
});

test("the items of the focus's list are drawn over the leaders that cross them", async () => {
  const { scene } = twoFrames();
  // The scene's via, an entity of its own at the height of the other frame's
  // track, whose leader crosses it.
  const via = scene.entities.length;
  scene.entities.push({ ...scene.entities[1], name: "v", kind: "via" });
  scene.vias = [{ ...scene.vias[0], entity: via, kind: "via" }];
  scene.trackHeaders[1].ly = scene.vias[0].ly;
  // What a draw does last of the via's glyph and of the track's name, which
  // follows its leader, and how often the via can be hit.
  const drawn = async (listed) => {
    scene.entities[2].listed = listed;
    const { root } = await mountFixture(728, 600, scene);
    const api = root._layoutView;
    const ctx = api.view.canvas.getContext("2d");
    const calls = [];
    const fillText = ctx.fillText.bind(ctx);
    ctx.fillText = (text, ...at) => {
      if (text === "t_in") calls.push("name");
      return fillText(text, ...at);
    };
    const strokeRect = ctx.strokeRect.bind(ctx);
    ctx.strokeRect = (...box) => {
      if (String(ctx.strokeStyle).toLowerCase() === "#fde68a") {
        calls.push("glyph");
      }
      return strokeRect(...box);
    };
    api.pin({ kind: "entity", index: 2 });
    const hits = api.view.hitTargets.filter(
      (ht) => ht.index === via && ht.x1 - ht.x0 < 15 * api.view.ratio,
    );
    return [calls.at(-1), hits.length];
  };
  assert.deepEqual(await drawn([via]), ["glyph", 1]);
  assert.deepEqual(await drawn([]), ["name", 1]);
});

test("the inspector picks the hovered item out in its list's text", async () => {
  const scene = sampleSceneData();
  scene.entities[2].heldBy = ["2 of 3 in `top_to_bottom(a, **b**, c)`."];
  const { window, root } = await mountFixture(728, 600, scene);
  root._layoutView.pin({ kind: "entity", index: 2 });
  await tick(window);
  const code = [...root.querySelectorAll(".inspector code")].find((el) =>
    el.textContent.startsWith("top_to_bottom"),
  );
  assert.equal(code.textContent, "top_to_bottom(a, b, c)");
  assert.equal(code.querySelector("strong").textContent, "b");
});

test("frames' names stand together under the drawing, clear of each other", async () => {
  const scene = sampleSceneData();
  // Three side by side, the middle one beside the middle of the first, its name
  // too long to stand between its neighbours', and the outer ones narrower than
  // their names, at the drawing's edges.
  scene.frames = [
    { name: "first", l: [-98, 0, -90, 100], p: [-2940, 0, -2700, 3000] },
    {
      name: "a_middle_one",
      l: [-88, 40, -10, 60],
      p: [-2640, 1200, -300, 1800],
    },
    { name: "last", l: [90, 20, 98, 90], p: [2700, 600, 2940, 2700] },
  ];
  // Wires run under all of them.
  scene.cellL = [-100, -10, 100, 110];
  scene.cellP = [-3000, -300, 3000, 3300];
  const { root } = await mountFixture(728, 600, scene);
  const api = root._layoutView;
  const v = api.view;
  const ctx = v.canvas.getContext("2d");
  let names = [];
  const fillText = ctx.fillText.bind(ctx);
  ctx.fillText = (text, x, y) => {
    if (String(text).startsWith("frame: ")) {
      const half = ctx.measureText(text).width / 2;
      names.push({ x0: x - half, x1: x + half, y });
    }
    return fillText(text, x, y);
  };
  for (const mode of ["logical", "prop"]) {
    api.setMode(mode, true);
    api.pin({ kind: "entity", index: 0 });
    names = [];
    api.pin(null);
    names = names.slice(-3);
    assert.equal(names.length, 3);
    const u = mode === "logical" ? 1 : 30;
    const lowest = v.y + 10 * u * v.scale;
    const [left, right] = [-100, 100].map((x) => x * u * v.scale + v.x);
    names.forEach(({ x0, x1, y }, i) => {
      assert.ok(y > lowest && y < lowest + 30 * v.ratio, `${mode} ${i}: ${y}`);
      assert.ok(x0 >= left - 0.5 && x1 <= right + 0.5, `${mode} ${i}: ${x0}`);
    });
    for (const [a, b] of [
      [names[0], names[1]],
      [names[1], names[2]],
    ]) {
      assert.ok(a.x1 < b.x0 || Math.abs(a.y - b.y) >= 9 * v.ratio);
    }
    assert.notEqual(names[0].y, names[1].y);
  }
});

test("overlay tags never overlap on opposing vertical arrows or dense open-order statements", async () => {
  const scene = sampleSceneData();
  // Opposing vertical arrows like `t_outp_outn_pmos`.
  scene.entities[1].overlays = [
    { k: "range", l: [-60, 40, 60, 70], p: [-1800, 1200, 1800, 2100] },
    {
      k: "arrow",
      l: [-10, 55, -10, 68],
      p: [-300, 1650, -300, 2040],
      label: "↑ t_upper (order only)",
    },
    {
      k: "arrow",
      l: [10, 55, 10, 42],
      p: [300, 1650, 300, 1260],
      label: "↓ t_lower (order only)",
    },
  ];
  // Dense 40-arrow statement like `Solver-chosen open orders`.
  scene.statements.push({
    id: "ord-dense",
    kind: "order_taken",
    badge: "ORD",
    title: "Solver-chosen open orders (40)",
    source: "",
    why: "",
    detail: "Dense open orders.",
    nets: [],
    devices: [],
    entities: [],
    overlays: Array.from({ length: 40 }, (_, i) => ({
      k: "arrow",
      l: [
        -80 + (i % 8) * 14,
        15 + Math.floor(i / 8) * 14,
        -66 + (i % 8) * 14,
        28 + Math.floor(i / 8) * 14,
      ],
      p: [
        -2400 + (i % 8) * 420,
        450 + Math.floor(i / 8) * 420,
        -1980 + (i % 8) * 420,
        840 + Math.floor(i / 8) * 420,
      ],
      label: i % 2 === 0 ? "below" : "left_of",
    })),
  });

  const { window, root } = await mountFixture(1000, 600, scene);
  const api = root._layoutView;
  const assertNoOverlaps = (tags, label) => {
    for (let i = 0; i < tags.length; i++) {
      for (let j = i + 1; j < tags.length; j++) {
        const a = tags[i];
        const b = tags[j];
        const ox = (a.w + b.w) * 0.5 - Math.abs(a.x - b.x);
        const oy = (a.h + b.h) * 0.5 - Math.abs(a.y - b.y);
        assert.ok(
          ox <= 0.5 || oy <= 0.5,
          `${label}: tags "${a.text}" and "${b.text}" overlap (ox=${ox.toFixed(1)}, oy=${oy.toFixed(1)})`,
        );
      }
    }
  };

  // 1. Track with opposing vertical arrows: both labels placed, zero overlap.
  api.pin({ kind: "entity", index: 1 });
  assert.equal(api.view.lastOverlayTags.length, 2);
  assertNoOverlaps(api.view.lastOverlayTags, "opposing arrows");

  // 2. Dense 40-arrow statement: renders compact visual icon pills with zero
  // overlaps and an icon key in the inspector below.
  api.pin({ kind: "statement", index: 1 });
  await tick(window);
  assert.ok(
    api.view.lastOverlayTags.length > 0,
    `dense statement places compact icon pills (got ${api.view.lastOverlayTags.length})`,
  );
  assert.ok(
    api.view.lastOverlayTags.every((t) => Array.isArray(t.icons) && t.w <= 16),
    "dense open-order overlays use compact icon pills instead of wide text",
  );
  assertNoOverlaps(api.view.lastOverlayTags, "dense open orders");
  const keyItems = [
    ...root.querySelectorAll(".inspector .icon-key > span"),
  ].map((s) => s.textContent);
  assert.deepEqual(keyItems, ["left_of", "below"]);
});

test("Mask -> Logical morphs as Proportional -> Logical does, compact statement buttons use pill-only class, and 1-finger touches leave vertical scroll native", async () => {
  const { window, root } = await mountFixture(700, 560);
  const api = root._layoutView;

  // Compact mode statement chips get `.stmt-btn` so CSS hides the long title.
  root.querySelector('.tabs button[data-tab="statements"]').click();
  await tick(window);
  const stmtBtns = root.querySelectorAll(".panel .row-btn.stmt-btn");
  assert.equal(stmtBtns.length, 1, "statement chip carries .stmt-btn class");

  // Install a rAF spy: Mask -> Logical schedules frames, as Proportional ->
  // Logical and Logical -> Proportional do.
  api.setMode("mask", true);
  let rafCount = 0;
  window.requestAnimationFrame = () => {
    rafCount += 1;
    return rafCount;
  };
  api.setMode("logical", false);
  assert.equal(api.view.mode, "logical");
  assert.equal(api.view.animating, true, "Mask -> Logical is a morph");
  assert.equal(api.view.modeT, 1, "which starts at Mask's end");
  assert.ok(rafCount > 0, "Mask -> Logical animates");

  api.setMode("prop", true);
  rafCount = 0;
  api.setMode("logical", false);
  assert.equal(api.view.animating, true);
  assert.ok(rafCount > 0, "Proportional -> Logical animates");

  api.setMode("logical", true);
  rafCount = 0;
  api.setMode("prop", false);
  assert.ok(rafCount > 0, "Logical -> Proportional animates cleanly");

  // 1-finger touch events are left untouched for native scrolling (no minor jump),
  // while 2-finger pinch/drag zooms and pans both axes.
  api.setMode("logical", true);
  const scroller = root.querySelector(".scroller");
  const dispatchTouches = (type, touches) => {
    const ev = new window.Event(type, { bubbles: true, cancelable: true });
    ev.touches = touches;
    scroller.dispatchEvent(ev);
    return ev.defaultPrevented;
  };
  const cx = 0 * api.view.scale + api.view.x;
  const cy = api.view.y - 50 * api.view.scale;
  api.zoom(4, cx, cy);
  const yBefore = api.view.y;
  assert.equal(
    dispatchTouches("touchstart", [{ clientX: 100, clientY: 100 }]),
    false,
    "1-finger touchstart is not prevented",
  );
  assert.equal(
    dispatchTouches("touchmove", [{ clientX: 100, clientY: 140 }]),
    false,
    "1-finger touchmove is not prevented (no JS jump)",
  );
  dispatchTouches("touchend", []);
  assert.equal(
    api.view.y,
    yBefore,
    "1-finger vertical touch does not jump view.y in JS",
  );

  // 2-finger vertical drag pans view.y smoothly.
  dispatchTouches("touchstart", [
    { clientX: 100, clientY: 100 },
    { clientX: 200, clientY: 100 },
  ]);
  assert.equal(
    dispatchTouches("touchmove", [
      { clientX: 100, clientY: 150 },
      { clientX: 200, clientY: 150 },
    ]),
    true,
  );
  dispatchTouches("touchend", []);
  assert.ok(
    api.view.y > yBefore + 10,
    `2-finger vertical drag panned view.y (before=${yBefore}, after=${api.view.y})`,
  );
});

test("Safari trackpad pinches share the layout camera with touch and wheel zoom", async () => {
  const { window, root, sr } = await mountFixture(1000, 600, null, {
    shadow: true,
  });
  const { view } = root._layoutView;
  const stage = sr.querySelector(".scroller");
  const bar = sr.querySelector(".bar");
  const initialScale = view.scale;
  const x = view.canvas.width / 2 + 12;
  const y = view.canvas.height / 2 - 8;
  const world = () => [(x - view.x) / view.scale, (y - view.y) / view.scale];
  const before = world();
  const dispatch = (target, type, props) => {
    const event = new window.Event(type, {
      bubbles: true,
      composed: true,
      cancelable: true,
    });
    Object.assign(event, props);
    return target.dispatchEvent(event);
  };
  const wheel = (options) =>
    stage.dispatchEvent(
      new window.WheelEvent("wheel", {
        bubbles: true,
        cancelable: true,
        deltaY: -100,
        clientX: x,
        clientY: y,
        ...options,
      }),
    );
  const assertScale = (factor) =>
    assert.ok(Math.abs(view.scale / initialScale - factor) < 1e-8);

  stage.dispatchEvent(
    new window.MouseEvent("mousemove", { clientX: x, clientY: y }),
  );
  assert.equal(dispatch(stage, "gesturestart", { scale: 1 }), false);
  assert.equal(dispatch(stage, "gesturechange", { scale: 1.5 }), false);
  assertScale(1.5);
  assert.equal(
    dispatch(view.canvas, "gesturechange", {
      scale: 2,
      clientX: x,
      clientY: y,
    }),
    false,
  );
  assertScale(2);
  for (const [index, coordinate] of world().entries()) {
    assert.ok(
      Math.abs(coordinate - before[index]) < 1e-8,
      "pointer stays anchored",
    );
  }
  assert.equal(wheel({ ctrlKey: true }), false, "synthetic wheel is prevented");
  assertScale(2);
  assert.equal(wheel({}), true, "ordinary scrolling remains native");
  dispatch(window, "gestureend", {});
  assert.equal(wheel({ ctrlKey: true }), false);
  assertScale(2 * Math.exp(0.5));

  sr.querySelector(".fit").click();
  assert.equal(dispatch(bar, "gesturestart", { scale: 1 }), false);
  assert.equal(dispatch(bar, "gesturechange", { scale: 2 }), false);
  assert.equal(dispatch(bar, "gestureend", {}), false);
  assertScale(1);

  const touch = { clientX: x, clientY: y };
  dispatch(stage, "touchstart", { touches: [touch] });
  dispatch(stage, "gesturestart", { scale: 1 });
  dispatch(stage, "gesturechange", { scale: 2 });
  assertScale(1);
  dispatch(bar, "touchend", { touches: [] });
  dispatch(stage, "gesturechange", { scale: 2 });
  assertScale(1);
  dispatch(stage, "gesturestart", { scale: 1 });
  dispatch(stage, "gesturechange", { scale: 1.5 });
  assertScale(1.5);
  window.close();
});

test("empty layers are hidden, disabled, and tagged 'empty' in Logical/Prop and Mask modes", async () => {
  const scene = sampleSceneData();
  // Add an unused layer (index 3) with zero geometry in Logical/Prop.
  scene.layers.push([
    94,
    20,
    "pplus (psdm.drawing)",
    "#9900e6",
    "#9900e6",
    1,
    0,
    1,
    "",
    0,
    0,
    null,
    [3],
    3,
  ]);
  // Add an unused text-only layer in Mask mode.
  scene.mask.layers.push([
    68,
    5,
    "met1.label",
    "#ffffff",
    "#ffffff",
    1,
    0,
    1,
    "",
    0,
    0,
    null,
    [99],
    1,
  ]);

  const { window, root } = await mountFixture(1000, 600, scene);
  const api = root._layoutView;
  const rows = [...root.querySelectorAll(".panel .layer-row")];
  assert.equal(rows.length, 4);

  const emptyRow = rows[3];
  assert.ok(emptyRow.classList.contains("empty"), "unused layer gets .empty");
  assert.ok(
    emptyRow.classList.contains("hidden"),
    "unused layer hidden by default",
  );
  assert.equal(emptyRow.querySelector(".empty-tag").textContent, "empty");
  const cb = emptyRow.querySelector("input[type=checkbox]");
  assert.equal(cb.disabled, true, "empty layer checkbox is disabled");
  assert.equal(cb.checked, false, "empty layer checkbox is unchecked");

  // Attempting to change an empty layer cannot make it visible.
  cb.checked = true;
  cb.dispatchEvent(new window.Event("change"));
  await tick(window);
  assert.equal(api.view.data.layers[3].visible, false);

  // Hovering the empty layer explains why in the inspector.
  emptyRow.dispatchEvent(new window.Event("mouseenter"));
  await tick(window);
  assert.match(root.querySelector(".inspector").textContent, /empty/i);
  assert.match(
    root.querySelector(".inspector").textContent,
    /No geometry on this layer/,
  );

  // Switching to Mask mode marks the unused mask label layer as empty too.
  api.setMode("mask", true);
  await tick(window);
  const maskRows = [...root.querySelectorAll(".panel .layer-row")];
  assert.equal(maskRows.length, 2);
  assert.equal(maskRows[0].classList.contains("empty"), false);
  assert.equal(maskRows[1].classList.contains("empty"), true);
  assert.equal(maskRows[1].querySelector("input").disabled, true);
});

test("Mask mode highlights full net polygons (including shared-track wires), net-only statements like single_cuts, and entity-scoped badge statements like cut_rooms", async () => {
  const scene = sampleSceneData();
  // Shared multi-net track (`ent.net = null`, matching StrongARM's `t_outp_outn`):
  // `t_x` carries net 0 on the left half and symmetry mate net 1 (`out`) on the right.
  scene.entities[1].net = null;
  scene.nets.push({
    name: "out",
    role: "OUT",
    dir: "out",
    color: "#38bdf8",
    mate: "x",
    rules: [],
    devices: [],
  });
  scene.entities.push({
    name: "v0",
    kind: "via",
    title: "Via `v0` (x)",
    source: "",
    net: 0,
    device: null,
    layer: 2,
    anchored: false,
    freedom: "free",
    lBox: [-59, 86, -51, 94],
    // Deliberately wider than the lowered polygon below so the gold-edge check
    // at (-800, 2600) verifies polygon highlighting rather than the pBox fallback.
    pBox: [-1100, 2250, -200, 2950],
    detail: "Via v0.",
    heldBy: [],
    leftOpen: [],
    propNote: "Cut choice: 2×X (free, `c0`).",
    mates: [],
    nbrs: [],
    unord: [],
    statements: [],
    overlays: [],
  });
  scene.pPolys = [
    [0, [[-2500, 300, 2500, 300, 2500, 1500, -2500, 1500]], null, 0, 0],
    // Net 0 (`x`) lowered M2 track spanning x = -1500..200, y = 2400..2800:
    [2, [[-1500, 2400, 200, 2400, 200, 2800, -1500, 2800]], 0, null, 1],
    // Net 1 (`out`, symmetry mate) lowered M2 track spanning x = 800..2200, y = 2400..2800:
    [2, [[800, 2400, 2200, 2400, 2200, 2800, 800, 2800]], 1, null, 1],
    // Via `v0` (entity 3) lowered M2 pad spanning x = -800..-500, y = 2450..2750:
    [2, [[-800, 2450, -500, 2450, -500, 2750, -800, 2750]], 0, null, 3],
  ];
  scene.pMerged = [
    [0, [[-2500, 300, 2500, 300, 2500, 1500, -2500, 1500]], null, 0, null],
    [2, [[-1500, 2400, 200, 2400, 200, 2800, -1500, 2800]], 0, null, null],
    [2, [[800, 2400, 2200, 2400, 2200, 2800, 800, 2800]], 1, null, null],
  ];
  scene.statements.push(
    {
      id: "single-cuts-0",
      kind: "single_cuts",
      badge: "1×",
      title: "single_cuts([x])",
      source: "",
      why: "",
      detail: "Allows single-cut vias on [x].",
      nets: [0],
      devices: [],
      entities: [],
      overlays: [],
    },
    {
      id: "solver-rooms",
      kind: "cut_rooms",
      badge: "CUT",
      title: "Solver via-cut choices (1)",
      source: "",
      why: "",
      detail: "Lowering decided 1 via cut room(s): c0: 2×X (free).",
      nets: [],
      devices: [],
      entities: [3],
      overlays: [
        {
          k: "badge",
          l: [-55, 90],
          p: [-650, 2600],
          label: "2×X",
          tone: "info",
        },
      ],
    },
  );

  const { root } = await mountFixture(1000, 600, scene);
  const api = root._layoutView;
  api.setMode("mask", true);

  const canvas = root.querySelector("canvas");
  const ctx = canvas.getContext("2d");
  const hasColorNear = (wx, wy, pred) => {
    const sx = Math.round(wx * api.view.scale + api.view.x);
    const sy = Math.round(api.view.y - wy * api.view.scale);
    const img = ctx.getImageData(
      Math.max(0, sx - 12),
      Math.max(0, sy - 12),
      25,
      25,
    ).data;
    for (let k = 0; k < img.length; k += 4) {
      if (pred(img[k], img[k + 1], img[k + 2])) return true;
    }
    return false;
  };
  // Bright gold outline (`#facc15` = 250, 204, 21) and sky-blue mate (`#93c5fd` = 147, 197, 253).
  const isGold = (r, g, b) => r > 200 && g > 160 && b < 80;
  const isMateBlue = (r, g, b) => r > 100 && r < 190 && g > 155 && b > 210;

  // 1. Net focus in Mask mode highlights the shared-track M2 wire at x=-400
  //    (outside column `x_col`'s box!) AND highlights symmetry mate `out` at x=1500.
  api.pin({ kind: "net", index: 0 });
  assert.equal(
    hasColorNear(-400, 2800, isGold),
    true,
    "Mask net focus traces lowered shared-track wire edge in gold, not just vias",
  );
  assert.equal(
    hasColorNear(1500, 2800, isMateBlue),
    true,
    "Mask net focus traces symmetry mate net edge in sky blue",
  );

  // 2. `single_cuts` (net-only statement, no overlays/entities) highlights net 0 in Mask mode.
  api.pin({ kind: "statement", index: 1 });
  assert.equal(
    hasColorNear(-400, 2800, isGold),
    true,
    "Mask single_cuts statement highlights its target nets' lowered polygons",
  );

  // 3. `cut_rooms` statement highlights its via entity AND places its cut-choice badge in Mask mode.
  //    Sample the via pad edge at (-800, 2600).
  api.pin({ kind: "statement", index: 2 });
  assert.equal(
    hasColorNear(-800, 2600, isGold),
    true,
    "Mask cut_rooms statement highlights its via entity's lowered polygon",
  );
  assert.equal(api.view.lastOverlayTags.length, 1);
  assert.equal(api.view.lastOverlayTags[0].text, "2×X");
});

test("Proportional <-> Mask preserves exact camera without vertical shift and via hover keeps nearby traces seamless", async () => {
  const scene = sampleSceneData();
  // Add a nearby trace on net 1 split across two abutting entities in `pPolys`
  // (seam at x = 500) that is seamlessly merged in `pMerged`.
  scene.nets.push({
    name: "y",
    role: "INT",
    dir: "",
    color: "#38bdf8",
    mate: "",
    rules: [],
    devices: [],
  });
  scene.entities.push(
    {
      name: "t_y_a",
      kind: "track",
      title: "Track `t_y_a` (y)",
      source: "",
      net: 1,
      device: null,
      layer: 2,
      anchored: true,
      freedom: "anchored",
      lBox: [-40, 60, 10, 70],
      pBox: [-1000, 1800, 500, 2100],
      detail: "",
      mates: [],
      nbrs: [],
      unord: [],
      statements: [],
      overlays: [],
    },
    {
      name: "t_y_b",
      kind: "via",
      title: "Via `t_y_b`",
      source: "",
      net: 1,
      device: null,
      layer: 2,
      anchored: true,
      freedom: "anchored",
      lBox: [10, 60, 40, 70],
      pBox: [500, 1800, 1500, 2100],
      detail: "",
      mates: [],
      nbrs: [],
      unord: [],
      statements: [],
      overlays: [],
    },
  );
  scene.pPolys.push(
    [2, [[-1000, 1800, 500, 1800, 500, 2100, -1000, 2100]], 1, null, 3],
    [2, [[500, 1800, 1500, 1800, 1500, 2100, 500, 2100]], 1, null, 4],
  );
  scene.pMerged = [
    ...scene.pPolys.slice(0, 3),
    [2, [[-1000, 1800, 1500, 1800, 1500, 2100, -1000, 2100]], 1, null, null],
  ];

  const { root } = await mountFixture(1000, 600, scene);
  const api = root._layoutView;
  const legend = root.querySelector(".legend");

  // 1. Zoomed Proportional <-> Mask preserves exact (x, y, scale) and keeps
  //    legend layout height stable (`visibility: hidden`, not `display: none`).
  api.setMode("prop", true);
  api.zoom(2.5, 400, 120);
  // Pan right up against Proportional's top margin (worst case for margin jump).
  api.translate(0, 1000);
  const propX = api.view.x;
  const propY = api.view.y;
  const propS = api.view.scale;
  api.setMode("mask", true);
  assert.notEqual(
    legend.style.display,
    "none",
    "Mask mode keeps legend in flow so canvas height never jumps",
  );
  assert.equal(legend.style.visibility, "hidden");
  assert.ok(
    Math.abs(api.view.x - propX) < 1e-6 &&
      Math.abs(api.view.y - propY) < 1e-6 &&
      Math.abs(api.view.scale - propS) < 1e-9,
    `Prop -> Mask must not shift camera (before=${propX},${propY} after=${api.view.x},${api.view.y})`,
  );
  api.setMode("prop", true);
  assert.equal(legend.style.visibility, "");
  assert.ok(
    Math.abs(api.view.x - propX) < 1e-6 && Math.abs(api.view.y - propY) < 1e-6,
    `Mask -> Prop must not shift camera (before=${propX},${propY} after=${api.view.x},${api.view.y})`,
  );

  // 2. Hovering/pinning a via on net 0 keeps nearby net 1's dimmed M2 trace
  //    drawn from `pMerged` with zero interior stroke seam at x = 500.
  api.setMode("prop", true);
  root.querySelector(".fit").click();
  const canvas = root.querySelector("canvas");
  const ctx = canvas.getContext("2d");
  // Sample the interior of net 1's merged M2 rect along x = 500 (seam in pPolys)
  // vs x = 0 (far from seam): both must match because `pMerged` is drawn.
  api.pin({ kind: "entity", index: 2 });
  const seamX = Math.round(500 * api.view.scale + api.view.x);
  const midX = Math.round(0 * api.view.scale + api.view.x);
  const midY = Math.round(api.view.y - 1950 * api.view.scale);
  const seamPx = ctx.getImageData(seamX, midY, 1, 1).data;
  const midPx = ctx.getImageData(midX, midY, 1, 1).data;
  // Layer 2 frame stroke is bright `#f9a8d4` (dimmed ~130, 87, 110); interior
  // fill is stipple/translucent `#ec4899` (dimmed ~43, 13, 28). A seam at x=500
  // would produce bright pink stroke pixels (`g > 60 && b > 80`) where midX has none.
  assert.ok(
    seamPx[1] <= midPx[1] + 20 && seamPx[2] <= midPx[2] + 20,
    `nearby trace must stay seamless when hovering a via (seam=${[...seamPx]} vs mid=${[...midPx]})`,
  );
});

test("a zoom of 128 times the fit carries unchanged among Mask, Proportional and Interface", async () => {
  const { window, root } = await mountFixture(
    1000,
    600,
    sampleInterfaceSceneData(),
  );
  const api = root._layoutView;
  const canvas = root.querySelector("canvas");
  api.setMode("mask", true);
  api.zoom(128, canvas.width / 2, canvas.height / 2);
  const zoomed = { scale: api.view.scale, x: api.view.x, y: api.view.y };
  assert.ok(
    Math.abs(zoomed.scale / api.view.fitScale - 128) < 1e-6,
    `Mask zooms to 128 times its fit (${zoomed.scale / api.view.fitScale})`,
  );
  for (const mode of ["prop", "interface", "mask", "interface", "prop"]) {
    api.setMode(mode, true);
    assert.equal(api.view.mode, mode);
    assert.equal(api.view.fitted, false, mode);
    assert.equal(api.view.scale, zoomed.scale, `${mode} keeps the scale`);
    assert.equal(api.view.x, zoomed.x, `${mode} keeps x`);
    assert.equal(api.view.y, zoomed.y, `${mode} keeps y`);
  }
  window.close();
});

test("Mask Fit matches Proportional Fit 1:1 and switching Logical <-> Proportional <-> Mask preserves zoom and position", async () => {
  const scene = sampleSceneData();
  // Mirror real blocks where mask.extent sits tightly inside padded pExtent.
  scene.mask.extent = [-3000, 0, 3000, 3000];
  const { window, root } = await mountFixture(1000, 600, scene);
  const api = root._layoutView;

  // 1. At Fit, Proportional and Mask share exact scale, x, y, and fitScale.
  api.setMode("prop", true);
  assert.equal(api.view.fitted, true);
  const propFit = {
    scale: api.view.scale,
    fitScale: api.view.fitScale,
    x: api.view.x,
    y: api.view.y,
  };
  api.setMode("mask", true);
  assert.equal(api.view.fitted, true);
  assert.equal(api.view.scale, propFit.scale);
  assert.equal(api.view.fitScale, propFit.fitScale);
  assert.equal(api.view.x, propFit.x);
  assert.equal(api.view.y, propFit.y);

  // Even a small 1.1x zoom (previously below Mask's tighter Fit scale) stays
  // untouched across Proportional <-> Mask.
  api.setMode("prop", true);
  const canvas = root.querySelector("canvas");
  api.zoom(1.1, canvas.width / 2, canvas.height / 2);
  const slight = {
    scale: api.view.scale,
    x: api.view.x,
    y: api.view.y,
  };
  api.setMode("mask", true);
  assert.equal(api.view.fitted, false);
  assert.equal(api.view.scale, slight.scale);
  assert.equal(api.view.x, slight.x);
  assert.equal(api.view.y, slight.y);
  api.setMode("prop", true);
  assert.equal(api.view.scale, slight.scale);
  assert.equal(api.view.x, slight.x);
  assert.equal(api.view.y, slight.y);

  // 2. Zoom + pan in Logical, then animate Logical -> Proportional -> Logical
  //    using a manual rAF pump: zoom ratio and relative position stay intact on
  //    every frame and at arrival.
  root.querySelector(".fit").click();
  api.setMode("logical", true);
  const anchorX = 40 * api.view.scale + api.view.x;
  const anchorY = api.view.y - 75 * api.view.scale;
  api.zoom(3.5, anchorX, anchorY);
  api.translate(-40, 35);
  const logRatio = api.view.scale / api.view.fitScale;
  const logBefore = {
    scale: api.view.scale,
    x: api.view.x,
    y: api.view.y,
  };

  // Re-clicking already-active Logical must not reset zoom/position.
  api.setMode("logical", false);
  assert.equal(api.view.fitted, false);
  assert.equal(api.view.scale, logBefore.scale);
  assert.equal(api.view.x, logBefore.x);
  assert.equal(api.view.y, logBefore.y);

  const rafQueue = [];
  window.requestAnimationFrame = (cb) => {
    rafQueue.push(cb);
    return rafQueue.length;
  };
  api.setMode("prop", false);
  assert.equal(rafQueue.length, 1, "Logical -> Prop schedules animation");
  // Pump start, midpoint, and end frames (`ANIM_MS = 450`).
  rafQueue.shift()(0);
  rafQueue.shift()(225);
  assert.equal(api.view.fitted, false, "mid-morph stays zoomed");
  assert.ok(
    Math.abs(api.view.scale / api.view.fitScale - logRatio) < 1e-6,
    "mid-morph keeps exact zoom ratio",
  );
  rafQueue.shift()(500);
  assert.equal(api.view.mode, "prop");
  assert.equal(api.view.modeT, 1);
  assert.equal(api.view.fitted, false, "arrival in Proportional stays zoomed");
  assert.ok(
    Math.abs(api.view.scale / api.view.fitScale - logRatio) < 1e-6,
    `Proportional keeps zoom ratio (expected ${logRatio}, got ${api.view.scale / api.view.fitScale})`,
  );
  // Panned away from Fit center, so Proportional view.x/y must also be off-center.
  assert.ok(
    Math.hypot(api.view.x - propFit.x, api.view.y - propFit.y) > 20,
    "Proportional preserves off-center pan position",
  );

  // 3. Switching Proportional -> Logical animates back while keeping zoom & pan.
  api.setMode("logical", false);
  rafQueue.shift()(1000);
  rafQueue.shift()(1500);
  assert.equal(api.view.mode, "logical");
  assert.equal(api.view.fitted, false);
  assert.ok(
    Math.abs(api.view.scale - logBefore.scale) < 1e-6 &&
      Math.abs(api.view.x - logBefore.x) < 1e-4 &&
      Math.abs(api.view.y - logBefore.y) < 1e-4,
    `round-trip Logical -> Prop -> Logical preserves camera (before=${JSON.stringify(logBefore)}, after=${api.view.scale},${api.view.x},${api.view.y})`,
  );

  // 4. Direct Logical -> Mask and Mask -> Logical run the same morph and
  //    preserve zoom & position.
  assert.equal(rafQueue.length, 0);
  api.setMode("mask", false);
  assert.equal(rafQueue.length, 1, "Logical -> Mask schedules animation");
  rafQueue.shift()(2000);
  rafQueue.shift()(2225);
  assert.equal(api.view.fitted, false, "mid-morph stays zoomed");
  assert.ok(
    Math.abs(api.view.scale / api.view.fitScale - logRatio) < 1e-6,
    "mid-morph to Mask keeps exact zoom ratio",
  );
  rafQueue.shift()(2500);
  assert.equal(rafQueue.length, 0);
  assert.equal(api.view.mode, "mask");
  assert.equal(api.view.modeT, 1);
  assert.equal(api.view.fitted, false);
  assert.ok(
    Math.abs(api.view.scale / api.view.fitScale - logRatio) < 1e-6,
    "Logical -> Mask preserves zoom ratio",
  );
  api.setMode("logical", false);
  assert.equal(rafQueue.length, 1, "Mask -> Logical schedules animation");
  rafQueue.shift()(3000);
  rafQueue.shift()(3500);
  assert.equal(rafQueue.length, 0);
  assert.equal(api.view.mode, "logical");
  assert.equal(api.view.modeT, 0);
  assert.equal(api.view.fitted, false);
  assert.ok(
    Math.abs(api.view.scale - logBefore.scale) < 1e-6 &&
      Math.abs(api.view.x - logBefore.x) < 1e-4 &&
      Math.abs(api.view.y - logBefore.y) < 1e-4,
    "round-trip Logical -> Mask -> Logical preserves camera",
  );
});

test("horizontal compact layer swatches show instant hover labels with empty/hidden state and stay hidden in vertical mode", async () => {
  const scene = sampleSceneData();
  // Add an unused layer so empty-layer hover tag is exercised too.
  scene.layers.push([
    94,
    20,
    "pplus (psdm.drawing)",
    "#9900e6",
    "#9900e6",
    1,
    0,
    1,
    "",
    0,
    0,
    null,
    [3],
    3,
  ]);

  // Compact (horizontal strip) viewport: 700px < 860px.
  const { window, root } = await mountFixture(700, 560, scene);
  assert.ok(root.classList.contains("compact"));
  const tip = root.querySelector(".swatch-tip");
  assert.ok(tip, "floating swatch tooltip exists");
  assert.equal(tip.classList.contains("visible"), false);

  const rows = [...root.querySelectorAll(".panel .layer-row")];
  assert.equal(rows.length, 4);

  // Hover visible layer swatch -> instant visible label with layer name, no native title.
  rows[1].dispatchEvent(new window.MouseEvent("mouseenter"));
  await tick(window);
  assert.equal(tip.classList.contains("visible"), true);
  assert.equal(tip.getAttribute("aria-hidden"), "false");
  assert.equal(tip.querySelector(".tip-name").textContent, "m1");
  assert.equal(tip.querySelector(".tip-tag"), null);
  assert.equal(rows[1].getAttribute("title"), null);

  // Toggling layer off while hovering updates the hover label with `hidden`.
  const box = rows[1].querySelector("input");
  box.checked = false;
  box.dispatchEvent(new window.Event("change"));
  await tick(window);
  assert.equal(tip.classList.contains("hidden"), true);
  assert.equal(tip.querySelector(".tip-tag").textContent, "hidden");

  // Leaving hides the tooltip.
  rows[1].dispatchEvent(new window.MouseEvent("mouseleave"));
  await tick(window);
  assert.equal(tip.classList.contains("visible"), false);
  assert.equal(tip.getAttribute("aria-hidden"), "true");

  // Hovering an empty layer swatch shows its name + `empty` tag.
  rows[3].dispatchEvent(new window.MouseEvent("mouseenter"));
  await tick(window);
  assert.equal(tip.classList.contains("visible"), true);
  assert.equal(
    tip.querySelector(".tip-name").textContent,
    "pplus (psdm.drawing)",
  );
  assert.equal(tip.querySelector(".tip-tag").textContent, "empty");

  // Switching tabs hides the tooltip.
  root.querySelector('.tabs button[data-tab="devices"]').click();
  await tick(window);
  assert.equal(tip.classList.contains("visible"), false);

  // Wide (vertical list) viewport: hovering a layer row does NOT activate the
  // horizontal hover tooltip because names are already visible inline.
  const wide = await mountFixture(1000, 600, scene);
  assert.equal(wide.root.classList.contains("compact"), false);
  const wideRow = wide.root.querySelector(".panel .layer-row");
  wideRow.dispatchEvent(new wide.window.MouseEvent("mouseenter"));
  await tick(wide.window);
  assert.equal(
    wide.root.querySelector(".swatch-tip").classList.contains("visible"),
    false,
  );
});

test("mid-morph Logical <-> Proportional animation unions abutting same-net metal segments with zero interior seams", async () => {
  const scene = sampleSceneData();
  // Replace morph rects with a two-piece abutting horizontal M2 trace (seam at
  // x=0 in Logical and x=0 in Proportional) on net 0, group 10000, so mid-morph
  // at t=0.5 must union them seamlessly with zero bright pink stroke at x=0.
  scene.morph = [
    [2, -80, 60, 0, 80, -2400, 1800, 0, 2600, 0, null, 1, 10000],
    [2, 0, 60, 80, 80, 0, 1800, 2400, 2600, 0, null, 2, 10000],
  ];
  // Clear overlays/labels/vias/axes so nothing draws on x=0 except the M2 trace.
  scene.axes = [];
  scene.vias = [];
  scene.labels = [];
  scene.rowGroups = [];
  scene.frames = [];
  scene.colHeaders = [];
  scene.trackHeaders = [];
  scene.rowHeaders = [];

  const { window, root } = await mountFixture(1000, 600, scene);
  const api = root._layoutView;
  const rafQueue = [];
  window.requestAnimationFrame = (cb) => {
    rafQueue.push(cb);
    return rafQueue.length;
  };
  api.setMode("prop", false);
  // Advance to visual midpoint (`u = 0.5`), where scale-compensated `modeT`
  // lies strictly inside `(0, 1)`.
  rafQueue.shift()(0);
  rafQueue.shift()(225);
  assert.ok(
    api.view.modeT > 1e-6 && api.view.modeT < 1 - 1e-6,
    `expected mid-morph 0 < modeT < 1, got ${api.view.modeT}`,
  );

  const canvas = root.querySelector("canvas");
  const ctx = canvas.getContext("2d");
  const midWorldY = 70 + (2200 - 70) * api.view.modeT;
  const interiorWorldX = -40 + (-1200 - -40) * api.view.modeT;
  const seamX = Math.round(0 * api.view.scale + api.view.x);
  const interiorX = Math.round(interiorWorldX * api.view.scale + api.view.x);
  const midY = Math.round(api.view.y - midWorldY * api.view.scale);
  const seamPx = ctx.getImageData(seamX, midY, 1, 1).data;
  const interiorPx = ctx.getImageData(interiorX, midY, 1, 1).data;
  // Layer 2 frame stroke is bright `#f9a8d4` (`g ≈ 168, b ≈ 212`). Without
  // mid-morph union, `seamX` has bright pink stroke pixels while `interiorX`
  // only has the stippled interior fill.
  assert.ok(
    seamPx[1] <= interiorPx[1] + 20 && seamPx[2] <= interiorPx[2] + 20,
    `mid-morph trace must have zero interior seam at x=0 (seam=${[...seamPx]} vs interior=${[...interiorPx]})`,
  );
});

test("dense rail labels stay below column headers, right-rail row badges spread without overlap, and morph easing is screen-space symmetric", async () => {
  const scene = sampleSceneData();
  // Create 45 dense left-rail tracks + 2 nearly overlapping right-rail tap rows.
  scene.trackHeaders = [];
  for (let i = 0; i < 45; i++) {
    const entIdx = scene.entities.length;
    scene.entities.push({
      name: `tr_${i}`,
      kind: "track",
      title: `Track tr_${i}`,
      source: "",
      net: 0,
      device: null,
      layer: 2,
      anchored: false,
      freedom: "free",
      lBox: [-80, 2 + i * 2, 80, 4 + i * 2],
      pBox: [-2000, 60 + i * 60, 2000, 120 + i * 60],
      detail: "",
      heldBy: [],
      leftOpen: [],
      propNote: "",
      mates: [],
      nbrs: [],
      unord: [],
      statements: [],
      overlays: [],
    });
    scene.trackHeaders.push({
      entity: entIdx,
      name: `tr_${i}`,
      pin: false,
      lx: -80,
      ly: 3 + i * 2,
      px: -2000,
      py: 90 + i * 60,
      frameLx: -100,
      framePx: -3000,
      net: 0,
    });
  }
  const tap2Ent = scene.entities.length;
  scene.entities.push({
    name: "vss_tap",
    kind: "tap row",
    title: "tap row vss_tap",
    source: "",
    net: null,
    device: null,
    layer: 0,
    anchored: true,
    lBox: [-80, 28, 80, 32],
    pBox: [-2500, 880, 2500, 920],
    detail: "",
    statements: [],
    overlays: [],
  });
  scene.rowHeaders.push({
    entity: tap2Ent,
    name: "vss_tap",
    pin: false,
    badge: "T",
    badgeKind: "tap",
    lx: 100,
    ly: 31,
    px: 3000,
    py: 910,
  });

  const { window, root } = await mountFixture(700, 560, scene);
  const api = root._layoutView;
  const cellTopPx = api.view.y - scene.cellL[3] * api.view.scale;
  const trackTargets = api.view.hitTargets.filter(
    (ht) => ht.kind === "entity" && ht.priority === 8 && ht.x1 < 200,
  );
  assert.ok(trackTargets.length > 0, "visible left-rail tracks registered");
  const minTrackCenterY = Math.min(
    ...trackTargets.map((ht) => (ht.y0 + ht.y1) * 0.5),
  );
  assert.ok(
    minTrackCenterY >= cellTopPx - 0.5,
    `dense track labels must not climb above cellTopPx=${cellTopPx} into column headers (got minY=${minTrackCenterY})`,
  );

  // Two closely spaced right-rail row headers (`pair` at ly=30, `vss_tap` at ly=31)
  // must spread apart by at least 13.5px so badges never overlap.
  const rowTargets = api.view.hitTargets
    .filter((ht) => ht.kind === "entity" && ht.priority === 8 && ht.x0 > 200)
    .sort((a, b) => a.y0 - b.y0);
  assert.equal(rowTargets.length, 2);
  const rowGap =
    (rowTargets[1].y0 + rowTargets[1].y1) * 0.5 -
    (rowTargets[0].y0 + rowTargets[0].y1) * 0.5;
  assert.ok(
    rowGap >= 13.5,
    `adjacent right-rail row badges must not overlap (gap=${rowGap})`,
  );

  // Screen-space animation symmetry: track a wire's screen X from Logical -> Prop
  // at u=0.25, 0.50, 0.75 vs Prop -> Logical at u=0.75, 0.50, 0.25.
  // Pick an asymmetric coordinate: lx = -60, px = 1500.
  const screenX = () => {
    const wx = -60 + (1500 - -60) * api.view.modeT;
    return wx * api.view.scale + api.view.x;
  };
  const xAtL = screenX();
  api.setMode("prop", true);
  const xAtP = screenX();
  api.setMode("logical", true);

  const rafQueue = [];
  window.requestAnimationFrame = (cb) => {
    rafQueue.push(cb);
    return rafQueue.length;
  };
  const sampleTrip = (targetMode, times) => {
    api.setMode(targetMode, false);
    const out = [];
    rafQueue.shift()(0);
    for (const ms of times) {
      rafQueue.shift()(ms);
      out.push(screenX());
    }
    rafQueue.shift()(500);
    return out;
  };
  const fwd = sampleTrip("prop", [112.5, 225, 337.5]); // u = 0.25, 0.50, 0.75
  const rev = sampleTrip("logical", [112.5, 225, 337.5]); // u = 0.25, 0.50, 0.75
  const midExpected = (xAtL + xAtP) * 0.5;
  assert.ok(
    Math.abs(fwd[1] - midExpected) < 2,
    `Logical->Prop hits 50% visual midpoint at u=0.5 (expected ${midExpected}, got ${fwd[1]})`,
  );
  assert.ok(
    Math.abs(rev[1] - midExpected) < 2,
    `Prop->Logical hits 50% visual midpoint at u=0.5 (expected ${midExpected}, got ${rev[1]})`,
  );
  assert.ok(
    Math.abs(fwd[0] - rev[2]) < 2 && Math.abs(fwd[2] - rev[0]) < 2,
    `morph easing must be time-reversal symmetric (fwd=${fwd}, rev=${rev})`,
  );

  // When a top row scrolls above topSafeY and hides, a gap label above it (or
  // crowded beside it) must NOT pop back into view.
  const gapScene = sampleSceneData();
  const topRowEnt = gapScene.entities.length;
  gapScene.entities.push({
    name: "vdd_top",
    kind: "tap row",
    title: "tap row vdd_top",
    source: "",
    net: null,
    device: null,
    layer: 0,
    anchored: true,
    lBox: [-80, 92, 80, 96],
    pBox: [-2500, 2800, 2500, 2900],
    detail: "",
    statements: [],
    overlays: [],
  });
  gapScene.rowHeaders.push({
    entity: topRowEnt,
    name: "vdd_top",
    pin: false,
    badge: "T",
    badgeKind: "tap",
    lx: 100,
    ly: 94,
    px: 3000,
    py: 2850,
  });
  gapScene.gapLabels.push({
    exact: false,
    lx: 100,
    ly: 96,
    px: 3000,
    py: 2900,
    lText: "↕ auto",
    pText: "↕ auto",
  });
  const gapMount = await mountFixture(1000, 600, gapScene);
  const gApi = gapMount.root._layoutView;
  const gCtx = gapMount.root.querySelector("canvas").getContext("2d");
  // Zoom in 2x and pan down so column headers dock (`topSafeY = 24`) and
  // `vdd_top` (ly=94) sits just above `topSafeY` (at ~20px, hidden) while
  // the gap label above it (ly=96) sits at ~16px (`> 8px`, previously visible!).
  gApi.zoom(2, 0, gApi.view.y - 30 * gApi.view.scale);
  const vddY = gApi.view.y - 94 * gApi.view.scale;
  gApi.translate(0, 20 - vddY);
  const drawnTexts = [];
  const origFillText = gCtx.fillText.bind(gCtx);
  gCtx.fillText = (text, x, y, ...rest) => {
    drawnTexts.push(String(text));
    return origFillText(text, x, y, ...rest);
  };
  gApi.pin(null);
  assert.equal(
    drawnTexts.includes("vdd_top"),
    false,
    "vdd_top is hidden once above topSafeY",
  );
  assert.equal(
    drawnTexts.includes("↕ auto"),
    false,
    "gap label above hidden top row must stay hidden and never pop back in",
  );
});

test("mask-only bare GDS mode hides mode bar, legend, tabs, and inspector and renders .lyp groups via shared gds_render", async () => {
  const bareMask = {
    title: "bare_gds",
    pdk: "",
    hasLogical: false,
    hasProp: false,
    initialMode: "mask",
    unit: 0.001,
    lExtent: [0, 0, 10000, 10000],
    pExtent: [0, 0, 10000, 10000],
    cellL: [0, 0, 10000, 10000],
    cellP: [0, 0, 10000, 10000],
    layers: [],
    stipples: [],
    groups: [],
    frames: [],
    rowGroups: [],
    axes: [],
    colHeaders: [],
    trackHeaders: [],
    rowHeaders: [],
    gapLabels: [],
    vias: [],
    morph: [],
    lPolys: [],
    pPolys: [],
    lMerged: [],
    pMerged: [],
    devices: [],
    nets: [],
    statements: [],
    entities: [],
    labels: [],
    mask: {
      style: "klayout",
      tops: [0],
      unit: 0.001,
      extent: [0, 0, 10000, 10000],
      layers: [
        [
          68,
          20,
          "met1.drawing",
          "#3b82f6",
          "#7cb2ff",
          1,
          0,
          1,
          "",
          0,
          0,
          0,
          [0],
          0,
        ],
        [
          68,
          16,
          "met1.pin",
          "#ef4444",
          "#fca5a5",
          1,
          -1,
          1,
          "",
          0,
          0,
          0,
          [1],
          1,
        ],
      ],
      stipples: [["*.", ".*"]],
      groups: ["Metals"],
      structures: [
        [
          "top",
          [0, 0, 10000, 10000, 0],
          [0, 1],
          1,
          [[0, [1000, 1000, 8000, 8000], [], []]],
          [],
          [[1, 5000, 5000, "vdd", 1, 1]],
        ],
      ],
    },
  };

  const { window, root } = await mountFixture(1000, 600, bareMask);
  const api = root._layoutView;
  assert.equal(api.view.mode, "mask");
  assert.equal(root.classList.contains("mask-only"), true);
  assert.equal(root.classList.contains("no-tabs"), true);
  assert.equal(root.classList.contains("no-inspector"), true);

  // Empty tabs are hidden; group heading and member layers render in Layers panel.
  assert.equal(
    root
      .querySelector('.tabs button[data-tab="devices"]')
      .classList.contains("hidden"),
    true,
  );
  assert.equal(
    root
      .querySelector('.tabs button[data-tab="nets"]')
      .classList.contains("hidden"),
    true,
  );
  assert.equal(
    root
      .querySelector('.tabs button[data-tab="statements"]')
      .classList.contains("hidden"),
    true,
  );
  const groupHeadings = [
    ...root.querySelectorAll(".panel > li.layer-group"),
  ].map((li) => li.textContent);
  assert.deepEqual(groupHeadings, ["Metals"]);
  // Label-only pin layer is NOT falsely marked empty!
  const layerRows = root.querySelectorAll(".panel .layer-row");
  assert.equal(layerRows.length, 2);
  assert.equal(layerRows[1].classList.contains("empty"), false);

  // Idle readout shows physical dimensions.
  assert.equal(root.querySelector(".readout").textContent, "10.00 × 10.00 µm");

  // Canvas drew non-black pixels via shared gds_render.mjs.
  const canvas = root.querySelector("canvas");
  const data = canvas
    .getContext("2d")
    .getImageData(0, 0, canvas.width, canvas.height).data;
  assert.ok(data.some((v, idx) => idx % 4 !== 3 && v > 0));

  // Keyboard shortcuts 1/2 cannot leave Mask-only mode.
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "1" }));
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "2" }));
  assert.equal(api.view.mode, "mask");
});

test("mask-only mode with devices and nets shows Layers/Devices/Nets tabs and highlights shapes", async () => {
  const richMask = {
    title: "inv",
    pdk: "sky130A",
    hasLogical: false,
    hasProp: false,
    initialMode: "mask",
    unit: 0.001,
    lExtent: [0, 0, 4000, 4000],
    pExtent: [0, 0, 4000, 4000],
    cellL: [0, 0, 4000, 4000],
    cellP: [0, 0, 4000, 4000],
    layers: [
      [68, 20, "m1", "#3b82f6", "#7cb2ff", 1, 0, 1, "", 0, 0, null, [0], 0],
    ],
    stipples: [["*.", ".*"]],
    groups: [],
    frames: [],
    rowGroups: [],
    axes: [],
    colHeaders: [],
    trackHeaders: [],
    rowHeaders: [],
    gapLabels: [],
    vias: [],
    morph: [],
    lPolys: [],
    pPolys: [],
    lMerged: [],
    pMerged: [
      [0, [[500, 500, 3500, 500, 3500, 1200, 500, 1200]], 0, null, null],
    ],
    devices: [
      {
        name: "M1",
        kind: "NMOS",
        summary: "W=1.00 L=0.15 nf=1",
        row: "",
        nets: ["out"],
        mate: "",
        matched: false,
        lBox: [500, 500, 3500, 1500],
        pBox: [500, 500, 3500, 1500],
        detail: "NMOS M1.",
      },
    ],
    nets: [
      {
        name: "out",
        role: "SIG",
        dir: "OUT",
        color: "#f59e0b",
        mate: "",
        rules: [],
        devices: ["M1"],
      },
    ],
    statements: [],
    entities: [],
    labels: [],
    mask: {
      style: "klayout",
      tops: [0],
      unit: 0.001,
      extent: [0, 0, 4000, 4000],
      layers: [
        [
          68,
          20,
          "met1.drawing",
          "#3b82f6",
          "#7cb2ff",
          1,
          0,
          1,
          "",
          0,
          0,
          null,
          [0],
          0,
        ],
      ],
      stipples: [["*.", ".*"]],
      groups: [],
      structures: [
        [
          "inv",
          [0, 0, 4000, 4000, 0],
          [0],
          0,
          [[0, [500, 500, 3000, 700], [], []]],
          [],
          [],
        ],
      ],
    },
  };

  const { window, root } = await mountFixture(1000, 600, richMask);
  const api = root._layoutView;
  assert.equal(api.view.mode, "mask");
  assert.equal(root.classList.contains("mask-only"), true);
  assert.equal(root.classList.contains("no-tabs"), false);
  assert.equal(root.classList.contains("no-inspector"), false);
  assert.equal(
    root
      .querySelector('.tabs button[data-tab="devices"]')
      .classList.contains("hidden"),
    false,
  );
  assert.equal(
    root
      .querySelector('.tabs button[data-tab="nets"]')
      .classList.contains("hidden"),
    false,
  );
  assert.equal(
    root
      .querySelector('.tabs button[data-tab="statements"]')
      .classList.contains("hidden"),
    true,
  );

  // Pin device M1, verify inspector has net jump chip, click it to jump to net `out`.
  api.pin({ kind: "device", index: 0 });
  await tick(window);
  const jumpBtn = root.querySelector(".inspector .net-jump");
  assert.ok(jumpBtn, "device inspector exposes clickable net jump chip");
  assert.equal(jumpBtn.textContent, "out");
  jumpBtn.click();
  await tick(window);
  assert.equal(api.view.pinned.kind, "net");
  assert.equal(api.view.pinned.index, 0);
  assert.equal(api.view.activeTab, "nets");
  assert.ok(root.querySelector(".inspector").textContent.includes("Net out"));
});

test("mask highlights suppress hidden geometry under wildcard .lyp entries without fallback box", async () => {
  // Mask `.lyp` entry 0 uses representative `68/5` (wildcard `68/*`) while
  // `maskKeyLayers` maps `"68/20"` to `[0]`. Hiding entry 0 must suppress
  // highlighting net `out` on `68/20` (and NOT draw a yellow fallback box).
  const wildcardMask = {
    title: "wc",
    pdk: "sky130A",
    hasLogical: false,
    hasProp: false,
    initialMode: "mask",
    unit: 0.001,
    lExtent: [0, 0, 4000, 4000],
    pExtent: [0, 0, 4000, 4000],
    cellL: [0, 0, 4000, 4000],
    cellP: [0, 0, 4000, 4000],
    layers: [
      [68, 20, "m1", "#3b82f6", "#7cb2ff", 1, 0, 1, "", 0, 0, null, [0], 0],
    ],
    stipples: [["*.", ".*"]],
    groups: [],
    frames: [],
    rowGroups: [],
    axes: [],
    colHeaders: [],
    trackHeaders: [],
    rowHeaders: [],
    gapLabels: [],
    vias: [],
    morph: [],
    lPolys: [],
    pPolys: [],
    lMerged: [],
    pMerged: [],
    maskPolys: [
      [
        0,
        [[500, 500, 3500, 500, 3500, 1200, 500, 1200]],
        0,
        null,
        null,
        "68/20",
      ],
    ],
    maskKeyLayers: { "68/5": [0], "68/20": [0] },
    devices: [
      {
        name: "C_ambig",
        kind: "CAP",
        summary: "ambiguous",
        row: "",
        nets: ["out"],
        mate: "",
        matched: false,
        lBox: [0, 0, 0, 0],
        pBox: [0, 0, 0, 0],
        detail: "Ambiguous cap.",
      },
    ],
    nets: [
      {
        name: "out",
        role: "SIG",
        dir: "OUT",
        color: "#f59e0b",
        mate: "",
        rules: [],
        devices: ["C_ambig"],
      },
    ],
    statements: [],
    entities: [],
    labels: [],
    mask: {
      style: "klayout",
      tops: [0],
      unit: 0.001,
      extent: [0, 0, 4000, 4000],
      layers: [
        [
          68,
          5,
          "met1.all",
          "#3b82f6",
          "#7cb2ff",
          1,
          0,
          1,
          "",
          0,
          0,
          null,
          [0, 1],
          0,
        ],
      ],
      stipples: [["*.", ".*"]],
      groups: [],
      structures: [
        [
          "wc",
          [0, 0, 4000, 4000, 0],
          [1],
          0,
          [[1, [500, 500, 3000, 700], [], []]],
          [],
          [],
        ],
      ],
    },
  };

  const { window, root } = await mountFixture(800, 500, wildcardMask);
  const api = root._layoutView;
  const canvas = root.querySelector("canvas");
  const hasLitPixels = () =>
    canvas
      .getContext("2d")
      .getImageData(0, 0, canvas.width, canvas.height)
      .data.some((v, idx) => idx % 4 !== 3 && v > 0);

  // Visible wildcard layer draws net `out` highlight.
  api.pin({ kind: "net", index: 0 });
  assert.equal(hasLitPixels(), true);

  // Hiding the wildcard entry suppresses both the base layer AND the lifted
  // highlight (even though its representative `68/5` != `"68/20"`).
  const cb = root.querySelector(".panel input[type=checkbox]");
  cb.checked = false;
  cb.dispatchEvent(new window.Event("change"));
  await tick(window);
  assert.equal(
    hasLitPixels(),
    false,
    "hidden wildcard layer must not redraw or draw fallback box",
  );

  // Pinning a device with ambiguous/empty geometry shows clear inspector notice
  // and draws no degenerate origin fallback box.
  api.pin({ kind: "device", index: 0 });
  await tick(window);
  assert.match(
    root.querySelector(".inspector").textContent,
    /geometry unavailable/i,
  );
  assert.equal(hasLitPixels(), false);
});

test("sidebar click keeps DOM stable and clears stale hover before net-chip jump", async () => {
  const { window, root } = await mountFixture(1000, 600);
  const api = root._layoutView;
  const devTab = root.querySelector('.tabs button[data-tab="devices"]');
  devTab.click();
  await tick(window);

  const btn = root.querySelector(".panel .row-btn");
  assert.ok(btn, "device button rendered");
  // Simulate hovering the device button, clicking it, leaving the panel, then
  // clicking its net-jump chip in the inspector.
  btn.dispatchEvent(new window.MouseEvent("mouseenter"));
  await tick(window);
  assert.equal(api.view.hover.kind, "device");
  btn.click();
  await tick(window);
  // Button DOM node stays stable (not torn down by click) and marked pinned.
  assert.equal(root.querySelector(".panel .row-btn"), btn);
  assert.equal(btn.classList.contains("pinned"), true);

  root
    .querySelector(".panel")
    .dispatchEvent(new window.MouseEvent("mouseleave"));
  await tick(window);
  assert.equal(
    api.view.hover,
    null,
    "panel mouseleave clears device hover as well as layer hover",
  );

  const jump = root.querySelector(".inspector .net-jump");
  assert.ok(jump, "device inspector has net chip");
  const netName = jump.textContent;
  jump.click();
  await tick(window);
  assert.equal(api.view.hover, null);
  assert.equal(api.view.pinned.kind, "net");
  assert.match(
    root.querySelector(".inspector").textContent,
    new RegExp(`Net ${netName}`),
  );

  // Keyboard tab switch while a device is hovered (without mouseleave) must
  // clear hover AND refresh the inspector so the old device does not linger.
  api.pin(null);
  devTab.click();
  await tick(window);
  const devBtn2 = root.querySelector(".panel .row-btn");
  devBtn2.dispatchEvent(new window.MouseEvent("mouseenter"));
  await tick(window);
  assert.equal(api.view.hover.kind, "device");
  assert.match(root.querySelector(".inspector").textContent, /M1/);
  const netsTab = root.querySelector('.tabs button[data-tab="nets"]');
  netsTab.click();
  await tick(window);
  assert.equal(api.view.hover, null);
  assert.doesNotMatch(
    root.querySelector(".inspector").textContent,
    /NMOS M1 in pair/,
    "inspector refreshes away from cleared device hover on tab switch",
  );
});

test("multi-fragment keyboard shortcuts are scoped to focused viewer and destroy tears down cleanly", async () => {
  const scene1 = sampleSceneData();
  const scene2 = sampleSceneData();
  const dom = new JSDOM(
    `<!DOCTYPE html><html><body>
      ${viewerMarkup("rv-one", scene1)}
      ${viewerMarkup("rv-two", scene2)}
    </body></html>`,
    { runScripts: "outside-only" },
  );
  const { window } = dom;
  const { document } = window;
  window.DOMMatrix = DOMMatrix;
  window.devicePixelRatio = 1;
  const origCreate = document.createElement.bind(document);
  document.createElement = (tag) => {
    const el = origCreate(tag);
    if (String(tag).toLowerCase() === "canvas") attachCanvas(el, 16, 16);
    return el;
  };
  let roDisconnected = 0;
  window.ResizeObserver = class {
    observe() {}
    disconnect() {
      roDisconnected += 1;
    }
  };
  let mediaRemoved = 0;
  window.matchMedia = () => ({
    addEventListener() {},
    removeEventListener() {
      mediaRemoved += 1;
    },
  });

  const mountOne = (id) => {
    const root = document.getElementById(id);
    Object.defineProperty(root, "clientWidth", {
      value: 1000,
      configurable: true,
    });
    attachCanvas(root.querySelector("canvas"), 720, 520);
    const scriptEl = document.createElement("script");
    root.append(scriptEl);
    Object.defineProperty(document, "currentScript", {
      value: scriptEl,
      configurable: true,
    });
    window.eval(scriptSource);
    return root;
  };

  const root1 = mountOne("rv-one");
  const root2 = mountOne("rv-two");
  window.eval(ALPINE);
  await tick(window);
  const api1 = root1._layoutView;
  const api2 = root2._layoutView;

  api1.zoom(2, 360, 260);
  api2.zoom(2, 360, 260);
  assert.equal(api1.view.fitted, false);
  assert.equal(api2.view.fitted, false);

  // Dispatching '0' from a control inside viewer 1 resets ONLY viewer 1.
  const btn1 = root1.querySelector(".zoom-in");
  btn1.focus();
  btn1.dispatchEvent(
    new window.KeyboardEvent("keydown", { key: "0", bubbles: true }),
  );
  assert.equal(api1.view.fitted, true, "focused viewer 1 resets to fit");
  assert.equal(api2.view.fitted, false, "unfocused viewer 2 stays zoomed");

  // Explicit destroy() tears down observers, matchMedia, _layoutView handle,
  // AND all local toolbar/tab/panel/surface DOM listeners on a still-mounted root.
  const view1 = api1.view;
  const scaleBefore = view1.scale;
  const xBefore = view1.x;
  const yBefore = view1.y;
  const modeBefore = view1.mode;
  const tabBefore = view1.activeTab;
  const netsTab1 = root1.querySelector('.tabs button[data-tab="nets"]');
  assert.ok(netsTab1, "Alpine rendered tab buttons before destroy");
  api1.destroy();
  assert.equal(root1._layoutView, undefined);
  assert.equal(roDisconnected, 1);
  assert.equal(mediaRemoved, 1);

  root1.querySelector(".zoom-in").click();
  root1.querySelector(".zoom-out").click();
  root1.querySelector(".fit").click();
  root1.querySelector(".mode-mask").click();
  netsTab1.click();
  root1
    .querySelector("canvas")
    .dispatchEvent(
      new window.WheelEvent("wheel", { ctrlKey: true, deltaY: -120 }),
    );
  assert.equal(view1.scale, scaleBefore, "zoom-in/wheel inert after destroy");
  assert.equal(view1.x, xBefore, "camera x unchanged after destroy");
  assert.equal(view1.y, yBefore, "camera y unchanged after destroy");
  assert.equal(view1.mode, modeBefore, "mode buttons inert after destroy");
  assert.equal(view1.activeTab, tabBefore, "tab buttons inert after destroy");

  // Detaching viewer 2 from DOM auto-tears down on next window event.
  root2.remove();
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "0" }));
  assert.equal(root2._layoutView, undefined);
  assert.equal(roDisconnected, 2);
  assert.equal(mediaRemoved, 2);
});

test("render_png rejects unavailable modes instead of substituting another mode", () => {
  const maskOnly = {
    title: "bare",
    pdk: "",
    hasLogical: false,
    hasProp: false,
    initialMode: "mask",
    unit: 0.001,
    lExtent: [0, 0, 1000, 1000],
    pExtent: [0, 0, 1000, 1000],
    cellL: [0, 0, 1000, 1000],
    cellP: [0, 0, 1000, 1000],
    layers: [],
    stipples: [],
    groups: [],
    frames: [],
    rowGroups: [],
    axes: [],
    colHeaders: [],
    trackHeaders: [],
    rowHeaders: [],
    gapLabels: [],
    vias: [],
    morph: [],
    lPolys: [],
    pPolys: [],
    lMerged: [],
    pMerged: [],
    maskPolys: [],
    maskKeyLayers: {},
    devices: [],
    nets: [],
    statements: [],
    entities: [],
    labels: [],
    mask: {
      style: "klayout",
      tops: [0],
      unit: 0.001,
      extent: [0, 0, 1000, 1000],
      layers: [
        [1, 0, "1/0", "#ff0000", "#ff0000", 1, null, 1, "", 0, 0, null, [0], 0],
      ],
      stipples: [],
      groups: [],
      structures: [
        [
          "top",
          [0, 0, 1000, 1000, 0],
          [0],
          0,
          [[0, [0, 0, 1000, 1000], [], []]],
          [],
          [],
        ],
      ],
    },
  };
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "rv-png-test-"));
  const htmlPath = path.join(tmpDir, "mask_only.html");
  const outPath = path.join(tmpDir, "out.png");
  // Place inline script inside root so `document.currentScript.parentElement` is `.layout-view`.
  const fixedHtml = `<!DOCTYPE html><html><body>${viewerMarkup(
    "rv-png",
    maskOnly,
  ).replace(
    /<\/div>\s*$/,
    `<script>${scriptSource}</script></div>`,
  )}</body></html>`;
  fs.writeFileSync(htmlPath, fixedHtml);

  const renderPngPath = path.join(import.meta.dirname, "render_png.mjs");
  const badProp = spawnSync(
    process.execPath,
    [renderPngPath, `--html=${htmlPath}`, `--output=${outPath}`, "--mode=prop"],
    { encoding: "utf8" },
  );
  assert.notEqual(badProp.status, 0, "prop mode on mask-only HTML must fail");
  assert.match(badProp.stderr, /proportional mode is not available/);
  assert.equal(fs.existsSync(outPath), false);

  const badLogical = spawnSync(
    process.execPath,
    [
      renderPngPath,
      `--html=${htmlPath}`,
      `--output=${outPath}`,
      "--mode=logical",
    ],
    { encoding: "utf8" },
  );
  assert.notEqual(
    badLogical.status,
    0,
    "logical mode on mask-only HTML must fail",
  );
  assert.match(badLogical.stderr, /logical mode is not available/);

  // Omitting `--mode` defaults to `initialMode` ("mask") and succeeds.
  const okDefault = spawnSync(
    process.execPath,
    [renderPngPath, `--html=${htmlPath}`, `--output=${outPath}`],
    { encoding: "utf8" },
  );
  assert.equal(okDefault.status, 0, okDefault.stderr);
  assert.equal(fs.existsSync(outPath), true);
  fs.rmSync(tmpDir, { recursive: true, force: true });
});

test("Mask mode derives device band from maskPolys and never draws stale pBox bands or device-only statement fallbacks", async () => {
  const scene = sampleSceneData();
  scene.pExtent = [0, 0, 10000, 50000];
  scene.cellP = [0, 0, 10000, 50000];
  scene.mask.extent = [0, 0, 10000, 50000];
  scene.mask.structures = [
    [
      "ota",
      [0, 0, 10000, 50000, 0],
      [0],
      0,
      [[0, [1000, 36570, 5000, 5000], [], []]],
      [],
      [],
    ],
  ];
  scene.maskKeyLayers = { "68/20": [0] };
  // Device 0 (`C0`) has stale pre-lowering `pBox` at y = 28330..34990, while
  // its finished `maskPolys` sit at y = 36570..41570.
  // Device 1 (`C_unavail`) has a stale non-zero `pBox` at y = 5000..10000
  // but ZERO `maskPolys` (ambiguous/unavailable geometry).
  scene.devices = [
    {
      name: "C0",
      kind: "CAP",
      summary: "5u x 5u",
      row: "bank",
      nets: ["x"],
      mate: "",
      matched: false,
      lBox: [-50, 10, 50, 40],
      pBox: [1000, 28330, 6000, 34990],
      detail: "C0",
    },
    {
      name: "C_unavail",
      kind: "CAP",
      summary: "ambig",
      row: "bank",
      nets: ["x"],
      mate: "",
      matched: false,
      lBox: [-50, 50, 50, 80],
      pBox: [1000, 5000, 6000, 10000],
      detail: "Unavailable in mask",
    },
  ];
  scene.maskPolys = [
    [
      1,
      [[1000, 36570, 6000, 36570, 6000, 41570, 1000, 41570]],
      null,
      0,
      null,
      "68/20",
    ],
  ];
  scene.hasMaskGeometry = true;
  scene.statements = [
    {
      id: "dev-only-unavail",
      kind: "matching",
      badge: "MAT",
      title: "matched(C_unavail)",
      source: "",
      why: "",
      detail: "Device-only statement on unavailable device.",
      nets: [],
      devices: [1],
      entities: [],
      overlays: [],
    },
    {
      id: "fill-excl-0",
      kind: "exclude_fill",
      badge: "FILL",
      title: "exclude_fill(C0)",
      source: "",
      why: "",
      detail: "Keeps fill off C0.",
      nets: [],
      devices: [0],
      entities: [],
      overlays: [
        {
          k: "band",
          l: [-50, 10, 50, 40],
          p: [1000, 28330, 6000, 34990],
          label: "exclude_fill",
          tone: "warn",
        },
      ],
    },
  ];

  const { window, root } = await mountFixture(1000, 600, scene);
  const api = root._layoutView;
  api.setMode("mask", true);
  await tick(window);
  const canvas = root.querySelector("canvas");
  const ctx = canvas.getContext("2d");

  const hasNonBlackInWorldRect = (wx0, wy0, wx1, wy1) => {
    const sx0 = Math.max(0, Math.floor(wx0 * api.view.scale + api.view.x));
    const sx1 = Math.min(
      canvas.width,
      Math.ceil(wx1 * api.view.scale + api.view.x),
    );
    const sy0 = Math.max(0, Math.floor(api.view.y - wy1 * api.view.scale));
    const sy1 = Math.min(
      canvas.height,
      Math.ceil(api.view.y - wy0 * api.view.scale),
    );
    if (sx1 <= sx0 || sy1 <= sy0) return false;
    const data = ctx.getImageData(sx0, sy0, sx1 - sx0, sy1 - sy0).data;
    for (let k = 0; k < data.length; k += 4) {
      if (data[k] > 5 || data[k + 1] > 5 || data[k + 2] > 5) return true;
    }
    return false;
  };

  // 1. Pinning C0 draws its highlight & band at finished y=36570..41570 and
  //    draws NOTHING at the stale pre-lowering pBox y=28330..34990.
  api.pin({ kind: "device", index: 0 });
  assert.equal(
    hasNonBlackInWorldRect(1000, 36570, 6000, 41570),
    true,
    "C0 finished Mask geometry is highlighted",
  );
  assert.equal(
    hasNonBlackInWorldRect(1000, 28330, 6000, 34990),
    false,
    "stale pre-lowering pBox must NOT draw a device band in Mask mode",
  );
  assert.equal(api.view.lastOverlayTags.length, 1);
  // The C0 band tag must sit near y=41570, NOT near y=34990.
  const c0TagWorldY =
    (api.view.y - api.view.lastOverlayTags[0].y) / api.view.scale;
  assert.ok(
    c0TagWorldY > 36000,
    `C0 overlay tag should anchor to maskPolys (got world y=${c0TagWorldY})`,
  );

  // 2. Pinning C_unavail reports geometry unavailable and draws NO band at its
  //    stale pBox y=5000..10000.
  api.pin({ kind: "device", index: 1 });
  await tick(window);
  assert.match(
    root.querySelector(".inspector").textContent,
    /geometry unavailable/i,
  );
  assert.equal(api.view.lastOverlayTags.length, 0);
  assert.equal(
    hasNonBlackInWorldRect(1000, 5000, 6000, 10000),
    false,
    "unavailable device must draw NO band at stale pBox",
  );

  // 3. Pinning a device-only statement referencing C_unavail also draws NO
  //    stale fallback box at y=5000..10000.
  api.pin({ kind: "statement", index: 0 });
  assert.equal(
    hasNonBlackInWorldRect(1000, 5000, 6000, 10000),
    false,
    "device-only statement must draw NO stale pBox fallback in Mask mode",
  );

  // 4. Pinning `exclude_fill(C0)` derives its band from visible `maskPolys`
  //    (NOT its stored stale `p` box at y=28330..34990), and hides it when
  //    every Mask layer is hidden.
  api.pin({ kind: "statement", index: 1 });
  assert.equal(
    hasNonBlackInWorldRect(1000, 28330, 6000, 34990),
    false,
    "exclude_fill must NOT draw stored stale pBox band in Mask mode",
  );
  assert.equal(api.view.lastOverlayTags.length, 1);
  const fillTagY =
    (api.view.y - api.view.lastOverlayTags[0].y) / api.view.scale;
  assert.ok(
    fillTagY > 36000,
    `exclude_fill overlay tag should anchor to finished maskPolys (got ${fillTagY})`,
  );
  // Hide every Mask layer: both `exclude_fill` AND unmapped (no-PDK `gdsKey: null`)
  // device highlights/bands must disappear completely.
  api.view.data.mask.layers.forEach((ml) => {
    ml.visible = false;
  });
  api.pin({ kind: "statement", index: 1 });
  assert.equal(
    api.view.lastOverlayTags.length,
    0,
    "exclude_fill band hides when all Mask layers are hidden",
  );
  api.view.data.maskPolys[0].gdsKey = null;
  api.pin({ kind: "device", index: 0 });
  assert.equal(
    api.view.lastOverlayTags.length,
    0,
    "no-PDK device band (gdsKey=null) hides when all Mask layers are hidden",
  );
  assert.equal(
    hasNonBlackInWorldRect(1000, 36570, 6000, 41570),
    false,
    "no-PDK device highlight hides when all Mask layers are hidden",
  );

  // 5. CLI without `--cells` (`hasMaskGeometry: false`, `maskPolys: []`) never
  //    falls back to pre-lowering `dev.pBox` in Mask mode.
  const noCellsScene = JSON.parse(JSON.stringify(scene));
  noCellsScene.hasMaskGeometry = false;
  noCellsScene.maskPolys = [];
  const { window: noCellsWindow, root: noCellsRoot } = await mountFixture(
    1000,
    600,
    noCellsScene,
  );
  const noCellsApi = noCellsRoot._layoutView;
  noCellsApi.setMode("mask", true);
  noCellsApi.pin({ kind: "device", index: 0 });
  await tick(noCellsWindow);
  assert.match(
    noCellsRoot.querySelector(".inspector").textContent,
    /geometry unavailable/i,
  );
  assert.equal(
    noCellsApi.view.lastOverlayTags.length,
    0,
    "no-cells Mask mode must draw NO stale pBox device band",
  );
});

test("Shadow DOM fragment mounts Alpine chrome once whether Alpine starts before, unstarted, or after", async () => {
  const setupDom = (bodyHtml = "") => {
    const dom = new JSDOM(
      `<!DOCTYPE html><html><head></head><body>${bodyHtml}</body></html>`,
      { runScripts: "dangerously", pretendToBeVisual: true },
    );
    const { window } = dom;
    const { document } = window;
    window.DOMMatrix = DOMMatrix;
    const origCreate = document.createElement.bind(document);
    document.createElement = (tag) => {
      const el = origCreate(tag);
      if (String(tag).toLowerCase() === "canvas") attachCanvas(el, 600, 400);
      return el;
    };
    return { dom, window, document };
  };

  const runScript = (window, text, parent = window.document.body) => {
    const s = window.document.createElement("script");
    s.textContent = text;
    parent.appendChild(s);
    return s;
  };

  const insertFragment = (window, parent = window.document.body) => {
    const holder = window.document.createElement("div");
    holder.innerHTML = viewerMarkup("rv-sd", sampleSceneData(), {
      shadow: true,
    });
    const root = holder.firstElementChild;
    Object.defineProperty(root, "clientWidth", {
      value: 1000,
      configurable: true,
    });
    const tpl = root.querySelector(":scope > template[shadowrootmode]");
    attachCanvas(tpl.content.querySelector("canvas"), 600, 400);
    parent.appendChild(root);
    runScript(window, scriptSource, root);
    return root;
  };

  // 1. Alpine started BEFORE fragment mounts.
  {
    const { window } = setupDom();
    runScript(window, ALPINE);
    await tick(window);
    assert.ok(window.Alpine);
    const root = insertFragment(window);
    await tick(window);
    assert.ok(root.shadowRoot, "open Shadow Root attached");
    const chromes = root.shadowRoot.querySelectorAll(".body > div.chrome");
    assert.equal(chromes.length, 1);
    assert.equal(root.shadowRoot.querySelector("template.chrome"), null);
    assert.ok(chromes[0]._x_dataStack, "Alpine initialized Shadow DOM chrome");
    assert.equal(
      root.shadowRoot.querySelectorAll(".panel .swatch svg").length,
      3,
    );
    window.close();
  }

  // 2. Fragment mounts BEFORE Alpine loads.
  {
    const { window } = setupDom();
    const root = insertFragment(window);
    assert.ok(root.shadowRoot.querySelector("template.chrome"));
    assert.equal(
      root.shadowRoot.querySelectorAll(".body > div.chrome").length,
      0,
    );
    runScript(window, ALPINE);
    await tick(window);
    const chromes = root.shadowRoot.querySelectorAll(".body > div.chrome");
    assert.equal(chromes.length, 1);
    assert.ok(chromes[0]._x_dataStack);
    assert.equal(
      root.shadowRoot.querySelectorAll(".panel .swatch svg").length,
      3,
    );
    window.close();
  }

  // 3. Alpine loaded but NOT yet started, then fragment, then Alpine.start().
  {
    const { window } = setupDom();
    const unstarted = ALPINE.replace(
      /queueMicrotask\(\(\)=>\{\w+\.start\(\)\}\)/,
      "",
    );
    assert.notEqual(
      unstarted,
      ALPINE,
      "Alpine starts itself via queueMicrotask",
    );
    runScript(window, unstarted);
    assert.ok(window.Alpine);
    const root = insertFragment(window);
    assert.equal(
      root.shadowRoot.querySelectorAll(".body > div.chrome").length,
      1,
    );
    window.Alpine.start();
    await tick(window);
    const chromes = root.shadowRoot.querySelectorAll(".body > div.chrome");
    assert.equal(chromes.length, 1);
    assert.ok(chromes[0]._x_dataStack);
    window.close();
  }
});

test("without Alpine, canvas draws pixels and zoom, fit, and mode switching still work", async () => {
  const { root, sr } = await mountFixture(1000, 600, null, {
    alpine: false,
    shadow: true,
  });
  const api = root._layoutView;
  assert.ok(api);
  assert.ok(
    sr.querySelector("template.chrome"),
    "chrome template waits for Alpine",
  );
  assert.equal(sr.querySelector(".body > div.chrome"), null);
  assert.equal(root.classList.contains("chrome-ready"), false);

  const canvas = sr.querySelector("canvas");
  const pixels = canvas
    .getContext("2d")
    .getImageData(0, 0, canvas.width, canvas.height).data;
  assert.ok(
    pixels.some((v, idx) => idx % 4 !== 3 && v > 0),
    "canvas draws pixels without Alpine",
  );

  sr.querySelector(".zoom-in").click();
  assert.equal(api.view.fitted, false);
  sr.querySelector(".fit").click();
  assert.equal(api.view.fitted, true);
  sr.querySelector(".mode-mask").click();
  assert.equal(api.view.mode, "mask");
  sr.querySelector(".mode-prop").click();
  assert.equal(api.view.mode, "prop");
});

test("fragment inside a host Alpine component keeps its chrome state isolated", async () => {
  const dom = new JSDOM(
    `<!DOCTYPE html><html><head></head><body><div id="host" x-data="{ mode: 'host-mode', activeTab: 'host-tab', version: 99 }"></div></body></html>`,
    { runScripts: "dangerously", pretendToBeVisual: true },
  );
  const { window } = dom;
  const { document } = window;
  window.DOMMatrix = DOMMatrix;
  const origCreate = document.createElement.bind(document);
  document.createElement = (tag) => {
    const el = origCreate(tag);
    if (String(tag).toLowerCase() === "canvas") attachCanvas(el, 600, 400);
    return el;
  };
  const s = document.createElement("script");
  s.textContent = ALPINE;
  document.body.appendChild(s);
  await tick(window);

  const host = document.getElementById("host");
  const holder = document.createElement("div");
  holder.innerHTML = viewerMarkup("rv-nested", sampleSceneData(), {
    shadow: true,
  });
  const root = holder.firstElementChild;
  Object.defineProperty(root, "clientWidth", {
    value: 1000,
    configurable: true,
  });
  const tpl = root.querySelector(":scope > template[shadowrootmode]");
  attachCanvas(tpl.content.querySelector("canvas"), 600, 400);
  host.appendChild(root);
  const vs = document.createElement("script");
  vs.textContent = scriptSource;
  root.appendChild(vs);
  await tick(window);

  const sr = root.shadowRoot;
  sr.querySelector('.tabs button[data-tab="devices"]').click();
  await tick(window);
  sr.querySelector(".panel .row-btn").click();
  await tick(window);

  const hostData = window.Alpine.$data(host);
  assert.equal(hostData.mode, "host-mode");
  assert.equal(hostData.activeTab, "host-tab");
  assert.equal(hostData.version, 99);
  window.close();
});

test("bidirectional ledare:select cross-probing announces pins and follows sibling view selections", async () => {
  const { window, root, sr } = await mountFixture(1000, 600, null, {
    alpine: true,
    shadow: true,
  });
  const api = root._layoutView;
  const announced = [];
  window.addEventListener("ledare:select", (event) => {
    announced.push({ ...event.detail });
  });

  // 1. Clicking a device in the sidebar announces `{ kind: "part", name, source, group }`.
  sr.querySelector('.tabs button[data-tab="devices"]').click();
  await tick(window);
  sr.querySelector(".panel .row-btn").click();
  await tick(window);
  assert.deepEqual(announced.at(-1), {
    kind: "part",
    name: "M1",
    source: root.id,
    group: "ota@demo",
  });

  // 2. Clicking a net jump chip in the inspector announces `{ kind: "net", name, source, group }`.
  sr.querySelector(".inspector .net-jump").click();
  await tick(window);
  assert.deepEqual(announced.at(-1), {
    kind: "net",
    name: "x",
    source: root.id,
    group: "ota@demo",
  });

  // 3. Clicking Unpin announces clearance `{ kind: null, name: null, source, group }`.
  sr.querySelector(".inspector .unpin").click();
  await tick(window);
  assert.deepEqual(announced.at(-1), {
    kind: null,
    name: null,
    source: root.id,
    group: "ota@demo",
  });

  // 4. Following an incoming `ledare:select` from a sibling view in the same group.
  const tell = (detail) =>
    window.dispatchEvent(new window.CustomEvent("ledare:select", { detail }));
  const pinOf = () => (api.view.pinned ? { ...api.view.pinned } : null);
  const beforeFollow = announced.length;
  tell({
    kind: "part",
    name: "M1",
    source: "schematic-view-ota",
    group: "ota@demo",
  });
  await tick(window);
  assert.deepEqual(pinOf(), { kind: "device", index: 0 });
  assert.match(sr.querySelector(".inspector").textContent, /M1/);
  assert.equal(
    announced.length,
    beforeFollow + 1,
    "following a sibling selection must not echo a second ledare:select",
  );

  // Events from a different probe group or with no group are ignored (including clears).
  tell({
    kind: "net",
    name: "x",
    source: "schematic-view-inv",
    group: "inv@demo",
  });
  await tick(window);
  assert.deepEqual(pinOf(), { kind: "device", index: 0 });
  tell({ kind: "net", name: "x", source: "schematic-view-ungrouped" });
  await tick(window);
  assert.deepEqual(pinOf(), { kind: "device", index: 0 });
  tell({
    kind: null,
    name: null,
    source: "schematic-view-inv",
    group: "inv@demo",
  });
  await tick(window);
  assert.deepEqual(pinOf(), { kind: "device", index: 0 });

  // Unknown part leaves current pin untouched.
  tell({
    kind: "part",
    name: "NO_SUCH_PART",
    source: "schematic-view-ota",
    group: "ota@demo",
  });
  await tick(window);
  assert.deepEqual(pinOf(), { kind: "device", index: 0 });

  // Incoming net selection switches pin to that net.
  tell({
    kind: "net",
    name: "x",
    source: "schematic-view-ota",
    group: "ota@demo",
  });
  await tick(window);
  assert.deepEqual(pinOf(), { kind: "net", index: 0 });
  assert.match(sr.querySelector(".inspector").textContent, /Net x/);

  // Incoming clearance clears a pinned net/device.
  tell({
    kind: null,
    name: null,
    source: "schematic-view-ota",
    group: "ota@demo",
  });
  await tick(window);
  assert.equal(api.view.pinned, null);

  // Incoming clearance preserves a layout-only pinned entity (matching schematic_view's intent rule).
  api.pin({ kind: "entity", index: 2 });
  tell({
    kind: null,
    name: null,
    source: "schematic-view-ota",
    group: "ota@demo",
  });
  await tick(window);
  assert.deepEqual(pinOf(), { kind: "entity", index: 2 });

  // Own Escape key clears the pin and announces null.
  (root.shadowRoot || root).querySelector(".shell").focus();
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "Escape" }));
  await tick(window);
  assert.equal(api.view.pinned, null);
  assert.deepEqual(announced.at(-1), {
    kind: null,
    name: null,
    source: root.id,
    group: "ota@demo",
  });
});

test("host reset `div { display: block !important }` does not collapse the shadow .shell flex column", async () => {
  const dom = new JSDOM(
    `<!DOCTYPE html><html><head><style>div { display: block !important; }</style></head><body>${viewerMarkup("rv-reset", sampleSceneData(), { shadow: true })}</body></html>`,
    { runScripts: "outside-only", pretendToBeVisual: true },
  );
  const { window } = dom;
  const { document } = window;
  window.DOMMatrix = DOMMatrix;
  const origCreate = document.createElement.bind(document);
  document.createElement = (tag) => {
    const el = origCreate(tag);
    if (String(tag).toLowerCase() === "canvas") attachCanvas(el, 1000, 600);
    return el;
  };
  const root = document.getElementById("rv-reset");
  const tpl = root.querySelector(":scope > template[shadowrootmode]");
  attachCanvas(tpl.content.querySelector("canvas"), 1000, 600);
  const s = document.createElement("script");
  s.textContent = scriptSource;
  root.appendChild(s);
  window.eval(
    `(function(){ Object.defineProperty(document, "currentScript", { value: document.querySelector("#rv-reset > script:last-of-type"), configurable: true }); ${scriptSource} })()`,
  );
  window.eval(ALPINE);
  await tick(window);

  assert.equal(window.getComputedStyle(root).display, "block");
  assert.equal(root.style.height, "600px");
  const shell = root.shadowRoot.querySelector(".shell");
  assert.ok(shell, "shadow root wraps viewer markup in .shell");
  assert.equal(shell.parentNode, root.shadowRoot);
  const styleText = root.shadowRoot.querySelector("style").textContent;
  assert.match(styleText, /\.shell\s*\{[^}]*display:\s*flex;/);
  assert.match(styleText, /\.shell\s*\{[^}]*flex-direction:\s*column;/);
  assert.match(styleText, /\.shell\s*\{[^}]*height:\s*100%;/);
  window.close();
});

test("dynamic innerHTML embed upgrades shadow DOM and mounts chrome once its script child is re-inserted", async () => {
  const dom = new JSDOM(
    `<!DOCTYPE html><html><head></head><body></body></html>`,
    {
      runScripts: "dangerously",
      pretendToBeVisual: true,
    },
  );
  const { window } = dom;
  const { document } = window;
  window.DOMMatrix = DOMMatrix;
  const origCreate = document.createElement.bind(document);
  document.createElement = (tag) => {
    const el = origCreate(tag);
    if (String(tag).toLowerCase() === "canvas") attachCanvas(el, 600, 400);
    return el;
  };
  const alpineScript = document.createElement("script");
  alpineScript.textContent = ALPINE;
  document.body.appendChild(alpineScript);
  await tick(window);

  // Build a complete fragment (including its inline viewer `<script>`), just as
  // `layout_view --fragment` writes.
  const fragment = viewerMarkup("rv-innerhtml", sampleSceneData(), {
    shadow: true,
  }).replace(/<\/div>\s*$/, `<script>${scriptSource}</script></div>`);
  const container = document.createElement("div");
  document.body.appendChild(container);
  container.innerHTML = fragment;

  const root = document.getElementById("rv-innerhtml");
  assert.equal(
    root.shadowRoot,
    null,
    "HTML5 innerHTML leaves declarative shadow template and script inert until activated",
  );
  assert.equal(root._layoutView, undefined);

  // Documented host insertion step: re-insert executable `<script>` children.
  Object.defineProperty(root, "clientWidth", {
    value: 1000,
    configurable: true,
  });
  const tpl = root.querySelector(":scope > template[shadowrootmode]");
  attachCanvas(tpl.content.querySelector("canvas"), 600, 400);
  for (const oldScript of [...root.querySelectorAll("script")]) {
    if (oldScript.type === "application/json") continue;
    const fresh = document.createElement("script");
    fresh.textContent = oldScript.textContent;
    oldScript.replaceWith(fresh);
  }
  await tick(window);

  assert.ok(root.shadowRoot, "re-inserted script upgraded Shadow Root");
  assert.ok(root._layoutView, "layout view mounted");
  assert.equal(
    root.shadowRoot.querySelectorAll(".body > div.chrome").length,
    1,
  );
  assert.ok(root.shadowRoot.querySelector(".body > div.chrome")._x_dataStack);
  const canvas = root.shadowRoot.querySelector("canvas");
  const pixels = canvas
    .getContext("2d")
    .getImageData(0, 0, canvas.width, canvas.height).data;
  assert.ok(pixels.some((v, idx) => idx % 4 !== 3 && v > 0));
  window.close();
});

test("x-ignore on a host ancestor (direct or across an outer Shadow Root) leaves chrome unmounted in both Alpine load orders", async () => {
  for (const nestedInOuterShadow of [false, true]) {
    for (const alpineFirst of [true, false]) {
      const dom = new JSDOM(
        `<!DOCTYPE html><html><head></head><body><main id="host" x-data="{}" x-ignore></main></body></html>`,
        { runScripts: "dangerously", pretendToBeVisual: true },
      );
      const { window } = dom;
      const { document } = window;
      window.DOMMatrix = DOMMatrix;
      const origCreate = document.createElement.bind(document);
      document.createElement = (tag) => {
        const el = origCreate(tag);
        if (String(tag).toLowerCase() === "canvas") attachCanvas(el, 600, 400);
        return el;
      };
      const runScript = (text, parent = document.body) => {
        const s = document.createElement("script");
        s.textContent = text;
        parent.appendChild(s);
      };
      if (alpineFirst) {
        runScript(ALPINE);
        await tick(window);
      }
      const host = document.getElementById("host");
      let mountPoint = host;
      if (nestedInOuterShadow) {
        const card = document.createElement("div");
        host.appendChild(card);
        mountPoint = card.attachShadow({ mode: "open" });
      }
      const holder = document.createElement("div");
      holder.innerHTML = viewerMarkup("rv-xignore", sampleSceneData(), {
        shadow: true,
      });
      const root = holder.firstElementChild;
      Object.defineProperty(root, "clientWidth", {
        value: 1000,
        configurable: true,
      });
      const tpl = root.querySelector(":scope > template[shadowrootmode]");
      attachCanvas(tpl.content.querySelector("canvas"), 600, 400);
      mountPoint.appendChild(root);
      runScript(
        `(function(__ledareHost,__ledareHostId){${scriptSource}\n})(this&&this.nodeType===1?this:null,${JSON.stringify("rv-xignore")});`,
        root,
      );
      if (!alpineFirst) {
        runScript(ALPINE);
      }
      await tick(window);

      const label = `nestedInOuterShadow=${nestedInOuterShadow}, alpineFirst=${alpineFirst}`;
      const sr = root.shadowRoot;
      assert.ok(sr.querySelector("template.chrome"), label);
      assert.equal(sr.querySelector(".body > div.chrome"), null, label);
      assert.equal(root.classList.contains("chrome-ready"), false, label);
      sr.querySelector(".zoom-in").click();
      assert.equal(root._layoutView.view.fitted, false, label);
      sr.querySelector(".mode-mask").click();
      assert.equal(root._layoutView.view.mode, "mask", label);
      window.close();
    }
  }
});

test("same-named targets from different packages stay isolated for cross-probing and mixed-view/shadow keyboard focus", async () => {
  const mkOta = () => {
    const data = sampleSceneData();
    data.title = "ota";
    data.pdk = "sky130A";
    data.nets[0].name = "vdd";
    return data;
  };
  const dom = new JSDOM(
    `<!DOCTYPE html><html><head></head><body><div id="sv-other" class="ledare-view schematic-view" tabindex="-1"></div></body></html>`,
    { runScripts: "dangerously", pretendToBeVisual: true },
  );
  const { window } = dom;
  const { document } = window;
  window.DOMMatrix = DOMMatrix;
  const origCreate = document.createElement.bind(document);
  document.createElement = (tag) => {
    const el = origCreate(tag);
    if (String(tag).toLowerCase() === "canvas") attachCanvas(el, 600, 400);
    return el;
  };
  const alpineScript = document.createElement("script");
  alpineScript.textContent = ALPINE;
  document.body.appendChild(alpineScript);
  await tick(window);

  const mountOne = (id, probeGroup, parent = document.body) => {
    const holder = document.createElement("div");
    holder.innerHTML = viewerMarkup(id, mkOta(), {
      shadow: true,
      probeGroup,
    });
    const root = holder.firstElementChild;
    Object.defineProperty(root, "clientWidth", {
      value: 1000,
      configurable: true,
    });
    const tpl = root.querySelector(":scope > template[shadowrootmode]");
    attachCanvas(tpl.content.querySelector("canvas"), 600, 400);
    parent.appendChild(root);
    const s = document.createElement("script");
    s.textContent = `(function(__ledareHost,__ledareHostId){${scriptSource}\n})(this&&this.nodeType===1?this:null,${JSON.stringify(id)});`;
    root.appendChild(s);
    return root;
  };

  // Both circuits share display title `ota` and PDK `sky130A`, distinguished by
  // canonical package-qualified probe groups `//a:ota@sky130A` vs `//b:ota@sky130A`.
  const outerCardA = document.createElement("div");
  document.body.appendChild(outerCardA);
  const outerSrA = outerCardA.attachShadow({ mode: "open" });
  const otaA = mountOne("rv-a-ota", "//a:ota@sky130A", outerSrA);
  const outerCardB = document.createElement("div");
  document.body.appendChild(outerCardB);
  const outerSrB = outerCardB.attachShadow({ mode: "open" });
  const otaB = mountOne("rv-b-ota", "//b:ota@sky130A", outerSrB);
  await tick(window);

  const announced = [];
  window.addEventListener("ledare:select", (event) => {
    announced.push({ ...event.detail });
  });
  const tell = (detail) =>
    window.dispatchEvent(new window.CustomEvent("ledare:select", { detail }));

  // Selecting `vdd` in `//a:ota` selects `vdd` only in `rv-a-ota`, never `rv-b-ota`.
  tell({
    kind: "net",
    name: "vdd",
    source: "sv-a-ota",
    group: "//a:ota@sky130A",
  });
  await tick(window);
  assert.deepEqual(
    { ...otaA._layoutView.view.pinned },
    { kind: "net", index: 0 },
  );
  assert.equal(otaB._layoutView.view.pinned, null);

  // Clicking `M1` in `//b:ota` announces `//b:ota@sky130A` and leaves `//a:ota` alone.
  otaB.shadowRoot.querySelector('.tabs button[data-tab="devices"]').click();
  await tick(window);
  otaB.shadowRoot.querySelector(".panel .row-btn").click();
  await tick(window);
  assert.deepEqual(announced.at(-1), {
    kind: "part",
    name: "M1",
    source: "rv-b-ota",
    group: "//b:ota@sky130A",
  });
  assert.deepEqual(
    { ...otaB._layoutView.view.pinned },
    { kind: "device", index: 0 },
  );
  assert.deepEqual(
    { ...otaA._layoutView.view.pinned },
    { kind: "net", index: 0 },
  );

  // Clearing `//a:ota` clears only `rv-a-ota`, never `rv-b-ota`.
  tell({
    kind: null,
    name: null,
    source: "sv-a-ota",
    group: "//a:ota@sky130A",
  });
  await tick(window);
  assert.equal(otaA._layoutView.view.pinned, null);
  assert.deepEqual(
    { ...otaB._layoutView.view.pinned },
    { kind: "device", index: 0 },
  );

  // Keyboard ownership across an outer Shadow Root: zoom both viewers in, focus
  // `rv-b-ota` inside `outerCard.shadowRoot`, and press `0` -> only `rv-b-ota`
  // resets to fit while `rv-a-ota` stays zoomed in.
  otaA.shadowRoot.querySelector(".zoom-in").click();
  otaB.shadowRoot.querySelector(".zoom-in").click();
  assert.equal(otaA._layoutView.view.fitted, false);
  assert.equal(otaB._layoutView.view.fitted, false);
  const shellB = otaB.shadowRoot.querySelector(".shell");
  assert.equal(
    otaB.hasAttribute("tabindex"),
    false,
    "layout shadow host omits tabindex so Tab reaches inside the shadow tree",
  );
  assert.equal(shellB.getAttribute("tabindex"), "-1");
  shellB.focus();
  shellB.dispatchEvent(
    new window.KeyboardEvent("keydown", {
      key: "0",
      bubbles: true,
      composed: true,
    }),
  );
  assert.equal(otaB._layoutView.view.fitted, true);
  assert.equal(otaA._layoutView.view.fitted, false);

  // Focusing a button outside both separate Shadow Roots and pressing `0` must
  // NOT reset either viewer.
  otaB.shadowRoot.querySelector(".zoom-in").click();
  assert.equal(otaB._layoutView.view.fitted, false);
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
  assert.equal(otaA._layoutView.view.fitted, false);
  assert.equal(otaB._layoutView.view.fitted, false);

  // Pressing Escape while a sibling `.schematic-view` holds focus must not clear
  // any layout view's pin.
  otaA._layoutView.pin({ kind: "entity", index: 2 });
  const schematicView = document.getElementById("sv-other");
  schematicView.focus();
  assert.equal(document.activeElement, schematicView);
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "Escape" }));
  await tick(window);
  assert.deepEqual(
    { ...otaA._layoutView.view.pinned },
    { kind: "entity", index: 2 },
  );
  assert.deepEqual(
    { ...otaB._layoutView.view.pinned },
    { kind: "device", index: 0 },
  );
  window.close();
});

test("activating the second of two identical layout fragments in separate or shared Shadow Roots never mounts the first", async () => {
  for (const sharedShadow of [false, true]) {
    const dom = new JSDOM(
      `<!DOCTYPE html><html><head></head><body></body></html>`,
      {
        runScripts: "dangerously",
        pretendToBeVisual: true,
      },
    );
    const { window } = dom;
    const { document } = window;
    window.DOMMatrix = DOMMatrix;
    const origCreate = document.createElement.bind(document);
    document.createElement = (tag) => {
      const el = origCreate(tag);
      if (String(tag).toLowerCase() === "canvas") attachCanvas(el, 600, 400);
      return el;
    };
    const boundScript = `(function(__ledareHost,__ledareHostId){${scriptSource}\n})(this&&this.nodeType===1?this:null,${JSON.stringify("rv-dup")});`;
    const fragmentHtml = viewerMarkup("rv-dup", sampleSceneData(), {
      shadow: true,
    }).replace(/<\/div>\s*$/, `<script>${boundScript}</script></div>`);

    let first;
    let second;
    if (sharedShadow) {
      const card = document.createElement("div");
      const cardSr = card.attachShadow({ mode: "open" });
      cardSr.innerHTML = fragmentHtml + fragmentHtml;
      document.body.appendChild(card);
      [first, second] = cardSr.querySelectorAll(".ledare-view.layout-view");
      for (const r of [first, second]) {
        const tpl = r.querySelector(":scope > template[shadowrootmode]");
        attachCanvas(tpl.content.querySelector("canvas"), 600, 400);
      }
    } else {
      const embedInert = () => {
        const card = document.createElement("div");
        const cardSr = card.attachShadow({ mode: "open" });
        cardSr.innerHTML = fragmentHtml;
        const root = cardSr.firstElementChild;
        const tpl = root.querySelector(":scope > template[shadowrootmode]");
        attachCanvas(tpl.content.querySelector("canvas"), 600, 400);
        document.body.appendChild(card);
        return root;
      };
      first = embedInert();
      second = embedInert();
    }
    const label = `sharedShadow=${sharedShadow}`;
    assert.equal(first.id, second.id, label);

    // Bare replacement on duplicate-ID copies refuses to mount `first`.
    const old = second.querySelector(":scope > script:not([type])");
    const scriptText = old.textContent;
    const fresh = document.createElement("script");
    fresh.textContent = scriptText;
    old.replaceWith(fresh);
    await tick(window);
    assert.equal(first.shadowRoot, null, label);
    assert.equal(first._layoutView, undefined, label);

    // Host-bound activation (`new Function(text).call(second)`) mounts ONLY `second`.
    new window.Function(scriptText).call(second);
    await tick(window);
    assert.equal(first.shadowRoot, null, label);
    assert.equal(first._layoutView, undefined, label);
    assert.ok(second.shadowRoot, label);
    assert.ok(second._layoutView, label);

    // Repeat activation on already-mounted `second` (host-bound, bare script
    // replacement, AND `<script type="text/javascript">` replacement) must
    // never mount `first`.
    const secondView = second._layoutView;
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
    assert.equal(first._layoutView, undefined, label);
    assert.equal(second._layoutView, secondView, label);
    window.close();
  }
});

test("host focus switches to Mask, updates inspector, clears via Unpin/Escape, yields to later user pin, and ignores external ledare:select clears", async () => {
  const { window, root, sr } = await mountFixture(1000, 600);
  const api = root._layoutView;
  assert.equal(api.view.mode, "logical");

  const announced = [];
  window.addEventListener("ledare:select", (event) => {
    announced.push({ ...event.detail });
  });
  const hostFocusEvents = [];
  root.addEventListener("ledare:focus", (event) => {
    hostFocusEvents.push(event.detail);
  });

  // Calling focus switches instantly from Logical to Mask and names the set in the inspector.
  const res = JSON.parse(
    JSON.stringify(
      api.focus({
        devices: ["M1"],
        nets: ["x"],
        layer: "m1",
        points: [[0, 900]],
      }),
    ),
  );
  await tick(window);
  assert.equal(api.view.mode, "mask");
  assert.deepEqual(res.shown.devices, ["M1"]);
  assert.deepEqual(res.shown.nets, ["x"]);
  assert.equal(res.shown.layer, "m1");
  assert.equal(res.shown.points, 1);
  assert.equal(announced.length, 0, "host focus does not echo ledare:select");
  assert.equal(
    hostFocusEvents.length,
    0,
    "host's own focus() call does not fire ledare:focus",
  );

  const inspector = sr.querySelector(".inspector");
  assert.match(inspector.textContent, /M1/);
  assert.match(inspector.textContent, /net x on m1/);
  assert.match(inspector.textContent, /Unpin/);

  // External ledare:select clear must not clear a host set focus.
  window.dispatchEvent(
    new window.CustomEvent("ledare:select", {
      detail: { kind: null, name: null, source: "other", group: "ota@demo" },
    }),
  );
  await tick(window);
  assert.equal(api.view.pinned?.kind, "set");
  assert.equal(hostFocusEvents.length, 0);

  // Hovering a device previews on top of the set focus, and leaving restores it.
  sr.querySelector('.tabs button[data-tab="devices"]').click();
  await tick(window);
  const devBtn = sr.querySelector(".panel .row-btn");
  devBtn.dispatchEvent(new window.MouseEvent("mouseenter"));
  assert.equal(api.view.hover?.kind, "device");
  devBtn.dispatchEvent(new window.MouseEvent("mouseleave"));
  assert.equal(api.view.hover, null);
  assert.equal(api.view.pinned?.kind, "set");

  // Clicking a device in the sidebar afterwards replaces the set focus with the
  // user's pin and notifies the host via `ledare:focus` (detail: null).
  devBtn.click();
  await tick(window);
  assert.deepEqual({ ...api.view.pinned }, { kind: "device", index: 0 });
  assert.deepEqual(hostFocusEvents, [null]);
  assert.equal(announced.at(-1).kind, "part");

  // Setting focus again and clicking Unpin clears it, notifies the host via
  // `ledare:focus`, and does NOT broadcast a null `ledare:select` to siblings.
  const announcedBeforeUnpin = announced.length;
  api.focus({ points: [[0, 900]] });
  await tick(window);
  assert.equal(api.view.pinned?.kind, "set");
  assert.match(inspector.textContent, /Point \(0\.00, 0\.90\) µm/);
  inspector.querySelector(".unpin").click();
  await tick(window);
  assert.equal(api.view.pinned, null);
  assert.deepEqual(hostFocusEvents, [null, null]);
  assert.equal(
    announced.length,
    announcedBeforeUnpin,
    "Unpin of host set focus does not clear sibling views via ledare:select",
  );

  // Escape likewise notifies the host via `ledare:focus` without sending null `ledare:select`.
  api.focus({ boxes: [[-1000, 500, 1000, 1500]] });
  await tick(window);
  assert.equal(api.view.pinned?.kind, "set");
  (root.shadowRoot || root).querySelector(".shell").focus();
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "Escape" }));
  await tick(window);
  assert.equal(api.view.pinned, null);
  assert.deepEqual(hostFocusEvents, [null, null, null]);
  assert.equal(
    announced.length,
    announcedBeforeUnpin,
    "Escape of host set focus does not clear sibling views via ledare:select",
  );

  // Host calling `focus(null)` itself does NOT emit `ledare:focus`.
  api.focus({ points: [[0, 900]] });
  api.focus(null);
  assert.equal(api.view.pinned, null);
  assert.deepEqual(hostFocusEvents, [null, null, null]);
  window.close();
});

test("render_png accepts --focus JSON and rejects malformed --focus JSON", () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "rv-png-focus-"));
  const squareHtml = path.join(import.meta.dirname, "square.html");
  const plainPng = path.join(tmpDir, "plain.png");
  const focusedPng = path.join(tmpDir, "focused.png");
  const renderPngPath = path.join(import.meta.dirname, "render_png.mjs");

  const runPlain = spawnSync(
    process.execPath,
    [
      renderPngPath,
      `--html=${squareHtml}`,
      `--output=${plainPng}`,
      "--width=320",
      "--height=240",
    ],
    { encoding: "utf8" },
  );
  assert.equal(runPlain.status, 0, runPlain.stderr);

  const focusJson = JSON.stringify({
    boxes: [[2000, 2000, 4000, 4000]],
    points: [[3000, 3000]],
    reveal: true,
  });
  const runFocused = spawnSync(
    process.execPath,
    [
      renderPngPath,
      `--html=${squareHtml}`,
      `--output=${focusedPng}`,
      "--width=320",
      "--height=240",
      "--focus",
      focusJson,
    ],
    { encoding: "utf8" },
  );
  assert.equal(runFocused.status, 0, runFocused.stderr);
  const plainBytes = fs.readFileSync(plainPng);
  const focusedBytes = fs.readFileSync(focusedPng);
  assert.ok(focusedBytes.length > 0);
  assert.equal(
    plainBytes.equals(focusedBytes),
    false,
    "focused PNG differs from plain PNG",
  );

  const runBad = spawnSync(
    process.execPath,
    [
      renderPngPath,
      `--html=${squareHtml}`,
      `--output=${path.join(tmpDir, "bad.png")}`,
      "--focus={not-json}",
    ],
    { encoding: "utf8" },
  );
  assert.notEqual(runBad.status, 0);
  assert.match(runBad.stderr, /--focus: invalid JSON/);
});

test("host focus with reveal handles a layout embedded in a hidden tab before and after it becomes visible", async () => {
  const { window, root } = await mountFixture(1000, 600);
  const api = root._layoutView;
  const canvas = root.querySelector("canvas");
  let cw = 0;
  let ch = 0;
  Object.defineProperty(canvas, "clientWidth", {
    get: () => cw,
    configurable: true,
  });
  Object.defineProperty(canvas, "clientHeight", {
    get: () => ch,
    configurable: true,
  });

  // Simulate mount while hidden inside `div.layout-embed[hidden]`.
  window.dispatchEvent(new window.Event("resize"));
  assert.equal(canvas.width, 1);
  assert.equal(canvas.height, 1);

  // Case 1: focus({ reveal: true }) called while still hidden, then tab opens.
  api.focus({ points: [[2000, 1000]], reveal: true });
  assert.ok(api.view.pendingReveal, "defers reveal while canvas is 0x0");
  cw = 480;
  ch = 400;
  window.dispatchEvent(new window.Event("resize"));
  assert.equal(
    api.view.pendingReveal,
    null,
    "applies pending reveal once visible",
  );
  assert.equal(canvas.width, 480);
  assert.equal(canvas.height, 400);
  assert.equal(api.view.fitted, false, "zoomed in from fit to reveal point");
  const px = 2000 * api.view.scale + api.view.x;
  const py = api.view.y - 1000 * api.view.scale;
  assert.ok(px > 20 && px < 460 && py > 20 && py < 380);

  // Case 2: tab becomes visible and focus({ reveal: true }) runs synchronously
  // before ResizeObserver fires.
  cw = 0;
  ch = 0;
  window.dispatchEvent(new window.Event("resize"));
  assert.equal(canvas.width, 1);
  cw = 420;
  ch = 360;
  api.focus({ points: [[-2000, 2000]], reveal: true });
  assert.equal(canvas.width, 420, "resizes canvas synchronously before reveal");
  assert.equal(canvas.height, 360);
  assert.equal(api.view.fitted, false);
  const px2 = -2000 * api.view.scale + api.view.x;
  const py2 = api.view.y - 2000 * api.view.scale;
  assert.ok(px2 > 20 && px2 < 400 && py2 > 20 && py2 < 340);
  window.close();
});

test("root._layoutView.configure controls title badge and slim inspector without changing defaults or resizing on hover", async () => {
  const scene = sampleSceneData();
  scene.devices.push({ ...scene.devices[0], name: "M2" });
  const { window, root } = await mountFixture(700, 560, scene);
  const api = root._layoutView;
  const sr = root.shadowRoot || root;
  const inspector = sr.querySelector(".inspector");
  assert.ok(inspector, "inspector mounted");

  // 1. Default state (no configure call): neither host class present, hovering
  //    never touches inspector.style.height or `.hover-locked`.
  assert.equal(root.classList.contains("hide-title"), false);
  assert.equal(root.classList.contains("slim-inspector"), false);
  sr.querySelector('.tabs button[data-tab="devices"]').click();
  await tick(window);
  const devBtns = Array.from(sr.querySelectorAll(".panel .row-btn"));
  assert.ok(devBtns.length >= 2, "at least two devices in fixture");
  devBtns[0].dispatchEvent(new window.MouseEvent("mouseenter"));
  assert.equal(inspector.classList.contains("hover-locked"), false);
  assert.equal(inspector.style.height, "");
  devBtns[0].dispatchEvent(new window.MouseEvent("mouseleave"));
  await tick(window);

  // 2. Partial calls merge options, omitted keys keep their current value, and
  //    malformed calls throw TypeError without mutating state.
  const plain = (v) => JSON.parse(JSON.stringify(v));
  assert.deepEqual(plain(api.configure({})), {
    hideTitle: false,
    slimInspector: false,
  });
  assert.deepEqual(plain(api.configure({ hideTitle: true })), {
    hideTitle: true,
    slimInspector: false,
  });
  assert.equal(root.classList.contains("hide-title"), true);
  assert.equal(root.classList.contains("slim-inspector"), false);

  for (const [bad, pattern] of [
    [null, /plain object/],
    [undefined, /plain object/],
    ["compact", /plain object/],
    [[], /plain object/],
    [new Map([["hideTitle", true]]), /plain object/],
    [new Date(0), /plain object/],
    [new (class Options {})(), /plain object/],
    [Object.create({ hideTitle: true }), /plain object/],
    [{ compact: true }, /unknown key "compact"/],
    [{ hideTitle: 1 }, /hideTitle must be a boolean/],
    [{ slimInspector: "yes" }, /slimInspector must be a boolean/],
  ]) {
    assert.throws(() => api.configure(bad), {
      name: "TypeError",
      message: pattern,
    });
  }
  assert.equal(root.classList.contains("hide-title"), true);
  assert.equal(root.classList.contains("slim-inspector"), false);
  // An option inherited, or not enumerable, isn't one given: it changes
  // nothing and isn't answered.
  const inherited = Object.create(
    Object.assign(Object.create(null), { slimInspector: "yes" }),
  );
  const hidden = Object.defineProperty({}, "slimInspector", {
    value: "yes",
    enumerable: false,
  });
  for (const odd of [inherited, hidden]) {
    assert.deepEqual(plain(api.configure(odd)), {
      hideTitle: true,
      slimInspector: false,
    });
  }
  // The slim inspector is two lines tall at least, so that a hovered
  // device's description shows and pinning one leaves the canvas as it is
  // (jsdom lays nothing out: the rule's text is what a test here can hold).
  assert.match(
    squarePageHtml,
    /:host\(\.slim-inspector\) \.inspector\s*\{[^}]*min-height:\s*52px/,
  );

  // 3. Enabling slimInspector locks inspector height during hover previews and
  //    keeps it locked across rapid adjacent-item transitions, then unlocks
  //    after Alpine restores idle/pinned content.
  assert.deepEqual(plain(api.configure({ slimInspector: true })), {
    hideTitle: true,
    slimInspector: true,
  });
  assert.equal(root.classList.contains("hide-title"), true);
  assert.equal(root.classList.contains("slim-inspector"), true);

  let measuredHeight = 30;
  inspector.getBoundingClientRect = () => ({
    top: 0,
    left: 0,
    right: 440,
    bottom: measuredHeight,
    width: 440,
    height: measuredHeight,
  });

  // Hover device 0 from idle: locks immediately at 30px before Alpine flushes.
  devBtns[0].dispatchEvent(new window.MouseEvent("mouseenter"));
  assert.equal(inspector.classList.contains("hover-locked"), true);
  assert.equal(inspector.style.height, "30px");

  // Rapid move from device 0 -> device 1 before nextTick: stays locked at 30px
  // without ever unlocking or re-measuring hover height.
  measuredHeight = 72;
  devBtns[0].dispatchEvent(new window.MouseEvent("mouseleave"));
  devBtns[1].dispatchEvent(new window.MouseEvent("mouseenter"));
  assert.equal(inspector.classList.contains("hover-locked"), true);
  assert.equal(inspector.style.height, "30px");
  await tick(window);
  assert.equal(inspector.classList.contains("hover-locked"), true);
  assert.equal(inspector.style.height, "30px");

  // Leaving device 1 unlocks on nextTick once idle content is restored.
  measuredHeight = 30;
  devBtns[1].dispatchEvent(new window.MouseEvent("mouseleave"));
  await tick(window);
  assert.equal(inspector.classList.contains("hover-locked"), false);
  assert.equal(inspector.style.height, "");

  // Clicking device 0 while hovering pins it and unlocks so the pinned content
  // and "Unpin (Esc)" can grow up to the cap.
  devBtns[0].dispatchEvent(new window.MouseEvent("mouseenter"));
  assert.equal(inspector.classList.contains("hover-locked"), true);
  devBtns[0].click();
  await tick(window);
  assert.equal(inspector.classList.contains("hover-locked"), false);
  assert.equal(inspector.style.height, "");
  assert.ok(inspector.querySelector(".unpin"), "Unpin button reachable");

  // Hovering device 1 while device 0 is pinned (56px tall) locks at 56px.
  measuredHeight = 56;
  devBtns[1].dispatchEvent(new window.MouseEvent("mouseenter"));
  assert.equal(inspector.classList.contains("hover-locked"), true);
  assert.equal(inspector.style.height, "56px");
  devBtns[1].dispatchEvent(new window.MouseEvent("mouseleave"));
  await tick(window);
  assert.equal(inspector.classList.contains("hover-locked"), false);
  assert.equal(inspector.style.height, "");

  // 4. Host focus({ reveal: true }) re-frames cleanly if slimInspector changes
  //    canvas height when Alpine flushes the new pinned inspector.
  const canvas = sr.querySelector("canvas");
  let cw = 446;
  let ch = 374;
  Object.defineProperty(canvas, "clientWidth", {
    get: () => cw,
    configurable: true,
  });
  Object.defineProperty(canvas, "clientHeight", {
    get: () => ch,
    configurable: true,
  });
  window.dispatchEvent(new window.Event("resize"));
  assert.equal(canvas.height, 374);
  api.focus({ points: [[2000, 1000]], reveal: true });
  // Simulate inspector growing by 24px as Alpine flushes the pinned set focus.
  ch = 350;
  await tick(window);
  assert.equal(canvas.height, 350, "re-measured post-flush canvas height");
  const px = 2000 * api.view.scale + api.view.x;
  const py = api.view.y - 1000 * api.view.scale;
  assert.ok(px > 20 && px < 426 && py > 20 && py < 330);

  // 5. Turning options back off restores default classes and clears any lock.
  devBtns[1].dispatchEvent(new window.MouseEvent("mouseenter"));
  assert.equal(inspector.classList.contains("hover-locked"), true);
  assert.deepEqual(
    plain(api.configure({ hideTitle: false, slimInspector: false })),
    {
      hideTitle: false,
      slimInspector: false,
    },
  );
  assert.equal(root.classList.contains("hide-title"), false);
  assert.equal(root.classList.contains("slim-inspector"), false);
  assert.equal(inspector.classList.contains("hover-locked"), false);
  assert.equal(inspector.style.height, "");
  window.close();
});

test("keyboard navigation: host omits tabindex, Tab order flows toolbar -> sidebar tabs -> roving lists -> inspector, and Escape unpins cleanly", async () => {
  const data = sampleSceneData();
  // Add a large Devices list (40 devices) so roving tabindex is tested at scale.
  const baseDev = data.devices[0];
  data.devices = Array.from({ length: 40 }, (_, i) => ({
    ...baseDev,
    name: `M${i + 1}`,
    summary: `dev ${i + 1}`,
  }));
  const dom = new JSDOM(
    `<!DOCTYPE html><html><body>${viewerMarkup("rv-kbd", data, { shadow: true })}</body></html>`,
    { runScripts: "outside-only", pretendToBeVisual: true },
  );
  const { window } = dom;
  const { document } = window;
  window.DOMMatrix = DOMMatrix;
  window.devicePixelRatio = 1;
  const origCreate = document.createElement.bind(document);
  document.createElement = (tag) => {
    const el = origCreate(tag);
    if (String(tag).toLowerCase() === "canvas") attachCanvas(el, 16, 16);
    return el;
  };
  const root = document.getElementById("rv-kbd");
  Object.defineProperty(root, "clientWidth", {
    value: 1000,
    configurable: true,
  });
  const tpl = root.querySelector('template[shadowrootmode="open"]');
  const sr = root.attachShadow({ mode: "open" });
  sr.appendChild(tpl.content.cloneNode(true));
  tpl.remove();
  attachCanvas(sr.querySelector("canvas"), 720, 520);
  const scriptEl = document.createElement("script");
  root.append(scriptEl);
  Object.defineProperty(document, "currentScript", {
    value: scriptEl,
    configurable: true,
  });
  window.eval(scriptSource);
  window.eval(ALPINE);
  await tick(window);

  const api = root._layoutView;
  const shell = sr.querySelector(".shell");
  assert.equal(
    root.hasAttribute("tabindex"),
    false,
    "shadow host carries no tabindex so Tab enters the shadow tree",
  );
  assert.equal(
    shell.getAttribute("tabindex"),
    "-1",
    ".shell carries tabindex=-1 for pointer focus scoping",
  );

  // Collect all tabbable controls in shadow DOM order (excluding disabled,
  // hidden, and tabindex=-1).
  const tabbables = () =>
    Array.from(sr.querySelectorAll("button, input, [tabindex]")).filter(
      (el) => {
        if (el.disabled) return false;
        if (el.classList.contains("hidden")) return false;
        const ti = el.getAttribute("tabindex");
        if (ti !== null && Number(ti) < 0) return false;
        return true;
      },
    );

  // At Fit on Layers tab: Logical, Proportional, Mask, `+` (`-` and `Fit`
  // disabled), 1 active tab ("Layers"), 1 active non-empty layer checkbox.
  const initialStops = tabbables();
  assert.deepEqual(
    initialStops.map((el) =>
      el.tagName === "INPUT"
        ? `layer:${el.getAttribute("aria-label")}`
        : el.textContent.trim(),
    ),
    ["Logical", "Proportional", "Mask", "+", "Layers", "layer:diff"],
  );

  const describeEl = (el) =>
    el
      ? `<${el.tagName.toLowerCase()} class="${el.className}" data-tab="${el.dataset?.tab || ""}" data-index="${el.dataset?.index || ""}" data-layer="${el.dataset?.layerIndex || ""}">`
      : String(el);
  const assertFocused = (expected, msg) => {
    assert.ok(
      sr.activeElement === expected,
      `${msg}: expected ${describeEl(expected)}, got ${describeEl(sr.activeElement)}`,
    );
  };

  // Canvas mousedown focuses `.shell` for view-scoped shortcuts without
  // making the shadow host itself `tabindex="-1"`.
  sr.querySelector("canvas").dispatchEvent(
    new window.MouseEvent("mousedown", { button: 0, bubbles: true }),
  );
  assertFocused(shell, "canvas mousedown focuses .shell");

  const press = async (target, key) => {
    target.dispatchEvent(
      new window.KeyboardEvent("keydown", {
        key,
        bubbles: true,
        cancelable: true,
        composed: true,
      }),
    );
    await tick(window);
  };

  // Sidebar tablist is a single roving tab stop: ArrowRight moves to Devices
  // and updates aria-selected + tabindex.
  const layersTab = sr.querySelector('.tabs button[data-tab="layers"]');
  const devicesTab = sr.querySelector('.tabs button[data-tab="devices"]');
  layersTab.focus();
  await press(layersTab, "ArrowRight");
  assertFocused(devicesTab, "ArrowRight moves focus to Devices tab");
  assert.equal(devicesTab.getAttribute("tabindex"), "0");
  assert.equal(devicesTab.getAttribute("aria-selected"), "true");
  assert.equal(layersTab.getAttribute("tabindex"), "-1");
  assert.equal(layersTab.getAttribute("aria-selected"), "false");

  // Even with 40 devices, Devices list is ONE tab stop (`tabindex="0"` on one
  // row-btn, `tabindex="-1"` on the other 39).
  const devBtns = Array.from(sr.querySelectorAll("ul.panel button.row-btn"));
  assert.equal(devBtns.length, 40);
  assert.equal(
    devBtns.filter((b) => b.getAttribute("tabindex") === "0").length,
    1,
    "40 devices expose exactly 1 roving tab stop",
  );
  assert.equal(devBtns[0].getAttribute("tabindex"), "0");

  // ArrowDown / ArrowRight / End / Home move roving focus within the list.
  devBtns[0].focus();
  await press(devBtns[0], "ArrowDown");
  assertFocused(devBtns[1], "ArrowDown moves to second device");
  assert.equal(devBtns[1].getAttribute("tabindex"), "0");
  assert.equal(devBtns[0].getAttribute("tabindex"), "-1");
  await press(devBtns[1], "End");
  assertFocused(devBtns[39], "End moves to last device");
  assert.equal(devBtns[39].getAttribute("tabindex"), "0");
  await press(devBtns[39], "Home");
  assertFocused(devBtns[0], "Home moves to first device");

  // Pinning device 0 mounts inspector controls AFTER the sidebar in Tab order.
  devBtns[0].click();
  await tick(window);
  assert.deepEqual({ ...api.view.pinned }, { kind: "device", index: 0 });
  assert.equal(devBtns[0].getAttribute("aria-pressed"), "true");
  const pinnedStops = tabbables();
  const labels = pinnedStops.map((el) =>
    el.classList.contains("row-btn")
      ? `row:${el.dataset.index}`
      : el.textContent.trim(),
  );
  const rowPos = labels.indexOf("row:0");
  const unpinPos = labels.indexOf("Unpin (Esc)");
  assert.ok(
    rowPos >= 0 && unpinPos > rowPos,
    `Unpin follows sidebar: ${labels}`,
  );

  // Escape from a focused Devices row unpins cleanly.
  devBtns[0].focus();
  await press(devBtns[0], "Escape");
  assert.equal(api.view.pinned, null);
  assertFocused(devBtns[0], "focus stays on Devices row");

  // Re-pin, move focus to Unpin button, press Escape -> unpins and restores
  // focus to the sidebar roving item rather than dropping to document.body.
  devBtns[0].click();
  await tick(window);
  const unpinBtn = sr.querySelector(".inspector button.unpin");
  assert.ok(unpinBtn);
  unpinBtn.focus();
  await press(unpinBtn, "Escape");
  assert.equal(api.view.pinned, null);
  assertFocused(
    devBtns[0],
    "focus returns to sidebar roving control after focused Unpin unmounts",
  );

  // Switch back to Layers (Home on tabs): roving focus across non-empty layers,
  // and Escape still unpins while focus sits on a layer checkbox.
  devicesTab.focus();
  await press(devicesTab, "Home");
  assertFocused(layersTab, "Home moves focus back to Layers tab");
  const layerBoxes = Array.from(
    sr.querySelectorAll('ul.panel input[type="checkbox"]:not(:disabled)'),
  );
  assert.ok(layerBoxes.length >= 2);
  assert.equal(
    layerBoxes.filter((b) => b.getAttribute("tabindex") === "0").length,
    1,
    "Layers list is a single roving tab stop",
  );
  layerBoxes[0].focus();
  await press(layerBoxes[0], "ArrowDown");
  assertFocused(layerBoxes[1], "ArrowDown moves to second non-empty layer");
  assert.equal(layerBoxes[1].getAttribute("tabindex"), "0");

  api.pin({ kind: "device", index: 0 });
  await tick(window);
  await press(layerBoxes[1], "Escape");
  assert.equal(
    api.view.pinned,
    null,
    "Escape works when focus is on a layer checkbox (not blocked by isEditableKeyTarget)",
  );

  // Item 2: Mode shortcut digits (`3`, `2`, `1`) typed while focus sits on a
  // layer checkbox keep focus on the new mode's roving layer checkbox instead
  // of dropping to `document.body`.
  layerBoxes[1].focus();
  await press(layerBoxes[1], "3");
  assert.equal(api.view.mode, "mask");
  const maskBox = sr.querySelector(
    'ul.panel input[type="checkbox"][tabindex="0"]:not(:disabled)',
  );
  assert.ok(maskBox, "Mask mode mounts a roving non-empty layer checkbox");
  assertFocused(
    maskBox,
    "digit 3 on a layer checkbox keeps focus on Mask mode's roving checkbox",
  );
  await press(maskBox, "2");
  assert.equal(api.view.mode, "prop");
  const propBox = sr.querySelector(
    'ul.panel input[type="checkbox"][tabindex="0"]:not(:disabled)',
  );
  assert.ok(propBox, "Proportional mode mounts a roving layer checkbox");
  assertFocused(
    propBox,
    "digit 2 from Mask keeps focus on Proportional mode's roving checkbox",
  );
  await press(propBox, "1");
  assert.equal(api.view.mode, "logical");
  const logBox = sr.querySelector(
    'ul.panel input[type="checkbox"][tabindex="0"]:not(:disabled)',
  );
  assertFocused(
    logBox,
    "digit 1 from Proportional keeps focus on Logical mode's roving checkbox",
  );

  // Item 2 (zoom controls): pressing `0` (Fit) while focus sits on the now-
  // disabled Fit button moves focus to an enabled zoom sibling instead of
  // dropping to `document.body`.
  const zoomIn = sr.querySelector(".zoom-in");
  const fitBtn = sr.querySelector(".fit");
  zoomIn.click();
  assert.equal(fitBtn.disabled, false);
  fitBtn.focus();
  await press(fitBtn, "0");
  assert.equal(fitBtn.disabled, true);
  assertFocused(
    zoomIn,
    "Fit shortcut moves focus off the newly disabled Fit button to Zoom in",
  );

  // Item 3: When something is pinned (a device with net chips, or a host set
  // focus) and keyboard focus moves to a layer checkbox (setting
  // `view.focusedLayer`), the pin's inspector controls (`net-jump` chips and
  // `Unpin (Esc)`) remain mounted in Tab order after the checkbox while
  // pointer hover over a layer keeps its non-pinned preview unchanged.
  api.pin({ kind: "device", index: 0 });
  await tick(window);
  // jsdom does not track `:focus-visible`, so stub `matches(':focus-visible')`
  // on the checkbox to exercise the keyboard-focus layer preview path.
  const origMatches = logBox.matches.bind(logBox);
  logBox.matches = (sel) =>
    sel === ":focus-visible" ? true : origMatches(sel);
  logBox.blur();
  logBox.focus();
  await tick(window);
  assert.equal(api.view.focusedLayer, Number(logBox.dataset.layerIndex));
  assert.ok(
    sr.querySelector(".inspector button.unpin"),
    "Unpin stays mounted during keyboard focus on a layer checkbox",
  );
  const kbdNetChips = sr.querySelectorAll(".inspector button.net-jump");
  assert.ok(
    kbdNetChips.length > 0,
    "pinned device net chips stay mounted during keyboard focus on a layer checkbox",
  );
  const stopsWhileLayerFocused = tabbables();
  const cbPos = stopsWhileLayerFocused.indexOf(logBox);
  const chipPos = stopsWhileLayerFocused.indexOf(kbdNetChips[0]);
  const unpinKbdPos = stopsWhileLayerFocused.indexOf(
    sr.querySelector(".inspector button.unpin"),
  );
  assert.ok(
    cbPos >= 0 && chipPos > cbPos && unpinKbdPos > chipPos,
    "Tab order flows layer checkbox -> pinned net chips -> Unpin (Esc)",
  );
  // Moving focus from the layer checkbox onto the first net chip blurs the
  // layer and restores the pinned device in the inspector without unmounting
  // the focused chip button.
  const firstChip = kbdNetChips[0];
  firstChip.focus();
  await tick(window);
  assert.equal(api.view.focusedLayer, null);
  assert.equal(firstChip.isConnected, true);
  assertFocused(firstChip, "Tab onto net chip keeps focus after layer blur");

  // Same for a host set focus (as in sign-off "On the layout"): api.focus
  // switches to Mask mode, so query the Mask layer checkbox and check that
  // Unpin stays mounted during keyboard layer focus while pointer hover over
  // the layer still omits Unpin.
  api.focus({ devices: ["M1"] });
  await tick(window);
  assert.equal(api.view.mode, "mask");
  const maskLayerBox = sr.querySelector(
    'ul.panel input[type="checkbox"]:not(:disabled)',
  );
  assert.ok(maskLayerBox);
  const origMaskMatches = maskLayerBox.matches.bind(maskLayerBox);
  maskLayerBox.matches = (sel) =>
    sel === ":focus-visible" ? true : origMaskMatches(sel);
  maskLayerBox.focus();
  await tick(window);
  assert.equal(api.view.focusedLayer, Number(maskLayerBox.dataset.layerIndex));
  assert.ok(
    sr.querySelector(".inspector button.unpin"),
    "Unpin stays mounted for host set focus during keyboard layer focus",
  );
  const layerRow = maskLayerBox.closest(".layer-row");
  layerRow.dispatchEvent(new window.MouseEvent("mouseenter"));
  await tick(window);
  assert.equal(
    sr.querySelector(".inspector button.unpin"),
    null,
    "pointer hover preview over a layer keeps its non-pinned inspector",
  );
  layerRow.dispatchEvent(new window.MouseEvent("mouseleave"));
  await tick(window);
  maskLayerBox.matches = origMaskMatches;
  logBox.matches = origMatches;

  window.close();
});

test("Ports tab lists ordered groups and ungrouped ports, collapses, draws split pins, and flags missing pins", async () => {
  const data = sampleSceneData();
  data.hasMaskGeometry = true;
  data.nets = [
    {
      name: "vdd",
      role: "PWR",
      dir: "",
      color: "#ef4444",
      mate: "",
      rules: [],
      devices: ["M1"],
    },
    {
      name: "b0",
      role: "SIG",
      dir: "IN",
      color: "#f59e0b",
      mate: "",
      rules: [],
      devices: ["M1"],
    },
    {
      name: "b1",
      role: "SIG",
      dir: "IN",
      color: "#10b981",
      mate: "",
      rules: [],
      devices: ["M1"],
    },
    {
      name: "out",
      role: "SIG",
      dir: "OUT",
      color: "#ec4899",
      mate: "",
      rules: [],
      devices: ["M1"],
    },
    {
      name: "x",
      role: "INT",
      dir: "",
      color: "#a855f7",
      mate: "",
      rules: [],
      devices: ["M1"],
    },
  ];
  // Mirrored physical coordinates (b0 sits right of b1), but declaration order
  // stays vdd, bits[b0, b1], out. `b0` has two split pins; `b1` has no pin.
  data.ports = [
    {
      name: "vdd",
      role: "PWR",
      dir: "",
      net: 0,
      pins: [{ layer: "m2", rect: [-2000, 2600, 2000, 2800] }],
    },
    {
      name: "b0",
      role: "SIG",
      dir: "IN",
      group: "bits",
      net: 1,
      pins: [
        { layer: "m1", rect: [1000, 200, 1400, 600] },
        { layer: "m1", rect: [1800, 200, 2200, 600] },
      ],
    },
    {
      name: "b1",
      role: "SIG",
      dir: "IN",
      group: "bits",
      net: 2,
      pins: [],
    },
    {
      name: "out",
      role: "SIG",
      dir: "OUT",
      net: 3,
      pins: [{ layer: "m1", rect: [2400, 1000, 2800, 1400] }],
    },
  ];
  data.portGroups = [{ name: "bits", ports: [1, 2] }];

  const { window, root } = await mountFixture(1000, 600, data, {
    shadow: true,
  });
  const api = root._layoutView;
  const sr = root.shadowRoot;

  // Nets tab stays unchanged and still lists internal net `x`.
  const netsTab = sr.querySelector('.tabs button[data-tab="nets"]');
  const portsTab = sr.querySelector('.tabs button[data-tab="ports"]');
  assert.ok(
    portsTab && !portsTab.hidden,
    "Ports tab visible with circuit ports",
  );
  netsTab.click();
  await tick(window);
  const netNames = Array.from(
    sr.querySelectorAll("ul.panel button.row-btn .main-lbl"),
  ).map((el) => el.textContent);
  assert.deepEqual(netNames, ["vdd", "b0", "b1", "out", "x"]);

  // Switch to Ports tab: schematic declaration order, internal net excluded.
  portsTab.click();
  await tick(window);
  const readPortRows = () =>
    Array.from(sr.querySelectorAll("ul.panel button.row-btn")).map((btn) => ({
      kind: btn.dataset.kind,
      index: Number(btn.dataset.index),
      label: btn.querySelector(".main-lbl").textContent,
      sub: btn.querySelector(".sub")?.textContent || "",
      missing: Boolean(btn.querySelector(".sub.missing-pin")),
    }));

  const expanded = readPortRows();
  assert.deepEqual(expanded, [
    { kind: "port", index: 0, label: "vdd", sub: "", missing: false },
    {
      kind: "port-group",
      index: 0,
      label: "bits",
      sub: "1 missing",
      missing: true,
    },
    { kind: "port", index: 1, label: "b0", sub: "2 pins", missing: false },
    { kind: "port", index: 2, label: "b1", sub: "missing pin", missing: true },
    { kind: "port", index: 3, label: "out", sub: "OUT", missing: false },
  ]);

  // Collapse the `bits` group via its toggle button: member rows disappear.
  const toggleBtn = sr.querySelector(
    'button.pg-toggle[data-toggle-group="bits"]',
  );
  assert.ok(toggleBtn);
  assert.equal(toggleBtn.getAttribute("aria-expanded"), "true");
  toggleBtn.click();
  await tick(window);
  assert.equal(toggleBtn.getAttribute("aria-expanded"), "false");
  assert.deepEqual(
    readPortRows().map((r) => `${r.kind}:${r.label}`),
    ["port:vdd", "port-group:bits", "port:out"],
  );

  // Re-expand the group.
  toggleBtn.click();
  await tick(window);
  assert.equal(toggleBtn.getAttribute("aria-expanded"), "true");
  assert.equal(readPortRows().length, 5);

  // Roving tab stop: the entire Ports list exposes exactly one Tab stop
  // (`tabindex="-1"` on `.pg-toggle`), and ArrowLeft/ArrowRight collapse and
  // expand a focused port-group row from the keyboard.
  const portTabStops = Array.from(
    sr.querySelectorAll("ul.panel button:not(:disabled)"),
  ).filter((b) => b.tabIndex >= 0);
  assert.equal(
    portTabStops.length,
    1,
    "Ports list exposes exactly one roving Tab stop",
  );
  assert.equal(toggleBtn.getAttribute("tabindex"), "-1");
  const groupBtn = sr.querySelector(
    'button.row-btn[data-kind="port-group"][data-index="0"]',
  );
  groupBtn.focus();
  groupBtn.dispatchEvent(
    new window.KeyboardEvent("keydown", {
      key: "ArrowLeft",
      bubbles: true,
      cancelable: true,
      composed: true,
    }),
  );
  await tick(window);
  assert.equal(toggleBtn.getAttribute("aria-expanded"), "false");
  assert.equal(readPortRows().length, 3);
  groupBtn.dispatchEvent(
    new window.KeyboardEvent("keydown", {
      key: "ArrowRight",
      bubbles: true,
      cancelable: true,
      composed: true,
    }),
  );
  await tick(window);
  assert.equal(toggleBtn.getAttribute("aria-expanded"), "true");
  assert.equal(readPortRows().length, 5);

  // Pinning `bits` shows group inspector (member names, 2 pins, 1 missing pin, net chips).
  groupBtn.click();
  await tick(window);
  assert.deepEqual({ ...api.view.pinned }, { kind: "port-group", index: 0 });
  assert.equal(
    sr.querySelector(".inspector .title").textContent,
    "Port group bits",
  );
  const groupInspText = sr.querySelector(".inspector").textContent;
  assert.match(groupInspText, /Members: b0, b1\./);
  assert.match(groupInspText, /Pin geometry missing for b1\./);

  // Spy on canvas strokeRect calls in Proportional and Mask modes: split pins on
  // `b0` must produce 2 pin marker boxes (each stroked twice: halo + gold).
  const ctx = api.view.context;
  const origStrokeRect = ctx.strokeRect.bind(ctx);
  let goldStrokeCount = 0;
  ctx.strokeRect = (...args) => {
    if (ctx.strokeStyle === "#facc15") goldStrokeCount += 1;
    return origStrokeRect(...args);
  };

  // Logical -> Proportional -> Mask all redraw cleanly with `port-group` pinned.
  api.setMode("logical", true);
  await tick(window);
  goldStrokeCount = 0;
  api.setMode("prop", true);
  await tick(window);
  assert.ok(
    goldStrokeCount >= 2,
    `Proportional mode draws both split pin boxes (got ${goldStrokeCount})`,
  );

  goldStrokeCount = 0;
  api.setMode("mask", true);
  await tick(window);
  assert.ok(
    goldStrokeCount >= 2,
    `Mask mode draws both split pin boxes (got ${goldStrokeCount})`,
  );

  // Pinning individual missing-pin port `b1` flags missing pin geometry cleanly.
  const b1Btn = sr.querySelector(
    'button.row-btn[data-kind="port"][data-index="2"]',
  );
  b1Btn.click();
  await tick(window);
  assert.deepEqual({ ...api.view.pinned }, { kind: "port", index: 2 });
  assert.equal(sr.querySelector(".inspector .title").textContent, "Port b1");
  const b1InspText = sr.querySelector(".inspector").textContent;
  assert.match(b1InspText, /pin geometry missing/);
  assert.match(b1InspText, /Pin geometry is missing from the finished cell\./);

  // Clicking the net chip on `b1` jumps cleanly to the Nets tab.
  const netChip = sr.querySelector(".inspector button.net-jump");
  assert.ok(netChip);
  netChip.click();
  await tick(window);
  assert.deepEqual({ ...api.view.pinned }, { kind: "net", index: 2 });

  window.close();
});

test("standalone interface scene keeps interface-referenced layers non-empty and visible", async () => {
  const standaloneScene = {
    title: "inv_stick",
    pdk: "sky130A",
    hasInterface: true,
    hasLogical: false,
    hasProp: false,
    hasMaskGeometry: false,
    initialMode: "interface",
    unit: 0.001,
    lExtent: [-1600, -400, 1600, 7000],
    pExtent: [-1600, -400, 1600, 7000],
    cellL: [-1365, 0, 1365, 6645],
    cellP: [-1365, 0, 1365, 6645],
    layers: [
      [
        70,
        20,
        "m3 (met3.drawing)",
        "#9a63e3",
        "#9a63e3",
        1,
        null,
        1,
        "",
        0,
        0,
        null,
        [0],
        0,
      ],
      [
        69,
        20,
        "m2 (met2.drawing)",
        "#ec4899",
        "#f9a8d4",
        1,
        null,
        1,
        "",
        0,
        0,
        null,
        [1],
        1,
      ],
    ],
    layerIndices: { m3: [0], m2: [1] },
    stipples: [],
    groups: [],
    interface: {
      targetLabel: "//ledare/tests/physical_interface_authoring_test:inv_stick",
      pdk: "sky130A",
      topCell: "inv_stick",
      occurrencePath: "",
      hasGeometry: true,
      declarationOnly: false,
      checked: true,
      passed: true,
      unchecked: false,
      outline: [-1365, 0, 1365, 6645],
      localOriginNm: [0, 0],
      abuttingEdges: [],
      landmarks: [],
      portGroups: [],
      ports: [
        {
          name: "y",
          group: "",
          canLeaveOpen: false,
          singleUnnamedPin: true,
          status: "passed",
          selectionKey: {
            occurrencePath: "",
            resourceKind: "port",
            publicKey: "y",
          },
          pins: [
            {
              key: "",
              displayName: "y",
              layer: "m3",
              optionalPin: false,
              accessRole: "required_access",
              straightOrientation: "vertical",
              selectionKey: {
                occurrencePath: "",
                resourceKind: "pin",
                publicKey: "y",
              },
              loops: [
                [
                  [-150, 0],
                  [150, 0],
                  [150, 6645],
                  [-150, 6645],
                ],
              ],
              hitRects: [[-150, 0, 150, 6645]],
              bounds: [-150, 0, 150, 6645],
              anchor: [0, 3322.5],
              designated: null,
              incidentalEdgeSides: [],
              origins: [],
              attachments: [],
              status: "passed",
              inspector: {
                rule: "pin",
                source: "",
                owner: "inv_stick",
                units: "nm",
                status: "passed",
                detail: "",
              },
            },
          ],
          policyRows: [],
          sideCoverage: [],
          inspector: {
            rule: "port",
            source: "",
            owner: "inv_stick",
            units: "",
            status: "passed",
            detail: "",
          },
        },
      ],
      guarantees: [],
      reportSummary: "",
      diagnostics: [],
      internalChecks: [],
    },
    childBoundaries: [],
    frames: [],
    rowGroups: [],
    axes: [],
    colHeaders: [],
    trackHeaders: [],
    rowHeaders: [],
    gapLabels: [],
    vias: [],
    morph: [],
    lPolys: [],
    pPolys: [],
    devices: [],
    nets: [],
    statements: [],
    entities: [],
    labels: [],
    limits: [],
    stats: {},
  };

  const { window, root } = await mountFixture(1000, 600, standaloneScene);
  const api = root._layoutView;
  assert.equal(
    api.view.data.layers[0].empty,
    false,
    "used interface layer m3 must not be empty",
  );
  assert.equal(
    api.view.data.layers[0].visible,
    true,
    "used interface layer m3 must stay visible",
  );
  assert.equal(
    api.view.data.layers[1].empty,
    true,
    "unreferenced layer m2 stays empty",
  );
  assert.equal(
    api.view.data.layers[1].visible,
    false,
    "unreferenced layer m2 stays hidden",
  );
  window.close();
});

function sampleInterfaceSceneData() {
  const base = sampleSceneData();
  base.hasInterface = true;
  base.layerIndices = { diff: [0], m1: [1], m2: [2] };
  base.nets = [
    {
      name: "busy",
      role: "SIG",
      dir: "IN",
      color: "#38bdf8",
      mate: "",
      rules: [],
      devices: ["M1"],
    },
    {
      name: "clk",
      role: "SIG",
      dir: "IN",
      color: "#ec4899",
      mate: "",
      rules: [],
      devices: ["M1"],
    },
    {
      name: "b0",
      role: "SIG",
      dir: "IN",
      color: "#f59e0b",
      mate: "",
      rules: [],
      devices: ["M1"],
    },
    {
      name: "b1",
      role: "SIG",
      dir: "IN",
      color: "#10b981",
      mate: "",
      rules: [],
      devices: ["M1"],
    },
    {
      name: "vref",
      role: "PWR",
      dir: "",
      color: "#f97316",
      mate: "",
      rules: [],
      devices: ["M1"],
    },
    {
      name: "int_bus",
      role: "INT",
      dir: "",
      color: "#a855f7",
      mate: "",
      rules: [],
      devices: ["M1"],
    },
  ];
  base.maskPolys = [
    [1, [[1000, 200, 1200, 200, 1200, 1000, 1000, 1000]], 0, null, null, null],
  ];
  // Inverted-U pin `busy.u_arm`: left arm [1000..1200, 200..1000],
  // right arm [1800..2000, 200..1000], crossbar [1000..2000, 800..1000].
  // Empty notch is [1200..1800, 200..800].
  const uLoop = [
    [1000, 200],
    [1200, 200],
    [1200, 800],
    [1800, 800],
    [1800, 200],
    [2000, 200],
    [2000, 1000],
    [1000, 1000],
  ];
  // Hollow frame pin `clk.a`: outer [2400..3400, 400..1400], hole [2650..3150, 650..1150].
  const frameOuter = [
    [2400, 400],
    [3400, 400],
    [3400, 1400],
    [2400, 1400],
  ];
  const frameHole = [
    [2650, 650],
    [2650, 1150],
    [3150, 1150],
    [3150, 650],
  ];
  base.interface = {
    targetLabel: "//blocks/ota:ota",
    pdk: "demo",
    topCell: "ota",
    formatVersion: 1,
    semanticsVersion: 1,
    checked: true,
    passed: false,
    unchecked: false,
    externalGdsCell: null,
    declarationOnly: false,
    hasGeometry: true,
    isPrivateSubcell: false,
    occurrencePath: "",
    enclosingWiringCheck: null,
    outline: [0, 0, 4000, 2000],
    abuttingEdges: [
      {
        edge: "left",
        line: [0, 0, 0, 2000],
        status: "passed",
        selectionKey: {
          occurrencePath: "",
          resourceKind: "guarantee",
          publicKey: "abut:left",
        },
        inspector: {
          rule: "abutment",
          source: "ota.stk:10",
          owner: "//blocks/ota:ota",
          units: "",
          status: "passed",
          detail: "Abutting left edge.",
        },
      },
    ],
    landmarks: [
      {
        name: "signal",
        axis: "horizontal",
        coordinateQuarterNm: 4160,
        coordinateNm: 1040,
        line: [0, 1040, 4000, 1040],
        selectionKey: {
          occurrencePath: "",
          resourceKind: "landmark",
          publicKey: "signal",
        },
        publishedPosition: {
          requestedNm: 1000,
          requestedQuarterNm: 4000,
          actualQuarterNm: 4160,
          actualNm: 1040,
          localOriginNm: [0, 0],
          tickPoint: [2000, 1040],
          status: "violated",
          selectionKey: {
            occurrencePath: "",
            resourceKind: "guarantee",
            publicKey: "guarantee:line_at:signal",
          },
          diagnostics: [
            {
              key: "guarantee:line_at:signal",
              rule: "line_at",
              status: "violated",
              message: "landmark signal drifted by 40 nm",
              declaringLocation: "ota.stk:15",
              usingLocation: "",
              occurrencePath: "",
              port: "",
              pinKey: "",
            },
          ],
          inspector: {
            rule: "line_at",
            source: "ota.stk:15",
            owner: "//blocks/ota:ota",
            units: "nm",
            status: "violated",
            detail:
              "line_at `signal`: actual 1040 nm vs requested 1000 nm relative to local origin (0, 0).",
          },
        },
        sharedSources: [
          {
            port: "clk",
            pinKey: "a",
            handle: "run_clk",
            selectionKey: {
              occurrencePath: "",
              resourceKind: "pin",
              publicKey: "clk:a",
            },
          },
        ],
        inspector: {
          rule: "landmark",
          source: "ota.stk:15",
          owner: "//blocks/ota:ota",
          units: "quarter_nm",
          status: "violated",
          detail: "horizontal landmark `signal` at 1040 nm.",
        },
      },
      {
        name: "busy",
        axis: "vertical",
        coordinateQuarterNm: 2400,
        coordinateNm: 600,
        line: [600, 0, 600, 2000],
        selectionKey: {
          occurrencePath: "",
          resourceKind: "landmark",
          publicKey: "busy",
        },
        publishedPosition: null,
        sharedSources: [],
        inspector: {
          rule: "landmark",
          source: "ota.stk:18",
          owner: "//blocks/ota:ota",
          units: "quarter_nm",
          status: "passed",
          detail: "vertical landmark `busy` at 600 nm.",
        },
      },
    ],
    portGroups: [
      {
        name: "bits",
        portIndices: [2, 3],
        portNames: ["b0", "b1"],
        selectionKey: {
          occurrencePath: "",
          resourceKind: "port_group",
          publicKey: "bits",
        },
        hasWarning: true,
        missingFeeds: [
          {
            instance: "",
            port: "b1",
            pinKey: "c",
            detail: "branch right_wing unfed when only a is connected",
            selectionKey: {
              occurrencePath: "",
              resourceKind: "requirement",
              publicKey: "b1:any_of:c,d",
            },
          },
        ],
      },
    ],
    ports: [
      {
        name: "busy",
        group: "",
        canLeaveOpen: false,
        canLeaveOpenDetail: "drives latch clock gate",
        singleUnnamedPin: false,
        selectionKey: {
          occurrencePath: "",
          resourceKind: "port",
          publicKey: "busy",
        },
        pins: [
          {
            key: "u_arm",
            displayName: "busy.u_arm",
            layer: "m1",
            optionalPin: false,
            accessRole: "required_access",
            straightOrientation: "unspecified",
            selectionKey: {
              occurrencePath: "",
              resourceKind: "pin",
              publicKey: "busy:u_arm",
            },
            loops: [uLoop],
            hitRects: [
              [1000, 200, 1200, 1000],
              [1200, 800, 1800, 1000],
              [1800, 200, 2000, 1000],
            ],
            bounds: [1000, 200, 2000, 1000],
            anchor: [1100, 600],
            designated: null,
            incidentalEdgeSides: [],
            origins: [
              {
                instance: "XP",
                port: "busy",
                pinKey: "upper",
                selectionKey: {
                  occurrencePath: "XP",
                  resourceKind: "pin",
                  publicKey: "busy:upper",
                },
              },
            ],
            attachments: [],
            status: "passed",
            inspector: {
              rule: "pin",
              source: "ota.stk:22",
              owner: "//blocks/ota:ota",
              units: "nm",
              status: "passed",
              detail: "Pin `busy.u_arm` on `m1` (access pin)",
            },
          },
          {
            key: "extra",
            displayName: "busy.extra",
            layer: "m2",
            optionalPin: true,
            accessRole: "extra_access",
            straightOrientation: "horizontal",
            selectionKey: {
              occurrencePath: "",
              resourceKind: "pin",
              publicKey: "busy:extra",
            },
            loops: [
              [
                [200, 0],
                [500, 0],
                [500, 250],
                [200, 250],
              ],
            ],
            hitRects: [[200, 0, 500, 250]],
            bounds: [200, 0, 500, 250],
            anchor: [350, 125],
            designated: null,
            incidentalEdgeSides: ["bottom"],
            origins: [],
            attachments: [],
            status: "passed",
            inspector: {
              rule: "optional_pin",
              source: "ota.stk:24",
              owner: "//blocks/ota:ota",
              units: "nm",
              status: "passed",
              detail:
                "Pin `busy.extra` on `m2` (extra access); incidental edge metal on bottom",
            },
          },
        ],
        sideCoverage: [
          {
            side: "left",
            coversAll: true,
            offeredPins: ["u_arm"],
            choices: [
              {
                choiceLabel: "busy.u_arm",
                requiredPins: ["u_arm"],
                offeredPins: ["u_arm"],
                covered: true,
              },
            ],
            missingChoices: [],
          },
          {
            side: "right",
            coversAll: false,
            offeredPins: ["u_arm"],
            choices: [
              {
                choiceLabel: "busy.other",
                requiredPins: ["other"],
                offeredPins: [],
                covered: false,
              },
            ],
            missingChoices: ["busy.other"],
          },
        ],
        policyRows: [
          {
            selectionKey: {
              occurrencePath: "",
              resourceKind: "requirement",
              publicKey: "busy:all_of:u_arm",
            },
            form: "all_of",
            label: "all of u_arm",
            requirementKindNote: "authored physical requirement",
            pinKeys: ["u_arm"],
            originKind: "own",
            originInstance: "",
            originPort: "",
            status: "open_obligation",
            openToParent: true,
            coveringRequirements: [],
            componentPaths: [],
            attachments: [],
            counterexample: null,
            inspector: {
              rule: "connect",
              source: "ota.stk:30",
              owner: "//blocks/ota:ota",
              units: "",
              status: "open_obligation",
              detail: "Authored physical requirement `all of u_arm` on `busy`.",
            },
          },
        ],
        unfedInternalBranches: [],
        status: "open_obligation",
        inspector: {
          rule: "port",
          source: "ota.stk:20",
          owner: "//blocks/ota:ota",
          units: "",
          status: "open_obligation",
          detail:
            "Port `busy` (2 pin(s), cannot leave open: drives latch clock gate).",
        },
      },
      {
        name: "clk",
        group: "",
        canLeaveOpen: true,
        canLeaveOpenDetail: "",
        singleUnnamedPin: false,
        selectionKey: {
          occurrencePath: "",
          resourceKind: "port",
          publicKey: "clk",
        },
        pins: [
          {
            key: "a",
            displayName: "clk.a",
            layer: "m2",
            optionalPin: false,
            accessRole: "required_access",
            straightOrientation: "horizontal",
            selectionKey: {
              occurrencePath: "",
              resourceKind: "pin",
              publicKey: "clk:a",
            },
            loops: [frameOuter, frameHole],
            hitRects: [
              [2400, 400, 2650, 1400],
              [3150, 400, 3400, 1400],
              [2650, 400, 3150, 650],
              [2650, 1150, 3150, 1400],
            ],
            bounds: [2400, 400, 3400, 1400],
            anchor: [2525, 900],
            designated: {
              orientation: "horizontal",
              layer: "m2",
              rect: [2400, 1150, 4000, 1400],
              widthNm: 250,
              matingEnds: [
                {
                  side: "left",
                  continuable: false,
                  outwardDirection: [-1, 0],
                  endSegment: [2400, 1150, 2400, 1400],
                  widthNm: 250,
                  usedByParent: false,
                  status: "passed",
                  selectionKey: {
                    occurrencePath: "",
                    resourceKind: "guarantee",
                    publicKey: "guarantee:mating_offer:clk:a:left",
                  },
                  inspector: {
                    rule: "reaches",
                    source: "ota.stk:40",
                    owner: "//blocks/ota:ota",
                    units: "nm",
                    status: "passed",
                    detail:
                      "Offered reaches end on left edge (m2 width 250 nm).",
                  },
                },
                {
                  side: "right",
                  continuable: true,
                  outwardDirection: [1, 0],
                  endSegment: [4000, 1150, 4000, 1400],
                  widthNm: 250,
                  usedByParent: false,
                  status: "passed",
                  selectionKey: {
                    occurrencePath: "",
                    resourceKind: "guarantee",
                    publicKey: "guarantee:mating_offer:clk:a:right",
                  },
                  inspector: {
                    rule: "continuable",
                    source: "ota.stk:41",
                    owner: "//blocks/ota:ota",
                    units: "nm",
                    status: "passed",
                    detail:
                      "Offered continuable end on right edge (m2 width 250 nm).",
                  },
                },
              ],
            },
            incidentalEdgeSides: [],
            origins: [],
            attachments: [],
            status: "passed",
            inspector: {
              rule: "pin",
              source: "ota.stk:39",
              owner: "//blocks/ota:ota",
              units: "nm",
              status: "passed",
              detail: "Pin `clk.a` on `m2` (access pin)",
            },
          },
        ],
        sideCoverage: [],
        policyRows: [],
        unfedInternalBranches: [],
        status: "deliberately_unused",
        inspector: {
          rule: "port",
          source: "ota.stk:38",
          owner: "//blocks/ota:ota",
          units: "",
          status: "deliberately_unused",
          detail: "Port `clk` (1 pin(s), can_leave_open=true).",
        },
      },
      {
        name: "b0",
        group: "bits",
        canLeaveOpen: false,
        canLeaveOpenDetail: "",
        singleUnnamedPin: true,
        selectionKey: {
          occurrencePath: "",
          resourceKind: "port",
          publicKey: "b0",
        },
        pins: [
          {
            key: "",
            displayName: "b0",
            layer: "m1",
            optionalPin: false,
            accessRole: "required_access",
            straightOrientation: "vertical",
            selectionKey: {
              occurrencePath: "",
              resourceKind: "pin",
              publicKey: "b0",
            },
            loops: [
              [
                [3500, 0],
                [3700, 0],
                [3700, 300],
                [3500, 300],
              ],
            ],
            hitRects: [[3500, 0, 3700, 300]],
            bounds: [3500, 0, 3700, 300],
            anchor: [3600, 150],
            designated: null,
            incidentalEdgeSides: ["bottom"],
            origins: [],
            attachments: [],
            status: "passed",
            inspector: {
              rule: "pin",
              source: "",
              owner: "//blocks/ota:ota",
              units: "nm",
              status: "passed",
              detail: "Pin `b0` on `m1`",
            },
          },
        ],
        sideCoverage: [],
        policyRows: [
          {
            selectionKey: {
              occurrencePath: "",
              resourceKind: "requirement",
              publicKey: "b0:all_of:",
            },
            form: "all_pins",
            label: "all pins (b0)",
            requirementKindNote: "authored physical requirement",
            pinKeys: [""],
            originKind: "own",
            originInstance: "",
            originPort: "",
            status: "passed",
            openToParent: false,
            coveringRequirements: ["parent:b0"],
            componentPaths: [],
            attachments: [],
            counterexample: null,
            inspector: {
              rule: "connect",
              source: "",
              owner: "//blocks/ota:ota",
              units: "",
              status: "passed",
              detail: "Authored physical requirement `all pins (b0)`.",
            },
          },
        ],
        unfedInternalBranches: [],
        status: "passed",
        inspector: {
          rule: "port",
          source: "",
          owner: "//blocks/ota:ota",
          units: "",
          status: "passed",
          detail: "Port `b0`.",
        },
      },
      {
        name: "b1",
        group: "bits",
        canLeaveOpen: false,
        canLeaveOpenDetail: "",
        singleUnnamedPin: false,
        selectionKey: {
          occurrencePath: "",
          resourceKind: "port",
          publicKey: "b1",
        },
        pins: [
          {
            key: "a",
            displayName: "b1.a",
            layer: "m1",
            optionalPin: false,
            accessRole: "required_access",
            straightOrientation: "vertical",
            selectionKey: {
              occurrencePath: "",
              resourceKind: "pin",
              publicKey: "b1:a",
            },
            loops: [
              [
                [100, 1500],
                [300, 1500],
                [300, 1800],
                [100, 1800],
              ],
            ],
            hitRects: [[100, 1500, 300, 1800]],
            bounds: [100, 1500, 300, 1800],
            anchor: [200, 1650],
            designated: null,
            incidentalEdgeSides: [],
            origins: [],
            attachments: [
              {
                instance: "",
                port: "b1",
                pinKey: "a",
                layer: "m1",
                rect: [120, 1550, 280, 1750],
                cutCount: 2,
                parentNet: "b1",
                padRects: [[120, 1550, 280, 1750]],
                cutRects: [
                  [140, 1600, 180, 1640],
                  [220, 1600, 260, 1640],
                ],
              },
            ],
            status: "passed",
            inspector: {
              rule: "pin",
              source: "",
              owner: "//blocks/ota:ota",
              units: "nm",
              status: "passed",
              detail: "Pin `b1.a` on `m1`",
            },
          },
          {
            key: "c",
            displayName: "b1.c",
            layer: "m1",
            optionalPin: false,
            accessRole: "required_access",
            straightOrientation: "vertical",
            selectionKey: {
              occurrencePath: "",
              resourceKind: "pin",
              publicKey: "b1:c",
            },
            loops: [
              [
                [500, 1500],
                [700, 1500],
                [700, 1800],
                [500, 1800],
              ],
            ],
            hitRects: [[500, 1500, 700, 1800]],
            bounds: [500, 1500, 700, 1800],
            anchor: [600, 1650],
            designated: null,
            incidentalEdgeSides: [],
            origins: [],
            attachments: [],
            status: "violated",
            inspector: {
              rule: "pin",
              source: "",
              owner: "//blocks/ota:ota",
              units: "nm",
              status: "violated",
              detail: "Pin `b1.c` on `m1` missing feed",
            },
          },
        ],
        sideCoverage: [],
        policyRows: [
          {
            selectionKey: {
              occurrencePath: "",
              resourceKind: "requirement",
              publicKey: "b1:any_of:a,b",
            },
            form: "any_of",
            label: "one of a, b",
            requirementKindNote: "authored physical requirement",
            pinKeys: ["a", "b"],
            originKind: "own",
            originInstance: "",
            originPort: "",
            status: "satisfied_locally",
            openToParent: false,
            coveringRequirements: ["local_strap"],
            componentPaths: [["b1.a", "M1.g"]],
            attachments: [
              {
                instance: "",
                port: "b1",
                pinKey: "a",
                layer: "m1",
                rect: [120, 1550, 280, 1750],
                cutCount: 2,
                parentNet: "b1",
                padRects: [],
                cutRects: [],
              },
            ],
            counterexample: null,
            inspector: {
              rule: "connect",
              source: "ota.stk:50",
              owner: "//blocks/ota:ota",
              units: "",
              status: "satisfied_locally",
              detail: "Row 1 (`one of a, b`) satisfied locally.",
            },
          },
          {
            selectionKey: {
              occurrencePath: "",
              resourceKind: "requirement",
              publicKey: "b1:any_of:c,d",
            },
            form: "any_of",
            label: "one of c, d",
            requirementKindNote: "authored physical requirement",
            pinKeys: ["c", "d"],
            originKind: "own",
            originInstance: "",
            originPort: "",
            status: "violated",
            openToParent: true,
            coveringRequirements: [],
            componentPaths: [],
            attachments: [],
            counterexample: {
              description: "Connecting only b1.a leaves right_wing unfed.",
              connectedPins: ["b1.a"],
              unfedBranches: ["right_wing"],
            },
            inspector: {
              rule: "connect",
              source: "ota.stk:51",
              owner: "//blocks/ota:ota",
              units: "",
              status: "violated",
              detail: "Row 2 (`one of c, d`) violated: right_wing unfed.",
            },
          },
        ],
        unfedInternalBranches: ["right_wing"],
        status: "violated",
        inspector: {
          rule: "port",
          source: "ota.stk:49",
          owner: "//blocks/ota:ota",
          units: "",
          status: "violated",
          detail: "Port `b1` violated.",
        },
      },
      {
        name: "vref",
        group: "",
        canLeaveOpen: false,
        canLeaveOpenDetail: "",
        singleUnnamedPin: false,
        selectionKey: {
          occurrencePath: "",
          resourceKind: "port",
          publicKey: "vref",
        },
        pins: [
          {
            key: "bit0",
            displayName: "vref.bit0",
            layer: "m2",
            optionalPin: false,
            accessRole: "required_access",
            straightOrientation: "vertical",
            selectionKey: {
              occurrencePath: "",
              resourceKind: "pin",
              publicKey: "vref:bit0",
            },
            loops: [
              [
                [1200, 1600],
                [1400, 1600],
                [1400, 2000],
                [1200, 2000],
              ],
            ],
            hitRects: [[1200, 1600, 1400, 2000]],
            bounds: [1200, 1600, 1400, 2000],
            anchor: [1300, 1800],
            designated: null,
            incidentalEdgeSides: ["top"],
            origins: [],
            attachments: [],
            status: "unchecked",
            inspector: {
              rule: "pin",
              source: "",
              owner: "//blocks/ota:ota",
              units: "nm",
              status: "unchecked",
              detail: "Pin `vref.bit0` on `m2`",
            },
          },
        ],
        sideCoverage: [],
        policyRows: [
          {
            selectionKey: {
              occurrencePath: "",
              resourceKind: "requirement",
              publicKey: "vref:whole_forward:XB.vref:bit0",
            },
            form: "whole_forward",
            label: "whole forward from XB.vref",
            requirementKindNote: "authored physical requirement",
            pinKeys: ["bit0"],
            originKind: "child",
            originInstance: "XB",
            originPort: "vref",
            status: "covered_by_public_requirement",
            openToParent: true,
            coveringRequirements: ["vref"],
            componentPaths: [],
            attachments: [],
            counterexample: null,
            inspector: {
              rule: "whole_forward",
              source: "ota.stk:60",
              owner: "//blocks/ota:ota",
              units: "",
              status: "covered_by_public_requirement",
              detail:
                "Authored whole-forward physical requirement from `XB.vref`.",
            },
          },
        ],
        unfedInternalBranches: [],
        status: "covered_by_public_requirement",
        inspector: {
          rule: "port",
          source: "",
          owner: "//blocks/ota:ota",
          units: "",
          status: "covered_by_public_requirement",
          detail: "Port `vref`.",
        },
      },
    ],
    guarantees: [
      {
        key: "guarantee:abutment:0",
        kind: "abutment",
        label: "abut(left)",
        status: "passed",
        selectionKey: {
          occurrencePath: "",
          resourceKind: "guarantee",
          publicKey: "guarantee:abutment:0",
        },
        witnesses: [],
        diagnostics: [],
        inspector: {
          rule: "abutment",
          source: "ota.stk:10",
          owner: "//blocks/ota:ota",
          units: "",
          status: "passed",
          detail: "abut(left)",
        },
      },
      {
        key: "guarantee:line_at:signal",
        kind: "line_at",
        label: "line_at(signal, y = 1000 nm)",
        status: "violated",
        selectionKey: {
          occurrencePath: "",
          resourceKind: "guarantee",
          publicKey: "guarantee:line_at:signal",
        },
        witnesses: [
          {
            label: "signal.y",
            unit: "nm",
            actual: 1040,
            requested: 1000,
            detail: "drifted",
          },
        ],
        diagnostics: [
          {
            key: "guarantee:line_at:signal",
            rule: "line_at",
            status: "violated",
            message: "landmark signal drifted by 40 nm",
            declaringLocation: "ota.stk:15",
            usingLocation: "",
            occurrencePath: "",
            port: "",
            pinKey: "",
          },
        ],
        inspector: {
          rule: "line_at",
          source: "ota.stk:15",
          owner: "//blocks/ota:ota",
          units: "nm",
          status: "violated",
          detail: "landmark signal drifted by 40 nm",
        },
      },
    ],
    reportSummary: "1 guarantee violation, 1 missing feed on b1.",
    diagnostics: [
      {
        key: "external_wiring:coverage:b1:1",
        rule: "connect",
        status: "violated",
        message: "missing feed on b1.c",
        declaringLocation: "ota.stk:51",
        usingLocation: "parent.stk:12",
        occurrencePath: "",
        port: "b1",
        pinKey: "c",
      },
    ],
    internalChecks: [
      {
        key: "external_wiring:internal:int_bus",
        net: "int_bus",
        status: "violated",
        attachments: [
          {
            instance: "XP",
            port: "busy",
            pinKey: "upper",
            layer: "m1",
            rect: [1000, 500, 1200, 700],
            cutCount: 2,
            parentNet: "int_bus",
            padRects: [],
            cutRects: [],
          },
        ],
        componentPaths: [["XP.busy.upper", "XN.busy.upper"]],
        counterexample: {
          description: "Lower branch of XP.busy unfed.",
          connectedPins: ["XP.busy.upper"],
          unfedBranches: ["XP.busy.lower"],
        },
        diagnostics: [
          {
            key: "external_wiring:internal:int_bus",
            rule: "internal_net_connectivity",
            status: "violated",
            message: "XP.busy.lower unfed on internal net int_bus",
            declaringLocation: "pump.stk:12",
            usingLocation: "ota.stk:88",
            occurrencePath: "XP",
            port: "busy",
            pinKey: "lower",
          },
        ],
        inspector: {
          rule: "internal_net_connectivity",
          source: "ota.stk:88",
          owner: "//blocks/ota:ota",
          units: "",
          status: "violated",
          detail: "XP.busy.lower unfed on internal net int_bus",
        },
      },
    ],
  };
  return base;
}

function worldToCanvasPx(view, wx, wy) {
  return [
    Math.round(wx * view.scale + view.x),
    Math.round(view.y - wy * view.scale),
  ];
}

function readCanvasPixel(view, px, py) {
  return Array.from(view.context.getImageData(px, py, 1, 1).data);
}

function countNonBgPixels(view, cx, cy, bg, radius = 2) {
  let count = 0;
  for (let dy = -radius; dy <= radius; dy++) {
    for (let dx = -radius; dx <= radius; dx++) {
      const px = readCanvasPixel(view, cx + dx, cy + dy);
      if (
        px[0] !== bg[0] ||
        px[1] !== bg[1] ||
        px[2] !== bg[2] ||
        px[3] !== bg[3]
      ) {
        count += 1;
      }
    }
  }
  return count;
}

function plainObj(v) {
  return v == null ? v : JSON.parse(JSON.stringify(v));
}

test("Interface view mode sits after Logical/Proportional/Mask, switches by click and keyboard, and renders private subcell indicator", async () => {
  const data = sampleInterfaceSceneData();
  const { window, root } = await mountFixture(1000, 600, data, {
    shadow: true,
  });
  const sr = root.shadowRoot;
  const api = root._layoutView;

  const modeBtns = Array.from(
    sr.querySelectorAll(".bar .seg.mode button:not(.hidden)"),
  ).map((b) => b.textContent.trim());
  // In the order of their keys, the modes that share a camera together.
  assert.deepEqual(modeBtns, ["Logical", "Proportional", "Mask", "Interface"]);
  assert.equal(api.view.mode, "logical");

  // Switch to Interface via button click.
  sr.querySelector(".mode-interface").click();
  await tick(window);
  assert.equal(api.view.mode, "interface");
  assert.equal(root.classList.contains("mode-interface"), true);
  assert.equal(
    sr.querySelector(".mode-interface").classList.contains("active"),
    true,
  );
  // Idle Interface inspector shows contract summary and status.
  const idleText = sr.querySelector(".inspector").textContent;
  assert.match(idleText, /status: violated/);
  assert.match(idleText, /5 ports/);
  assert.match(idleText, /2 landmarks/);

  // Switch back to Logical ('1') and back to Interface ('i').
  const shell = sr.querySelector(".shell");
  shell.focus();
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "1" }));
  assert.equal(api.view.mode, "logical");
  assert.equal(root.classList.contains("mode-interface"), false);
  window.dispatchEvent(new window.KeyboardEvent("keydown", { key: "i" }));
  assert.equal(api.view.mode, "interface");
  assert.equal(root.classList.contains("mode-interface"), true);
  window.close();

  // Private subcell cut omits policy rows and surfaces enclosing wiring check.
  const privData = sampleInterfaceSceneData();
  privData.hasLogical = false;
  privData.hasProp = false;
  privData.mask = null;
  privData.initialMode = "interface";
  privData.interface.isPrivateSubcell = true;
  privData.interface.occurrencePath = "core_cut";
  privData.interface.enclosingWiringCheck = "//blocks/preamp:external_wiring";
  for (const p of privData.interface.ports) p.policyRows = [];
  const priv = await mountFixture(1000, 600, privData, { shadow: true });
  const privSr = priv.root.shadowRoot;
  assert.equal(priv.root._layoutView.view.mode, "interface");
  assert.match(
    privSr.querySelector(".inspector").textContent,
    /private subcell cut/,
  );
  assert.match(
    privSr.querySelector(".inspector").textContent,
    /\/\/blocks\/preamp:external_wiring/,
  );
  // The Iface tab lists what can be inspected on the canvas or in the
  // inspector, and no row for the contract itself: the canvas badge and the
  // idle inspector above state it.
  privSr.querySelector('.tabs button[data-tab="interface"]').click();
  await tick(priv.window);
  assert.equal(
    privSr.querySelector('ul.panel button.row-btn[data-sel-kind="contract"]'),
    null,
    "the Iface tab holds no row for the contract",
  );
  assert.ok(
    privSr.querySelectorAll("ul.panel button.row-btn").length > 0,
    "the Iface tab lists the interface's landmarks and checks",
  );
  priv.window.close();
});

test("Interface view renders seam-free nonrectangular U and hollow-frame pins without filling cavities and excludes cavities from hit testing", async () => {
  const data = sampleInterfaceSceneData();
  data.initialMode = "interface";
  // As in a real block, the physical extent that Interface shares with
  // Proportional and Mask frames the cell that the interface outlines. The
  // stage is wide enough that a pin's label, anchored in its metal, stays
  // clear of the cavities sampled below.
  data.pExtent = [-300, -300, 4300, 2300];
  data.cellP = [0, 0, 4000, 2000];
  const { window, root } = await mountFixture(1300, 760, data, {
    shadow: true,
  });
  const api = root._layoutView;
  const view = api.view;
  assert.equal(view.mode, "interface");

  // Outline interior background color is #0d1624 = (13, 22, 36).
  // Compare an empty outline point with 5x5 patches in the U-shape cavity,
  // hollow-frame hole, and solid/stippled metal arms.
  const emptyBg = readCanvasPixel(view, ...worldToCanvasPx(view, 300, 1000));
  const uLeftArmPx = countNonBgPixels(
    view,
    ...worldToCanvasPx(view, 1100, 500),
    emptyBg,
  );
  const uRightArmPx = countNonBgPixels(
    view,
    ...worldToCanvasPx(view, 1900, 500),
    emptyBg,
  );
  const uCrossbarPx = countNonBgPixels(
    view,
    ...worldToCanvasPx(view, 1500, 900),
    emptyBg,
  );
  const uCavityPx = countNonBgPixels(
    view,
    ...worldToCanvasPx(view, 1500, 500),
    emptyBg,
  );
  const frameBarPx = countNonBgPixels(
    view,
    ...worldToCanvasPx(view, 2525, 900),
    emptyBg,
  );
  const frameHolePx = countNonBgPixels(
    view,
    ...worldToCanvasPx(view, 2900, 900),
    emptyBg,
  );

  assert.equal(
    uCavityPx,
    0,
    "U-shape notch cavity must stay completely unfilled outline background",
  );
  assert.equal(
    frameHolePx,
    0,
    "hollow-frame center hole must stay completely unfilled outline background",
  );
  assert.ok(uLeftArmPx > 0, "U left arm renders metal pixels");
  assert.ok(uRightArmPx > 0, "U right arm renders metal pixels");
  assert.ok(uCrossbarPx > 0, "U crossbar renders metal pixels");
  assert.ok(frameBarPx > 0, "hollow frame bar renders metal pixels");

  // Cavity-excluding hit testing: both legs and crossbar select `busy:u_arm`,
  // while the empty notch between the arms returns null!
  const hitLeft = api.hitTest(...worldToCanvasPx(view, 1100, 500));
  const hitRight = api.hitTest(...worldToCanvasPx(view, 1900, 500));
  const hitCross = api.hitTest(...worldToCanvasPx(view, 1500, 900));
  const hitNotch = api.hitTest(...worldToCanvasPx(view, 1500, 500));
  assert.deepEqual(plainObj(hitLeft?.sel), {
    occurrencePath: "",
    resourceKind: "pin",
    publicKey: "busy:u_arm",
  });
  assert.deepEqual(plainObj(hitRight?.sel), plainObj(hitLeft?.sel));
  assert.deepEqual(plainObj(hitCross?.sel), plainObj(hitLeft?.sel));
  assert.equal(hitNotch, null, "hover/click inside U notch must not hit pin");

  // Hollow frame: frame bar selects `clk:a`, center hole returns null!
  const hitFrame = api.hitTest(...worldToCanvasPx(view, 2525, 900));
  const hitHole = api.hitTest(...worldToCanvasPx(view, 2900, 900));
  assert.deepEqual(plainObj(hitFrame?.sel), {
    occurrencePath: "",
    resourceKind: "pin",
    publicKey: "clk:a",
  });
  assert.equal(
    hitHole,
    null,
    "hover/click inside hollow-frame hole must not hit pin",
  );

  // Real click on U right arm pins `busy:u_arm`; click inside notch clears it
  // instead of pinning the pin.
  const scroller = root.shadowRoot.querySelector(".scroller");
  const [rx, ry] = worldToCanvasPx(view, 1900, 500);
  scroller.dispatchEvent(
    new window.MouseEvent("click", { clientX: rx, clientY: ry, bubbles: true }),
  );
  await tick(window);
  assert.deepEqual(plainObj(api.getSelection()), {
    occurrencePath: "",
    resourceKind: "pin",
    publicKey: "busy:u_arm",
  });
  const [nx, ny] = worldToCanvasPx(view, 1500, 500);
  scroller.dispatchEvent(
    new window.MouseEvent("click", { clientX: nx, clientY: ny, bubbles: true }),
  );
  await tick(window);
  assert.equal(api.getSelection(), null);

  window.close();
});

test("Ports and Interface sidebar list ordered port_groups, repeated connect policies, optional pins, mating/continuable offers, and report counterexamples", async () => {
  const data = sampleInterfaceSceneData();
  data.initialMode = "interface";
  const { window, root } = await mountFixture(1000, 600, data, {
    shadow: true,
  });
  const sr = root.shadowRoot;
  const api = root._layoutView;

  // Switch to Ports tab: ordered port_group `bits` with warning visible when collapsed.
  sr.querySelector('.tabs button[data-tab="ports"]').click();
  await tick(window);
  const bitsToggle = sr.querySelector(
    'button.pg-toggle[data-toggle-group="bits"]',
  );
  assert.ok(bitsToggle, "ordered port group bits has toggle button");
  bitsToggle.click();
  await tick(window);
  const bitsBtn = sr.querySelector(
    'button.row-btn[data-sel-kind="port_group"][data-sel-key="bits"]',
  );
  assert.ok(bitsBtn, "collapsed port group row visible");
  assert.match(bitsBtn.textContent, /FAIL/);
  assert.match(bitsBtn.textContent, /1 missing/);

  // Pinning collapsed group shows missing feed details in inspector.
  bitsBtn.click();
  await tick(window);
  const collapsedInsp = sr.querySelector(".inspector").textContent;
  assert.match(collapsedInsp, /Missing feed/);
  assert.match(collapsedInsp, /b1\.c/);

  // Re-expand `bits` and verify repeated `any_of` rows render independently.
  bitsToggle.click();
  await tick(window);
  const row1Btn = sr.querySelector(
    'button.row-btn[data-sel-kind="requirement"][data-sel-key="b1:any_of:a,b"]',
  );
  const row2Btn = sr.querySelector(
    'button.row-btn[data-sel-kind="requirement"][data-sel-key="b1:any_of:c,d"]',
  );
  assert.ok(
    row1Btn && row2Btn,
    "repeated connect rows appear on separate rows",
  );
  assert.match(row1Btn.textContent, /any_of/);
  assert.match(row1Btn.textContent, /LOCAL/);
  assert.match(row2Btn.textContent, /any_of/);
  assert.match(row2Btn.textContent, /FAIL/);

  // Click violated row 2: inspector shows color-independent status, rule,
  // owner, authored physical requirement note, and counterexample branches.
  row2Btn.click();
  await tick(window);
  const row2Insp = sr.querySelector(".inspector").textContent;
  assert.match(row2Insp, /status: violated/);
  assert.match(row2Insp, /rule: connect/);
  assert.match(row2Insp, /authored physical requirement/);
  assert.match(row2Insp, /Connecting only b1\.a leaves right_wing unfed/);
  assert.match(row2Insp, /right_wing/);

  // Verify `all_of`, `all_pins`, `whole_forward` and `optional_pin` badges
  // are all present as readable text.
  const panelText = sr.querySelector("ul.panel").textContent;
  assert.match(panelText, /all_of/);
  assert.match(panelText, /all_pins/);
  assert.match(panelText, /whole_fwd/);
  assert.match(panelText, /OPT/);

  // A port that may be left open, as nearly every port may, says nothing of
  // it in its row: `clk` has no badge. A port whose branches its parent must
  // join is the exception that the row marks: `busy`, with why in its tip.
  assert.doesNotMatch(panelText, /OPEN-OK|can_leave_open/);
  const portRow = (name) =>
    sr.querySelector(
      `button.row-btn[data-sel-kind="port"][data-sel-key="${name}"]`,
    );
  assert.equal(portRow("clk").querySelector(".pill"), null);
  assert.doesNotMatch(portRow("clk").title, /can_leave_open|bridge/);
  const bridge = portRow("busy").querySelector(".pill");
  assert.equal(bridge.textContent, "MUST BRIDGE");
  assert.equal(bridge.classList.contains("pill-bridge"), true);
  assert.match(bridge.title, /parent must bridge/);
  assert.match(bridge.title, /cannot leave the port open/);
  // The inspector keeps the whole of it for either port.
  portRow("clk").click();
  await tick(window);
  assert.match(sr.querySelector(".inspector").textContent, /can_leave_open/);
  portRow("busy").click();
  await tick(window);
  assert.match(sr.querySelector(".inspector").textContent, /must bridge/);

  // Click optional pin `busy.extra`: inspector labels extra access and
  // incidental edge metal (not offered).
  const optBtn = sr.querySelector(
    'button.row-btn[data-sel-kind="pin"][data-sel-key="busy:extra"]',
  );
  assert.ok(optBtn);
  optBtn.click();
  await tick(window);
  const optInsp = sr.querySelector(".inspector").textContent;
  assert.match(optInsp, /extra access \(optional\)/);
  assert.match(optInsp, /Incidental edge metal \(not offered\): bottom/);
  assert.match(optInsp, /Side coverage: left \(full\), right \(partial\)/);

  // Click pin `clk.a`: inspector shows offered reaches & continuable ends and
  // DrawingBindings shared source with landmark `signal`.
  const clkPinBtn = sr.querySelector(
    'button.row-btn[data-sel-kind="pin"][data-sel-key="clk:a"]',
  );
  assert.ok(clkPinBtn);
  clkPinBtn.click();
  await tick(window);
  const clkInsp = sr.querySelector(".inspector").textContent;
  assert.match(clkInsp, /Offered reaches on left/);
  assert.match(clkInsp, /Offered continuable on right/);
  assert.match(clkInsp, /Shared source with landmark signal via run_clk/);

  // Switch to Interface tab: landmarks, line_at witness, abutting edge, internal check.
  sr.querySelector('.tabs button[data-tab="interface"]').click();
  await tick(window);
  const lmBtn = sr.querySelector(
    'button.row-btn[data-sel-kind="landmark"][data-sel-key="signal"]',
  );
  assert.ok(lmBtn);
  lmBtn.click();
  await tick(window);
  const lmInsp = sr.querySelector(".inspector").textContent;
  assert.match(lmInsp, /line_at requested: 1000 nm; actual: 1040 nm/);
  assert.match(lmInsp, /Shared drawing source with clk\.a via run_clk/);

  const intCheckBtn = sr.querySelector(
    'button.row-btn[data-sel-kind="internal_check"]',
  );
  assert.ok(intCheckBtn);
  intCheckBtn.click();
  await tick(window);
  const intInsp = sr.querySelector(".inspector").textContent;
  assert.match(intInsp, /Internal net int_bus/);
  assert.match(intInsp, /Lower branch of XP\.busy unfed/);
  assert.match(intInsp, /2 cuts/);

  // Landmark `busy` stays distinct from port `busy` (no shared source inferred by name).
  api.select({
    occurrencePath: "",
    resourceKind: "landmark",
    publicKey: "busy",
  });
  await tick(window);
  assert.equal(
    sr.querySelector(".inspector .title").textContent,
    "Landmark busy",
  );
  assert.match(
    sr.querySelector(".inspector").textContent,
    /No shared drawing source binding/,
  );

  window.close();
});

test("Shared SelectionIdentity persists across Interface, Logical, Proportional, and Mask views", async () => {
  const data = sampleInterfaceSceneData();
  data.initialMode = "interface";
  const { window, root } = await mountFixture(1000, 600, data, {
    shadow: true,
  });
  const api = root._layoutView;
  const ctx = api.view.context;

  const pinSel = {
    occurrencePath: "",
    resourceKind: "pin",
    publicKey: "busy:u_arm",
  };
  assert.equal(api.select(pinSel), true);
  assert.deepEqual(plainObj(api.getSelection()), pinSel);

  let goldStrokes = 0;
  const origStroke = ctx.stroke.bind(ctx);
  ctx.stroke = (...args) => {
    if (ctx.strokeStyle === "#facc15") goldStrokes += 1;
    return origStroke(...args);
  };

  // Switch through Logical -> Proportional -> Mask -> Interface and verify
  // SelectionIdentity is preserved identically and gold outlines render in Prop & Mask.
  api.setMode("logical", true);
  await tick(window);
  assert.equal(api.view.mode, "logical");
  assert.deepEqual(plainObj(api.getSelection()), pinSel);

  goldStrokes = 0;
  api.setMode("prop", true);
  await tick(window);
  assert.equal(api.view.mode, "prop");
  assert.deepEqual(plainObj(api.getSelection()), pinSel);
  assert.ok(
    goldStrokes > 0,
    "Proportional outlines selected pin loops in gold",
  );

  goldStrokes = 0;
  api.setMode("mask", true);
  await tick(window);
  assert.equal(api.view.mode, "mask");
  assert.deepEqual(plainObj(api.getSelection()), pinSel);
  assert.ok(goldStrokes > 0, "Mask outlines selected pin loops in gold");

  goldStrokes = 0;
  api.setMode("interface", true);
  await tick(window);
  assert.equal(api.view.mode, "interface");
  assert.deepEqual(plainObj(api.getSelection()), pinSel);
  assert.ok(
    goldStrokes > 0,
    "Interface restores selected pin highlight in gold",
  );

  // Clearing selection clears cleanly across views.
  api.select(null);
  assert.equal(api.getSelection(), null);
  window.close();
});

test("Declaration-only failed-drawing fallback shows banner/diagnostics without inventing geometry, while Mask-only stays unchanged", async () => {
  const declData = {
    title: "broken_block",
    pdk: "demo",
    hasInterface: true,
    hasLogical: false,
    hasProp: false,
    initialMode: "interface",
    unit: 0.001,
    lExtent: [0, 0, 0, 0],
    pExtent: [0, 0, 0, 0],
    cellL: [0, 0, 0, 0],
    cellP: [0, 0, 0, 0],
    layers: [],
    stipples: [],
    groups: [],
    interface: {
      targetLabel: "//blocks/broken:broken",
      pdk: "demo",
      topCell: "broken",
      checked: true,
      passed: false,
      unchecked: false,
      externalGdsCell: null,
      declarationOnly: true,
      hasGeometry: false,
      isPrivateSubcell: false,
      occurrencePath: "",
      enclosingWiringCheck: null,
      outline: null,
      abuttingEdges: [],
      landmarks: [],
      portGroups: [],
      ports: [
        {
          name: "out",
          group: "",
          canLeaveOpen: false,
          canLeaveOpenDetail: "",
          singleUnnamedPin: false,
          selectionKey: {
            occurrencePath: "",
            resourceKind: "port",
            publicKey: "out",
          },
          pins: [],
          sideCoverage: [],
          policyRows: [],
          unfedInternalBranches: [],
          status: "violated",
          inspector: {
            rule: "port",
            source: "broken.stk:5",
            owner: "//blocks/broken:broken",
            units: "",
            status: "violated",
            detail: "Declared port `out` (no drawn geometry).",
          },
        },
      ],
      guarantees: [],
      reportSummary: "Drawing failed: open on net out.",
      diagnostics: [
        {
          key: "draw:open:out",
          rule: "draw",
          status: "violated",
          message: "open on net out",
          declaringLocation: "broken.stk:5",
          usingLocation: "",
          occurrencePath: "",
          port: "out",
          pinKey: "",
        },
      ],
      internalChecks: [],
    },
    frames: [],
    rowGroups: [],
    axes: [],
    colHeaders: [],
    trackHeaders: [],
    rowHeaders: [],
    gapLabels: [],
    vias: [],
    morph: [],
    lPolys: [],
    pPolys: [],
    devices: [],
    nets: [],
    statements: [],
    entities: [],
    labels: [],
    mask: null,
  };

  const { window, root } = await mountFixture(1000, 600, declData, {
    shadow: true,
  });
  const sr = root.shadowRoot;
  const api = root._layoutView;
  assert.equal(api.view.mode, "interface");
  assert.equal(root.classList.contains("interface-only"), true);
  assert.equal(root.classList.contains("mask-only"), false);

  // Banner is shown with FAILED status and report summary; zoom buttons disabled.
  const banner = sr.querySelector(".decl-banner");
  assert.ok(banner && !banner.hidden, "declaration-only banner is visible");
  assert.match(banner.textContent, /FAILED/);
  assert.match(banner.textContent, /Drawing failed: open on net out/);
  assert.equal(sr.querySelector(".zoom-in").disabled, true);
  assert.equal(sr.querySelector(".zoom-out").disabled, true);
  assert.equal(sr.querySelector(".fit").disabled, true);

  // Layers tab hidden (no geometry), Interface tab active showing diagnostic.
  assert.equal(
    sr
      .querySelector('.tabs button[data-tab="layers"]')
      .classList.contains("hidden"),
    true,
  );
  assert.equal(api.view.activeTab, "interface");
  const diagBtn = sr.querySelector(
    'ul.panel button.row-btn[data-sel-kind="diagnostic"]',
  );
  assert.ok(diagBtn, "diagnostic row rendered in Interface tab");
  diagBtn.click();
  await tick(window);
  assert.match(sr.querySelector(".inspector").textContent, /open on net out/);
  window.close();

  // Mask-only scene without interface stays completely unchanged.
  const maskOnlyData = {
    title: "bare",
    pdk: "demo",
    hasLogical: false,
    hasProp: false,
    initialMode: "mask",
    unit: 0.001,
    lExtent: [0, 0, 1000, 1000],
    pExtent: [0, 0, 1000, 1000],
    cellL: [0, 0, 1000, 1000],
    cellP: [0, 0, 1000, 1000],
    layers: [],
    stipples: [],
    groups: [],
    frames: [],
    rowGroups: [],
    axes: [],
    colHeaders: [],
    trackHeaders: [],
    rowHeaders: [],
    gapLabels: [],
    vias: [],
    morph: [],
    lPolys: [],
    pPolys: [],
    devices: [],
    nets: [],
    statements: [],
    entities: [],
    labels: [],
    mask: sampleSceneData().mask,
  };
  const mo = await mountFixture(1000, 600, maskOnlyData, { shadow: true });
  const moSr = mo.root.shadowRoot;
  assert.equal(mo.root.classList.contains("mask-only"), true);
  assert.equal(
    moSr.querySelector(".mode-interface").classList.contains("hidden"),
    true,
  );
  assert.equal(
    moSr
      .querySelector('.tabs button[data-tab="interface"]')
      .classList.contains("hidden"),
    true,
  );
  mo.window.close();

  // Verify render_png.mjs supports --mode=interface on an Interface-only page
  // and rejects --mode=interface on square.html (Mask-only).
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "ledare-iface-png-"));
  const ifaceHtmlPath = path.join(tmpDir, "iface.html");
  const ifacePngPath = path.join(tmpDir, "iface.png");
  const ifacePage = `<!doctype html><html><body>${viewerMarkup(
    "iv",
    sampleInterfaceSceneData(),
    { shadow: true },
  ).replace(
    /<\/div>\s*$/,
    `<script>${scriptSource}</script></div>`,
  )}</body></html>`;
  fs.writeFileSync(ifaceHtmlPath, ifacePage, "utf8");
  const renderPngPath = path.join(import.meta.dirname, "render_png.mjs");
  const okRun = spawnSync(
    process.execPath,
    [
      renderPngPath,
      `--html=${ifaceHtmlPath}`,
      `--output=${ifacePngPath}`,
      "--mode=interface",
      "--width=640",
      "--height=480",
    ],
    { encoding: "utf8" },
  );
  assert.equal(
    okRun.status,
    0,
    `render_png --mode=interface failed: ${okRun.stderr}`,
  );
  assert.ok(
    fs.statSync(ifacePngPath).size > 200,
    "rendered non-empty Interface PNG",
  );

  const badRun = spawnSync(
    process.execPath,
    [
      renderPngPath,
      `--html=${path.join(import.meta.dirname, "square.html")}`,
      `--output=${path.join(tmpDir, "bad.png")}`,
      "--mode=interface",
    ],
    { encoding: "utf8" },
  );
  assert.notEqual(
    badRun.status,
    0,
    "render_png rejects --mode=interface when unavailable",
  );
  assert.match(badRun.stderr, /interface mode is not available/);
  fs.rmSync(tmpDir, { recursive: true, force: true });
});

test("Proportional and Logical views render placed child boundaries, cavity-excluding child pins, attachments vs unoccupied metal, continued routes, and physical detail indicators", async () => {
  const data = sampleSceneData();
  data.layerIndices = { diff: [0], m1: [1], m2: [2] };
  data.nets = [
    {
      name: "topp",
      role: "SIG",
      dir: "OUT",
      color: "#38bdf8",
      mate: "",
      rules: [],
      devices: ["XP"],
    },
    {
      name: "vdd",
      role: "PWR",
      dir: "",
      color: "#ef4444",
      mate: "",
      rules: [],
      devices: ["XP"],
    },
  ];
  data.devices = [
    {
      name: "XP",
      kind: "CELL",
      summary: "cdac (mirrored)",
      row: "r_cells",
      nets: ["topp", "vdd"],
      mate: "",
      matched: false,
      lBox: [-80, 10, 40, 80],
      pBox: [-2000, 200, 1000, 2200],
      detail: "Placed child XP.",
    },
  ];
  // Child XP has an inverted-U pin `top:u` in Proportional coordinates:
  // left arm [-1800..-1600, 400..1200], right arm [-1000..-800, 400..1200],
  // crossbar [-1800..-800, 1000..1200]. Empty notch: [-1600..-1000, 400..1000].
  const childULoop = [
    [-1800, 400],
    [-1600, 400],
    [-1600, 1000],
    [-1000, 1000],
    [-1000, 400],
    [-800, 400],
    [-800, 1200],
    [-1800, 1200],
  ];
  data.childBoundaries = [
    {
      instance: "XP",
      row: "r_cells",
      targetLabel: "//blocks/cdac:cdac",
      topCell: "cdac",
      x: 1000,
      y: 200,
      rotation: 0,
      mirror: true,
      localOriginP: [1000, 200],
      lOutline: [-80, 10, 40, 80],
      pOutline: [-2000, 200, 1000, 2200],
      selectionKey: {
        occurrencePath: "XP",
        resourceKind: "instance",
        publicKey: "XP",
      },
      abuttingEdges: [
        {
          edge: "right",
          lLine: [40, 10, 40, 80],
          pLine: [1000, 200, 1000, 2200],
          status: "passed",
          selectionKey: {
            occurrencePath: "XP",
            resourceKind: "guarantee",
            publicKey: "abut:left",
          },
          inspector: {
            rule: "abutment",
            source: "",
            owner: "XP",
            units: "",
            status: "passed",
            detail: "Child `XP` abutting right edge (transformed).",
          },
        },
      ],
      landmarks: [
        {
          name: "signal",
          axis: "horizontal",
          coordinateQuarterNm: 4800,
          coordinateNm: 1200,
          lLine: [-80, 45, 40, 45],
          pLine: [-2000, 1200, 1000, 1200],
          promisedCoincident: true,
          selectionKey: {
            occurrencePath: "XP",
            resourceKind: "landmark",
            publicKey: "signal",
          },
          publishedPosition: {
            requestedNm: 1000,
            requestedQuarterNm: 4000,
            actualQuarterNm: 4800,
            actualNm: 1200,
            localOriginP: [1000, 200],
            lTick: [-20, 45],
            pTick: [-500, 1200],
            status: "passed",
            selectionKey: {
              occurrencePath: "XP",
              resourceKind: "guarantee",
              publicKey: "guarantee:line_at:signal",
            },
            inspector: {
              rule: "line_at",
              source: "",
              owner: "XP",
              units: "nm",
              status: "passed",
              detail:
                "Child `XP` line_at `signal`: local 1000 nm, placed 1200 nm.",
            },
          },
          inspector: {
            rule: "landmark",
            source: "",
            owner: "XP",
            units: "quarter_nm",
            status: "passed",
            detail:
              "horizontal landmark `XP.signal` at 1200 nm (promised axis coincidence).",
          },
        },
      ],
      portGroups: [],
      ports: [
        {
          childPort: "top",
          parentNet: "topp",
          parentNetIndex: 0,
          group: "",
          canLeaveOpen: false,
          singleUnnamedPin: false,
          selectionKey: {
            occurrencePath: "XP",
            resourceKind: "port",
            publicKey: "top",
          },
          obligationStatus: "satisfied_locally",
          pins: [
            {
              key: "u",
              displayName: "top.u",
              layer: "m1",
              optionalPin: false,
              accessRole: "required_access",
              straightOrientation: "unspecified",
              selectionKey: {
                occurrencePath: "XP",
                resourceKind: "pin",
                publicKey: "top:u",
              },
              pLoops: [childULoop],
              pHitRects: [
                [-1800, 400, -1600, 1200],
                [-1600, 1000, -1000, 1200],
                [-1000, 400, -800, 1200],
              ],
              pBounds: [-1800, 400, -800, 1200],
              pAnchor: [-1700, 800],
              lBox: [-60, 25, -20, 55],
              lAnchor: [-40, 40],
              designated: {
                orientation: "horizontal",
                layer: "m1",
                pRect: [-1800, 1000, 1000, 1200],
                widthNm: 200,
                matingEnds: [
                  {
                    side: "right",
                    continuable: true,
                    outwardDirection: [1, 0],
                    lEndSegment: [-20, 45, -20, 55],
                    pEndSegment: [1000, 1000, 1000, 1200],
                    widthNm: 200,
                    usedByParent: true,
                    status: "passed",
                    selectionKey: {
                      occurrencePath: "XP",
                      resourceKind: "guarantee",
                      publicKey: "guarantee:mating_offer:top:u:left",
                    },
                    inspector: {
                      rule: "continuable",
                      source: "",
                      owner: "XP",
                      units: "nm",
                      status: "passed",
                      detail:
                        "Used continuable end on `XP.top.u` (right, m1, 200 nm).",
                    },
                  },
                ],
              },
              incidentalEdgeSides: [],
              origins: [],
              attachments: [
                {
                  kind: "via",
                  layer: "m1",
                  parentNet: "topp",
                  pRect: [-1780, 480, -1620, 640],
                  lPoint: [-40, 40],
                  cutCount: 2,
                  padRects: [[-1780, 480, -1620, 640]],
                  cutRects: [
                    [-1750, 520, -1710, 560],
                    [-1690, 520, -1650, 560],
                  ],
                },
              ],
              unoccupiedMetalPresent: true,
              labelText: "top.u (topp)",
              labelPlacement: "inline",
              labelL: [-40, 40],
              leaderL: null,
              status: "satisfied_locally",
              inspector: {
                rule: "pin",
                source: "",
                owner: "XP",
                units: "nm",
                status: "satisfied_locally",
                detail:
                  "Child pin `XP.top.u` on `m1`; parent net `topp`; 1 attachment(s), 2 cut(s)",
              },
            },
            {
              key: "alt",
              displayName: "top.alt",
              layer: "m2",
              optionalPin: true,
              accessRole: "extra_access",
              straightOrientation: "horizontal",
              selectionKey: {
                occurrencePath: "XP",
                resourceKind: "pin",
                publicKey: "top:alt",
              },
              pLoops: [
                [
                  [200, 1400],
                  [800, 1400],
                  [800, 1700],
                  [200, 1700],
                ],
              ],
              pHitRects: [[200, 1400, 800, 1700]],
              pBounds: [200, 1400, 800, 1700],
              pAnchor: [500, 1550],
              lBox: [-45, 38, -30, 50],
              lAnchor: [-38, 44],
              designated: null,
              incidentalEdgeSides: [],
              origins: [],
              attachments: [],
              unoccupiedMetalPresent: true,
              labelText: "top.alt (topp)",
              labelPlacement: "leader",
              labelL: [-38, 44],
              leaderL: [-24, 54],
              status: "satisfied_locally",
              inspector: {
                rule: "optional_pin",
                source: "",
                owner: "XP",
                units: "nm",
                status: "satisfied_locally",
                detail:
                  "Child pin `XP.top.alt` on `m2`; extra access; no parent attachment",
              },
            },
          ],
          policyRows: [],
          inspector: {
            rule: "child_port",
            source: "",
            owner: "XP",
            units: "",
            status: "satisfied_locally",
            detail:
              "Child port `XP.top` -> parent net `topp` (status: satisfied_locally).",
          },
        },
      ],
      continuedRoutes: [
        {
          instance: "XP",
          childPort: "top",
          pinKey: "u",
          side: "right",
          layer: "m1",
          parentNet: "topp",
          widthNm: 200,
          widthSource: "XP.top.u continuable right (m1, 200 nm)",
          stoppingTerminal: "via `v_join`",
          selectionKey: {
            occurrencePath: "XP",
            resourceKind: "continued_route",
            publicKey: "continued:XP:top:u:right",
          },
          pieces: [
            {
              segmentName: "seg_cont_0",
              lRect: [-20, 45, 70, 55],
              pRect: [1000, 1000, 2200, 1200],
            },
          ],
          inspector: {
            rule: "continuable",
            source: "XP.top.u continuable right (m1, 200 nm)",
            owner: "XP",
            units: "nm",
            status: "active",
            detail:
              "Continued route from `XP.top.u continuable right (m1, 200 nm)` on `topp` up to via `v_join`.",
          },
        },
      ],
      detailIndicators: [
        {
          kind: "cavity_geometry",
          label:
            "Pin `XP.top.u` has nonrectangular cavity/notch geometry; inspect at physical scale.",
          pBox: [-1800, 400, -800, 1200],
          lAnchor: [-40, 40],
          selectionKeys: [
            {
              occurrencePath: "XP",
              resourceKind: "pin",
              publicKey: "top:u",
            },
          ],
        },
      ],
      hasWarning: true,
      inspector: {
        rule: "child_boundary",
        source: "",
        owner: "XP",
        units: "nm",
        status: "satisfied_locally",
        detail:
          "Placed child `XP` (cdac) at (1000, 200) nm, rot=0°, mirror=true.",
      },
    },
  ];
  // Clear legacy overlapping morph shapes so pixel assertions isolate child boundary rendering.
  data.morph = [];
  data.lPolys = [];
  data.pPolys = [];
  data.lMerged = [];
  data.pMerged = [];
  data.vias = [];
  data.colHeaders = [];
  data.trackHeaders = [];

  const { window, root } = await mountFixture(1000, 600, data, {
    shadow: true,
  });
  const sr = root.shadowRoot;
  const api = root._layoutView;
  const view = api.view;

  // Logical mode: child pin hit test selects `XP` `top:u` with stable SelectionIdentity.
  assert.equal(view.mode, "logical");
  const hitLogical = api.hitTest(...worldToCanvasPx(view, -40, 40));
  assert.deepEqual(plainObj(hitLogical?.sel), {
    occurrencePath: "XP",
    resourceKind: "pin",
    publicKey: "top:u",
  });
  assert.equal(api.select(hitLogical.sel), true);
  await tick(window);
  const childPinInsp = sr.querySelector(".inspector").textContent;
  assert.match(childPinInsp, /Child pin XP\.top\.u/);
  assert.match(childPinInsp, /2 cuts/);
  assert.match(childPinInsp, /Unoccupied pin metal visible/);

  // Switch to Proportional: exact SelectionIdentity preserved, U-shape arm hits
  // while U-shape empty notch returns null!
  api.setMode("prop", true);
  await tick(window);
  assert.equal(view.mode, "prop");
  assert.deepEqual(plainObj(api.getSelection()), {
    occurrencePath: "XP",
    resourceKind: "pin",
    publicKey: "top:u",
  });

  const hitPropArm = api.hitTest(...worldToCanvasPx(view, -1700, 700));
  const hitPropNotch = api.hitTest(...worldToCanvasPx(view, -1300, 700));
  assert.deepEqual(plainObj(hitPropArm?.sel), {
    occurrencePath: "XP",
    resourceKind: "pin",
    publicKey: "top:u",
  });
  assert.equal(
    hitPropNotch,
    null,
    "Proportional placed child U-shape notch must not hit the child pin",
  );

  // Interface sidebar tab lists placed child, continued route, and detail indicator.
  sr.querySelector('.tabs button[data-tab="interface"]').click();
  await tick(window);
  const contBtn = sr.querySelector(
    'button.row-btn[data-sel-kind="continued_route"]',
  );
  assert.ok(contBtn, "continued route row listed in Interface tab");
  contBtn.click();
  await tick(window);
  const contInsp = sr.querySelector(".inspector").textContent;
  assert.match(contInsp, /XP\.top\.u continuable right \(m1, 200 nm\)/);
  assert.match(contInsp, /via v_join/);

  const detailBtn = sr.querySelector('button.row-btn[data-sel-kind="detail"]');
  assert.ok(detailBtn, "physical detail indicator listed in Interface tab");
  detailBtn.click();
  await tick(window);
  const detailInsp = sr.querySelector(".inspector").textContent;
  assert.match(detailInsp, /Physical-scale detail/);
  assert.match(detailInsp, /cavity_geometry/);
  assert.match(detailInsp, /Proportional mode/);

  window.close();
});

test("Unchecked ExternalGds and legacy interface projections render UNCHECKED instead of FAIL or violated", async () => {
  for (const cfg of [
    {
      name: "ExternalGds unchecked projection",
      checked: false,
      passed: false,
      unchecked: true,
      externalGdsCell: "ext_pad_cell",
      declarationOnly: false,
      hasGeometry: true,
    },
    {
      name: "Legacy unchecked projection with unchecked omitted",
      checked: false,
      passed: false,
      unchecked: false,
      externalGdsCell: null,
      declarationOnly: false,
      hasGeometry: true,
    },
    {
      name: "Declaration-only unchecked projection",
      checked: false,
      passed: false,
      unchecked: true,
      externalGdsCell: "ext_decl_cell",
      declarationOnly: true,
      hasGeometry: false,
    },
  ]) {
    const data = sampleInterfaceSceneData();
    data.initialMode = "interface";
    data.interface.checked = cfg.checked;
    data.interface.passed = cfg.passed;
    data.interface.unchecked = cfg.unchecked;
    data.interface.externalGdsCell = cfg.externalGdsCell;
    data.interface.declarationOnly = cfg.declarationOnly;
    data.interface.hasGeometry = cfg.hasGeometry;
    if (cfg.declarationOnly) {
      data.interface.outline = null;
      data.interface.reportSummary = "Awaiting external GDS verification.";
    }

    const { window, root } = await mountFixture(1000, 600, data, {
      shadow: true,
    });
    const sr = root.shadowRoot;
    const api = root._layoutView;

    // Spy on canvas fillText calls during an Interface redraw.
    const drawnTexts = [];
    const ctx = api.view.context;
    const origFillText = ctx.fillText.bind(ctx);
    ctx.fillText = (text, ...rest) => {
      drawnTexts.push(String(text));
      return origFillText(text, ...rest);
    };
    api.setMode("logical", true);
    api.setMode("interface", true);
    await tick(window);
    ctx.fillText = origFillText;

    // Idle Interface inspector must show unchecked and never violated/FAIL.
    const idleInsp = sr.querySelector(".inspector").textContent;
    assert.match(idleInsp, /status: unchecked/, cfg.name);
    assert.doesNotMatch(idleInsp, /status: violated|\bFAIL\b/, cfg.name);

    // Canvas corner badge or declaration-only card must show UNCHECKED, never FAIL.
    assert.ok(
      drawnTexts.some((t) => /UNCHECKED/.test(t)),
      `${cfg.name}: expected UNCHECKED on canvas, saw ${JSON.stringify(drawnTexts)}`,
    );
    assert.equal(
      drawnTexts.some((t) => /CONTRACT:\s*FAIL|STATUS:\s*FAILED/.test(t)),
      false,
      `${cfg.name}: must never render FAIL/FAILED on canvas`,
    );

    if (cfg.declarationOnly) {
      const banner = sr.querySelector(".decl-banner");
      assert.match(banner.textContent, /\[UNCHECKED\]/, cfg.name);
      assert.doesNotMatch(banner.textContent, /\[FAILED\]/, cfg.name);
    }

    // The Iface tab has no row for the contract; a host that selects the
    // contract by its identity reads status: unchecked in the inspector.
    sr.querySelector('.tabs button[data-tab="interface"]').click();
    await tick(window);
    assert.equal(
      sr.querySelector('ul.panel button.row-btn[data-sel-kind="contract"]'),
      null,
      `${cfg.name}: no contract row`,
    );
    assert.equal(
      api.select({
        occurrencePath: "",
        resourceKind: "contract",
        publicKey: data.interface.topCell,
      }),
      true,
      `${cfg.name}: the contract is selectable by identity`,
    );
    await tick(window);
    const selectedInsp = sr.querySelector(".inspector").textContent;
    assert.match(selectedInsp, /status: unchecked/, cfg.name);
    assert.doesNotMatch(selectedInsp, /status: violated/, cfg.name);

    window.close();
  }
});

test("Interface sidebar exposes placed child portGroups with collapsed warnings and individual child policyRows for mouse and keyboard selection", async () => {
  const data = sampleSceneData();
  data.layerIndices = { diff: [0], m1: [1], m2: [2] };
  data.nets = [
    {
      name: "o0_net",
      role: "SIG",
      dir: "OUT",
      color: "#38bdf8",
      mate: "",
      rules: [],
      devices: ["XBANK"],
    },
    {
      name: "o1_net",
      role: "SIG",
      dir: "OUT",
      color: "#f59e0b",
      mate: "",
      rules: [],
      devices: ["XBANK"],
    },
  ];
  data.devices = [
    {
      name: "XBANK",
      kind: "CELL",
      summary: "bank (mirrored)",
      row: "r_bank",
      nets: ["o0_net", "o1_net"],
      mate: "",
      matched: false,
      lBox: [-80, 10, 40, 80],
      pBox: [-2000, 200, 1000, 2200],
      detail: "Reflected bank child XBANK.",
    },
  ];
  data.childBoundaries = [
    {
      instance: "XBANK",
      row: "r_bank",
      targetLabel: "//blocks/bank:bank",
      topCell: "bank",
      x: 1000,
      y: 200,
      rotation: 0,
      mirror: true,
      localOriginP: [1000, 200],
      lOutline: [-80, 10, 40, 80],
      pOutline: [-2000, 200, 1000, 2200],
      selectionKey: {
        occurrencePath: "XBANK",
        resourceKind: "instance",
        publicKey: "XBANK",
      },
      abuttingEdges: [],
      landmarks: [],
      portGroups: [
        {
          name: "outputs",
          portIndices: [0, 1],
          portNames: ["o0", "o1"],
          selectionKey: {
            occurrencePath: "XBANK",
            resourceKind: "port_group",
            publicKey: "outputs",
          },
          hasWarning: true,
          missingFeeds: [
            {
              instance: "XBANK",
              port: "o1",
              pinKey: "right",
              detail: "right branch unfed on XBANK.o1",
              selectionKey: {
                occurrencePath: "XBANK",
                resourceKind: "requirement",
                publicKey: "o1:any_of:right",
              },
            },
          ],
        },
      ],
      ports: [
        {
          childPort: "o0",
          parentNet: "o0_net",
          parentNetIndex: 0,
          group: "outputs",
          canLeaveOpen: false,
          singleUnnamedPin: true,
          selectionKey: {
            occurrencePath: "XBANK",
            resourceKind: "port",
            publicKey: "o0",
          },
          obligationStatus: "satisfied_locally",
          pins: [
            {
              key: "",
              displayName: "o0",
              layer: "m1",
              optionalPin: false,
              accessRole: "required_access",
              straightOrientation: "vertical",
              selectionKey: {
                occurrencePath: "XBANK",
                resourceKind: "pin",
                publicKey: "o0",
              },
              pLoops: [
                [
                  [-1800, 400],
                  [-1600, 400],
                  [-1600, 1000],
                  [-1800, 1000],
                ],
              ],
              pHitRects: [[-1800, 400, -1600, 1000]],
              pBounds: [-1800, 400, -1600, 1000],
              pAnchor: [-1700, 700],
              lBox: [-70, 25, -50, 55],
              lAnchor: [-60, 40],
              designated: null,
              incidentalEdgeSides: [],
              origins: [],
              attachments: [],
              unoccupiedMetalPresent: true,
              labelText: "o0 (o0_net)",
              labelPlacement: "inline",
              labelL: [-60, 40],
              leaderL: null,
              status: "satisfied_locally",
              inspector: {
                rule: "pin",
                source: "",
                owner: "XBANK",
                units: "nm",
                status: "satisfied_locally",
                detail: "Child pin `XBANK.o0`.",
              },
            },
          ],
          policyRows: [],
          inspector: {
            rule: "child_port",
            source: "",
            owner: "XBANK",
            units: "",
            status: "satisfied_locally",
            detail: "Child port `XBANK.o0`.",
          },
        },
        {
          childPort: "o1",
          parentNet: "o1_net",
          parentNetIndex: 1,
          group: "outputs",
          canLeaveOpen: false,
          singleUnnamedPin: false,
          selectionKey: {
            occurrencePath: "XBANK",
            resourceKind: "port",
            publicKey: "o1",
          },
          obligationStatus: "violated",
          pins: [
            {
              key: "left",
              displayName: "o1.left",
              layer: "m1",
              optionalPin: false,
              accessRole: "required_access",
              straightOrientation: "vertical",
              selectionKey: {
                occurrencePath: "XBANK",
                resourceKind: "pin",
                publicKey: "o1:left",
              },
              pLoops: [
                [
                  [-1200, 400],
                  [-1000, 400],
                  [-1000, 1000],
                  [-1200, 1000],
                ],
              ],
              pHitRects: [[-1200, 400, -1000, 1000]],
              pBounds: [-1200, 400, -1000, 1000],
              pAnchor: [-1100, 700],
              lBox: [-40, 25, -20, 55],
              lAnchor: [-30, 40],
              designated: null,
              incidentalEdgeSides: [],
              origins: [],
              attachments: [],
              unoccupiedMetalPresent: true,
              labelText: "o1.left (o1_net)",
              labelPlacement: "inline",
              labelL: [-30, 40],
              leaderL: null,
              status: "satisfied_locally",
              inspector: {
                rule: "pin",
                source: "",
                owner: "XBANK",
                units: "nm",
                status: "satisfied_locally",
                detail: "Child pin `XBANK.o1.left`.",
              },
            },
            {
              key: "right",
              displayName: "o1.right",
              layer: "m1",
              optionalPin: false,
              accessRole: "required_access",
              straightOrientation: "vertical",
              selectionKey: {
                occurrencePath: "XBANK",
                resourceKind: "pin",
                publicKey: "o1:right",
              },
              pLoops: [
                [
                  [-600, 400],
                  [-400, 400],
                  [-400, 1000],
                  [-600, 1000],
                ],
              ],
              pHitRects: [[-600, 400, -400, 1000]],
              pBounds: [-600, 400, -400, 1000],
              pAnchor: [-500, 700],
              lBox: [-10, 25, 10, 55],
              lAnchor: [0, 40],
              designated: null,
              incidentalEdgeSides: [],
              origins: [],
              attachments: [],
              unoccupiedMetalPresent: true,
              labelText: "o1.right (o1_net)",
              labelPlacement: "inline",
              labelL: [0, 40],
              leaderL: null,
              status: "violated",
              inspector: {
                rule: "pin",
                source: "",
                owner: "XBANK",
                units: "nm",
                status: "violated",
                detail: "Child pin `XBANK.o1.right` missing feed.",
              },
            },
          ],
          policyRows: [
            {
              selectionKey: {
                occurrencePath: "XBANK",
                resourceKind: "requirement",
                publicKey: "o1:any_of:left",
              },
              form: "any_of",
              label: "one of left",
              requirementKindNote: "authored physical requirement",
              pinKeys: ["left"],
              originKind: "own",
              originInstance: "",
              originPort: "",
              status: "satisfied_locally",
              openToParent: false,
              coveringRequirements: [],
              componentPaths: [],
              attachments: [],
              counterexample: null,
              inspector: {
                rule: "connect",
                source: "bank.stk:20",
                owner: "XBANK",
                units: "",
                status: "satisfied_locally",
                detail: "Left arm feed satisfied locally.",
              },
            },
            {
              selectionKey: {
                occurrencePath: "XBANK",
                resourceKind: "requirement",
                publicKey: "o1:any_of:right",
              },
              form: "any_of",
              label: "one of right",
              requirementKindNote: "authored physical requirement",
              pinKeys: ["right"],
              originKind: "own",
              originInstance: "",
              originPort: "",
              status: "violated",
              openToParent: true,
              coveringRequirements: [],
              componentPaths: [],
              attachments: [],
              counterexample: {
                description: "Feeding only o1.left leaves right_arm unfed.",
                connectedPins: ["o1.left"],
                unfedBranches: ["right_arm"],
              },
              inspector: {
                rule: "connect",
                source: "bank.stk:21",
                owner: "XBANK",
                units: "",
                status: "violated",
                detail: "Right arm feed missing.",
              },
            },
          ],
          inspector: {
            rule: "child_port",
            source: "",
            owner: "XBANK",
            units: "",
            status: "violated",
            detail: "Child port `XBANK.o1` violated.",
          },
        },
      ],
      continuedRoutes: [],
      detailIndicators: [],
      hasWarning: true,
      inspector: {
        rule: "child_boundary",
        source: "",
        owner: "XBANK",
        units: "nm",
        status: "violated",
        detail: "Reflected bank child XBANK.",
      },
    },
  ];
  data.morph = [];
  data.lPolys = [];
  data.pPolys = [];
  data.lMerged = [];
  data.pMerged = [];
  data.vias = [];
  data.colHeaders = [];
  data.trackHeaders = [];

  const { window, root } = await mountFixture(1000, 600, data, {
    shadow: true,
  });
  const sr = root.shadowRoot;
  const api = root._layoutView;
  api.setMode("prop", true);
  await tick(window);

  sr.querySelector('.tabs button[data-tab="interface"]').click();
  await tick(window);

  // Child portGroup `outputs` appears in the Interface sidebar tree with warning badge.
  const groupBtn = sr.querySelector(
    'ul.panel button.row-btn[data-sel-occ="XBANK"][data-sel-kind="port_group"][data-sel-key="outputs"]',
  );
  assert.ok(groupBtn, "placed child portGroup row listed in Interface tab");
  assert.match(groupBtn.textContent, /outputs/);
  assert.match(groupBtn.textContent, /FAIL/);
  assert.match(groupBtn.textContent, /1 missing/);

  // Both independent child policyRows appear under `o1`.
  const polOkBtn = sr.querySelector(
    'ul.panel button.row-btn[data-sel-occ="XBANK"][data-sel-kind="requirement"][data-sel-key="o1:any_of:left"]',
  );
  const polFailBtn = sr.querySelector(
    'ul.panel button.row-btn[data-sel-occ="XBANK"][data-sel-kind="requirement"][data-sel-key="o1:any_of:right"]',
  );
  assert.ok(
    polOkBtn && polFailBtn,
    "individual child policyRows listed in Interface tab",
  );
  assert.match(polOkBtn.textContent, /LOCAL/);
  assert.match(polFailBtn.textContent, /FAIL/);
  assert.match(polFailBtn.textContent, /unfed: right_arm/);

  // Collapse child portGroup via keyboard ArrowLeft: members collapse while
  // collapsed warning indicator stays visible on the group row; ArrowRight re-expands.
  const panel = sr.querySelector("ul.panel");
  groupBtn.focus();
  panel.dispatchEvent(
    new window.KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }),
  );
  await tick(window);
  assert.equal(
    sr.querySelector(
      'ul.panel button.row-btn[data-sel-occ="XBANK"][data-sel-kind="requirement"]',
    ),
    null,
    "collapsing child portGroup hides member policy rows",
  );
  const collapsedGroupBtn = sr.querySelector(
    'ul.panel button.row-btn[data-sel-occ="XBANK"][data-sel-kind="port_group"][data-sel-key="outputs"]',
  );
  assert.match(collapsedGroupBtn.textContent, /FAIL/);
  assert.match(collapsedGroupBtn.textContent, /1 missing/);

  // Select collapsed group and verify inspector shows members + missing feeds.
  collapsedGroupBtn.click();
  await tick(window);
  assert.deepEqual(plainObj(api.getSelection()), {
    occurrencePath: "XBANK",
    resourceKind: "port_group",
    publicKey: "outputs",
  });
  const groupInsp = sr.querySelector(".inspector").textContent;
  assert.match(groupInsp, /Child group XBANK\.outputs/);
  assert.match(groupInsp, /o0, o1/);
  assert.match(groupInsp, /right branch unfed/);

  // Expand via ArrowRight, then keyboard-navigate down to the violated policyRow.
  collapsedGroupBtn.focus();
  panel.dispatchEvent(
    new window.KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }),
  );
  await tick(window);

  // Walk with ArrowDown until activeElement reaches the violated policy row.
  let reachedFailPolicy = false;
  for (let i = 0; i < 12; i++) {
    panel.dispatchEvent(
      new window.KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }),
    );
    const active = sr.activeElement;
    if (
      active &&
      active.dataset?.selKind === "requirement" &&
      active.dataset?.selKey === "o1:any_of:right"
    ) {
      reachedFailPolicy = true;
      break;
    }
  }
  assert.equal(
    reachedFailPolicy,
    true,
    "keyboard ArrowDown navigates directly onto child policyRow",
  );

  // Activating the focused child policyRow selects it, renders inspector
  // details, and strokes its pin geometry in gold.
  let goldStrokes = 0;
  const ctx = api.view.context;
  const origStroke = ctx.stroke.bind(ctx);
  ctx.stroke = (...args) => {
    if (ctx.strokeStyle === "#facc15") goldStrokes += 1;
    return origStroke(...args);
  };
  sr.activeElement.click();
  await tick(window);
  ctx.stroke = origStroke;

  assert.deepEqual(plainObj(api.getSelection()), {
    occurrencePath: "XBANK",
    resourceKind: "requirement",
    publicKey: "o1:any_of:right",
  });
  assert.ok(goldStrokes > 0, "selecting child policyRow highlights geometry");
  const polInsp = sr.querySelector(".inspector").textContent;
  assert.match(polInsp, /Child obligation XBANK\.o1: one of right/);
  assert.match(polInsp, /status: violated/);
  assert.match(polInsp, /right_arm/);

  window.close();
});

test("Diagnostic selection highlights empty-port check keys identically to guarantees and pans off-screen anchors into view", async () => {
  const data = sampleInterfaceSceneData();
  data.initialMode = "interface";
  // Include the `guarantee:line_at:signal` diagnostic (empty `port`) in top-level
  // `diagnostics`, matching the backend report projection.
  data.interface.diagnostics.push({
    key: "guarantee:line_at:signal",
    rule: "line_at",
    status: "violated",
    message: "landmark signal drifted by 40 nm",
    declaringLocation: "ota.stk:15",
    usingLocation: "",
    occurrencePath: "",
    port: "",
    pinKey: "",
  });

  const { window, root } = await mountFixture(1000, 600, data, {
    shadow: true,
  });
  const sr = root.shadowRoot;
  const api = root._layoutView;
  const view = api.view;

  // Record highlight stroke operations (color + path commands) for a draw.
  const captureHighlightStrokes = () => {
    const strokes = [];
    const ctx = view.context;
    let curPath = [];
    const origBegin = ctx.beginPath.bind(ctx);
    const origMove = ctx.moveTo.bind(ctx);
    const origLine = ctx.lineTo.bind(ctx);
    const origStroke = ctx.stroke.bind(ctx);
    ctx.beginPath = () => {
      curPath = [];
      return origBegin();
    };
    ctx.moveTo = (x, y) => {
      curPath.push(["M", Math.round(x), Math.round(y)]);
      return origMove(x, y);
    };
    ctx.lineTo = (x, y) => {
      curPath.push(["L", Math.round(x), Math.round(y)]);
      return origLine(x, y);
    };
    ctx.stroke = (...args) => {
      if (ctx.strokeStyle === "#facc15" || ctx.strokeStyle === "#38bdf8") {
        strokes.push({
          color: ctx.strokeStyle,
          path: curPath.slice(),
        });
      }
      return origStroke(...args);
    };
    return {
      strokes,
      restore: () => {
        ctx.beginPath = origBegin;
        ctx.moveTo = origMove;
        ctx.lineTo = origLine;
        ctx.stroke = origStroke;
      },
    };
  };

  // Compare strokes when selecting the guarantee vs selecting the empty-port diagnostic.
  const guarCap = captureHighlightStrokes();
  assert.equal(
    api.select({
      occurrencePath: "",
      resourceKind: "guarantee",
      publicKey: "guarantee:line_at:signal",
    }),
    true,
  );
  guarCap.restore();

  const diagCap = captureHighlightStrokes();
  assert.equal(
    api.select({
      occurrencePath: "",
      resourceKind: "diagnostic",
      publicKey: "guarantee:line_at:signal:1",
    }),
    true,
  );
  diagCap.restore();

  assert.ok(
    guarCap.strokes.length > 0,
    "selecting guarantee emits highlight strokes",
  );
  assert.deepEqual(
    diagCap.strokes,
    guarCap.strokes,
    "selecting empty-port diagnostic emits the exact same highlight strokes as its guarantee",
  );

  // Off-screen missing-feed diagnostic (`b1.c` at anchor [600, 1650]):
  // zoom in 5x on the bottom-right corner so [600, 1650] is strictly off-screen.
  api.select(null);
  const [brx, bry] = worldToCanvasPx(view, 3600, 200);
  api.zoom(5, brx, bry);
  api.translate(-400, -300);
  const [beforeX, beforeY] = worldToCanvasPx(view, 600, 1650);
  assert.equal(
    beforeX >= 0 && beforeX <= 1000 && beforeY >= 0 && beforeY <= 600,
    false,
    `expected b1.c anchor to start off-screen, got (${beforeX}, ${beforeY})`,
  );

  // Click the missing-feed diagnostic row in the Interface tab.
  sr.querySelector('.tabs button[data-tab="interface"]').click();
  await tick(window);
  const missingFeedBtn = sr.querySelector(
    'ul.panel button.row-btn[data-sel-kind="diagnostic"][data-sel-key="external_wiring:coverage:b1:1:0"]',
  );
  assert.ok(missingFeedBtn, "missing-feed diagnostic button exists");
  missingFeedBtn.click();
  await tick(window);

  const [afterX, afterY] = worldToCanvasPx(view, 600, 1650);
  assert.ok(
    afterX >= 20 && afterX <= 980 && afterY >= 20 && afterY <= 580,
    `activating off-screen diagnostic must pan anchor into viewport, got (${afterX}, ${afterY})`,
  );

  window.close();
});

test("render_png preserves Interface mode with --mode=interface --focus on multi-mode and Interface-only scenes and rejects unsupported targets", () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "ledare-iface-focus-"));
  const renderPngPath = path.join(import.meta.dirname, "render_png.mjs");

  const writePage = (name, scene) => {
    const filePath = path.join(tmpDir, `${name}.html`);
    const html = `<!doctype html><html><body>${viewerMarkup(name, scene, {
      shadow: true,
    }).replace(
      /<\/div>\s*$/,
      `<script>${scriptSource}</script></div>`,
    )}</body></html>`;
    fs.writeFileSync(filePath, html, "utf8");
    return filePath;
  };

  const multiHtml = writePage("multi", sampleInterfaceSceneData());
  const ifaceOnlyScene = sampleInterfaceSceneData();
  ifaceOnlyScene.hasLogical = false;
  ifaceOnlyScene.hasProp = false;
  ifaceOnlyScene.mask = null;
  ifaceOnlyScene.initialMode = "interface";
  const ifaceOnlyHtml = writePage("iface_only", ifaceOnlyScene);

  const runPng = (htmlPath, outName, extraArgs) => {
    const outPath = path.join(tmpDir, outName);
    const res = spawnSync(
      process.execPath,
      [
        renderPngPath,
        `--html=${htmlPath}`,
        `--output=${outPath}`,
        "--width=640",
        "--height=480",
        ...extraArgs,
      ],
      { encoding: "utf8" },
    );
    return { res, outPath };
  };

  const plainIface = runPng(multiHtml, "plain_iface.png", ["--mode=interface"]);
  assert.equal(plainIface.res.status, 0, plainIface.res.stderr);

  const focusedIface = runPng(multiHtml, "focused_iface.png", [
    "--mode=interface",
    '--focus={"points":[[1500,500]]}',
  ]);
  assert.equal(focusedIface.res.status, 0, focusedIface.res.stderr);

  const revealedIface = runPng(multiHtml, "revealed_iface.png", [
    "--mode=interface",
    '--focus={"points":[[1500,500]],"reveal":true}',
  ]);
  assert.equal(revealedIface.res.status, 0, revealedIface.res.stderr);

  const focusedMask = runPng(multiHtml, "focused_mask.png", [
    "--mode=mask",
    '--focus={"points":[[1500,500]]}',
  ]);
  assert.equal(focusedMask.res.status, 0, focusedMask.res.stderr);

  const plainBytes = fs.readFileSync(plainIface.outPath);
  const focusedIfaceBytes = fs.readFileSync(focusedIface.outPath);
  const revealedIfaceBytes = fs.readFileSync(revealedIface.outPath);
  const focusedMaskBytes = fs.readFileSync(focusedMask.outPath);

  assert.equal(
    focusedIfaceBytes.equals(focusedMaskBytes),
    false,
    "--mode=interface --focus must stay in Interface mode rather than falling back to Mask",
  );
  assert.equal(
    focusedIfaceBytes.equals(plainBytes),
    false,
    "--mode=interface --focus must draw focus markers on the Interface canvas",
  );
  assert.equal(
    revealedIfaceBytes.equals(focusedIfaceBytes),
    false,
    "--mode=interface --focus with reveal must frame the focus point in Interface mode",
  );

  // Verify the focused Interface PNG actually starts with a valid PNG header.
  assert.deepEqual(
    Array.from(focusedIfaceBytes.subarray(0, 8)),
    [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a],
    "focused Interface output is a valid PNG",
  );

  // Interface-only scene also draws focus markers and frames the point cleanly.
  const onlyPlain = runPng(ifaceOnlyHtml, "only_plain.png", [
    "--mode=interface",
  ]);
  assert.equal(onlyPlain.res.status, 0, onlyPlain.res.stderr);
  const onlyFocused = runPng(ifaceOnlyHtml, "only_focused.png", [
    "--mode=interface",
    '--focus={"points":[[1500,500]]}',
  ]);
  assert.equal(onlyFocused.res.status, 0, onlyFocused.res.stderr);
  const onlyRevealed = runPng(ifaceOnlyHtml, "only_revealed.png", [
    "--mode=interface",
    '--focus={"points":[[1500,500]],"reveal":true}',
  ]);
  assert.equal(onlyRevealed.res.status, 0, onlyRevealed.res.stderr);
  assert.equal(
    fs
      .readFileSync(onlyPlain.outPath)
      .equals(fs.readFileSync(onlyFocused.outPath)),
    false,
    "Interface-only focused PNG must visibly render focus markers",
  );
  assert.equal(
    fs
      .readFileSync(onlyFocused.outPath)
      .equals(fs.readFileSync(onlyRevealed.outPath)),
    false,
    "Interface-only focused PNG with reveal must reframe on the focus point",
  );

  // Unsupported --mode=interface --focus with devices is explicitly rejected.
  const unsupported = runPng(multiHtml, "bad_iface_dev.png", [
    "--mode=interface",
    '--focus={"devices":["M1"]}',
  ]);
  assert.notEqual(
    unsupported.res.status,
    0,
    "--mode=interface --focus with devices must be explicitly rejected",
  );
  assert.match(unsupported.res.stderr, /devices and cellBoxes/);

  fs.rmSync(tmpDir, { recursive: true, force: true });
});

test("Interface mode host focus preserves mode, draws gold point marker, and frames focus point on reveal", async () => {
  const data = sampleInterfaceSceneData();
  data.initialMode = "interface";
  const { window, root } = await mountFixture(640, 480, data, { shadow: true });
  const api = root._layoutView;
  const view = api.view;

  assert.equal(view.mode, "interface");
  const res = api.focus({ points: [[1500, 500]], reveal: true });
  assert.equal(view.mode, "interface", "focus stays in Interface mode");
  assert.equal(res.shown.points, 1);
  assert.equal(view.fitted, false, "reveal zooms to frame focus point");
  const [px, py] = worldToCanvasPx(view, 1500, 500);
  assert.ok(
    px > 80 && px < 560 && py > 60 && py < 420,
    `focus point framed inside viewport, got (${px}, ${py})`,
  );
  // Point marker draws a 12x12 px gold-stroked square around `(px, py)`.
  let goldBorderPixels = 0;
  for (let dy = -8; dy <= 8; dy++) {
    for (let dx = -8; dx <= 8; dx++) {
      const p = readCanvasPixel(view, px + dx, py + dy);
      if (p[0] > 200 && p[1] > 160 && p[2] < 80) goldBorderPixels += 1;
    }
  }
  assert.ok(
    goldBorderPixels > 0,
    "expected bright gold marker border pixels around focus point",
  );
  window.close();
});

test("Hiding a layer hides placed child metal, overlays, and hit targets and keeps a selected child pin's label clear of attachment markers", async () => {
  const data = sampleSceneData();
  data.layerIndices = { diff: [0], m1: [1], m2: [2] };
  data.nets = [
    {
      name: "topp",
      role: "SIG",
      dir: "OUT",
      color: "#38bdf8",
      mate: "",
      rules: [],
      devices: ["XP"],
    },
  ];
  data.devices = [
    {
      name: "XP",
      kind: "CELL",
      summary: "cdac (mirrored)",
      row: "r_cells",
      nets: ["topp"],
      mate: "",
      matched: false,
      lBox: [-80, 10, 40, 80],
      pBox: [-2000, 200, 1000, 2200],
      detail: "Placed child XP.",
    },
  ];
  const childULoop = [
    [-1800, 400],
    [-1600, 400],
    [-1600, 1000],
    [-1000, 1000],
    [-1000, 400],
    [-800, 400],
    [-800, 1200],
    [-1800, 1200],
  ];
  data.childBoundaries = [
    {
      instance: "XP",
      row: "r_cells",
      targetLabel: "//blocks/cdac:cdac",
      topCell: "cdac",
      x: 1000,
      y: 200,
      rotation: 0,
      mirror: true,
      localOriginP: [1000, 200],
      lOutline: [-80, 10, 40, 80],
      pOutline: [-2000, 200, 1000, 2200],
      selectionKey: {
        occurrencePath: "XP",
        resourceKind: "instance",
        publicKey: "XP",
      },
      abuttingEdges: [],
      landmarks: [],
      portGroups: [],
      ports: [
        {
          childPort: "top",
          parentNet: "topp",
          parentNetIndex: 0,
          group: "",
          canLeaveOpen: false,
          singleUnnamedPin: false,
          selectionKey: {
            occurrencePath: "XP",
            resourceKind: "port",
            publicKey: "top",
          },
          obligationStatus: "satisfied_locally",
          pins: [
            {
              key: "u",
              displayName: "top.u",
              layer: "m1",
              optionalPin: false,
              accessRole: "required_access",
              straightOrientation: "unspecified",
              selectionKey: {
                occurrencePath: "XP",
                resourceKind: "pin",
                publicKey: "top:u",
              },
              pLoops: [childULoop],
              pHitRects: [
                [-1800, 400, -1600, 1200],
                [-1600, 1000, -1000, 1200],
                [-1000, 400, -800, 1200],
              ],
              pBounds: [-1800, 400, -800, 1200],
              pAnchor: [-1700, 560],
              lBox: [-60, 25, -20, 55],
              lAnchor: [-40, 40],
              designated: null,
              incidentalEdgeSides: [],
              origins: [],
              attachments: [
                {
                  kind: "via",
                  layer: "m1",
                  parentNet: "topp",
                  pRect: [-1780, 480, -1620, 640],
                  lPoint: [-40, 40],
                  cutCount: 2,
                  padRects: [[-1780, 480, -1620, 640]],
                  cutRects: [
                    [-1750, 520, -1710, 560],
                    [-1690, 520, -1650, 560],
                  ],
                },
              ],
              unoccupiedMetalPresent: true,
              labelText: "top.u (topp)",
              labelPlacement: "inline",
              labelL: [-40, 40],
              leaderL: null,
              status: "satisfied_locally",
              inspector: {
                rule: "pin",
                source: "",
                owner: "XP",
                units: "nm",
                status: "satisfied_locally",
                detail: "Child pin `XP.top.u`.",
              },
            },
            {
              key: "alt",
              displayName: "top.alt",
              layer: "m2",
              optionalPin: true,
              accessRole: "extra_access",
              straightOrientation: "horizontal",
              selectionKey: {
                occurrencePath: "XP",
                resourceKind: "pin",
                publicKey: "top:alt",
              },
              pLoops: [
                [
                  [200, 1400],
                  [800, 1400],
                  [800, 1700],
                  [200, 1700],
                ],
              ],
              pHitRects: [[200, 1400, 800, 1700]],
              pBounds: [200, 1400, 800, 1700],
              pAnchor: [500, 1550],
              lBox: [-10, 25, 20, 55],
              lAnchor: [5, 40],
              designated: null,
              incidentalEdgeSides: [],
              origins: [],
              attachments: [],
              unoccupiedMetalPresent: true,
              labelText: "top.alt (topp)",
              labelPlacement: "inline",
              labelL: [5, 40],
              leaderL: null,
              status: "satisfied_locally",
              inspector: {
                rule: "optional_pin",
                source: "",
                owner: "XP",
                units: "nm",
                status: "satisfied_locally",
                detail: "Child pin `XP.top.alt`.",
              },
            },
          ],
          policyRows: [],
          inspector: {
            rule: "child_port",
            source: "",
            owner: "XP",
            units: "",
            status: "satisfied_locally",
            detail: "Child port `XP.top`.",
          },
        },
      ],
      continuedRoutes: [],
      detailIndicators: [
        {
          kind: "cavity_geometry",
          label: "Pin `XP.top.u` cavity geometry.",
          pBox: [-1800, 400, -800, 1200],
          lAnchor: [-40, 40],
          selectionKeys: [
            {
              occurrencePath: "XP",
              resourceKind: "pin",
              publicKey: "top:u",
            },
          ],
        },
      ],
      hasWarning: false,
      inspector: {
        rule: "child_boundary",
        source: "",
        owner: "XP",
        units: "nm",
        status: "satisfied_locally",
        detail: "Placed child `XP`.",
      },
    },
  ];
  data.morph = [];
  data.lPolys = [];
  data.pPolys = [];
  data.lMerged = [];
  data.pMerged = [];
  data.vias = [];
  data.colHeaders = [];
  data.trackHeaders = [];

  const { window, root } = await mountFixture(1000, 600, data, {
    shadow: true,
  });
  const sr = root.shadowRoot;
  const api = root._layoutView;
  const view = api.view;

  const boxesOverlap = (a, b) =>
    a.x0 < b.x1 && a.x1 > b.x0 && a.y0 < b.y1 && a.y1 > b.y0;

  // 1. Verify inline label `top.u (topp)`, which the pin's selection shows,
  //    never overlaps the attachment marker at its Logical or Proportional
  //    anchor, and that the idle scene labels no pin.
  const attachmentBoxes = () =>
    view.childAttachmentBoxes.filter(
      (b) => b.instance === "XP" && b.pinKey === "u",
    );
  const checkIdleHasNoLabel = (modeLabel) => {
    assert.deepEqual(
      Array.from(view.childLabelBoxes, (b) => b.text),
      [],
      `${modeLabel}: no child pin is labelled without a focus`,
    );
    assert.ok(
      attachmentBoxes().length > 0,
      `${modeLabel}: XP.top.u attachment recorded`,
    );
  };
  const checkLabelAttachmentClearance = (modeLabel) => {
    assert.deepEqual(
      Array.from(view.childLabelBoxes, (b) => b.text),
      ["top.u (topp)"],
      `${modeLabel}: the selected pin alone is labelled`,
    );
    const lbl = view.childLabelBoxes[0];
    const atts = attachmentBoxes();
    assert.ok(atts.length > 0, `${modeLabel}: XP.top.u attachment recorded`);
    for (const att of atts) {
      assert.equal(
        boxesOverlap(lbl, att),
        false,
        `${modeLabel}: label ${JSON.stringify(lbl)} must not overlap attachment ${JSON.stringify(att)}`,
      );
    }
  };

  assert.equal(view.mode, "logical");
  checkIdleHasNoLabel("Logical idle");
  api.select({
    occurrencePath: "XP",
    resourceKind: "pin",
    publicKey: "top:u",
  });
  checkLabelAttachmentClearance("Logical selected");

  api.setMode("prop", true);
  checkLabelAttachmentClearance("Proportional selected");
  api.select(null);
  checkIdleHasNoLabel("Proportional idle");

  // 2. Uncheck M1 in the Layers tab and verify `XP.top.u` geometry, selection
  //    overlays, and hit testing are suppressed in both Logical and Proportional
  //    modes while M2 (`XP.top.alt`) stays visible and selectable.
  const emptyChildPxProp = readCanvasPixel(
    view,
    ...worldToCanvasPx(view, -1300, 700),
  );
  assert.ok(
    countNonBgPixels(
      view,
      ...worldToCanvasPx(view, -1700, 700),
      emptyChildPxProp,
    ) > 0,
    "XP.top.u M1 arm renders pixels while M1 is visible",
  );

  const m1Checkbox = sr.querySelector('input[data-layer-index="1"]');
  assert.ok(m1Checkbox, "M1 layer checkbox mounted");
  m1Checkbox.checked = false;
  m1Checkbox.dispatchEvent(new window.Event("change", { bubbles: true }));
  await tick(window);

  assert.equal(
    api.hitTest(...worldToCanvasPx(view, -1700, 700)),
    null,
    "Proportional hitTest must ignore hidden M1 child pin XP.top.u",
  );
  assert.equal(
    countNonBgPixels(
      view,
      ...worldToCanvasPx(view, -1700, 700),
      emptyChildPxProp,
    ),
    0,
    "Proportional canvas must not draw hidden M1 child pin XP.top.u",
  );
  assert.deepEqual(
    plainObj(api.hitTest(...worldToCanvasPx(view, 500, 1550))?.sel),
    { occurrencePath: "XP", resourceKind: "pin", publicKey: "top:alt" },
    "Proportional visible M2 child pin XP.top.alt stays selectable",
  );

  // Even when `XP.top.u` is programmatically selected while M1 is hidden, no
  // gold selection outline may be stroked over hidden M1 geometry.
  let hiddenGoldStrokes = 0;
  const ctx = view.context;
  const origStroke = ctx.stroke.bind(ctx);
  ctx.stroke = (...args) => {
    if (ctx.strokeStyle === "#facc15") hiddenGoldStrokes += 1;
    return origStroke(...args);
  };
  api.select({
    occurrencePath: "XP",
    resourceKind: "pin",
    publicKey: "top:u",
  });
  ctx.stroke = origStroke;
  assert.equal(
    hiddenGoldStrokes,
    0,
    "selection overlay must not stroke hidden M1 child pin geometry",
  );
  api.select(null);

  // Switch to Logical with M1 still hidden: hitTest at Logical anchor returns null.
  api.setMode("logical", true);
  await tick(window);
  assert.equal(
    api.hitTest(...worldToCanvasPx(view, -40, 40)),
    null,
    "Logical hitTest must ignore hidden M1 child pin XP.top.u",
  );
  // The port's selection lights both of its pins: the one on the hidden
  // layer gets no label, the one on M2 does.
  api.select({ occurrencePath: "XP", resourceKind: "port", publicKey: "top" });
  assert.deepEqual(
    Array.from(view.childLabelBoxes, (b) => b.text),
    ["top.alt (topp)"],
    "Logical hidden M1 child pin suppresses its label",
  );
  api.select(null);
  assert.deepEqual(
    plainObj(api.hitTest(...worldToCanvasPx(view, 5, 40))?.sel),
    { occurrencePath: "XP", resourceKind: "pin", publicKey: "top:alt" },
    "Logical visible M2 child pin XP.top.alt stays selectable",
  );

  window.close();
});

test("Empty report-only interface preserves ordinary circuit Ports list and keyboard navigation", async () => {
  const data = sampleSceneData();
  data.ports = [
    {
      name: "inp",
      role: "SIG",
      dir: "IN",
      group: "diff_in",
      net: 0,
      pins: [{ layer: "m1", rect: [-1500, 1500, -1200, 2600] }],
    },
    {
      name: "inn",
      role: "SIG",
      dir: "IN",
      group: "diff_in",
      net: 0,
      pins: [{ layer: "m1", rect: [1200, 1500, 1500, 2600] }],
    },
    {
      name: "vdd",
      role: "PWR",
      dir: "",
      group: "",
      net: 0,
      pins: [{ layer: "m2", rect: [-1500, 2500, 1500, 2800] }],
    },
  ];
  data.portGroups = [{ name: "diff_in", ports: [0, 1] }];
  // Attach a report-only interface with zero declared ports.
  data.hasInterface = true;
  data.interface = {
    targetLabel: "//blocks/amp:amp",
    pdk: "demo",
    topCell: "amp",
    checked: true,
    passed: false,
    unchecked: false,
    declarationOnly: true,
    hasGeometry: false,
    isPrivateSubcell: false,
    occurrencePath: "",
    outline: null,
    abuttingEdges: [],
    landmarks: [],
    portGroups: [],
    ports: [],
    guarantees: [],
    reportSummary: "Report-only diagnostics without port list.",
    diagnostics: [
      {
        key: "draw:summary",
        rule: "draw",
        status: "violated",
        message: "report-only failure",
        declaringLocation: "",
        usingLocation: "",
        occurrencePath: "",
        port: "",
        pinKey: "",
      },
    ],
    internalChecks: [],
  };

  const { window, root } = await mountFixture(1000, 600, data, {
    shadow: true,
  });
  const sr = root.shadowRoot;
  const api = root._layoutView;

  sr.querySelector('.tabs button[data-tab="ports"]').click();
  await tick(window);

  const portButtons = Array.from(
    sr.querySelectorAll("ul.panel button.row-btn"),
  );
  assert.deepEqual(
    portButtons.map(
      (b) => `${b.dataset.kind}:${b.querySelector(".main-lbl").textContent}`,
    ),
    ["port-group:diff_in", "port:inp", "port:inn", "port:vdd"],
    "ordinary circuit port group and port rows stay intact in Ports tab",
  );

  // Keyboard ArrowDown navigates across ordinary port rows cleanly.
  const panel = sr.querySelector("ul.panel");
  portButtons[0].focus();
  panel.dispatchEvent(
    new window.KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }),
  );
  assert.equal(sr.activeElement, portButtons[1]);
  panel.dispatchEvent(
    new window.KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }),
  );
  assert.equal(sr.activeElement, portButtons[2]);

  // Clicking an ordinary port row pins it and populates the ordinary Port inspector.
  portButtons[3].click();
  await tick(window);
  assert.deepEqual(plainObj(api.view.pinned), { kind: "port", index: 2 });
  assert.match(sr.querySelector(".inspector").textContent, /Port vdd/);

  window.close();
});

test("Incidental edge marks on inverted-U pin emit two separate bottom intervals without bridging the empty cavity", async () => {
  const data = sampleInterfaceSceneData();
  data.initialMode = "interface";
  // Align bottom outline at y = 200 so the inverted-U pin `busy.u_arm`
  // ([1000..1200] and [1800..2000], cavity [1200..1800]) touches the bottom
  // outline with two separate arms.
  data.interface.outline = [0, 200, 4000, 2000];
  data.interface.abuttingEdges = [];
  data.interface.landmarks = [];
  const busyPort = data.interface.ports.find((p) => p.name === "busy");
  const uPin = busyPort.pins.find((s) => s.key === "u_arm");
  uPin.incidentalEdgeSides = ["bottom"];
  // Keep only `busy.u_arm` to isolate bottom incidental edge strokes cleanly.
  busyPort.pins = [uPin];
  data.interface.ports = [busyPort];

  const { window, root } = await mountFixture(1000, 600, data, {
    shadow: true,
  });
  const api = root._layoutView;
  const view = api.view;

  // Capture all incidental edge strokes (`#94a3b8` dashed segments) in world X.
  const incidentalSegments = [];
  const ctx = view.context;
  let curSeg = null;
  const origBegin = ctx.beginPath.bind(ctx);
  const origMove = ctx.moveTo.bind(ctx);
  const origLine = ctx.lineTo.bind(ctx);
  const origStroke = ctx.stroke.bind(ctx);
  ctx.beginPath = () => {
    curSeg = null;
    return origBegin();
  };
  ctx.moveTo = (x, y) => {
    curSeg = [x, y];
    return origMove(x, y);
  };
  ctx.lineTo = (x, y) => {
    if (curSeg) curSeg.push(x, y);
    return origLine(x, y);
  };
  ctx.stroke = (...args) => {
    if (
      ctx.strokeStyle === "#94a3b8" &&
      ctx.getLineDash().length > 0 &&
      curSeg &&
      curSeg.length === 4
    ) {
      const wx0 = Math.round((curSeg[0] - view.x) / view.scale);
      const wy0 = Math.round((view.y - curSeg[1]) / view.scale);
      const wx1 = Math.round((curSeg[2] - view.x) / view.scale);
      const wy1 = Math.round((view.y - curSeg[3]) / view.scale);
      incidentalSegments.push([wx0, wy0, wx1, wy1]);
    }
    return origStroke(...args);
  };
  api.setMode("logical", true);
  api.setMode("interface", true);
  ctx.beginPath = origBegin;
  ctx.moveTo = origMove;
  ctx.lineTo = origLine;
  ctx.stroke = origStroke;

  assert.equal(
    incidentalSegments.length,
    2,
    `expected 2 separate bottom incidental marks, got ${JSON.stringify(incidentalSegments)}`,
  );
  assert.deepEqual(incidentalSegments[0], [1000, 200, 1200, 200]);
  assert.deepEqual(incidentalSegments[1], [1800, 200, 2000, 200]);

  window.close();
});

test("Logical selection distinguishes distinct forwarded pins and own-metal bus on the same port", async () => {
  const data = sampleSceneData();
  data.hasInterface = true;
  data.initialMode = "logical";
  data.layers = [
    [68, 20, "m1", "#3b82f6", "#7cb2ff", 1, null, 1, "", 0, 0, null, [0], 0],
    [71, 20, "m4", "#f59e0b", "#fcd34d", 1, null, 1, "", 0, 0, null, [1], 1],
  ];
  data.layerIndices = { m1: [0], m4: [1] };
  data.nets = [
    {
      name: "vdd",
      role: "PWR",
      dir: "",
      color: "#f59e0b",
      mate: "",
      rules: [],
      devices: ["X1", "X2"],
    },
  ];
  data.lExtent = [-100, -20, 100, 120];
  data.pExtent = [-2500, -200, 2500, 7000];
  data.cellL = [-80, 0, 80, 100];
  data.cellP = [-2000, 0, 2000, 6600];
  data.lPolys = [[1, [[-70, 80, 70, 80, 70, 92, -70, 92]], 0, null, null]];
  data.lMerged = data.lPolys;
  data.pPolys = [
    [1, [[-2000, 5000, 2000, 5000, 2000, 5400, -2000, 5400]], 0, null, null],
  ];
  data.pMerged = data.pPolys;
  data.morph = [
    [1, -70, 80, 70, 92, -2000, 5000, 2000, 5400, 0, null, null, 10000],
  ];
  data.interface = {
    targetLabel: "//blocks/buf:buf",
    pdk: "sky130A",
    topCell: "buf",
    checked: true,
    passed: true,
    unchecked: false,
    declarationOnly: false,
    hasGeometry: true,
    isPrivateSubcell: false,
    occurrencePath: "",
    outline: [-2000, 0, 2000, 6600],
    abuttingEdges: [],
    landmarks: [],
    portGroups: [],
    ports: [
      {
        name: "vdd",
        group: "",
        canLeaveOpen: false,
        canLeaveOpenDetail: "",
        singleUnnamedPin: false,
        selectionKey: {
          occurrencePath: "",
          resourceKind: "port",
          publicKey: "vdd",
        },
        pins: [
          {
            key: "left",
            displayName: "vdd.left",
            layer: "m1",
            optionalPin: false,
            accessRole: "required_access",
            straightOrientation: "horizontal",
            selectionKey: {
              occurrencePath: "",
              resourceKind: "pin",
              publicKey: "vdd:left",
            },
            loops: [
              [
                [-2000, 6120],
                [0, 6120],
                [0, 6440],
                [-2000, 6440],
              ],
            ],
            hitRects: [[-2000, 6120, 0, 6440]],
            bounds: [-2000, 6120, 0, 6440],
            anchor: [-1000, 6280],
            designated: null,
            incidentalEdgeSides: [],
            origins: [
              {
                instance: "X1",
                port: "vdd",
                pinKey: "",
                selectionKey: {
                  occurrencePath: "X1",
                  resourceKind: "pin",
                  publicKey: "vdd",
                },
              },
            ],
            attachments: [],
            status: "passed",
            inspector: {
              rule: "pin",
              source: "",
              owner: "buf",
              units: "nm",
              status: "passed",
              detail: "",
            },
          },
          {
            key: "right",
            displayName: "vdd.right",
            layer: "m1",
            optionalPin: false,
            accessRole: "required_access",
            straightOrientation: "horizontal",
            selectionKey: {
              occurrencePath: "",
              resourceKind: "pin",
              publicKey: "vdd:right",
            },
            loops: [
              [
                [0, 6120],
                [2000, 6120],
                [2000, 6440],
                [0, 6440],
              ],
            ],
            hitRects: [[0, 6120, 2000, 6440]],
            bounds: [0, 6120, 2000, 6440],
            anchor: [1000, 6280],
            designated: null,
            incidentalEdgeSides: [],
            origins: [
              {
                instance: "X2",
                port: "vdd",
                pinKey: "",
                selectionKey: {
                  occurrencePath: "X2",
                  resourceKind: "pin",
                  publicKey: "vdd",
                },
              },
            ],
            attachments: [],
            status: "passed",
            inspector: {
              rule: "pin",
              source: "",
              owner: "buf",
              units: "nm",
              status: "passed",
              detail: "",
            },
          },
          {
            key: "bus",
            displayName: "vdd.bus",
            layer: "m4",
            optionalPin: true,
            accessRole: "extra_access",
            straightOrientation: "horizontal",
            selectionKey: {
              occurrencePath: "",
              resourceKind: "pin",
              publicKey: "vdd:bus",
            },
            loops: [
              [
                [-2000, 5000],
                [2000, 5000],
                [2000, 5400],
                [-2000, 5400],
              ],
            ],
            hitRects: [[-2000, 5000, 2000, 5400]],
            bounds: [-2000, 5000, 2000, 5400],
            anchor: [0, 5200],
            designated: null,
            incidentalEdgeSides: [],
            origins: [],
            attachments: [],
            status: "passed",
            inspector: {
              rule: "optional_pin",
              source: "",
              owner: "buf",
              units: "nm",
              status: "passed",
              detail: "",
            },
          },
        ],
        sideCoverage: [],
        policyRows: [],
        unfedInternalBranches: [],
        status: "passed",
        inspector: {
          rule: "port",
          source: "",
          owner: "buf",
          units: "",
          status: "passed",
          detail: "",
        },
      },
    ],
    guarantees: [],
    reportSummary: "",
    diagnostics: [],
    internalChecks: [],
  };
  data.childBoundaries = [
    {
      instance: "X1",
      row: "stages",
      targetLabel: "//blocks/inv:inv",
      topCell: "inv",
      x: -2000,
      y: 0,
      rotation: 0,
      mirror: false,
      lOutline: [-70, 10, -5, 65],
      pOutline: [-2000, 0, 0, 6600],
      selectionKey: {
        occurrencePath: "X1",
        resourceKind: "instance",
        publicKey: "X1",
      },
      abuttingEdges: [],
      landmarks: [],
      portGroups: [],
      ports: [
        {
          childPort: "vdd",
          parentNet: "vdd",
          parentNetIndex: 0,
          group: "",
          canLeaveOpen: false,
          singleUnnamedPin: true,
          selectionKey: {
            occurrencePath: "X1",
            resourceKind: "port",
            publicKey: "vdd",
          },
          obligationStatus: "covered_by_public_requirement",
          pins: [
            {
              key: "",
              displayName: "vdd",
              layer: "m1",
              optionalPin: false,
              accessRole: "required_access",
              straightOrientation: "horizontal",
              selectionKey: {
                occurrencePath: "X1",
                resourceKind: "pin",
                publicKey: "vdd",
              },
              pLoops: [
                [
                  [-2000, 6120],
                  [0, 6120],
                  [0, 6440],
                  [-2000, 6440],
                ],
              ],
              pHitRects: [[-2000, 6120, 0, 6440]],
              pBounds: [-2000, 6120, 0, 6440],
              pAnchor: [-1000, 6280],
              lBox: [-65, 45, -10, 58],
              lAnchor: [-37.5, 51.5],
              designated: null,
              incidentalEdgeSides: [],
              origins: [],
              attachments: [],
              unoccupiedMetalPresent: false,
              labelText: "vdd",
              labelPlacement: "inline",
              labelL: [-37.5, 51.5],
              leaderL: null,
              status: "passed",
              inspector: {
                rule: "pin",
                source: "",
                owner: "X1",
                units: "nm",
                status: "passed",
                detail: "",
              },
            },
          ],
          policyRows: [],
          inspector: {
            rule: "port",
            source: "",
            owner: "X1",
            units: "",
            status: "passed",
            detail: "",
          },
        },
      ],
      continuedRoutes: [],
      detailIndicators: [],
      hasWarning: false,
      inspector: {
        rule: "child_boundary",
        source: "",
        owner: "X1",
        units: "",
        status: "passed",
        detail: "",
      },
    },
    {
      instance: "X2",
      row: "stages",
      targetLabel: "//blocks/inv:inv",
      topCell: "inv",
      x: 0,
      y: 0,
      rotation: 0,
      mirror: false,
      lOutline: [5, 10, 70, 65],
      pOutline: [0, 0, 2000, 6600],
      selectionKey: {
        occurrencePath: "X2",
        resourceKind: "instance",
        publicKey: "X2",
      },
      abuttingEdges: [],
      landmarks: [],
      portGroups: [],
      ports: [
        {
          childPort: "vdd",
          parentNet: "vdd",
          parentNetIndex: 0,
          group: "",
          canLeaveOpen: false,
          singleUnnamedPin: true,
          selectionKey: {
            occurrencePath: "X2",
            resourceKind: "port",
            publicKey: "vdd",
          },
          obligationStatus: "covered_by_public_requirement",
          pins: [
            {
              key: "",
              displayName: "vdd",
              layer: "m1",
              optionalPin: false,
              accessRole: "required_access",
              straightOrientation: "horizontal",
              selectionKey: {
                occurrencePath: "X2",
                resourceKind: "pin",
                publicKey: "vdd",
              },
              pLoops: [
                [
                  [0, 6120],
                  [2000, 6120],
                  [2000, 6440],
                  [0, 6440],
                ],
              ],
              pHitRects: [[0, 6120, 2000, 6440]],
              pBounds: [0, 6120, 2000, 6440],
              pAnchor: [1000, 6280],
              lBox: [10, 45, 65, 58],
              lAnchor: [37.5, 51.5],
              designated: null,
              incidentalEdgeSides: [],
              origins: [],
              attachments: [],
              unoccupiedMetalPresent: false,
              labelText: "vdd",
              labelPlacement: "inline",
              labelL: [37.5, 51.5],
              leaderL: null,
              status: "passed",
              inspector: {
                rule: "pin",
                source: "",
                owner: "X2",
                units: "nm",
                status: "passed",
                detail: "",
              },
            },
          ],
          policyRows: [],
          inspector: {
            rule: "port",
            source: "",
            owner: "X2",
            units: "",
            status: "passed",
            detail: "",
          },
        },
      ],
      continuedRoutes: [],
      detailIndicators: [],
      hasWarning: false,
      inspector: {
        rule: "child_boundary",
        source: "",
        owner: "X2",
        units: "",
        status: "passed",
        detail: "",
      },
    },
  ];

  const { window, root } = await mountFixture(800, 500, data, { shadow: true });
  const api = root._layoutView;
  const view = api.view;
  assert.equal(view.mode, "logical");

  const captureGoldStrokeRects = (selKey) => {
    const rects = [];
    const ctx = view.context;
    const origStrokeRect = ctx.strokeRect.bind(ctx);
    ctx.strokeRect = (x, y, w, h) => {
      if (ctx.strokeStyle === "#facc15") {
        rects.push([
          Math.round(x),
          Math.round(y),
          Math.round(w),
          Math.round(h),
        ]);
      }
      return origStrokeRect(x, y, w, h);
    };
    api.select({
      occurrencePath: "",
      resourceKind: "pin",
      publicKey: selKey,
    });
    ctx.strokeRect = origStrokeRect;
    const pixels = Uint8Array.from(
      view.context.getImageData(0, 0, view.canvas.width, view.canvas.height)
        .data,
    );
    return { rects, pixels };
  };

  const pixelsEqual = (a, b) =>
    a.length === b.length && a.every((v, i) => v === b[i]);

  const left = captureGoldStrokeRects("vdd:left");
  const right = captureGoldStrokeRects("vdd:right");
  const bus = captureGoldStrokeRects("vdd:bus");

  assert.equal(
    pixelsEqual(left.pixels, right.pixels),
    false,
    "Logical canvas for vdd:left and vdd:right must differ",
  );
  assert.equal(
    pixelsEqual(left.pixels, bus.pixels),
    false,
    "Logical canvas for vdd:left and vdd:bus must differ",
  );
  assert.equal(
    pixelsEqual(right.pixels, bus.pixels),
    false,
    "Logical canvas for vdd:right and vdd:bus must differ",
  );
  assert.ok(left.rects.length > 0, "vdd:left strokes X1.vdd in gold");
  assert.ok(right.rects.length > 0, "vdd:right strokes X2.vdd in gold");
  assert.ok(bus.rects.length > 0, "vdd:bus strokes M4 bus in gold");
  assert.notDeepEqual(left.rects, right.rects);
  assert.notDeepEqual(left.rects, bus.rects);
  assert.notDeepEqual(right.rects, bus.rects);

  window.close();
});

test("Direct vertical and horizontal mating seams render and hit-test in Proportional and Interface modes", async () => {
  const vSeam = [0, 6120, 0, 6440];
  const hSeam = [200, 4000, 800, 4000];
  const data = sampleSceneData();
  data.hasInterface = true;
  data.initialMode = "prop";
  data.layers = [
    [68, 20, "m1", "#3b82f6", "#7cb2ff", 1, null, 1, "", 0, 0, null, [0], 0],
  ];
  data.layerIndices = { m1: [0] };
  data.nets = [
    {
      name: "vdd",
      role: "PWR",
      dir: "",
      color: "#fff",
      mate: "",
      rules: [],
      devices: [],
    },
  ];
  data.pExtent = [-1400, 3400, 1400, 6900];
  data.cellP = [-1200, 3600, 1200, 6600];
  data.lPolys = [];
  data.lMerged = [];
  data.pPolys = [];
  data.pMerged = [];
  data.morph = [];
  data.interface = {
    targetLabel: "//blocks/buf_adj:buf_adj",
    pdk: "sky130A",
    topCell: "buf_adj",
    checked: true,
    passed: true,
    unchecked: false,
    declarationOnly: false,
    hasGeometry: true,
    isPrivateSubcell: false,
    occurrencePath: "",
    outline: [-1200, 3600, 1200, 6600],
    abuttingEdges: [],
    landmarks: [],
    portGroups: [],
    ports: [
      {
        name: "vdd",
        group: "",
        canLeaveOpen: false,
        canLeaveOpenDetail: "",
        singleUnnamedPin: false,
        selectionKey: {
          occurrencePath: "",
          resourceKind: "port",
          publicKey: "vdd",
        },
        pins: [
          {
            key: "left",
            displayName: "vdd.left",
            layer: "m1",
            optionalPin: false,
            accessRole: "required_access",
            straightOrientation: "horizontal",
            selectionKey: {
              occurrencePath: "",
              resourceKind: "pin",
              publicKey: "vdd:left",
            },
            loops: [
              [
                [-1200, 6120],
                [0, 6120],
                [0, 6440],
                [-1200, 6440],
              ],
            ],
            hitRects: [[-1200, 6120, 0, 6440]],
            bounds: [-1200, 6120, 0, 6440],
            anchor: [-600, 6280],
            designated: null,
            incidentalEdgeSides: [],
            origins: [],
            attachments: [
              {
                instance: "X1",
                port: "vdd",
                pinKey: "",
                layer: "m1",
                rect: vSeam,
                cutCount: 0,
                parentNet: "vdd",
                padRects: [],
                cutRects: [],
              },
            ],
            status: "passed",
            inspector: {
              rule: "pin",
              source: "",
              owner: "buf_adj",
              units: "nm",
              status: "passed",
              detail: "",
            },
          },
          {
            key: "bot",
            displayName: "vdd.bot",
            layer: "m1",
            optionalPin: false,
            accessRole: "required_access",
            straightOrientation: "vertical",
            selectionKey: {
              occurrencePath: "",
              resourceKind: "pin",
              publicKey: "vdd:bot",
            },
            loops: [
              [
                [200, 4000],
                [800, 4000],
                [800, 4400],
                [200, 4400],
              ],
            ],
            hitRects: [[200, 4000, 800, 4400]],
            bounds: [200, 4000, 800, 4400],
            anchor: [500, 4200],
            designated: null,
            incidentalEdgeSides: [],
            origins: [],
            attachments: [
              {
                instance: "X2",
                port: "vdd",
                pinKey: "",
                layer: "m1",
                rect: hSeam,
                cutCount: 0,
                parentNet: "vdd",
                padRects: [],
                cutRects: [],
              },
            ],
            status: "passed",
            inspector: {
              rule: "pin",
              source: "",
              owner: "buf_adj",
              units: "nm",
              status: "passed",
              detail: "",
            },
          },
        ],
        sideCoverage: [],
        policyRows: [],
        unfedInternalBranches: [],
        status: "passed",
        inspector: {
          rule: "port",
          source: "",
          owner: "buf_adj",
          units: "",
          status: "passed",
          detail: "",
        },
      },
    ],
    guarantees: [],
    reportSummary: "",
    diagnostics: [],
    internalChecks: [],
  };
  data.childBoundaries = [
    {
      instance: "X1",
      row: "stages",
      targetLabel: "//blocks/inv:inv",
      topCell: "inv",
      x: -1200,
      y: 3600,
      rotation: 0,
      mirror: false,
      lOutline: [-50, 0, 0, 50],
      pOutline: [-1200, 3600, 0, 6600],
      selectionKey: {
        occurrencePath: "X1",
        resourceKind: "instance",
        publicKey: "X1",
      },
      abuttingEdges: [],
      landmarks: [],
      portGroups: [],
      ports: [
        {
          childPort: "vdd",
          parentNet: "vdd",
          parentNetIndex: 0,
          group: "",
          canLeaveOpen: false,
          singleUnnamedPin: false,
          selectionKey: {
            occurrencePath: "X1",
            resourceKind: "port",
            publicKey: "vdd",
          },
          obligationStatus: "satisfied_locally",
          pins: [
            {
              key: "vert",
              displayName: "vdd.vert",
              layer: "m1",
              optionalPin: false,
              accessRole: "required_access",
              straightOrientation: "horizontal",
              selectionKey: {
                occurrencePath: "X1",
                resourceKind: "pin",
                publicKey: "vdd:vert",
              },
              pLoops: [
                [
                  [-1200, 6120],
                  [0, 6120],
                  [0, 6440],
                  [-1200, 6440],
                ],
              ],
              pHitRects: [[-1200, 6120, 0, 6440]],
              pBounds: [-1200, 6120, 0, 6440],
              pAnchor: [-600, 6280],
              lBox: [-40, 30, -5, 42],
              lAnchor: [-22.5, 36],
              designated: null,
              incidentalEdgeSides: [],
              origins: [],
              attachments: [
                {
                  kind: "wire_touch",
                  layer: "m1",
                  parentNet: "vdd",
                  pRect: vSeam,
                  lPoint: [-5, 36],
                  cutCount: 0,
                  padRects: [],
                  cutRects: [],
                },
              ],
              unoccupiedMetalPresent: false,
              labelText: "vdd.vert",
              labelPlacement: "inline",
              labelL: [-22.5, 36],
              leaderL: null,
              status: "passed",
              inspector: {
                rule: "pin",
                source: "",
                owner: "X1",
                units: "nm",
                status: "passed",
                detail: "",
              },
            },
            {
              key: "horiz",
              displayName: "vdd.horiz",
              layer: "m1",
              optionalPin: false,
              accessRole: "required_access",
              straightOrientation: "vertical",
              selectionKey: {
                occurrencePath: "X1",
                resourceKind: "pin",
                publicKey: "vdd:horiz",
              },
              pLoops: [
                [
                  [200, 4000],
                  [800, 4000],
                  [800, 4400],
                  [200, 4400],
                ],
              ],
              pHitRects: [[200, 4000, 800, 4400]],
              pBounds: [200, 4000, 800, 4400],
              pAnchor: [500, 4200],
              lBox: [10, 10, 40, 22],
              lAnchor: [25, 16],
              designated: null,
              incidentalEdgeSides: [],
              origins: [],
              attachments: [
                {
                  kind: "wire_touch",
                  layer: "m1",
                  parentNet: "vdd",
                  pRect: hSeam,
                  lPoint: [25, 10],
                  cutCount: 0,
                  padRects: [],
                  cutRects: [],
                },
              ],
              unoccupiedMetalPresent: false,
              labelText: "vdd.horiz",
              labelPlacement: "inline",
              labelL: [25, 16],
              leaderL: null,
              status: "passed",
              inspector: {
                rule: "pin",
                source: "",
                owner: "X1",
                units: "nm",
                status: "passed",
                detail: "",
              },
            },
          ],
          policyRows: [],
          inspector: {
            rule: "port",
            source: "",
            owner: "X1",
            units: "",
            status: "passed",
            detail: "",
          },
        },
      ],
      continuedRoutes: [],
      detailIndicators: [],
      hasWarning: false,
      inspector: {
        rule: "child_boundary",
        source: "",
        owner: "X1",
        units: "",
        status: "passed",
        detail: "",
      },
    },
  ];

  const { window, root } = await mountFixture(900, 600, data, { shadow: true });
  const api = root._layoutView;
  const view = api.view;

  // Proportional unselected: both vertical and horizontal seams populate
  // attachment boxes and register hit targets.
  assert.equal(view.mode, "prop");
  assert.equal(
    view.childAttachmentBoxes.filter((b) => b.pinKey === "vert").length,
    1,
    "vertical mating seam draws in Proportional mode",
  );
  assert.equal(
    view.childAttachmentBoxes.filter((b) => b.pinKey === "horiz").length,
    1,
    "horizontal mating seam draws in Proportional mode",
  );
  assert.deepEqual(
    plainObj(api.hitTest(...worldToCanvasPx(view, 0, 6280))?.sel),
    { occurrencePath: "X1", resourceKind: "pin", publicKey: "vdd:vert" },
  );
  assert.deepEqual(
    plainObj(api.hitTest(...worldToCanvasPx(view, 500, 4000))?.sel),
    { occurrencePath: "X1", resourceKind: "pin", publicKey: "vdd:horiz" },
  );

  // Proportional selected: vertical seam strokes in gold.
  let goldStrokes = 0;
  const ctx = view.context;
  const origStroke = ctx.stroke.bind(ctx);
  ctx.stroke = (...args) => {
    if (ctx.strokeStyle === "#facc15") goldStrokes += 1;
    return origStroke(...args);
  };
  api.select({
    occurrencePath: "X1",
    resourceKind: "pin",
    publicKey: "vdd:vert",
  });
  ctx.stroke = origStroke;
  assert.ok(goldStrokes > 0, "selected vertical seam strokes in gold");

  // Interface mode draws the block's own pins without the seams, which are
  // the block's wiring onto its children; the pins hit-test at their edges.
  api.select(null);
  let whiteSeamStrokes = 0;
  ctx.stroke = (...args) => {
    if (ctx.strokeStyle === "#f8fafc") whiteSeamStrokes += 1;
    return origStroke(...args);
  };
  api.setMode("interface", true);
  assert.equal(whiteSeamStrokes, 0, "no seam on the block's own interface");

  // A private subcell's cut is a placed boundary, and Interface draws its
  // parent's seams onto it.
  view.data.interface.isPrivateSubcell = true;
  api.pin(null);
  ctx.stroke = origStroke;
  assert.ok(
    whiteSeamStrokes >= 2,
    `expected vertical + horizontal white seam strokes on a private cut, got ${whiteSeamStrokes}`,
  );
  view.data.interface.isPrivateSubcell = false;
  api.pin(null);
  assert.deepEqual(
    plainObj(api.hitTest(...worldToCanvasPx(view, 0, 6280))?.sel),
    { occurrencePath: "", resourceKind: "pin", publicKey: "vdd:left" },
  );
  assert.deepEqual(
    plainObj(api.hitTest(...worldToCanvasPx(view, 500, 4000))?.sel),
    { occurrencePath: "", resourceKind: "pin", publicKey: "vdd:bot" },
  );

  window.close();
});

test("Hiding cut layers hides child attachment cuts, and hiding Mask layers hides selection overlays", async () => {
  const data = sampleInterfaceSceneData();
  data.initialMode = "prop";
  data.layers = [
    [70, 20, "m3", "#14b8a6", "#5eead4", 1, null, 1, "", 0, 0, null, [0], 0],
    [70, 44, "via3", "#06b6d4", "#67e8f9", 1, null, 1, "", 0, 0, null, [1], 1],
    [68, 20, "m1", "#3b82f6", "#7cb2ff", 1, null, 1, "", 0, 0, null, [2], 2],
  ];
  data.layerIndices = { m3: [0], via3: [1], m1: [2] };
  const cutA = [1040, 500, 1160, 620];
  const cutB = [1040, 680, 1160, 800];
  data.morph = [
    [1, -20, 40, -16, 44, ...cutA, 0, null, null, 200],
    [1, -20, 50, -16, 54, ...cutB, 0, null, null, 201],
  ];
  data.lPolys = [
    [0, [[-40, 20, 40, 20, 40, 60, -40, 60]], 0, null, null],
    [1, [[-20, 40, -16, 40, -16, 44, -20, 44]], 0, null, null],
    [2, [[-40, 0, 40, 0, 40, 15, -40, 15]], 0, null, null],
  ];
  data.lMerged = data.lPolys;
  data.pPolys = [
    [0, [[1000, 400, 1200, 400, 1200, 900, 1000, 900]], 0, null, null],
    [1, [[1040, 500, 1160, 500, 1160, 620, 1040, 620]], 0, null, null],
    [1, [[1040, 680, 1160, 680, 1160, 800, 1040, 800]], 0, null, null],
    [2, [[1000, 200, 1200, 200, 1200, 1000, 1000, 1000]], 0, null, null],
  ];
  data.pMerged = data.pPolys;
  data.childBoundaries = [
    {
      instance: "XL",
      row: "left_buf",
      targetLabel: "//blocks/buf:buf",
      topCell: "buf",
      x: 0,
      y: 0,
      rotation: 0,
      mirror: false,
      lOutline: [-50, 0, 50, 80],
      pOutline: [800, 200, 1600, 1200],
      selectionKey: {
        occurrencePath: "XL",
        resourceKind: "instance",
        publicKey: "XL",
      },
      abuttingEdges: [],
      landmarks: [],
      portGroups: [],
      ports: [
        {
          childPort: "vdd",
          parentNet: "busy",
          parentNetIndex: 0,
          group: "",
          canLeaveOpen: false,
          singleUnnamedPin: false,
          selectionKey: {
            occurrencePath: "XL",
            resourceKind: "port",
            publicKey: "vdd",
          },
          obligationStatus: "satisfied_locally",
          pins: [
            {
              key: "left",
              displayName: "vdd.left",
              layer: "m3",
              optionalPin: false,
              accessRole: "required_access",
              straightOrientation: "vertical",
              selectionKey: {
                occurrencePath: "XL",
                resourceKind: "pin",
                publicKey: "vdd:left",
              },
              pLoops: [
                [
                  [1000, 400],
                  [1200, 400],
                  [1200, 900],
                  [1000, 900],
                ],
              ],
              pHitRects: [[1000, 400, 1200, 900]],
              pBounds: [1000, 400, 1200, 900],
              pAnchor: [1100, 650],
              lBox: [-30, 30, -10, 60],
              lAnchor: [-20, 45],
              designated: null,
              incidentalEdgeSides: [],
              origins: [],
              attachments: [
                {
                  kind: "via",
                  layer: "m3",
                  parentNet: "busy",
                  pRect: [1020, 460, 1180, 840],
                  lPoint: [-20, 45],
                  cutCount: 2,
                  padRects: [[1020, 460, 1180, 840]],
                  cutRects: [cutA, cutB],
                },
              ],
              unoccupiedMetalPresent: false,
              labelText: "vdd.left",
              labelPlacement: "inline",
              labelL: [-20, 45],
              leaderL: null,
              status: "passed",
              inspector: {
                rule: "pin",
                source: "",
                owner: "XL",
                units: "nm",
                status: "passed",
                detail: "",
              },
            },
          ],
          policyRows: [],
          inspector: {
            rule: "port",
            source: "",
            owner: "XL",
            units: "",
            status: "passed",
            detail: "",
          },
        },
      ],
      continuedRoutes: [],
      detailIndicators: [],
      hasWarning: false,
      inspector: {
        rule: "child_boundary",
        source: "",
        owner: "XL",
        units: "",
        status: "passed",
        detail: "",
      },
    },
  ];
  data.maskKeyLayers = { "70/20": [0], "70/44": [1], "68/20": [2] };
  data.maskPolys = [
    [0, [[1000, 400, 1200, 400, 1200, 900, 1000, 900]], 0, null, null, "70/20"],
  ];
  data.mask = {
    style: "klayout",
    unit: 1e-3,
    extent: [0, 0, 4000, 2000],
    layers: [
      [
        70,
        20,
        "met3.drawing",
        "#14b8a6",
        "#5eead4",
        1,
        null,
        1,
        "",
        0,
        0,
        null,
        [0],
        0,
      ],
      [
        70,
        44,
        "via3.drawing",
        "#06b6d4",
        "#67e8f9",
        1,
        null,
        1,
        "",
        0,
        0,
        null,
        [1],
        1,
      ],
      [
        68,
        20,
        "met1.drawing",
        "#3b82f6",
        "#7cb2ff",
        1,
        null,
        1,
        "",
        0,
        0,
        null,
        [2],
        2,
      ],
    ],
    stipples: [],
    groups: [],
    tops: [0],
    structures: [
      [
        "top",
        [0, 0, 4000, 2000, 0],
        [0, 1, 2],
        0,
        [
          [0, [1000, 400, 200, 500], [], []],
          [1, [1040, 500, 120, 120, 1040, 680, 120, 120], [], []],
          [2, [1000, 200, 200, 800], [], []],
        ],
        [],
        [],
      ],
    ],
  };

  const { window, root } = await mountFixture(900, 600, data, { shadow: true });
  const sr = root.shadowRoot;
  const api = root._layoutView;
  const view = api.view;
  const ctx = view.context;

  const countYellowCutFills = (fn) => {
    let cuts = 0;
    const origFillRect = ctx.fillRect.bind(ctx);
    const origArc = ctx.arc.bind(ctx);
    ctx.fillRect = (...args) => {
      if (ctx.fillStyle === "#facc15") cuts += 1;
      return origFillRect(...args);
    };
    ctx.arc = (...args) => {
      if (ctx.fillStyle === "#facc15") cuts += 1;
      return origArc(...args);
    };
    fn();
    ctx.fillRect = origFillRect;
    ctx.arc = origArc;
    return cuts;
  };

  // 1. With `via3` visible, Proportional draws both yellow cuts on XL.vdd:left
  //    and Logical draws 1 yellow cut dot.
  api.setMode("logical", true);
  const cutsVisibleProp = countYellowCutFills(() => {
    api.setMode("prop", true);
  });
  assert.equal(cutsVisibleProp, 2, "expected 2 yellow via3 cuts when visible");
  const cutsVisibleLogical = countYellowCutFills(() => {
    api.setMode("logical", true);
  });
  assert.equal(
    cutsVisibleLogical,
    1,
    "expected 1 yellow via3 cut dot in Logical mode when visible",
  );
  api.setMode("prop", true);

  // 2. Hide `via3` via Layers tab: ZERO yellow cuts draw in Proportional or Logical!
  const via3Checkbox = sr.querySelector('input[data-layer-index="1"]');
  assert.ok(via3Checkbox, "via3 layer checkbox present");
  via3Checkbox.checked = false;
  via3Checkbox.dispatchEvent(new window.Event("change", { bubbles: true }));
  await tick(window);
  assert.equal(view.data.layers[1].visible, false);

  api.setMode("logical", true);
  const cutsHiddenProp = countYellowCutFills(() => {
    api.setMode("prop", true);
  });
  assert.equal(
    cutsHiddenProp,
    0,
    "hiding via3 must suppress all yellow via3 cuts in Proportional mode",
  );
  const cutsHiddenLogical = countYellowCutFills(() => {
    api.setMode("logical", true);
  });
  assert.equal(
    cutsHiddenLogical,
    0,
    "hiding via3 must suppress yellow via3 cut dot in Logical mode",
  );

  // 3. Switch to Mask mode and select `XL.vdd:left` (m3 pin + m3 attachment).
  api.setMode("mask", true);
  await tick(window);
  const countMaskGoldDraws = (fn) => {
    let gold = 0;
    const origStroke = ctx.stroke.bind(ctx);
    const origStrokeRect = ctx.strokeRect.bind(ctx);
    ctx.stroke = (...args) => {
      if (ctx.strokeStyle === "#facc15") gold += 1;
      return origStroke(...args);
    };
    ctx.strokeRect = (...args) => {
      if (ctx.strokeStyle === "#facc15") gold += 1;
      return origStrokeRect(...args);
    };
    fn();
    ctx.stroke = origStroke;
    ctx.strokeRect = origStrokeRect;
    return gold;
  };

  const maskGoldVisible = countMaskGoldDraws(() => {
    api.select({
      occurrencePath: "XL",
      resourceKind: "pin",
      publicKey: "vdd:left",
    });
  });
  assert.ok(
    maskGoldVisible > 0,
    "Mask mode outlines visible selected pin and attachment in gold",
  );

  // Hide `met3.drawing` in Mask mode (while `met1.drawing` stays visible):
  // selected m3 pin loops and attachment markers must disappear.
  view.data.mask.layers[0].visible = false;
  api.setMode("prop", true);
  const maskGoldM3Hidden = countMaskGoldDraws(() => {
    api.setMode("mask", true);
  });
  assert.equal(
    maskGoldM3Hidden,
    0,
    "hiding met3 in Mask mode must hide selected m3 pin loops and attachment markers",
  );

  // Hide ALL Mask layers: even a selected landmark + pin + attachment draws nothing in gold.
  for (const ml of view.data.mask.layers) ml.visible = false;
  const maskGoldAllHidden = countMaskGoldDraws(() => {
    api.select({
      occurrencePath: "",
      resourceKind: "landmark",
      publicKey: "signal",
    });
    api.select({
      occurrencePath: "",
      resourceKind: "pin",
      publicKey: "busy:u_arm",
    });
  });
  assert.equal(
    maskGoldAllHidden,
    0,
    "hiding every Mask layer must suppress all selection pin, attachment, and landmark overlays",
  );

  window.close();
});

// A block with a physical interface and two placed children, for the mode
// switches, the hover and the sidebar: `vdd.left` and `vdd.right` on m1 mate
// at a seam on the cell's centre line, `a` on m2 crosses `vdd.left`, and each
// child offers one labelled pin with an attachment.
function interfaceBlockSceneData() {
  const data = sampleSceneData();
  data.hasInterface = true;
  data.layerIndices = { diff: [0], m1: [1], m2: [2] };
  const sel = (occurrencePath, resourceKind, publicKey) => ({
    occurrencePath,
    resourceKind,
    publicKey,
  });
  const inspector = (rule, status = "passed") => ({
    rule,
    source: "",
    owner: "ota",
    units: "nm",
    status,
    detail: "",
  });
  const ring = ([x0, y0, x1, y1]) => [
    [x0, y0],
    [x1, y0],
    [x1, y1],
    [x0, y1],
  ];
  const seam = [0, 2400, 0, 2800];
  const rootPin = (port, key, layer, rect, attachments = []) => ({
    key,
    displayName: key ? `${port}.${key}` : port,
    layer,
    optionalPin: false,
    accessRole: "required_access",
    straightOrientation: "horizontal",
    selectionKey: sel("", "pin", key ? `${port}:${key}` : port),
    loops: [ring(rect)],
    hitRects: [rect],
    bounds: rect,
    anchor: [(rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2],
    designated: null,
    incidentalEdgeSides: [],
    origins: [],
    attachments,
    status: "passed",
    inspector: inspector("pin"),
  });
  const seamAttachment = (instance) => ({
    instance,
    port: "vdd",
    pinKey: "",
    layer: "m1",
    rect: seam,
    cutCount: 0,
    parentNet: "vdd",
    padRects: [],
    cutRects: [],
  });
  const rootPort = (name, pins) => ({
    name,
    group: "",
    canLeaveOpen: false,
    canLeaveOpenDetail: "",
    singleUnnamedPin: pins.length === 1,
    selectionKey: sel("", "port", name),
    pins,
    sideCoverage: [],
    policyRows: [
      {
        selectionKey: sel("", "requirement", `${name}:all_pins:0`),
        form: "all_pins",
        label: "all pins",
        pinKeys: pins.map((s) => s.key),
        status: "passed",
        openToParent: false,
        attachments: [],
        counterexample: null,
        inspector: inspector("connect"),
      },
    ],
    unfedInternalBranches: [],
    status: "passed",
    inspector: inspector("port"),
  });
  data.interface = {
    targetLabel: "//blocks/ota:ota",
    pdk: "demo",
    topCell: "ota",
    checked: true,
    passed: true,
    unchecked: false,
    declarationOnly: false,
    hasGeometry: true,
    isPrivateSubcell: false,
    occurrencePath: "",
    outline: [-3000, 0, 3000, 3000],
    abuttingEdges: [],
    landmarks: [
      {
        name: "mid",
        axis: "horizontal",
        coordinateQuarterNm: 6000,
        coordinateNm: 1500,
        line: [-3000, 1500, 3000, 1500],
        selectionKey: sel("", "landmark", "mid"),
        publishedPosition: null,
        sharedSources: [],
        inspector: inspector("landmark"),
      },
    ],
    portGroups: [],
    ports: [
      rootPort("vdd", [
        rootPin(
          "vdd",
          "left",
          "m1",
          [-3000, 2400, 0, 2800],
          [seamAttachment("X1")],
        ),
        rootPin(
          "vdd",
          "right",
          "m1",
          [0, 2400, 3000, 2800],
          [seamAttachment("X2")],
        ),
      ]),
      rootPort("a", [rootPin("a", "", "m2", [-2000, 0, -1700, 3000])]),
    ],
    guarantees: [],
    reportSummary: "checked physical interface passed",
    diagnostics: [],
    internalChecks: [],
  };
  const child = (instance, lOutline, pOutline, port, lBox, pBounds) => ({
    instance,
    row: "stages",
    targetLabel: "//blocks/inv:inv",
    topCell: "inv",
    x: pOutline[0],
    y: pOutline[1],
    rotation: 0,
    mirror: false,
    lOutline,
    pOutline,
    selectionKey: sel(instance, "instance", instance),
    abuttingEdges: [],
    landmarks: [],
    portGroups: [],
    ports: [
      {
        childPort: port,
        parentNet: "x",
        parentNetIndex: 0,
        group: "",
        canLeaveOpen: false,
        singleUnnamedPin: true,
        selectionKey: sel(instance, "port", port),
        obligationStatus: "satisfied_locally",
        pins: [
          {
            key: "",
            displayName: port,
            layer: "m1",
            optionalPin: false,
            accessRole: "required_access",
            straightOrientation: "vertical",
            selectionKey: sel(instance, "pin", port),
            pLoops: [ring(pBounds)],
            pHitRects: [pBounds],
            pBounds,
            pAnchor: [(pBounds[0] + pBounds[2]) / 2, 1500],
            lBox,
            lAnchor: [(lBox[0] + lBox[2]) / 2, 50],
            designated: null,
            incidentalEdgeSides: [],
            origins: [],
            attachments: [
              {
                kind: "via",
                layer: "m1",
                parentNet: "x",
                pRect: [pBounds[0], 1900, pBounds[2], 2100],
                lPoint: [(lBox[0] + lBox[2]) / 2, 70],
                cutCount: 1,
                padRects: [[pBounds[0], 1900, pBounds[2], 2100]],
                cutRects: [],
              },
            ],
            unoccupiedMetalPresent: true,
            labelText: `${port} (x)`,
            labelPlacement: "inline",
            leaderL: null,
            status: "satisfied_locally",
            inspector: inspector("pin", "satisfied_locally"),
          },
        ],
        policyRows: [],
        inspector: inspector("child_port", "satisfied_locally"),
      },
    ],
    continuedRoutes: [],
    detailIndicators: [],
    hasWarning: false,
    inspector: inspector("child_boundary", "satisfied_locally"),
  });
  data.childBoundaries = [
    child(
      "X1",
      [-95, 5, -5, 95],
      [-2900, 100, -100, 2900],
      "y",
      [-40, 10, -34, 90],
      [-900, 200, -700, 2800],
    ),
    child(
      "X2",
      [5, 5, 95, 95],
      [100, 100, 2900, 2900],
      "a",
      [34, 10, 40, 90],
      [700, 200, 900, 2800],
    ),
  ];
  // The children are devices of the block too, as its Devices tab lists them.
  for (const name of ["X1", "X2"]) {
    data.devices.push({
      name,
      kind: "CELL",
      summary: "inv",
      row: "stages",
      nets: ["x"],
      mate: "",
      matched: false,
      lBox: [-95, 5, 95, 95],
      pBox: [-2900, 100, 2900, 2900],
      detail: `Placed child ${name}.`,
    });
  }
  return data;
}

function cameraOf(view) {
  return { scale: view.scale, x: view.x, y: view.y, fitted: view.fitted };
}

function canvasBytes(view) {
  return Buffer.from(
    view.context.getImageData(0, 0, view.canvas.width, view.canvas.height).data,
  );
}

// The kinds of the pictures that a running transition dissolves over the
// scene, in the order they are drawn: none where no transition runs.
function overlayKinds(view) {
  return view.morphOverlay
    ? Array.from(view.morphOverlay.pictures, (pic) => pic.kind)
    : [];
}

// Animation frames run by hand at given times, for stepping through a morph.
function manualFrames(window) {
  const queue = [];
  window.requestAnimationFrame = (cb) => {
    queue.push(cb);
    return queue.length;
  };
  return {
    queue,
    step(ms) {
      const cb = queue.shift();
      if (cb) cb(ms);
      return Boolean(cb);
    },
    finish() {
      for (let ms = 1000; queue.length > 0 && ms < 100000; ms += 1000) {
        queue.shift()(ms);
      }
    },
  };
}

test("Interface, Proportional and Mask share one camera: a switch among them keeps the scale and the position, fitted or zoomed", async () => {
  const { window, root } = await mountFixture(
    1000,
    600,
    interfaceBlockSceneData(),
  );
  const api = root._layoutView;
  const view = api.view;

  api.setMode("prop", true);
  const fit = cameraOf(view);
  const order = [
    "interface",
    "mask",
    "interface",
    "prop",
    "mask",
    "prop",
    "interface",
  ];
  for (const mode of order) {
    // Without a flag for it: among these three no morph is run.
    api.setMode(mode, false);
    assert.equal(view.mode, mode);
    assert.equal(view.animating, false, `no morph into ${mode}`);
    assert.deepEqual(cameraOf(view), fit, `fitted camera kept into ${mode}`);
  }

  // Zoomed and panned in Interface: every mode shows the same place.
  api.zoom(3, 420, 180);
  api.translate(-37, 21);
  const zoomed = cameraOf(view);
  assert.equal(zoomed.fitted, false);
  assert.ok(zoomed.scale > fit.scale * 2.9);
  for (const mode of ["prop", "interface", "mask", "interface", "prop"]) {
    api.setMode(mode, false);
    assert.deepEqual(cameraOf(view), zoomed, `zoomed camera kept into ${mode}`);
  }
  window.close();
});

test("Logical <-> Proportional morphs placed children in place: no pin outgrows its ends, each label of the focus travels from where it starts to where it ends, and no label appears without a focus", async () => {
  const { window, root } = await mountFixture(
    1000,
    600,
    interfaceBlockSceneData(),
  );
  const api = root._layoutView;
  const view = api.view;
  const pinId = (inst, port) => `${inst}\0pin\0${port}`;
  const pinBox = (id) => {
    const boxes = view.hitTargets.filter(
      (ht) => ht.kind === "selection" && ht.id === id,
    );
    assert.equal(boxes.length, 1, "one hit target per child pin");
    const ht = boxes[0];
    if (ht.hitType !== "pin-loops") return [ht.x0, ht.y0, ht.x1, ht.y1];
    // The exact polygon of the physical end, in device pixels.
    const [x0, y0, x1, y1] = ht.hitRects[0];
    return [
      x0 * view.scale + view.x,
      view.y - y1 * view.scale,
      x1 * view.scale + view.x,
      view.y - y0 * view.scale,
    ];
  };
  const labels = () =>
    new Map(
      view.childLabelBoxes.map((b) => [
        `${b.instance}.${b.port}`,
        [(b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2],
      ]),
    );
  const sample = () => ({
    scale: view.scale,
    modeT: view.modeT,
    pins: [pinBox(pinId("X1", "y")), pinBox(pinId("X2", "a"))],
    labels: labels(),
  });

  // Without a focus neither end labels a pin, and no frame between them
  // does: no label comes and goes on the way.
  assert.equal(sample().labels.size, 0, "Logical at rest labels no pin");
  api.setMode("prop", true);
  assert.equal(sample().labels.size, 0, "Proportional at rest labels no pin");
  const frames = manualFrames(window);
  for (const target of ["logical", "prop"]) {
    api.setMode(target, false);
    assert.equal(view.animating, true);
    frames.step(0);
    for (const ms of [45, 135, 225, 315, 405, 440]) {
      frames.step(ms);
      assert.equal(
        view.childLabelBoxes.length,
        0,
        `no label at ${ms} ms toward ${target} without a focus`,
      );
    }
    frames.finish();
    assert.equal(view.animating, false);
    assert.equal(view.childLabelBoxes.length, 0);
  }

  // The net `x`, pinned, lights both children's pins: their labels are
  // drawn at both ends and in every frame between them.
  api.setMode("logical", true);
  api.pin({ kind: "net", index: 0 });
  const atLogical = sample();
  api.setMode("prop", true);
  const atProp = sample();
  assert.equal(atLogical.labels.size, 2);
  assert.equal(atProp.labels.size, 2);

  const between = (v, a, b, slack, what) =>
    assert.ok(
      v >= Math.min(a, b) - slack && v <= Math.max(a, b) + slack,
      `${what}: ${v} outside [${Math.min(a, b)}, ${Math.max(a, b)}]`,
    );
  const times = [45, 90, 135, 180, 225, 270, 315, 360, 405, 440];
  for (const [target, from, to] of [
    ["logical", atProp, atLogical],
    ["prop", atLogical, atProp],
  ]) {
    api.setMode(target, false);
    assert.equal(view.animating, true);
    frames.step(0);
    let prevLabels = from.labels;
    let sawMid = false;
    for (const ms of times) {
      frames.step(ms);
      const now = sample();
      if (now.modeT > 0.2 && now.modeT < 0.9) sawMid = true;
      between(now.scale, from.scale, to.scale, 1e-9, `scale at ${ms} ms`);
      // No pin grows beyond the larger of its two ends, on either axis, nor
      // leaves the span between them.
      now.pins.forEach((box, i) => {
        for (let k = 0; k < 4; k++) {
          between(
            box[k],
            from.pins[i][k],
            to.pins[i][k],
            3,
            `pin ${i} edge ${k} at ${ms} ms toward ${target}`,
          );
        }
      });
      // Each label lies between its start and its end, and moves toward its
      // end from frame to frame: it never gathers toward a point and returns.
      assert.equal(now.labels.size, 2, `both labels drawn at ${ms} ms`);
      for (const [key, [x, y]] of now.labels) {
        const [fx, fy] = from.labels.get(key);
        const [tx, ty] = to.labels.get(key);
        between(x, fx, tx, 1, `label ${key} x at ${ms} ms toward ${target}`);
        between(y, fy, ty, 1, `label ${key} y at ${ms} ms toward ${target}`);
        const [px, py] = prevLabels.get(key);
        assert.ok(
          Math.abs(tx - x) <= Math.abs(tx - px) + 0.5 &&
            Math.abs(ty - y) <= Math.abs(ty - py) + 0.5,
          `label ${key} nears its end at ${ms} ms toward ${target}`,
        );
      }
      prevLabels = now.labels;
    }
    assert.ok(sawMid, "a frame deep between the two ends was sampled");
    frames.finish();
    assert.equal(view.animating, false);
    const end = sample();
    for (const [key, [x, y]] of end.labels) {
      const [tx, ty] = to.labels.get(key);
      assert.ok(
        Math.abs(x - tx) < 0.01 && Math.abs(y - ty) < 0.01,
        `label ${key} ends where the mode at rest places it`,
      );
      const [px, py] = prevLabels.get(key);
      assert.ok(
        Math.hypot(x - px, y - py) < 6,
        `label ${key} does not jump on the last frame toward ${target}`,
      );
    }
  }
  window.close();
});

test("Interface <-> Logical morphs through the routing scene, the Interface picture dissolving out of the first frames and into the last", async () => {
  const { window, root } = await mountFixture(
    1000,
    600,
    interfaceBlockSceneData(),
  );
  const api = root._layoutView;
  const view = api.view;

  api.setMode("logical", true);
  const logicalCam = cameraOf(view);
  const logicalPicture = canvasBytes(view);
  api.setMode("interface", true);
  const interfaceCam = cameraOf(view);
  const interfacePicture = canvasBytes(view);
  assert.notDeepEqual(interfacePicture, logicalPicture);

  const frames = manualFrames(window);

  // Interface -> Logical: the first frame is the Interface picture still.
  api.setMode("logical", false);
  assert.equal(view.mode, "logical");
  assert.equal(view.animating, true, "the switch is a morph");
  frames.step(0);
  frames.step(0);
  assert.deepEqual(
    canvasBytes(view),
    interfacePicture,
    "the morph's first frame shows what Interface showed",
  );
  const scales = [];
  for (const ms of [60, 150, 225, 300, 390]) {
    frames.step(ms);
    assert.ok(view.modeT > 0 && view.modeT < 1, `between the ends at ${ms}`);
    scales.push(view.scale);
  }
  for (let i = 1; i < scales.length; i++) {
    assert.ok(
      scales[i] >= scales[i - 1],
      "the camera moves one way from Interface's scale to Logical's",
    );
  }
  assert.ok(
    scales[0] >= interfaceCam.scale && scales.at(-1) <= logicalCam.scale,
  );
  frames.finish();
  assert.equal(view.animating, false);
  assert.equal(view.modeT, 0);
  assert.deepEqual(cameraOf(view), logicalCam);
  assert.deepEqual(canvasBytes(view), logicalPicture);

  // Logical -> Interface: the last frames arrive at the Interface picture.
  api.setMode("interface", false);
  assert.equal(view.mode, "interface");
  assert.equal(view.animating, true);
  frames.step(0);
  frames.step(100);
  assert.ok(view.modeT > 0 && view.modeT < 1);
  assert.ok(
    view.hitTargets.some((ht) => ht.kind === "entity"),
    "between the ends the routing scene is drawn",
  );
  frames.step(449);
  const lastMorphFrame = canvasBytes(view);
  frames.finish();
  assert.equal(view.animating, false);
  assert.equal(view.modeT, 1);
  assert.deepEqual(cameraOf(view), interfaceCam);
  const arrived = canvasBytes(view);
  assert.deepEqual(arrived, interfacePicture);
  let worst = 0;
  for (let i = 0; i < arrived.length; i++) {
    worst = Math.max(worst, Math.abs(arrived[i] - lastMorphFrame[i]));
  }
  assert.ok(
    worst <= 2,
    `the frame before the last differs from Interface at rest by ${worst} levels`,
  );
  assert.ok(
    view.hitTargets.every((ht) => ht.kind === "selection"),
    "at rest Interface's own targets are hit",
  );
  window.close();
});

// The largest difference between two pictures, in levels of a channel.
function worstDifference(a, b) {
  let worst = 0;
  for (let i = 0; i < a.length; i++) {
    worst = Math.max(worst, Math.abs(a[i] - b[i]));
  }
  return worst;
}

test("Logical morphs to and from Mask as it does to and from Proportional and Interface: one trajectory, the snapshot scene's picture dissolving out of the first frames and into the last", async () => {
  const { window, root } = await mountFixture(
    1000,
    600,
    interfaceBlockSceneData(),
  );
  const api = root._layoutView;
  const view = api.view;

  api.setMode("logical", true);
  const logicalCam = cameraOf(view);
  const logicalPicture = canvasBytes(view);
  const rest = {};
  for (const mode of ["prop", "mask", "interface"]) {
    api.setMode(mode, true);
    rest[mode] = { cam: cameraOf(view), picture: canvasBytes(view) };
  }
  assert.notDeepEqual(rest.mask.picture, rest.prop.picture);
  assert.notDeepEqual(rest.mask.picture, rest.interface.picture);
  assert.deepEqual(rest.mask.cam, rest.prop.cam);
  assert.deepEqual(rest.interface.cam, rest.prop.cam);

  const frames = manualFrames(window);
  const sample = () => ({
    modeT: view.modeT,
    camera: cameraOf(view),
    routing: view.hitTargets.some((ht) => ht.kind === "entity"),
  });

  // Logical -> each mode: the same `modeT` and camera at the same time, the
  // routing scene drawn on the way, and the mode at rest at the end.
  const arrive = (to) => {
    api.setMode("logical", true);
    api.setMode(to, false);
    assert.equal(view.mode, to);
    assert.equal(view.animating, true, `Logical -> ${to} is a morph`);
    const samples = [];
    let halfway = null;
    for (const ms of [0, 60, 150, 225, 300, 390, 449]) {
      frames.step(ms);
      samples.push(sample());
      if (ms === 225) halfway = canvasBytes(view);
    }
    for (const s of samples.slice(1)) {
      assert.ok(s.modeT > 0 && s.modeT < 1, `${to}: between the ends`);
      assert.equal(s.routing, true, `${to}: the routing scene on the way`);
    }
    const lastMorphFrame = canvasBytes(view);
    frames.finish();
    assert.equal(view.animating, false);
    assert.equal(view.morphOverlay, null);
    assert.equal(view.modeT, 1);
    assert.deepEqual(cameraOf(view), rest[to].cam);
    assert.deepEqual(canvasBytes(view), rest[to].picture);
    const worst = worstDifference(rest[to].picture, lastMorphFrame);
    assert.ok(
      worst <= 2,
      `${to}: the frame before the last differs from the mode at rest by ${worst} levels`,
    );
    return { samples, halfway };
  };
  const toProp = arrive("prop");
  const toMask = arrive("mask");
  const toInterface = arrive("interface");
  assert.deepEqual(toMask.samples, toProp.samples);
  assert.deepEqual(toInterface.samples, toProp.samples);
  // Halfway no picture has begun to arrive: the three draw one scene.
  assert.deepEqual(toMask.halfway, toProp.halfway);
  assert.deepEqual(toInterface.halfway, toProp.halfway);

  // Each mode -> Logical: the first frame is the mode's picture still, then
  // the same trajectory back.
  const leave = (from) => {
    api.setMode(from, true);
    api.setMode("logical", false);
    assert.equal(view.mode, "logical");
    assert.equal(view.animating, true, `${from} -> Logical is a morph`);
    frames.step(0);
    frames.step(0);
    assert.deepEqual(
      canvasBytes(view),
      rest[from].picture,
      `${from}: the morph's first frame shows what the mode showed`,
    );
    const samples = [];
    let halfway = null;
    for (const ms of [60, 150, 225, 300, 390]) {
      frames.step(ms);
      samples.push(sample());
      if (ms === 225) halfway = canvasBytes(view);
    }
    frames.finish();
    assert.equal(view.animating, false);
    assert.equal(view.morphOverlay, null);
    assert.equal(view.modeT, 0);
    assert.deepEqual(cameraOf(view), logicalCam);
    assert.deepEqual(canvasBytes(view), logicalPicture);
    return { samples, halfway };
  };
  const fromProp = leave("prop");
  const fromMask = leave("mask");
  const fromInterface = leave("interface");
  assert.deepEqual(fromMask.samples, fromProp.samples);
  assert.deepEqual(fromInterface.samples, fromProp.samples);
  assert.deepEqual(fromMask.halfway, fromProp.halfway);
  assert.deepEqual(fromInterface.halfway, fromProp.halfway);

  // Which pictures a morph carries: the snapshot scene it leaves, the
  // snapshot scene it arrives in, and none between the routing scene's ends.
  const pictures = () => overlayKinds(view);
  for (const [from, to, kinds] of [
    ["logical", "prop", []],
    ["prop", "logical", []],
    ["logical", "mask", ["in"]],
    ["logical", "interface", ["in"]],
    ["mask", "logical", ["out"]],
    ["interface", "logical", ["out"]],
  ]) {
    api.setMode(from, true);
    api.setMode(to, false);
    assert.deepEqual(pictures(), kinds, `${from} -> ${to}`);
    frames.finish();
  }
  window.close();
});

test("Proportional, Mask and Interface dissolve into one another at one camera, every pair alike, and a switch asked for at once or under reduced motion runs no frame", async () => {
  const { window, root } = await mountFixture(
    1000,
    600,
    interfaceBlockSceneData(),
  );
  const api = root._layoutView;
  const view = api.view;
  const modes = ["prop", "mask", "interface"];

  api.setMode("prop", true);
  api.zoom(3, 420, 180);
  api.translate(-37, 21);
  const cam = cameraOf(view);
  assert.equal(cam.fitted, false);
  const rest = {};
  for (const mode of modes) {
    api.setMode(mode, true);
    assert.deepEqual(cameraOf(view), cam);
    rest[mode] = canvasBytes(view);
  }

  const frames = manualFrames(window);
  for (const from of modes) {
    for (const to of modes) {
      if (from === to) continue;
      const pair = `${from} -> ${to}`;
      api.setMode(from, true);
      assert.equal(frames.queue.length, 0, `${pair}: nothing runs before`);
      api.setMode(to, false);
      // The mode is at rest at once, at the camera it had.
      assert.equal(view.mode, to);
      assert.equal(view.animating, false, `${pair}: no morph`);
      assert.equal(view.modeT, 1);
      assert.deepEqual(cameraOf(view), cam, `${pair}: the camera stays`);
      assert.equal(frames.queue.length, 1, `${pair}: a dissolve runs`);
      assert.deepEqual(overlayKinds(view), ["cross"]);
      assert.deepEqual(
        canvasBytes(view),
        rest[from],
        `${pair}: it starts as the picture it left`,
      );
      frames.step(1000);
      assert.deepEqual(canvasBytes(view), rest[from]);
      // Halfway through its 160 ms: every pixel between the two pictures.
      frames.step(1080);
      const mid = canvasBytes(view);
      let outside = 0;
      let moved = 0;
      for (let i = 0; i < mid.length; i++) {
        const lo = Math.min(rest[from][i], rest[to][i]);
        const hi = Math.max(rest[from][i], rest[to][i]);
        if (mid[i] < lo - 1 || mid[i] > hi + 1) outside += 1;
        if (hi - lo > 8 && mid[i] > lo + 2 && mid[i] < hi - 2) moved += 1;
      }
      assert.equal(outside, 0, `${pair}: a blend of the two pictures`);
      assert.ok(moved > 0, `${pair}: partway from one to the other`);
      assert.deepEqual(cameraOf(view), cam);
      frames.step(1159);
      assert.equal(frames.queue.length, 1, `${pair}: still running at 159 ms`);
      frames.step(1160);
      assert.equal(frames.queue.length, 0, `${pair}: over at 160 ms`);
      assert.equal(view.morphOverlay, null);
      assert.deepEqual(
        canvasBytes(view),
        rest[to],
        `${pair}: it ends as the mode at rest`,
      );
      assert.deepEqual(cameraOf(view), cam);
    }
  }

  // The scene under the dissolve is the arriving mode's: its targets are hit.
  api.setMode("prop", true);
  api.setMode("interface", false);
  assert.ok(view.hitTargets.length > 0);
  assert.ok(view.hitTargets.every((ht) => ht.kind === "selection"));
  // A camera that moves during the dissolve leaves the picture taken at the
  // old one behind: the scene is drawn alone, as it is at rest.
  frames.step(2000);
  frames.step(2040);
  assert.notDeepEqual(canvasBytes(view), rest.interface);
  api.translate(-9, 4);
  const panned = canvasBytes(view);
  assert.ok(view.morphOverlay, "the dissolve still runs");
  // Asked for at once in the mode it is in, the dissolve ends.
  api.setMode("interface", true);
  assert.equal(view.morphOverlay, null);
  assert.deepEqual(canvasBytes(view), panned);
  frames.finish();
  assert.deepEqual(canvasBytes(view), panned);

  // Asked for at once: no frame, no picture, in either kind of switch.
  for (const [from, to] of [
    ["prop", "mask"],
    ["mask", "interface"],
    ["interface", "logical"],
    ["logical", "mask"],
    ["mask", "logical"],
  ]) {
    api.setMode(from, true);
    api.setMode(to, true);
    assert.equal(frames.queue.length, 0, `${from} -> ${to} at once`);
    assert.equal(view.animating, false);
    assert.equal(view.morphOverlay, null);
    assert.equal(view.modeT, to === "logical" ? 0 : 1);
  }

  // The reader prefers reduced motion: the same, without the flag.
  const reduced = { matches: true };
  window.matchMedia = (query) => ({
    matches: query.includes("prefers-reduced-motion") && reduced.matches,
    addEventListener() {},
    removeEventListener() {},
  });
  for (const [from, to] of [
    ["prop", "mask"],
    ["mask", "interface"],
    ["interface", "prop"],
    ["interface", "logical"],
    ["logical", "mask"],
    ["mask", "logical"],
    ["logical", "prop"],
  ]) {
    api.setMode(from, true);
    api.setMode(to, false);
    assert.equal(view.mode, to);
    assert.equal(
      frames.queue.length,
      0,
      `${from} -> ${to} under reduced motion`,
    );
    assert.equal(view.animating, false);
    assert.equal(view.morphOverlay, null);
    assert.equal(view.modeT, to === "logical" ? 0 : 1);
  }
  // And with motion again, both kinds run.
  reduced.matches = false;
  api.setMode("prop", true);
  api.setMode("mask", false);
  assert.ok(view.morphOverlay, "a dissolve");
  frames.finish();
  api.setMode("logical", false);
  assert.equal(view.animating, true, "a morph");
  frames.finish();
  window.close();
});

test("A switch of mode that interrupts another starts from what the canvas shows", async () => {
  const { window, root } = await mountFixture(
    1000,
    600,
    interfaceBlockSceneData(),
  );
  const api = root._layoutView;
  const view = api.view;
  api.setMode("logical", true);
  const logicalPicture = canvasBytes(view);
  api.setMode("interface", true);
  const interfacePicture = canvasBytes(view);
  api.setMode("mask", true);
  const maskPicture = canvasBytes(view);
  const frames = manualFrames(window);
  const pictures = () => overlayKinds(view);
  // Runs the frames that are queued, the interrupted switch's among them,
  // which draws nothing more.
  const firstFrame = (ms) => {
    while (frames.queue.length > 1) frames.step(ms);
    frames.step(ms);
  };

  // A dissolve interrupted halfway: Proportional -> Mask, then Interface.
  api.setMode("prop", true);
  api.setMode("mask", false);
  frames.step(1000);
  frames.step(1080);
  const midDissolve = canvasBytes(view);
  assert.notDeepEqual(midDissolve, maskPicture);
  api.setMode("interface", false);
  assert.equal(view.mode, "interface");
  assert.deepEqual(pictures(), ["cross"]);
  assert.deepEqual(
    canvasBytes(view),
    midDissolve,
    "the new dissolve starts as the blend that was shown",
  );
  firstFrame(2000);
  assert.deepEqual(canvasBytes(view), midDissolve);
  frames.finish();
  assert.equal(view.morphOverlay, null);
  assert.deepEqual(canvasBytes(view), interfacePicture);

  // A morph interrupted while the arriving picture shows: Logical -> Mask,
  // then back. What was shown dissolves out of the morph back.
  api.setMode("logical", true);
  api.setMode("mask", false);
  frames.step(0);
  frames.step(400);
  assert.ok(view.modeT > 0 && view.modeT < 1);
  const midArrival = canvasBytes(view);
  api.setMode("logical", false);
  assert.equal(view.animating, true);
  assert.deepEqual(pictures(), ["out"]);
  firstFrame(5000);
  assert.deepEqual(
    canvasBytes(view),
    midArrival,
    "the morph back starts as the frame that was shown",
  );
  frames.finish();
  assert.deepEqual(canvasBytes(view), logicalPicture);

  // The same, turned to another snapshot scene: what was shown leaves over
  // the first frames and the new scene arrives over the last.
  api.setMode("mask", true);
  api.setMode("logical", false);
  frames.step(0);
  frames.step(40);
  const midDeparture = canvasBytes(view);
  api.setMode("interface", false);
  assert.equal(view.animating, true);
  assert.deepEqual(pictures(), ["out", "in"]);
  firstFrame(7000);
  assert.deepEqual(canvasBytes(view), midDeparture);
  frames.finish();
  assert.deepEqual(canvasBytes(view), interfacePicture);

  // Interrupted where the routing scene alone is shown, it goes on from
  // there with no picture of it.
  api.setMode("logical", true);
  api.setMode("mask", false);
  frames.step(0);
  frames.step(225);
  const halfT = view.modeT;
  api.setMode("prop", false);
  assert.deepEqual(pictures(), []);
  assert.equal(view.modeT, halfT);
  api.setMode("interface", false);
  assert.deepEqual(pictures(), ["in"]);
  frames.finish();
  assert.deepEqual(canvasBytes(view), interfacePicture);

  // At a morph's very end, where the scene stands in the physical frame
  // already, a switch among the physical modes is a dissolve.
  api.setMode("logical", true);
  api.setMode("mask", false);
  frames.step(0);
  frames.step(449.9999);
  assert.equal(view.animating, true);
  const nearlyMask = canvasBytes(view);
  api.setMode("interface", false);
  assert.equal(view.animating, false);
  assert.deepEqual(pictures(), ["cross"]);
  assert.deepEqual(canvasBytes(view), nearlyMask);
  frames.finish();
  assert.deepEqual(canvasBytes(view), interfacePicture);
  window.close();
});

test("An item chosen in a mode that does not show it is shown in the nearest mode along the bar that does", async () => {
  const { window, root } = await mountFixture(
    1000,
    600,
    interfaceBlockSceneData(),
  );
  const api = root._layoutView;
  const view = api.view;
  const tab = async (id) => {
    root.querySelector(`.tabs button[data-tab="${id}"]`).click();
    await tick(window);
  };
  const row = (text) => {
    const found = Array.from(
      root.querySelectorAll("ul.panel button.row-btn"),
    ).find((b) => b.querySelector(".main-lbl").textContent === text);
    assert.ok(found, `row ${text}`);
    return found;
  };
  const frames = manualFrames(window);
  // Chooses the row `text` of `tabId` in `from`, and says how the view shows
  // it: the mode, and whether by a morph, by a dissolve or as it stood.
  const choose = async (from, tabId, text) => {
    api.setMode(from, true);
    api.pin(null);
    await tab(tabId);
    const before = cameraOf(view);
    row(text).click();
    const how = view.animating
      ? "morph"
      : view.morphOverlay
        ? "dissolve"
        : "stays";
    if (how !== "morph") {
      assert.deepEqual(cameraOf(view), before, "the camera stays");
    }
    assert.ok(view.pinned, `${text} is pinned`);
    frames.finish();
    await tick(window);
    return `${view.mode} ${how}`;
  };

  for (const [from, tabId, text, expected] of [
    // From Interface, to its neighbour Mask for what Mask shows.
    ["interface", "devices", "M1", "mask dissolve"],
    ["interface", "devices", "X1", "mask dissolve"],
    ["interface", "nets", "x", "mask dissolve"],
    // A statement and a placed child's own ports are the routing scene's:
    // past Mask to Proportional, still at the camera it had. A child's port
    // with one plain pin is one row with its pin.
    ["interface", "statements", "mirror_x", "prop dissolve"],
    ["interface", "interface", "X1", "prop dissolve"],
    ["interface", "interface", "y → x", "prop dissolve"],
    // What Interface draws stays.
    ["interface", "ports", "vdd", "interface stays"],
    ["interface", "interface", "mid", "interface stays"],
    // From Mask, a statement and a placed child's selections to Proportional.
    ["mask", "statements", "mirror_x", "prop dissolve"],
    ["mask", "interface", "y → x", "prop dissolve"],
    ["mask", "devices", "M1", "mask stays"],
    ["mask", "nets", "x", "mask stays"],
    ["mask", "ports", "vdd", "mask stays"],
    // The routing scene's own stay in it.
    ["prop", "statements", "mirror_x", "prop stays"],
    ["prop", "devices", "M1", "prop stays"],
    ["prop", "interface", "y → x", "prop stays"],
    ["logical", "statements", "mirror_x", "logical stays"],
    ["logical", "devices", "X1", "logical stays"],
    ["logical", "interface", "y → x", "logical stays"],
    // A landmark and a port's pins, given in nanometres alone, have nothing
    // in Logical: to Proportional, by the morph.
    ["logical", "interface", "mid", "prop morph"],
    ["logical", "ports", "vdd", "prop morph"],
  ]) {
    assert.equal(
      await choose(from, tabId, text),
      expected,
      `${text} chosen in ${from}`,
    );
  }

  // A second click on the row unpins it and leaves the mode alone.
  api.setMode("interface", true);
  api.pin(null);
  await tab("devices");
  row("M1").click();
  frames.finish();
  await tick(window);
  assert.equal(view.mode, "mask");
  row("M1").click();
  assert.equal(view.pinned, null);
  assert.equal(view.mode, "mask");
  assert.equal(view.morphOverlay, null);
  window.close();
});

test("Interface hovers nothing across a mating seam or overlapping pins, where a click's pin changes once, and a label's hover holds across 1 px steps", async () => {
  const data = interfaceBlockSceneData();
  data.initialMode = "interface";
  const { window, root } = await mountFixture(1000, 600, data);
  const api = root._layoutView;
  const view = api.view;
  const scroller = root.querySelector(".scroller");
  const moveTo = (px, py) => {
    scroller.dispatchEvent(
      new window.MouseEvent("mousemove", {
        clientX: px,
        clientY: py,
        bubbles: true,
      }),
    );
    return view.hover ? view.hover.sel.publicKey : null;
  };
  // The hover at a point, the pointer resting there: it is asked for again
  // and again, as a pointer that trembles on one pixel asks.
  const rest = (px, py) => {
    const first = moveTo(px, py);
    for (let i = 0; i < 4; i++) {
      assert.equal(moveTo(px, py), first, `hover holds at (${px}, ${py})`);
    }
    return first;
  };
  // The pin that a click at a point pins, the pointer having moved there.
  const pins = (px, py) => {
    assert.equal(rest(px, py), null, `no hover on metal at (${px}, ${py})`);
    assert.equal(view.hoverHit, true, "metal shows a click's cursor");
    return api.hitTest(px, py).sel.publicKey;
  };
  const changes = (seq) => seq.filter((v, i) => i > 0 && v !== seq[i - 1]);

  // Across the seam between vdd.left and vdd.right, at its mid-height.
  const [seamX, seamY] = worldToCanvasPx(view, 0, 2600);
  const across = [];
  for (let dx = -14; dx <= 14; dx++) across.push(pins(seamX + dx, seamY));
  assert.equal(across[0], "vdd:left");
  assert.equal(across.at(-1), "vdd:right");
  assert.deepEqual(
    changes(across),
    ["vdd:right"],
    `one change, at the seam: ${across.join(" ")}`,
  );
  // And back: the same pins, changing once.
  const back = [];
  for (let dx = 14; dx >= -14; dx--) back.push(pins(seamX + dx, seamY));
  assert.deepEqual(changes(back), ["vdd:left"]);
  // Along the seam, up and down its marker: one pin throughout.
  const along = [];
  for (let dy = -6; dy <= 6; dy++) along.push(pins(seamX - 3, seamY + dy));
  assert.deepEqual(changes(along), []);
  assert.equal(along[0], "vdd:left");

  // Across `a` on m2 where it crosses vdd.left on m1, below vdd.left's
  // label: the smaller pin is pinned wherever both lie under the pointer,
  // whichever was drawn last.
  const [aLeft, crossY] = worldToCanvasPx(view, -2000, 2450);
  const [aRight] = worldToCanvasPx(view, -1700, 2450);
  const overlap = [];
  for (let px = aLeft - 12; px <= aRight + 12; px++) {
    overlap.push(pins(px, crossY));
  }
  assert.deepEqual(
    changes(overlap),
    ["a", "vdd:left"],
    `into a and out of it, once each: ${overlap.join(" ")}`,
  );
  const inside = overlap.slice(16, overlap.length - 16);
  assert.ok(inside.length > 0 && inside.every((v) => v === "a"));

  // Across vdd.left's label, which lies over `a` and vdd.left: the pointer
  // hovers vdd.left from the label's one edge to its other, and nothing
  // before or after. The label stays where it is while it is hovered.
  const labelOf = (key) =>
    view.hitTargets.find(
      (ht) => !ht.hitType && !ht.clickOnly && ht.sel.publicKey === key,
    );
  const label = labelOf("vdd:left");
  const labelBox = [label.x0, label.y0, label.x1, label.y1];
  const labelY = Math.round((label.y0 + label.y1) / 2);
  const over = [];
  for (let px = Math.floor(label.x0) - 8; px <= Math.ceil(label.x1) + 8; px++) {
    over.push(rest(px, labelY));
    const now = labelOf("vdd:left");
    assert.deepEqual([now.x0, now.y0, now.x1, now.y1], labelBox);
  }
  assert.deepEqual(
    changes(over),
    ["vdd:left", null],
    `into the label and out of it, once each: ${over.join(" ")}`,
  );
  assert.ok(
    over.filter((v) => v === "vdd:left").length >= label.x1 - label.x0 - 1,
    "the label is hovered across its whole width",
  );

  // The hit at a point is the same whichever pin the scene lit last.
  const [ox, oy] = worldToCanvasPx(view, -1950, 2450);
  for (const key of ["vdd:left", "vdd:right", "a"]) {
    api.select({ occurrencePath: "", resourceKind: "pin", publicKey: key });
    assert.equal(api.hitTest(ox, oy).sel.publicKey, "a");
    assert.equal(api.hitTest(seamX - 3, seamY).sel.publicKey, "vdd:left");
    assert.equal(api.hitTest(seamX + 3, seamY).sel.publicKey, "vdd:right");
  }
  window.close();
});

test("Interface leaves its scene undimmed for an item it does not draw, shows the item in the mode that draws it, and lists no row for the contract", async () => {
  const data = interfaceBlockSceneData();
  data.initialMode = "interface";
  const { window, root } = await mountFixture(1000, 600, data);
  const api = root._layoutView;
  const view = api.view;
  const tab = async (id) => {
    root.querySelector(`.tabs button[data-tab="${id}"]`).click();
    await tick(window);
  };
  const row = (text) => {
    const found = Array.from(
      root.querySelectorAll("ul.panel button.row-btn"),
    ).find((b) => b.querySelector(".main-lbl").textContent === text);
    assert.ok(found, `row ${text}`);
    return found;
  };
  const hover = (btn, on) =>
    btn.dispatchEvent(new window.MouseEvent(on ? "mouseenter" : "mouseleave"));
  const idle = canvasBytes(view);

  // The tab says `Iface`; the mode's button says `Interface`.
  const ifaceTab = root.querySelector('.tabs button[data-tab="interface"]');
  assert.equal(ifaceTab.textContent, "Iface");
  assert.equal(root.querySelector(".mode-interface").textContent, "Interface");

  // The Iface tab: landmarks, checks and placed children, no contract row.
  await tab("interface");
  assert.equal(
    root.querySelector('ul.panel button.row-btn[data-sel-kind="contract"]'),
    null,
  );
  assert.equal(
    Array.from(root.querySelectorAll("ul.panel .pill")).some(
      (p) => p.textContent === "IFACE",
    ),
    false,
    "no IFACE row",
  );
  assert.ok(row("mid"), "the landmark is listed");

  // Hovering what Interface does not draw leaves the canvas as it is: a
  // placed child, a child's port, a device, a statement.
  for (const text of ["X1", "y → x"]) {
    hover(row(text), true);
    assert.deepEqual(canvasBytes(view), idle, `${text} hovered: undimmed`);
    hover(row(text), false);
  }
  await tab("devices");
  for (const text of ["M1", "X1"]) {
    hover(row(text), true);
    assert.deepEqual(canvasBytes(view), idle, `device ${text}: undimmed`);
    hover(row(text), false);
  }
  await tab("statements");
  hover(row("mirror_x"), true);
  assert.deepEqual(canvasBytes(view), idle, "statement hovered: undimmed");
  hover(row("mirror_x"), false);

  // Hovering what it draws lights it and dims the rest.
  await tab("ports");
  hover(row("vdd"), true);
  assert.notDeepEqual(canvasBytes(view), idle, "a port's pins are lit");
  hover(row("vdd"), false);
  assert.deepEqual(canvasBytes(view), idle);

  // Clicking what Interface draws stays in Interface.
  row("vdd").click();
  await tick(window);
  assert.equal(view.mode, "interface");
  assert.equal(view.pinned.sel.publicKey, "vdd");
  await tab("interface");
  row("mid").click();
  await tick(window);
  assert.equal(view.mode, "interface");

  // Clicking what Interface does not draw goes to the nearest mode along
  // the bar that shows it: a device or a net to Mask, a statement to
  // Proportional. Both stand in Interface's frame, so the camera stays and
  // the picture dissolves.
  const frames = manualFrames(window);
  api.zoom(2, 400, 200);
  for (const [tabId, text, kind, shownIn] of [
    ["devices", "M1", "device", "mask"],
    ["devices", "X1", "device", "mask"],
    ["nets", "x", "net", "mask"],
    ["statements", "mirror_x", "statement", "prop"],
  ]) {
    api.setMode("interface", true);
    api.pin(null);
    const before = cameraOf(view);
    await tab(tabId);
    row(text).click();
    assert.equal(view.mode, shownIn, `${text} is shown in ${shownIn}`);
    assert.equal(view.animating, false, "without a morph");
    assert.deepEqual(cameraOf(view), before, "at the camera it had");
    assert.equal(view.pinned.kind, kind);
    assert.deepEqual(overlayKinds(view), ["cross"], "by a dissolve");
    frames.finish();
    assert.equal(view.morphOverlay, null);
    await tick(window);
    assert.equal(
      root.querySelector(`.mode-${shownIn}`).classList.contains("active"),
      true,
    );
  }

  // Clicking a placed child's internals goes to Proportional, which draws
  // them in Interface's own frame: the camera stays.
  api.setMode("interface", true);
  api.pin(null);
  const before = cameraOf(view);
  await tab("interface");
  row("y → x").click();
  assert.equal(view.mode, "prop");
  assert.equal(view.animating, false);
  assert.deepEqual(cameraOf(view), before);
  assert.equal(view.pinned.sel.occurrencePath, "X1");
  frames.finish();

  // Unpinning by a second click leaves the mode alone.
  await tick(window);
  row("y → x").click();
  assert.equal(view.pinned, null);
  assert.equal(view.mode, "prop");
  window.close();
});

test("Beside the stage the Ports and Iface lists are trees: rows indent by depth under parents that carry the chevron", async () => {
  const data = interfaceBlockSceneData();
  data.initialMode = "interface";
  const { window, root } = await mountFixture(1200, 700, data);
  assert.equal(root.classList.contains("compact"), false);
  const rows = () =>
    Array.from(root.querySelectorAll("ul.panel > li"))
      .filter((li) => li.querySelector(".row-btn"))
      .map((li) => ({
        li,
        text: li.querySelector(".main-lbl").textContent,
        depth: Number(li.style.getPropertyValue("--depth")),
        toggle: li.querySelector("button.pg-toggle"),
        leaf: li.querySelector(".tree-leaf"),
      }));
  const shape = () => rows().map((r) => `${r.depth} ${r.text}`);

  // Ports: Port -> Pins / Feed policies.
  root.querySelector('.tabs button[data-tab="ports"]').click();
  await tick(window);
  assert.deepEqual(shape(), [
    "0 vdd",
    "1 pin left",
    "1 pin right",
    "1 all pins",
    "0 a",
    "1 pin a",
    "1 all pins",
  ]);
  for (const r of rows()) {
    assert.ok(r.li.classList.contains("tree-row"), `${r.text} is a tree row`);
    // A parent carries the chevron before its button; a leaf keeps the
    // chevron's column instead.
    assert.equal(Boolean(r.toggle), r.depth === 0, `${r.text} chevron`);
    assert.equal(Boolean(r.leaf), r.depth > 0, `${r.text} leaf column`);
    const shown = Array.from(r.li.children).filter(
      (el) => el.tagName !== "TEMPLATE",
    );
    assert.deepEqual(
      shown.map((el) => el.className.split(" ")[0]),
      [r.toggle ? "pg-toggle" : "tree-leaf", "row-btn"],
      `${r.text}: the chevron's column, then the row`,
    );
    if (r.toggle) {
      assert.equal(r.toggle.getAttribute("aria-expanded"), "true");
    }
  }
  // Folding a port takes its rows away; unfolding brings them back.
  const vddToggle = root.querySelector(
    'button.pg-toggle[data-toggle-group="port:vdd"]',
  );
  vddToggle.click();
  await tick(window);
  assert.deepEqual(shape(), ["0 vdd", "0 a", "1 pin a", "1 all pins"]);
  assert.equal(
    root
      .querySelector('button.pg-toggle[data-toggle-group="port:vdd"]')
      .getAttribute("aria-expanded"),
    "false",
  );
  root.querySelector('button.pg-toggle[data-toggle-group="port:vdd"]').click();
  await tick(window);
  assert.equal(shape().length, 7);

  // Iface: Cell -> Port, beside top-level landmarks. A port with one plain
  // pin is one row with it: a leaf that carries the pin's layer.
  root.querySelector('.tabs button[data-tab="interface"]').click();
  await tick(window);
  assert.deepEqual(shape(), ["0 mid", "0 X1", "1 y → x", "0 X2", "1 a → x"]);
  const byText = new Map(rows().map((r) => [r.text, r]));
  assert.ok(byText.get("X1").toggle, "a cell is a parent");
  assert.ok(byText.get("y → x").leaf, "a port with one plain pin is a leaf");
  assert.equal(byText.get("y → x").toggle, null);
  assert.equal(
    byText.get("y → x").li.querySelector(".row-btn .pill").textContent,
    "m1",
    "the port's row carries its pin's layer",
  );
  assert.ok(byText.get("mid").leaf, "a top-level landmark keeps the column");
  // Folding the cell folds everything under it.
  byText.get("X1").toggle.click();
  await tick(window);
  assert.deepEqual(shape(), ["0 mid", "0 X1", "0 X2", "1 a → x"]);

  // The port's row is its pin's too: a pin pinned from the canvas marks
  // the row, and a click on the row then unpins it.
  const api = root._layoutView;
  const portRow = () =>
    rows()
      .find((r) => r.text === "a → x")
      .li.querySelector(".row-btn");
  assert.equal(portRow().getAttribute("aria-pressed"), "false");
  api.select({ occurrencePath: "X2", resourceKind: "pin", publicKey: "a" });
  await tick(window);
  assert.equal(api.getSelection().resourceKind, "pin");
  assert.equal(portRow().getAttribute("aria-pressed"), "true");
  assert.ok(portRow().classList.contains("pinned"));
  portRow().click();
  await tick(window);
  assert.equal(api.getSelection(), null);
  assert.equal(portRow().getAttribute("aria-pressed"), "false");
  // A click on the row pins the port, which marks the row as well.
  portRow().click();
  await tick(window);
  assert.equal(api.getSelection().resourceKind, "port");
  assert.equal(portRow().getAttribute("aria-pressed"), "true");
  window.close();
});

test("The strip of a narrow view lists top-level rows alone, without chevrons, and a row's details are in the inspector", async () => {
  const data = interfaceBlockSceneData();
  data.initialMode = "interface";
  const { window, root } = await mountFixture(728, 656, data);
  assert.equal(root.classList.contains("compact"), true);
  assert.equal(root.classList.contains("mobile"), false);
  const labels = () =>
    Array.from(root.querySelectorAll("ul.panel button.row-btn .main-lbl")).map(
      (el) => el.textContent,
    );
  const noTree = (what) => {
    assert.equal(root.querySelectorAll("ul.panel .pg-toggle").length, 0, what);
    assert.equal(root.querySelectorAll("ul.panel .tree-leaf").length, 0, what);
    assert.equal(root.querySelectorAll("ul.panel li.tree-row").length, 0, what);
    assert.equal(
      root.querySelectorAll("ul.panel li.port-nested").length,
      0,
      what,
    );
  };

  assert.equal(
    root.querySelector('.tabs button[data-tab="interface"]').textContent,
    "Iface",
  );
  // The sidebar is its tabs and its strip in one row: a tab is always chosen.
  assert.equal(root.querySelector(".sidebar").classList.contains("open"), true);
  assert.equal(root.querySelectorAll(".tabs button.active").length, 1);

  root.querySelector('.tabs button[data-tab="ports"]').click();
  await tick(window);
  assert.deepEqual(labels(), ["vdd", "a"], "top-level ports alone");
  noTree("Ports strip");

  root.querySelector('.tabs button[data-tab="interface"]').click();
  await tick(window);
  assert.deepEqual(labels(), ["mid", "X1", "X2"], "landmark and cells alone");
  noTree("Iface strip");

  // A top-level row still selects, and the inspector holds its details.
  root.querySelector('.tabs button[data-tab="ports"]').click();
  await tick(window);
  const vdd = root.querySelector("ul.panel button.row-btn");
  vdd.click();
  await tick(window);
  assert.equal(vdd.getAttribute("aria-pressed"), "true");
  assert.equal(root._layoutView.view.pinned.sel.publicKey, "vdd");
  const inspector = root.querySelector(".inspector").textContent;
  assert.match(inspector, /vdd/);
  assert.match(inspector, /left/, "the port's pins are in the inspector");
  assert.match(inspector, /right/);

  // Keyboard: the strip is one roving stop over its top-level rows.
  const buttons = Array.from(root.querySelectorAll("ul.panel button.row-btn"));
  assert.deepEqual(
    buttons.map((b) => b.tabIndex),
    [0, -1],
  );
  window.close();
});

test("At phone width the tabs fill the sidebar and their contents are a drawer under them: shut at first, opened by a tab, shut by the open tab", async () => {
  const data = interfaceBlockSceneData();
  data.initialMode = "interface";
  const { window, root } = await mountFixture(390, 700, data);
  const view = root._layoutView.view;
  assert.equal(root.classList.contains("compact"), true);
  assert.equal(root.classList.contains("mobile"), true);
  const sidebar = root.querySelector(".sidebar");
  const tabBtn = (id) => root.querySelector(`.tabs button[data-tab="${id}"]`);
  const active = () =>
    Array.from(root.querySelectorAll(".tabs button.active")).map(
      (b) => b.dataset.tab,
    );
  const selected = () =>
    Array.from(root.querySelectorAll('.tabs button[aria-selected="true"]')).map(
      (b) => b.dataset.tab,
    );

  // Shut at first: no tab is chosen, and the stage has the room.
  assert.equal(sidebar.classList.contains("open"), false);
  assert.deepEqual(active(), []);
  assert.deepEqual(selected(), []);
  assert.equal(
    root.querySelectorAll('.tabs button[tabindex="0"]').length,
    1,
    "the tabs stay one stop for the keyboard",
  );

  // A tab opens the drawer on its contents: top-level rows, no chevrons.
  tabBtn("ports").click();
  await tick(window);
  assert.equal(sidebar.classList.contains("open"), true);
  assert.deepEqual(active(), ["ports"]);
  assert.deepEqual(selected(), ["ports"]);
  assert.deepEqual(
    Array.from(root.querySelectorAll("ul.panel .main-lbl")).map(
      (el) => el.textContent,
    ),
    ["vdd", "a"],
  );
  assert.equal(root.querySelectorAll("ul.panel .pg-toggle").length, 0);

  // Another tab changes the contents and keeps the drawer open.
  tabBtn("interface").click();
  await tick(window);
  assert.equal(sidebar.classList.contains("open"), true);
  assert.deepEqual(active(), ["interface"]);

  // The open tab shuts the drawer; the same tab opens it again.
  tabBtn("interface").click();
  await tick(window);
  assert.equal(sidebar.classList.contains("open"), false);
  assert.deepEqual(active(), []);
  assert.equal(view.activeTab, "interface", "the tab is kept for next time");
  tabBtn("interface").click();
  await tick(window);
  assert.equal(sidebar.classList.contains("open"), true);
  assert.deepEqual(active(), ["interface"]);

  // The drawer is a matter of the phone's width alone: shut there, the strip
  // of a wider view shows its tab's contents all the same.
  tabBtn("interface").click();
  await tick(window);
  assert.equal(sidebar.classList.contains("open"), false);
  Object.defineProperty(root, "clientWidth", {
    value: 728,
    configurable: true,
  });
  window.dispatchEvent(new window.Event("resize"));
  await tick(window);
  assert.equal(root.classList.contains("mobile"), false);
  assert.equal(sidebar.classList.contains("open"), true);
  assert.deepEqual(active(), ["interface"]);
  window.close();
});

test("The legend shows the entries that the view's scenes hold and no others, and a view with none has no legend row", async () => {
  const shown = (root, part) =>
    Array.from(root.querySelectorAll(`.legend .legend-${part} [data-legend]`))
      .filter((el) => !el.hidden)
      .map((el) => el.dataset.legend);
  const all = (root, part) =>
    Array.from(
      root.querySelectorAll(`.legend .legend-${part} [data-legend]`),
    ).map((el) => el.dataset.legend);

  // A block whose interface draws a landmark and plain pins, and whose
  // routing scene draws a free column, a free via, a hard limit and a
  // symmetry axis.
  const data = interfaceBlockSceneData();
  const { window, root } = await mountFixture(1000, 600, data);
  const api = root._layoutView;
  assert.deepEqual(all(root, "routing"), [
    "anchored",
    "slot",
    "free",
    "via",
    "free-via",
    "hard",
    "nbr",
    "list",
    "unord",
    "sym",
    "cuts",
    "attach",
  ]);
  assert.deepEqual(all(root, "interface"), [
    "abut",
    "landmark",
    "offer",
    "cont",
    "opt",
    "incidental",
    "attach",
    "viol",
  ]);
  // The block's attachments onto its placed children are the routing
  // scene's: its own interface draws none, though its pins record the seam
  // between the children, and has no entry for one.
  assert.deepEqual(shown(root, "routing"), [
    "free",
    "free-via",
    "hard",
    "sym",
    "cuts",
    "attach",
  ]);
  assert.deepEqual(shown(root, "interface"), ["landmark"]);
  assert.equal(root.classList.contains("no-legend"), false);
  // The entries are the same in every mode: the mode chooses which legend
  // is seen, and the row keeps its room.
  for (const mode of ["interface", "prop", "mask", "logical"]) {
    api.setMode(mode, true);
    assert.deepEqual(shown(root, "interface"), ["landmark"], mode);
    assert.equal(shown(root, "routing").length, 6, mode);
  }
  // Without the children's layer the attachments are not drawn, and the
  // entry goes with them.
  const childLayer = api.view.data.layers[1];
  assert.equal(childLayer.name, "m1");
  childLayer.visible = false;
  api.pin(null);
  assert.equal(shown(root, "routing").includes("attach"), false);
  childLayer.visible = true;
  api.pin(null);
  assert.equal(shown(root, "routing").includes("attach"), true);
  window.close();

  // A private subcell's cut is a placed boundary: Interface draws its
  // parent's attachments onto it, and its legend has the entry.
  const cutData = interfaceBlockSceneData();
  cutData.initialMode = "interface";
  cutData.interface.isPrivateSubcell = true;
  cutData.interface.occurrencePath = "XSUB";
  const cut = await mountFixture(1000, 600, cutData);
  assert.deepEqual(shown(cut.root, "interface"), ["landmark", "attach"]);
  cut.window.close();

  // Each feature the interface draws brings its entry.
  const rich = interfaceBlockSceneData();
  rich.initialMode = "interface";
  const iface = rich.interface;
  iface.abuttingEdges = [
    {
      edge: "left",
      line: [-3000, 0, -3000, 3000],
      status: "passed",
      selectionKey: {
        occurrencePath: "",
        resourceKind: "guarantee",
        publicKey: "abut:left",
      },
    },
  ];
  const [vddLeft, vddRight] = iface.ports[0].pins;
  const aPin = iface.ports[1].pins[0];
  vddLeft.optionalPin = true;
  vddRight.status = "violated";
  aPin.incidentalEdgeSides = ["top", "bottom"];
  const end = (continuable, key) => ({
    endSegment: [-3000, 2400, -3000, 2800],
    outwardDirection: [-1, 0],
    continuable,
    usedByParent: false,
    status: "passed",
    selectionKey: {
      occurrencePath: "",
      resourceKind: "guarantee",
      publicKey: key,
    },
  });
  vddLeft.designated = {
    layer: "m1",
    rect: [-3000, 2400, 0, 2800],
    matingEnds: [end(false, "reaches:vdd:left")],
  };
  aPin.designated = {
    layer: "m2",
    rect: [-2000, 0, -1700, 3000],
    matingEnds: [end(true, "continuable:a")],
  };
  const full = await mountFixture(1000, 600, rich);
  assert.deepEqual(shown(full.root, "interface"), [
    "abut",
    "landmark",
    "offer",
    "cont",
    "opt",
    "incidental",
    "viol",
  ]);
  // A pin on a hidden layer is not drawn, and neither are its entries: with
  // m1 hidden the optional pin, its `reaches` end and the violated pin go.
  const m1 = full.root._layoutView.view.data.layers[1];
  assert.equal(m1.name, "m1");
  m1.visible = false;
  full.root._layoutView.pin(null);
  assert.deepEqual(shown(full.root, "interface"), [
    "abut",
    "landmark",
    "cont",
    "incidental",
  ]);
  m1.visible = true;
  full.root._layoutView.pin(null);
  assert.equal(shown(full.root, "interface").length, 7);
  assert.equal(shown(full.root, "interface").includes("attach"), false);
  full.window.close();

  // An Interface-only view of plain pins draws none of them: every entry is
  // hidden and the legend's row is gone.
  const bare = interfaceBlockSceneData();
  bare.hasLogical = false;
  bare.hasProp = false;
  bare.mask = null;
  bare.initialMode = "interface";
  bare.interface.landmarks = [];
  const plain = await mountFixture(1000, 600, bare);
  assert.equal(plain.root._layoutView.view.mode, "interface");
  assert.deepEqual(shown(plain.root, "interface"), []);
  assert.deepEqual(shown(plain.root, "routing"), []);
  assert.equal(plain.root.classList.contains("no-legend"), true);
  plain.window.close();

  // A declaration-only interface draws a card and no feature.
  const decl = interfaceBlockSceneData();
  decl.hasLogical = false;
  decl.hasProp = false;
  decl.mask = null;
  decl.initialMode = "interface";
  decl.interface.declarationOnly = true;
  decl.interface.hasGeometry = false;
  const card = await mountFixture(1000, 600, decl);
  assert.deepEqual(shown(card.root, "interface"), []);
  assert.equal(card.root.classList.contains("no-legend"), true);
  card.window.close();
});

test("The toolbar keeps to one row: a title that would wrap is hidden, and the coordinates' room with it where that would wrap too", async () => {
  const { window, root } = await mountFixture(
    1000,
    600,
    interfaceBlockSceneData(),
  );
  const bar = root.querySelector(".bar");
  const badge = root.querySelector(".title-badge");
  assert.equal(badge.textContent, "ota · demo");
  // jsdom lays nothing out: the widths that a browser would measure are
  // given here. The mode buttons and the zoom buttons take 262 and 86 px,
  // the coordinates' room 150 px and the title 170 px, with 8 px between
  // the bar's parts and 10 px before the title.
  const widths = new Map([
    [root.querySelector(".bar > .seg.mode"), 262],
    [root.querySelector(".bar > .seg.mode").nextElementSibling, 86],
    [root.querySelector(".bar .readout"), 150],
    [badge, 170],
  ]);
  for (const [el, w] of widths) {
    assert.ok(el, "a part of the bar");
    Object.defineProperty(el, "offsetWidth", { value: w, configurable: true });
  }
  assert.equal(
    root.querySelector(".bar > .seg.mode").nextElementSibling
      .nextElementSibling,
    root.querySelector(".bar > .meta"),
    "the bar holds the mode buttons, the zoom buttons and the meta",
  );
  const layOut = async (barWidth) => {
    Object.defineProperty(bar, "clientWidth", {
      value: barWidth,
      configurable: true,
    });
    window.dispatchEvent(new window.Event("resize"));
    await tick(window);
    return {
      title: root.classList.contains("title-overflow"),
      meta: root.classList.contains("meta-overflow"),
    };
  };
  // All of it needs 262 + 8 + 86 + 8 + 150 + 10 + 170 = 694 px.
  assert.deepEqual(await layOut(900), { title: false, meta: false });
  assert.deepEqual(await layOut(694), { title: false, meta: false });
  // A pixel short, the title would wrap: it goes, the coordinates stay.
  assert.deepEqual(await layOut(693), { title: true, meta: false });
  assert.deepEqual(await layOut(514), { title: true, meta: false });
  // Without the title 514 px are needed: narrower, the coordinates' room
  // would wrap too, and the whole of the meta goes.
  assert.deepEqual(await layOut(513), { title: false, meta: true });
  assert.deepEqual(await layOut(390), { title: false, meta: true });
  // Wider again, both are back.
  assert.deepEqual(await layOut(800), { title: false, meta: false });

  // A host that hides the title itself leaves the coordinates to fit alone.
  const api = root._layoutView;
  await layOut(600);
  assert.equal(root.classList.contains("title-overflow"), true);
  Object.defineProperty(badge, "offsetWidth", { value: 0, configurable: true });
  api.configure({ hideTitle: true });
  assert.equal(root.classList.contains("title-overflow"), false);
  assert.equal(root.classList.contains("meta-overflow"), false);

  // Unmeasured (a view in a hidden tab), nothing is hidden.
  assert.deepEqual(await layOut(0), { title: false, meta: false });
  window.close();
});

test("Interface draws a block's own boundary without its wiring onto its children, which Proportional and Logical draw on the children", async () => {
  // The block's `vdd` pins record the seam at which its children X1 and X2
  // meet, and each child's pin a via of the block's.
  const data = interfaceBlockSceneData();
  data.initialMode = "interface";
  const { window, root } = await mountFixture(1000, 600, data);
  const api = root._layoutView;
  const view = api.view;
  const ctx = view.context;
  const legendShown = () =>
    Array.from(root.querySelectorAll(".legend [data-legend]"))
      .filter((el) => !el.hidden && el.dataset.legend === "attach")
      .map((el) => (el.closest(".legend-interface") ? "interface" : "routing"));
  // What a redraw strokes and fills in the attachment's white.
  const whites = (redraw) => {
    let count = 0;
    const stroke = ctx.stroke.bind(ctx);
    const strokeRect = ctx.strokeRect.bind(ctx);
    ctx.stroke = (...args) => {
      if (ctx.strokeStyle === "#f8fafc") count += 1;
      return stroke(...args);
    };
    ctx.strokeRect = (...args) => {
      if (ctx.strokeStyle === "#f8fafc") count += 1;
      return strokeRect(...args);
    };
    redraw();
    ctx.stroke = stroke;
    ctx.strokeRect = strokeRect;
    return count;
  };
  const seamTargets = () =>
    view.hitTargets.filter(
      (t) => t.hitType === "segment" && t.sel && t.sel.resourceKind === "pin",
    );

  // Interface: no attachment, no target of one, no entry in its legend, idle
  // or with a pin that records one selected.
  assert.equal(view.mode, "interface");
  assert.equal(
    whites(() => api.pin(null)),
    0,
  );
  assert.equal(seamTargets().length, 0);
  assert.equal(view.childAttachmentBoxes.length, 0);
  assert.deepEqual(legendShown(), ["routing"]);
  assert.equal(
    root
      .querySelector(".legend .legend-interface [data-legend=attach]")
      .hasAttribute("hidden"),
    true,
  );
  assert.equal(
    whites(() =>
      api.select({
        occurrencePath: "",
        resourceKind: "pin",
        publicKey: "vdd:left",
      }),
    ),
    0,
  );
  assert.equal(view.mode, "interface");
  api.select(null);
  // The pins that meet at the seam are hit on either side of it.
  const [seamX, seamY] = worldToCanvasPx(view, 0, 2600);
  assert.equal(api.hitTest(seamX - 3, seamY).sel.publicKey, "vdd:left");
  assert.equal(api.hitTest(seamX + 3, seamY).sel.publicKey, "vdd:right");
  // The inspector still lists a pin's attachments.
  api.select({
    occurrencePath: "",
    resourceKind: "pin",
    publicKey: "vdd:left",
  });
  await tick(window);
  assert.match(
    root.querySelector(".inspector").textContent,
    /Attachment on X1\.vdd: m1 · net vdd/,
  );
  api.select(null);

  // Proportional, in Interface's own frame: each child's via pad is drawn on
  // the child's pin, in white, and the routing legend names it.
  const before = cameraOf(view);
  assert.ok(whites(() => api.setMode("prop", true)) >= 2);
  assert.deepEqual(cameraOf(view), before);
  assert.deepEqual(
    Array.from(view.childAttachmentBoxes, (b) => b.instance).sort(),
    ["X1", "X2"],
  );
  assert.equal(
    root.querySelector(".legend .legend-routing [data-legend=attach]").hidden,
    false,
  );
  // Logical draws its square at each attachment.
  api.setMode("logical", true);
  assert.equal(view.childAttachmentBoxes.length, 2);

  // Back in Interface the picture is the one it was.
  api.setMode("interface", true);
  assert.equal(view.childAttachmentBoxes.length, 0);
  assert.equal(seamTargets().length, 0);
  window.close();
});

test("Landmarks whose lines end at one place have their names set apart, each legible, at desktop and medium widths", async () => {
  const boxOf = (view, name) => {
    const found = view.hitTargets.filter(
      (t) =>
        t.sel &&
        t.sel.resourceKind === "landmark" &&
        t.sel.publicKey === name &&
        t.hitType !== "segment",
    );
    assert.equal(found.length, 1, `one badge target for ${name}`);
    return found[0];
  };
  const overlap = (a, b) =>
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1;
  const landmark = (name, line) => ({
    name,
    axis: line[1] === line[3] ? "horizontal" : "vertical",
    coordinateQuarterNm: 6000,
    coordinateNm: 1500,
    line,
    selectionKey: {
      occurrencePath: "",
      resourceKind: "landmark",
      publicKey: name,
    },
    publishedPosition: null,
    sharedSources: [],
    inspector: {
      rule: "landmark",
      source: "",
      owner: "ota",
      units: "nm",
      status: "passed",
      detail: "",
    },
  });

  for (const [width, height] of [
    [1440, 900],
    [728, 656],
  ]) {
    const at = `${width}x${height}`;
    const data = interfaceBlockSceneData();
    data.initialMode = "interface";
    // Two names for the block's mid-height, as a comparator's two halves
    // give it, and two for its centre line.
    data.interface.landmarks = [
      landmark("left_mid", [-3000, 1500, 3000, 1500]),
      landmark("right_mid", [-3000, 1500, 3000, 1500]),
      landmark("centre", [0, 0, 0, 3000]),
      landmark("axis", [0, 0, 0, 3000]),
      landmark("low", [-3000, 300, 3000, 300]),
    ];
    const { window, root } = await mountFixture(width, height, data);
    const api = root._layoutView;
    const view = api.view;
    const r = view.ratio;
    const names = ["left_mid", "right_mid", "centre", "axis", "low"];
    const boxes = Object.fromEntries(names.map((n) => [n, boxOf(view, n)]));

    // No badge lies on another, and each is inside the canvas.
    for (let i = 0; i < names.length; i++) {
      for (let j = i + 1; j < names.length; j++) {
        assert.equal(
          overlap(boxes[names[i]], boxes[names[j]]),
          false,
          `${at}: ${names[i]} on ${names[j]}`,
        );
      }
      const b = boxes[names[i]];
      assert.ok(
        b.x0 >= 0 &&
          b.y0 >= 0 &&
          b.x1 <= view.canvas.width &&
          b.y1 <= view.canvas.height,
        `${at}: ${names[i]} inside the canvas`,
      );
    }

    // The first name of a line stands at the line's end; the second is set
    // apart across the line: a horizontal line's under it, in its column,
    // and a vertical line's beside it, in its row.
    const [, lineY] = worldToCanvasPx(view, 3000, 1500);
    const mid = (b) => [(b.x0 + b.x1) * 0.5, (b.y0 + b.y1) * 0.5];
    const [lmX, lmY] = mid(boxes.left_mid);
    const [rmX] = mid(boxes.right_mid);
    assert.ok(Math.abs(lmY - lineY) < 1, `${at}: left_mid on its line`);
    assert.ok(Math.abs(rmX - lmX) < 1, `${at}: right_mid in left_mid's column`);
    assert.ok(
      boxes.right_mid.y0 >= boxes.left_mid.y1 + 3 * r,
      `${at}: right_mid under left_mid`,
    );
    const [cX, cY] = mid(boxes.centre);
    const [, aY] = mid(boxes.axis);
    assert.ok(Math.abs(aY - cY) < 1, `${at}: axis in centre's row`);
    assert.ok(
      boxes.axis.x0 >= boxes.centre.x1 + 3 * r,
      `${at}: axis beside centre`,
    );
    const [lineX] = worldToCanvasPx(view, 0, 3000);
    assert.ok(Math.abs(cX - lineX) < 1, `${at}: centre over its line`);
    // A landmark with room keeps its place at its line's end.
    const [, lowY] = worldToCanvasPx(view, 3000, 300);
    assert.ok(Math.abs(mid(boxes.low)[1] - lowY) < 1, `${at}: low`);

    // Each name is hit where it is drawn, and its place does not depend on
    // which landmark is selected.
    for (const name of names) {
      const b = boxes[name];
      const hit = api.hitTest((b.x0 + b.x1) * 0.5, (b.y0 + b.y1) * 0.5);
      assert.equal(hit.sel.publicKey, name, `${at}: ${name} hit at its badge`);
    }
    api.select({
      occurrencePath: "",
      resourceKind: "landmark",
      publicKey: "right_mid",
    });
    for (const name of names) {
      const b = boxOf(view, name);
      assert.deepEqual(
        [b.x0, b.y0, b.x1, b.y1],
        [boxes[name].x0, boxes[name].y0, boxes[name].x1, boxes[name].y1],
        `${at}: ${name} stays where it was`,
      );
    }
    window.close();
  }
});

test("Metal is drawn from the stack's bottom to its top: a placed child's pins among the block's shapes, and Interface's pins, whatever their ports' order", async () => {
  // Layers that fill with their own colour on the view's own canvas, so that
  // a fill tells its layer.
  const colours = ["#3ea853", "#3b82f6", "#ec4899"];
  const data = interfaceBlockSceneData();
  data.initialMode = "prop";
  data.layers = data.layers.map((row, i) => {
    const next = row.slice();
    next[3] = colours[i];
    next[6] = null; // No stipple.
    next[9] = 0; // Not transparent.
    return next;
  });
  // X1's pin is on m2 and X2's on m1: the higher layer is declared first.
  data.childBoundaries[0].ports[0].pins[0].layer = "m2";
  data.childBoundaries[1].ports[0].pins[0].layer = "m1";
  // The block's own ports too: `a` on m2 before `vdd` on m1.
  data.interface.ports.reverse();
  const { window, root } = await mountFixture(1000, 600, data);
  const api = root._layoutView;
  const view = api.view;
  const ctx = view.context;
  assert.deepEqual(
    Array.from(view.data.layers, (layer) => layer.name),
    ["diff", "m1", "m2"],
  );

  // What a redraw fills, in order: a child's pin (its polygon by the
  // even-odd rule in Proportional, its box in Logical) or the block's own
  // shapes, each with its layer, and the veil that a focus draws.
  const fills = (redraw) => {
    const seen = [];
    const fill = ctx.fill.bind(ctx);
    const fillRect = ctx.fillRect.bind(ctx);
    const layerOf = () => colours.indexOf(String(ctx.fillStyle).toLowerCase());
    ctx.fill = (...args) => {
      const layer = layerOf();
      if (layer >= 0) {
        seen.push({ who: args[0] === "evenodd" ? "child" : "block", layer });
      }
      return fill(...args);
    };
    ctx.fillRect = (x, y, w, h) => {
      const layer = layerOf();
      if (w === view.canvas.width && h === view.canvas.height) {
        if (ctx.globalAlpha < 1) seen.push({ who: "veil", layer: -1 });
      } else if (layer >= 0) {
        seen.push({ who: "child", layer });
      }
      return fillRect(x, y, w, h);
    };
    redraw();
    ctx.fill = fill;
    ctx.fillRect = fillRect;
    return seen;
  };
  // Bottom to top, and on one layer the children's pins under the block's
  // shapes.
  const stacked = (seen, what) => {
    for (let i = 1; i < seen.length; i++) {
      const a = seen[i - 1];
      const b = seen[i];
      assert.ok(
        a.layer < b.layer ||
          (a.layer === b.layer && !(a.who === "block" && b.who === "child")),
        `${what}: ${a.who} on ${a.layer} before ${b.who} on ${b.layer}`,
      );
    }
  };
  const children = (seen) =>
    seen.filter((f) => f.who === "child").map((f) => f.layer);

  for (const mode of ["prop", "logical"]) {
    api.setMode(mode, true);
    const idle = fills(() => api.pin(null));
    assert.deepEqual(children(idle), [1, 2], `${mode}: m1 pin, then m2`);
    assert.ok(
      idle.some((f) => f.who === "block" && f.layer === 2),
      `${mode}: the block draws m2 shapes`,
    );
    assert.ok(
      idle.some((f) => f.who === "block" && f.layer < 2),
      `${mode}: the block draws shapes under m2`,
    );
    stacked(idle, mode);
    // The block's m2 shapes are drawn after the child's m1 pin, not under
    // it.
    assert.ok(
      idle.findIndex((f) => f.who === "block" && f.layer === 2) >
        idle.findIndex((f) => f.who === "child" && f.layer === 1),
      `${mode}: the block's m2 over the child's m1`,
    );

    // Under a focus: the pin it leaves under the veil, the pin it lights
    // over it, each among its pass's shapes in the stack's order.
    const lit = fills(() =>
      api.select({
        occurrencePath: "X2",
        resourceKind: "pin",
        publicKey: "a",
      }),
    );
    const veil = lit.findIndex((f) => f.who === "veil");
    assert.ok(veil > 0, `${mode}: the focus draws its veil`);
    assert.deepEqual(children(lit.slice(0, veil)), [2], `${mode}: X1 dimmed`);
    assert.deepEqual(children(lit.slice(veil + 1)), [1], `${mode}: X2 lit`);
    stacked(lit.slice(0, veil), `${mode} under the veil`);
    stacked(lit.slice(veil + 1), `${mode} over the veil`);
    // Each pin is hit as before: the target does not depend on the order.
    const pins = view.hitTargets.filter(
      (t) => t.sel && t.sel.resourceKind === "pin" && t.sel.occurrencePath,
    );
    assert.deepEqual(
      Array.from(
        pins,
        (t) => `${t.sel.occurrencePath}.${t.sel.publicKey}`,
      ).sort(),
      ["X1.y", "X2.a"],
      `${mode}: one target for each child pin`,
    );
    api.select(null);
  }

  // Interface: its pins' targets are pushed as the pins are drawn. `a` on
  // m2 is declared first and drawn last.
  const pinOrder = () =>
    Array.from(
      view.hitTargets.filter((t) => t.hitType === "pin-loops"),
      (t) => `${t.sel.publicKey}@${t.rank}`,
    );
  api.setMode("interface", true);
  assert.deepEqual(pinOrder(), ["vdd:left@1", "vdd:right@1", "a@2"]);
  // Under a focus the pins it leaves are drawn first and the ones it lights
  // after, each in the stack's order.
  api.select({ occurrencePath: "", resourceKind: "port", publicKey: "vdd" });
  assert.deepEqual(pinOrder(), ["a@2", "vdd:left@1", "vdd:right@1"]);
  api.select({ occurrencePath: "", resourceKind: "pin", publicKey: "a" });
  assert.deepEqual(pinOrder(), ["vdd:left@1", "vdd:right@1", "a@2"]);
  // Where `a` crosses `vdd.left` the smaller pin is hit, as before.
  api.select(null);
  // The place is clear of `vdd.left`'s label, which a click would pin
  // `vdd.left` on.
  const [ox, oy] = worldToCanvasPx(view, -1950, 2450);
  assert.equal(api.hitTest(ox, oy).sel.publicKey, "a");
  window.close();
});

// A comparator as its Logical and Proportional scene holds it: two placed
// buffers, `XL` and `XR`, mirrored about the cell's centre line. Each has
// vertical pins on m1 (`a`, `vdd.left`, `vdd.right`, and `vss.right`, which
// is violated and unattached), a horizontal `vdd.bus` on m2 from its left edge
// to its right, and a horizontal landmark `rails_mid` across it. A via of the
// block's lands on `XL.vdd.left`. Each pin's metal is among the scene's
// shapes once, as its child's. The block's own `vdd.left` and `vdd.right`
// forward `XL.vdd.left` and `XR.vdd.right`.
function comparatorSceneData() {
  const data = interfaceBlockSceneData();
  const sel = (occurrencePath, resourceKind, publicKey) => ({
    occurrencePath,
    resourceKind,
    publicKey,
  });
  const inspector = (rule, status) => ({
    rule,
    source: "",
    owner: "cmp",
    units: "nm",
    status,
    detail: "",
  });
  const net = (name) => ({
    name,
    role: "SIG",
    dir: "",
    color: "#38bdf8",
    mate: "",
    rules: [],
    devices: ["XL", "XR"],
  });
  data.nets = [data.nets[0], net("vdd"), net("al"), net("ar"), net("vss")];
  const netIndex = (name) => data.nets.findIndex((n) => n.name === name);
  const device = (name, lBox) => ({
    name,
    kind: "CELL",
    summary: "buf",
    row: name === "XL" ? "left_buf" : "right_buf",
    nets: ["vdd", "vss"],
    mate: "",
    matched: false,
    lBox,
    pBox: lBox.map((v) => v * 30),
    detail: `Placed child ${name}.`,
  });
  data.devices = [
    data.devices[0],
    device("XL", [-95, 5, -5, 95]),
    device("XR", [5, 5, 95, 95]),
  ];
  // Logical runs 30 nm a unit here, so a box is given once.
  const physical = (box) => box.map((v) => v * 30);
  const mirrored = ([x0, y0, x1, y1]) => [-x1, y0, -x0, y1];
  const centre = ([x0, y0, x1, y1]) => [(x0 + x1) / 2, (y0 + y1) / 2];
  const ring = ([x0, y0, x1, y1]) => [
    [x0, y0],
    [x1, y0],
    [x1, y1],
    [x0, y1],
  ];
  const flat = ([x0, y0, x1, y1]) => [x0, y0, x1, y0, x1, y1, x0, y1];
  data.morph = [];
  data.lPolys = [];
  data.pPolys = [];
  delete data.lMerged;
  delete data.pMerged;
  data.labels = [];
  data.colHeaders = [];
  data.trackHeaders = [];
  data.rowHeaders = [];
  // The via on `XL.vdd.left`, an entity of the routing scene.
  const viaAt = [-67, 80];
  data.entities.push({
    name: "t_vdd_l.vdd/left_buf.XL.vdd.left.via",
    kind: "via",
    title: "Via `t_vdd_l.vdd/left_buf.XL.vdd.left.via` (m1 ↔ m2, vdd)",
    source: "cmp.stk:41",
    net: netIndex("vdd"),
    device: null,
    layer: 2,
    anchored: true,
    freedom: "anchored",
    lBox: [viaAt[0] - 5, viaAt[1] - 5, viaAt[0] + 5, viaAt[1] + 5],
    pBox: physical([viaAt[0] - 5, viaAt[1] - 5, viaAt[0] + 5, viaAt[1] + 5]),
    detail: "Via onto XL.vdd.left.",
    statements: [],
    overlays: [],
  });
  const viaEntity = data.entities.length - 1;
  data.vias = [
    {
      entity: viaEntity,
      kind: "via",
      freeX: false,
      colVia: false,
      way: "1",
      noEndPad: false,
      lx: viaAt[0],
      ly: viaAt[1],
      px: viaAt[0] * 30,
      py: viaAt[1] * 30,
      net: netIndex("vdd"),
    },
  ];
  const child = (instance, deviceIndex, place) => {
    const pin = (port, key, parentNet, layer, box, extra = {}) => {
      const lBox = place(box);
      const pBounds = physical(lBox);
      const layerIndex = data.layerIndices[layer][0];
      // The pin's metal, once among the scene's shapes, as its child's.
      data.morph.push([
        layerIndex,
        ...lBox,
        ...pBounds,
        netIndex(parentNet),
        deviceIndex,
        null,
      ]);
      const poly = (b) => [
        layerIndex,
        [flat(b)],
        netIndex(parentNet),
        deviceIndex,
        null,
      ];
      data.lPolys.push(poly(lBox));
      data.pPolys.push(poly(pBounds));
      return {
        key,
        displayName: key ? `${port}.${key}` : port,
        layer,
        optionalPin: false,
        accessRole: "required_access",
        straightOrientation: layer === "m2" ? "horizontal" : "vertical",
        selectionKey: sel(instance, "pin", key ? `${port}:${key}` : port),
        pLoops: [ring(pBounds)],
        pHitRects: [pBounds],
        pBounds,
        pAnchor: centre(pBounds),
        lBox,
        lAnchor: centre(lBox),
        designated: null,
        incidentalEdgeSides: [],
        origins: [],
        attachments: [],
        unoccupiedMetalPresent: true,
        labelText: key ? `${port}.${key}` : `${port} (${parentNet})`,
        labelPlacement: "inline",
        leaderL: null,
        status: "covered_by_public_requirement",
        inspector: inspector("pin", "covered_by_public_requirement"),
        ...extra,
      };
    };
    const port = (childPort, parentNet, pins) => ({
      childPort,
      parentNet,
      parentNetIndex: netIndex(parentNet),
      group: "",
      canLeaveOpen: false,
      singleUnnamedPin: pins.length === 1 && pins[0].key === "",
      selectionKey: sel(instance, "port", childPort),
      obligationStatus: "covered_by_public_requirement",
      pins,
      policyRows: [],
      inspector: inspector("child_port", "covered_by_public_requirement"),
    });
    const input = instance === "XL" ? "al" : "ar";
    const attachment =
      instance === "XL"
        ? [
            {
              kind: "via",
              layer: "m1",
              parentNet: "vdd",
              pRect: physical([-70, 78, -64, 82]),
              lPoint: viaAt,
              cutCount: 2,
              padRects: [physical([-70, 78, -64, 82])],
              cutRects: [],
            },
          ]
        : [];
    const lOutline = place([-95, 5, -5, 95]);
    const lLine = place([-95, 60, -5, 60]);
    return {
      instance,
      row: instance === "XL" ? "left_buf" : "right_buf",
      targetLabel: "//blocks/buf:buf",
      topCell: "buf",
      x: lOutline[0] * 30,
      y: lOutline[1] * 30,
      rotation: 0,
      mirror: instance === "XR",
      lOutline,
      pOutline: physical(lOutline),
      selectionKey: sel(instance, "instance", instance),
      abuttingEdges: [],
      landmarks: [
        {
          name: "rails_mid",
          axis: "horizontal",
          lLine,
          pLine: physical(lLine),
          promisedCoincident: true,
          selectionKey: sel(instance, "landmark", "rails_mid"),
          publishedPosition: null,
          inspector: inspector("landmark", "passed"),
        },
      ],
      portGroups: [],
      ports: [
        port("a", input, [pin("a", "", input, "m1", [-88, 5, -82, 95])]),
        port("vdd", "vdd", [
          pin("vdd", "left", "vdd", "m1", [-70, 5, -64, 95], {
            attachments: attachment,
          }),
          pin("vdd", "right", "vdd", "m1", [-30, 5, -24, 95]),
          pin("vdd", "bus", "vdd", "m2", [-95, 40, -5, 46]),
        ]),
        port("vss", "vss", [
          pin("vss", "right", "vss", "m1", [-16, 5, -10, 95], {
            status: "violated",
            inspector: inspector("pin", "violated"),
          }),
        ]),
      ],
      continuedRoutes: [],
      detailIndicators: [],
      hasWarning: false,
      inspector: inspector("child_boundary", "satisfied_locally"),
    };
  };
  data.childBoundaries = [
    child("XL", 1, (box) => box),
    child("XR", 2, mirrored),
  ];
  // XR is XL mirrored, so its pins' keys are mirrored too: its `left` lies
  // on its right. The block's own pins forward the outer one of each child.
  const [vddLeft, vddRight] = data.interface.ports[0].pins;
  vddLeft.origins = [{ instance: "XL", port: "vdd", pinKey: "left" }];
  vddRight.origins = [{ instance: "XR", port: "vdd", pinKey: "left" }];
  return { data, viaEntity };
}

// The texts of the child pin labels that the scene drew, each as
// `<instance> <text>`, sorted.
function childLabelTexts(view) {
  return Array.from(
    view.childLabelBoxes,
    (b) => `${b.instance} ${b.text}`,
  ).sort();
}

test("Sweeping the pointer across a placed child in Logical and Proportional hovers nothing and leaves the canvas as it is, and a click pins the pin under it", async () => {
  const { data, viaEntity } = comparatorSceneData();
  const { window, root } = await mountFixture(1000, 600, data);
  const api = root._layoutView;
  const view = api.view;
  const scroller = root.querySelector(".scroller");
  const pointer = (type, [px, py]) =>
    scroller.dispatchEvent(
      new window.MouseEvent(type, { clientX: px, clientY: py, bubbles: true }),
    );
  const pinnedKey = () => {
    const pinned = api.getSelection();
    return pinned ? `${pinned.occurrencePath} ${pinned.publicKey}` : null;
  };

  for (const mode of ["logical", "prop"]) {
    api.setMode(mode, true);
    await tick(window);
    // A point of the scene, given in Logical units.
    const at = (lx, ly) =>
      mode === "logical"
        ? worldToCanvasPx(view, lx, ly)
        : worldToCanvasPx(view, lx * 30, ly * 30);
    const resting = canvasBytes(view);

    // Across XL and XR at three heights: over the vertical pins and the
    // gaps between them, along `vdd.bus`, and along `rails_mid`.
    const [x0] = at(-98, 0);
    const [x1] = at(98, 0);
    for (const ly of [20, 43, 60]) {
      const [, py] = at(0, ly);
      for (let px = x0; px <= x1; px += 2) {
        pointer("mousemove", [px, py]);
        assert.equal(
          view.hover,
          null,
          `${mode}: no hover at (${px}, ${py}) on the sweep at y = ${ly}`,
        );
      }
    }
    await tick(window);
    assert.ok(
      resting.equals(canvasBytes(view)),
      `${mode}: the sweep leaves every pixel as it was`,
    );
    // The cursor still says that a click on a pin does something.
    pointer("mousemove", at(-50, 43));
    assert.equal(view.hover, null);
    assert.equal(view.hoverHit, true, `${mode}: a pin shows a click's cursor`);
    pointer("mousemove", at(-50, 20));
    assert.equal(view.hoverHit, false, `${mode}: empty interior shows none`);

    // A click pins the pin under it, its mating metal or its line, with no
    // hover on the way; a second click on it unpins it.
    for (const [point, key, labels] of [
      [at(-50, 43), "XL vdd:bus", ["XL vdd.bus"]],
      [at(-85, 20), "XL a", ["XL a (al)"]],
      [at(50, 43), "XR vdd:bus", ["XR vdd.bus"]],
      [at(-50, 60), "XL rails_mid", []],
    ]) {
      pointer("mousemove", point);
      pointer("click", point);
      await tick(window);
      assert.equal(pinnedKey(), key, `${mode}: a click pins ${key}`);
      assert.equal(view.hover, null, `${mode}: pinning ${key} hovers nothing`);
      assert.deepEqual(
        childLabelTexts(view),
        labels,
        `${mode}: pinning ${key} labels what it pins`,
      );
      // The pointer moves on over the pinned pin: still no hover.
      pointer("mousemove", [point[0] + 2, point[1]]);
      assert.equal(view.hover, null);
      pointer("click", point);
      await tick(window);
      assert.equal(pinnedKey(), null, `${mode}: a second click unpins ${key}`);
    }
    assert.ok(
      resting.equals(canvasBytes(view)),
      `${mode}: unpinned, the scene is as it was at rest`,
    );

    // The explicit targets are hovered as before: the via on XL.vdd.left,
    // which dims the scene, and the child's name in its corner.
    pointer("mousemove", at(-67, 80));
    await tick(window);
    assert.deepEqual(plainObj(view.hover), {
      kind: "entity",
      index: viaEntity,
    });
    assert.equal(
      resting.equals(canvasBytes(view)),
      false,
      `${mode}: hovering the via dims the scene`,
    );
    const name = view.hitTargets.find(
      (ht) => ht.kind === "selection" && ht.sel.resourceKind === "instance",
    );
    assert.ok(name && !name.clickOnly, "the child's name is a hover target");
    // It is hit where the name is drawn, a few letters wide, and no further
    // over the child's pins.
    assert.ok(
      name.x1 - name.x0 < 40,
      `${mode}: the name's target is the name's width: ${name.x1 - name.x0}`,
    );
    pointer("mousemove", [(name.x0 + name.x1) / 2, (name.y0 + name.y1) / 2]);
    await tick(window);
    assert.equal(view.hover?.sel?.resourceKind, "instance");
    pointer("mousemove", at(-50, 20));
    await tick(window);
    assert.equal(view.hover, null);
    assert.ok(resting.equals(canvasBytes(view)));
  }
  window.close();
});

test("A placed child's pins are labelled by the focus alone: none at rest in Logical and Proportional, and those that a child, a net, a port, a pin or a via lights", async () => {
  const { data, viaEntity } = comparatorSceneData();
  const { window, root } = await mountFixture(1000, 600, data);
  const api = root._layoutView;
  const view = api.view;
  const rec = recordCanvas(root);
  const VIOLATED = "#f87171";
  const allOf = (instance) => [
    `${instance} a (${instance === "XL" ? "al" : "ar"})`,
    `${instance} vdd.bus`,
    `${instance} vdd.left`,
    `${instance} vdd.right`,
    `${instance} vss.right`,
  ];
  const pinLabel = /^(a \(a[lr]\)|vdd\.(left|right|bus)|vss\.right)$/;

  for (const mode of ["logical", "prop"]) {
    api.setMode(mode, true);
    await tick(window);
    rec.clear();
    api.pin(null);
    // At rest: each child's name in its corner, the mark on the violated
    // pin, and no pin's label.
    assert.deepEqual(childLabelTexts(view), [], `${mode}: no label at rest`);
    const texts = rec.texts.map((t) => t.text);
    assert.deepEqual(
      texts.filter((t) => pinLabel.test(t)),
      [],
      `${mode}: no pin's label is drawn at rest`,
    );
    assert.ok(texts.includes("XL"), `${mode}: XL's name is drawn`);
    assert.ok(texts.includes("XR · mirrored"), `${mode}: XR's name is drawn`);
    assert.ok(
      rec.strokes.some((st) => st.style === VIOLATED),
      `${mode}: the violated pin keeps its mark at rest`,
    );

    // A child, pinned as a device: its pins, none of its sibling's.
    api.pin({ kind: "device", index: 1 });
    assert.deepEqual(childLabelTexts(view), allOf("XL"), `${mode}: device XL`);
    // The labels stand clear of one another.
    const boxes = view.childLabelBoxes;
    for (let i = 0; i < boxes.length; i++) {
      for (let j = i + 1; j < boxes.length; j++) {
        const [a, b] = [boxes[i], boxes[j]];
        assert.ok(
          a.x1 <= b.x0 || b.x1 <= a.x0 || a.y1 <= b.y0 || b.y1 <= a.y0,
          `${mode}: ${a.text} and ${b.text} do not overlap`,
        );
      }
    }
    // The child's own selection, as the Iface tab's row pins it.
    api.select({
      occurrencePath: "XR",
      resourceKind: "instance",
      publicKey: "XR",
    });
    assert.deepEqual(childLabelTexts(view), allOf("XR"), `${mode}: child XR`);
    // A net: every child pin on it, whether the net is a port of the
    // block's (`vdd`, whose own pins forward two of the six) or not (`al`).
    const netNamed = (name) => data.nets.findIndex((n) => n.name === name);
    const onVdd = [
      "XL vdd.bus",
      "XL vdd.left",
      "XL vdd.right",
      "XR vdd.bus",
      "XR vdd.left",
      "XR vdd.right",
    ];
    api.pin({ kind: "net", index: netNamed("al") });
    assert.deepEqual(childLabelTexts(view), ["XL a (al)"], `${mode}: net al`);
    api.pin({ kind: "net", index: netNamed("vdd") });
    assert.deepEqual(childLabelTexts(view), onVdd, `${mode}: net vdd`);
    // A port of the block's: the child pins on its net.
    api.select({ occurrencePath: "", resourceKind: "port", publicKey: "vdd" });
    assert.deepEqual(childLabelTexts(view), onVdd, `${mode}: port vdd`);
    // A pin of the block's: the child pin that it forwards.
    api.select({
      occurrencePath: "",
      resourceKind: "pin",
      publicKey: "vdd:left",
    });
    assert.deepEqual(
      childLabelTexts(view),
      ["XL vdd.left"],
      `${mode}: the block's pin vdd.left`,
    );
    // A child's port, and one pin of it.
    api.select({
      occurrencePath: "XL",
      resourceKind: "port",
      publicKey: "vdd",
    });
    assert.deepEqual(
      childLabelTexts(view),
      ["XL vdd.bus", "XL vdd.left", "XL vdd.right"],
      `${mode}: child port XL.vdd`,
    );
    api.select({
      occurrencePath: "XR",
      resourceKind: "pin",
      publicKey: "vdd:bus",
    });
    assert.deepEqual(childLabelTexts(view), ["XR vdd.bus"], `${mode}: a pin`);
    // A via, hovered: the pin it lands on, in the pin's own colours.
    api.select(null);
    view.hover = { kind: "entity", index: viaEntity };
    rec.clear();
    api.pin(null);
    assert.deepEqual(childLabelTexts(view), ["XL vdd.left"], `${mode}: a via`);
    assert.deepEqual(
      rec.texts.filter((t) => t.text === "vdd.left").map((t) => t.style),
      ["#e2e8f0"],
      `${mode}: the label of the pin under a via is not gold`,
    );
    // A routing item that lands on no pin labels none.
    view.hover = { kind: "entity", index: 1 };
    api.pin(null);
    assert.deepEqual(childLabelTexts(view), [], `${mode}: a track`);
    view.hover = null;
    api.pin(null);
    assert.deepEqual(childLabelTexts(view), [], `${mode}: at rest again`);
  }

  // The lists light what they name: a child's row in Devices shows the
  // child's labels while the pointer is on it, and keeps them once clicked.
  root.querySelector('.tabs button[data-tab="devices"]').click();
  await tick(window);
  const row = Array.from(root.querySelectorAll(".panel .row-btn")).find(
    (b) => b.querySelector(".main-lbl")?.textContent === "XL",
  );
  assert.ok(row, "the Devices tab lists XL");
  row.dispatchEvent(new window.MouseEvent("mouseenter"));
  await tick(window);
  assert.deepEqual(childLabelTexts(view), allOf("XL"), "Devices row hovered");
  row.dispatchEvent(new window.MouseEvent("mouseleave"));
  await tick(window);
  assert.deepEqual(childLabelTexts(view), [], "Devices row left");
  row.click();
  await tick(window);
  assert.deepEqual(childLabelTexts(view), allOf("XL"), "Devices row clicked");
  window.close();
});

test("Logical <-> Proportional carries a focused child's labels through every frame", async () => {
  const { data } = comparatorSceneData();
  const { window, root } = await mountFixture(1000, 600, data);
  const api = root._layoutView;
  const view = api.view;
  api.pin({ kind: "device", index: 1 });
  const atLogical = childLabelTexts(view);
  assert.equal(atLogical.length, 5);
  const frames = manualFrames(window);
  for (const target of ["prop", "logical"]) {
    api.setMode(target, false);
    assert.equal(view.animating, true);
    frames.step(0);
    for (const ms of [45, 135, 225, 315, 405, 440]) {
      frames.step(ms);
      assert.deepEqual(
        childLabelTexts(view),
        atLogical,
        `XL's labels, and no other's, at ${ms} ms toward ${target}`,
      );
    }
    frames.finish();
    assert.equal(view.animating, false);
    assert.deepEqual(childLabelTexts(view), atLogical);
  }
  window.close();
});

test("Interface mode keeps its pins' labels at rest, hovers a pin at its label alone, and pins it by a click on its metal", async () => {
  const { data } = comparatorSceneData();
  data.initialMode = "interface";
  const { window, root } = await mountFixture(1000, 600, data);
  const api = root._layoutView;
  const view = api.view;
  const rec = recordCanvas(root);
  api.pin(null);
  assert.equal(view.mode, "interface");
  const texts = rec.texts.map((t) => t.text);
  for (const label of ["vdd.left", "vdd.right", "a"]) {
    assert.ok(texts.includes(label), `Interface labels ${label} at rest`);
  }
  // What is drawn across the scene is a click's target, and a label a
  // hover's.
  assert.ok(view.hitTargets.length > 0);
  for (const ht of view.hitTargets) {
    assert.equal(
      Boolean(ht.clickOnly),
      ht.hitType === "pin-loops" || ht.hitType === "segment",
      `${ht.id}: ${ht.hitType || "label"}`,
    );
  }
  const label = view.hitTargets.find(
    (ht) => !ht.hitType && ht.sel.publicKey === "vdd:left",
  );
  assert.ok(label, "vdd.left's label is a hover target");
  const labelBox = [label.x0, label.y0, label.x1, label.y1];
  const scroller = root.querySelector(".scroller");
  const pointer = (type, [px, py]) =>
    scroller.dispatchEvent(
      new window.MouseEvent(type, { clientX: px, clientY: py, bubbles: true }),
    );

  // On vdd.left's metal, clear of its label: no hover, and a click's cursor.
  const metal = worldToCanvasPx(view, -1000, 2600);
  assert.ok(
    metal[0] > label.x1 + 4 || metal[0] < label.x0 - 4,
    "the place on the metal is clear of the label",
  );
  const resting = canvasBytes(view);
  pointer("mousemove", metal);
  await tick(window);
  assert.equal(view.hover, null);
  assert.equal(view.hoverHit, true);
  assert.ok(resting.equals(canvasBytes(view)), "the scene is as it was");

  // On the label: the pin is hovered, and the label stays where it is.
  pointer("mousemove", [(label.x0 + label.x1) / 2, (label.y0 + label.y1) / 2]);
  await tick(window);
  assert.equal(view.hover?.sel?.publicKey, "vdd:left");
  const hovered = view.hitTargets.find(
    (ht) => !ht.hitType && ht.sel.publicKey === "vdd:left",
  );
  assert.deepEqual([hovered.x0, hovered.y0, hovered.x1, hovered.y1], labelBox);
  assert.equal(resting.equals(canvasBytes(view)), false, "the hover is shown");

  // A click on the metal pins the pin, with no hover.
  pointer("mousemove", metal);
  await tick(window);
  assert.equal(view.hover, null);
  pointer("click", metal);
  await tick(window);
  assert.deepEqual(plainObj(api.getSelection()), {
    occurrencePath: "",
    resourceKind: "pin",
    publicKey: "vdd:left",
  });
  assert.equal(view.hover, null);
  window.close();
});

test("A comparator's Logical and Proportional views draw one horizontal vdd.bus bar in each child, where its pin stands", async () => {
  // The bars along a column of the canvas inside a child: the runs of rows,
  // at least four pixels tall, whose pixel is not the child's empty
  // interior's. A landmark's dashed line is thinner.
  const barsIn = (view, mode, lx) => {
    const at = (x, y) =>
      mode === "logical"
        ? worldToCanvasPx(view, x, y)
        : worldToCanvasPx(view, x * 30, y * 30);
    const [px, top] = at(lx, 93);
    const [, bottom] = at(lx, 7);
    const empty = readCanvasPixel(view, ...at(lx, 20));
    const runs = [];
    let start = null;
    for (let py = top; py <= bottom + 1; py++) {
      const pixel = py <= bottom ? readCanvasPixel(view, px, py) : empty;
      const drawn = pixel.some((v, i) => v !== empty[i]);
      if (drawn && start === null) start = py;
      if (!drawn && start !== null) {
        if (py - start >= 4) runs.push([start, py - 1]);
        start = null;
      }
    }
    return { runs, at };
  };
  const check = async (data, expected, what) => {
    const { window, root } = await mountFixture(1000, 600, data);
    const api = root._layoutView;
    const view = api.view;
    for (const mode of ["logical", "prop"]) {
      api.setMode(mode, true);
      await tick(window);
      // A column between XL's `vdd.left` and `vdd.right`, and XR's.
      for (const lx of [-50, 50]) {
        const { runs, at } = barsIn(view, mode, lx);
        assert.equal(
          runs.length,
          expected[mode],
          `${what}, ${mode}, x = ${lx}: bars at rows ${JSON.stringify(runs)}`,
        );
        // The first bar from the bottom is the pin's own.
        const [, busTop] = at(lx, 46);
        const [, busBottom] = at(lx, 40);
        const [y0, y1] = runs.at(-1);
        assert.ok(
          Math.abs(y0 - busTop) <= 2 && Math.abs(y1 - busBottom) <= 2,
          `${what}, ${mode}, x = ${lx}: the bar [${y0}, ${y1}] is the pin's [${busTop}, ${busBottom}]`,
        );
      }
    }
    window.close();
  };

  const { data } = comparatorSceneData();
  await check(data, { logical: 1, prop: 1 }, "each pin once");

  // The scene as it was given before: each bus a second time as a row
  // contact's pad of no device, which Logical placed above the pin and past
  // the child's inner edge, and Proportional on the pin itself.
  const { data: ghosted } = comparatorSceneData();
  const flat = ([x0, y0, x1, y1]) => [x0, y0, x1, y0, x1, y1, x0, y1];
  for (const [lGhost, pBus] of [
    [
      [-95, 70, 1, 76],
      [-2850, 1200, -150, 1380],
    ],
    [
      [-1, 70, 95, 76],
      [150, 1200, 2850, 1380],
    ],
  ]) {
    ghosted.morph.push([2, ...lGhost, ...pBus, 1, null, null]);
    ghosted.lPolys.push([2, [flat(lGhost)], 1, null, null]);
    ghosted.pPolys.push([2, [flat(pBus)], 1, null, null]);
  }
  await check(ghosted, { logical: 2, prop: 1 }, "with a row contact's pad");
});

test("A host focus leaves Interface mode for Mask where Interface draws nothing of it, as from Logical", async () => {
  // `busy` is a port with drawn pins. `int_bus` is an internal net: it has
  // shapes in the mask and no pin in Interface.
  const sceneData = () => {
    const data = sampleInterfaceSceneData();
    const intBus = data.nets.findIndex((n) => n.name === "int_bus");
    assert.ok(intBus >= 0);
    data.maskPolys.push([
      1,
      [[2200, 200, 2300, 200, 2300, 1000, 2200, 1000]],
      intBus,
      null,
      null,
      null,
    ]);
    return data;
  };
  const mount = async (initialMode) => {
    const data = sceneData();
    data.initialMode = initialMode;
    const { window, root } = await mountFixture(640, 480, data, {
      shadow: true,
    });
    const api = root._layoutView;
    assert.equal(api.view.mode, initialMode);
    // The result's arrays are of the fixture window's realm: a plain copy
    // compares with this one's.
    const focus = (spec, options) =>
      JSON.parse(JSON.stringify(api.focus(spec, options)));
    return { window, focus, view: api.view };
  };

  // An internal net: from Interface the focus goes to Mask and shows it, with
  // the result that the same call gives from Logical.
  const fromInterface = await mount("interface");
  const internal = fromInterface.focus({ nets: ["int_bus"] });
  assert.equal(fromInterface.view.mode, "mask");
  assert.deepEqual(internal.shown.nets, ["int_bus"]);
  assert.deepEqual(internal.missing.nets, []);
  assert.deepEqual([...fromInterface.view.pinned.netNames], ["int_bus"]);
  const fromLogical = await mount("logical");
  const logical = fromLogical.focus({ nets: ["int_bus"] });
  assert.equal(fromLogical.view.mode, "mask");
  assert.deepEqual(logical, internal);
  fromLogical.window.close();
  fromInterface.window.close();

  // A port's net stays in Interface, which draws its pins.
  const port = await mount("interface");
  const shownPort = port.focus({ nets: ["busy"] });
  assert.equal(port.view.mode, "interface");
  assert.deepEqual(shownPort.shown.nets, ["busy"]);
  assert.deepEqual(shownPort.missing.nets, []);
  // On a layer where the port has a pin it stays too, and on one where it
  // has none it goes to Mask, which has the net's shapes on that layer.
  const pinLayer = port.view.data.interface.ports.find((p) => p.name === "busy")
    .pins[0].layer;
  const onPinLayer = port.focus({ nets: ["busy"], layer: pinLayer });
  assert.equal(port.view.mode, "interface");
  assert.deepEqual(onPinLayer.shown.nets, ["busy"]);
  assert.equal(onPinLayer.shown.layer, pinLayer);
  port.window.close();

  // One internal net beside a port's takes the whole focus to Mask, where
  // both are shown.
  const mixed = await mount("interface");
  const both = mixed.focus({ nets: ["busy", "int_bus"] });
  assert.equal(mixed.view.mode, "mask");
  assert.deepEqual(both.shown.nets, ["busy", "int_bus"]);
  assert.deepEqual(both.missing.nets, []);
  mixed.window.close();

  // A name that the layout has no net of is missing in every mode, and moves
  // nothing.
  const unknown = await mount("interface");
  const none = unknown.focus({ nets: ["no_such_net"] });
  assert.equal(unknown.view.mode, "interface");
  assert.deepEqual(none.shown.nets, []);
  assert.deepEqual(none.missing.nets, ["no_such_net"]);
  unknown.window.close();

  // A caller that names the mode keeps it: the internal net is missing in
  // Interface, as Interface draws nothing of it.
  const kept = await mount("interface");
  const preserved = kept.focus({ nets: ["int_bus"] }, { preserveMode: true });
  assert.equal(kept.view.mode, "interface");
  assert.deepEqual(preserved.shown.nets, []);
  assert.deepEqual(preserved.missing.nets, ["int_bus"]);
  kept.window.close();
});
