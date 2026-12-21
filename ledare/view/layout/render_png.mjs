// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Renders a layout_view HTML page headlessly to PNG using jsdom +
// @napi-rs/canvas (docs/proposals/done/routing_view.md, "Static output for agents").
//
// Usage:
//   node render_png.mjs --html=<page.html> --output=<out.png>
//       [--mode=interface|logical|prop|mask] [--width=960] [--height=640]
//       [--focus=<json>]

import fs from "node:fs";
import path from "node:path";
import process from "node:process";

import { DOMMatrix, createCanvas } from "@napi-rs/canvas";
import { JSDOM } from "jsdom";

function parseArgs(argv) {
  const opts = {
    html: null,
    output: null,
    mode: null,
    width: 960,
    height: 640,
    focus: null,
  };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg.startsWith("--html=")) opts.html = arg.slice(7);
    else if (arg.startsWith("--output=")) opts.output = arg.slice(9);
    else if (arg.startsWith("--mode=")) opts.mode = arg.slice(7);
    else if (arg.startsWith("--width="))
      opts.width = Number(arg.slice(8)) || 960;
    else if (arg.startsWith("--height="))
      opts.height = Number(arg.slice(9)) || 640;
    else if (arg.startsWith("--focus=")) opts.focus = arg.slice(8);
    else if (arg === "--focus" && i + 1 < argv.length) {
      opts.focus = argv[++i];
    } else throw new Error(`unknown argument: ${arg}`);
  }
  if (!opts.html || !opts.output) {
    throw new Error(
      "usage: render_png --html=<page.html> --output=<out.png> [--mode=interface|logical|prop|mask] [--width=960] [--height=640] [--focus=<json>]",
    );
  }
  return opts;
}

function main() {
  const opts = parseArgs(process.argv.slice(2));
  const html = fs.readFileSync(opts.html, "utf8");
  const dom = new JSDOM(html, { runScripts: "outside-only" });
  const { window } = dom;
  const { document } = window;
  window.DOMMatrix = DOMMatrix;
  window.devicePixelRatio = 1;

  const origCreate = document.createElement.bind(document);
  const attachCanvas = (el, w, h) => {
    const backing = createCanvas(w, h);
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
    el.getContext = (type, ctxOpts) => {
      if (type !== "2d") return null;
      const ctx = backing.getContext("2d", ctxOpts);
      if (!ctx._wrappedCreatePattern) {
        const rawCreatePattern = ctx.createPattern.bind(ctx);
        ctx.createPattern = (img, rep) =>
          rawCreatePattern(img && img._backing ? img._backing : img, rep);
        ctx._wrappedCreatePattern = true;
      }
      return ctx;
    };
    Object.defineProperty(el, "clientWidth", {
      value: w,
      configurable: true,
    });
    Object.defineProperty(el, "clientHeight", {
      value: h,
      configurable: true,
    });
    el.getBoundingClientRect = () => ({
      left: 0,
      top: 0,
      right: w,
      bottom: h,
      width: w,
      height: h,
    });
  };

  document.createElement = (tag) => {
    const el = origCreate(tag);
    if (String(tag).toLowerCase() === "canvas") attachCanvas(el, 16, 16);
    return el;
  };

  const root = document.querySelector(".layout-view");
  if (!root) throw new Error("no .layout-view root found in HTML");
  let sr = root.shadowRoot;
  if (!sr) {
    const tpl = root.querySelector(":scope > template[shadowrootmode]");
    if (tpl) {
      sr = root.attachShadow({ mode: "open" });
      sr.appendChild(tpl.content);
      tpl.remove();
    } else {
      sr = root;
    }
  }
  const canvas = sr.querySelector("canvas");
  if (!canvas) throw new Error("missing canvas in HTML");
  Object.defineProperty(root, "clientWidth", {
    value: opts.width + 280,
    configurable: true,
  });
  attachCanvas(canvas, opts.width, opts.height);

  const scripts = root.querySelectorAll("script:not([type])");
  const inlineScript = scripts[scripts.length - 1];
  if (!inlineScript) throw new Error("missing inline layout_view script");
  Object.defineProperty(document, "currentScript", {
    value: inlineScript,
    configurable: true,
  });
  window.eval(inlineScript.textContent);

  if (!root._layoutView) {
    throw new Error("layout_view script failed to mount");
  }
  const viewData = root._layoutView.view.data;
  const requested =
    opts.mode === null
      ? viewData.initialMode
      : opts.mode === "proportional"
        ? "prop"
        : opts.mode;
  if (requested === "interface") {
    if (!viewData.hasInterface) {
      throw new Error(
        "--mode=interface: interface mode is not available in this view",
      );
    }
  } else if (requested === "logical") {
    if (!viewData.hasLogical) {
      throw new Error(
        "--mode=logical: logical mode is not available in this view",
      );
    }
  } else if (requested === "prop") {
    if (!viewData.hasProp) {
      throw new Error(
        "--mode=prop: proportional mode is not available in this view",
      );
    }
  } else if (requested === "mask") {
    if (!viewData.mask) {
      throw new Error("--mode=mask: mask mode is not available in this view");
    }
  } else {
    throw new Error(
      `--mode=${opts.mode}: expected interface, logical, prop, or mask`,
    );
  }
  root._layoutView.setMode(requested, true);
  if (root._layoutView.view.mode !== requested) {
    throw new Error(
      `failed to switch viewer to requested mode '${requested}' (active mode is '${root._layoutView.view.mode}')`,
    );
  }
  if (opts.focus !== null) {
    let spec;
    try {
      spec = JSON.parse(opts.focus);
    } catch (err) {
      throw new Error(`--focus: invalid JSON: ${err.message}`, { cause: err });
    }
    const explicitMode = opts.mode !== null;
    if (explicitMode && requested === "interface") {
      const iface = viewData.interface;
      if (!iface || iface.declarationOnly || !iface.hasGeometry) {
        throw new Error(
          "--mode=interface --focus: interface view has no drawn geometry",
        );
      }
      if (
        (Array.isArray(spec?.devices) && spec.devices.length > 0) ||
        (spec?.cellBoxes !== undefined && spec?.cellBoxes !== null)
      ) {
        throw new Error(
          "--mode=interface --focus: devices and cellBoxes are not available in interface mode; use --mode=mask or --mode=prop",
        );
      }
    } else if (explicitMode && requested === "logical") {
      if (
        (Array.isArray(spec?.boxes) && spec.boxes.length > 0) ||
        (Array.isArray(spec?.points) && spec.points.length > 0) ||
        (spec?.cellBoxes !== undefined && spec?.cellBoxes !== null)
      ) {
        throw new Error(
          "--mode=logical --focus: physical coordinates (boxes, points, cellBoxes) require --mode=interface, --mode=prop, or --mode=mask",
        );
      }
    }
    root._layoutView.focus(
      spec,
      explicitMode ? { preserveMode: true } : undefined,
    );
    if (explicitMode && root._layoutView.view.mode !== requested) {
      throw new Error(
        `--mode=${opts.mode} --focus: focus changed active mode to '${root._layoutView.view.mode}'`,
      );
    }
  }

  const outDir = path.dirname(opts.output);
  if (outDir) fs.mkdirSync(outDir, { recursive: true });
  fs.writeFileSync(opts.output, canvas._backing.toBuffer("image/png"));
}

main();
