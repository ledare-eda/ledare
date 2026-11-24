// Tests of the GDS view's script, gds_view.js, under Node with no browser: the
// script runs in a global context of its own, as a page runs it, with a
// document whose current script stands in its view's root element, and draws
// on a canvas's 2D context that records the calls made on it.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { URL } from "node:url";
import vm from "node:vm";

const SCRIPT = new URL("gds_view.js", import.meta.url);

// A 2D context of a canvas of the size given, which records each method
// called on it, with its arguments, and each property set, with its value.
function recordingContext(width, height) {
  const calls = [];
  const context = new Proxy(
    { canvas: { width, height } },
    {
      get: (target, name) =>
        target[name] ?? ((...args) => calls.push([name, ...args])),
      set: (target, name, value) => calls.push([name + "=", value]) > 0,
    },
  );
  return { context, calls };
}

// A script element that stands in a view's root element, which holds its
// data and a canvas with the 2D context given.
function scriptInRoot(data, context) {
  const children = {
    'script[type="application/json"]': { textContent: JSON.stringify(data) },
    canvas: { getContext: (kind) => (kind === "2d" ? context : null) },
  };
  return {
    parentElement: { querySelector: (selector) => children[selector] ?? null },
  };
}

// Runs the script in the global context given, as a page runs it, with the
// script element given as the document's current script.
function runScript(globals, currentScript) {
  globals.document.currentScript = currentScript;
  vm.runInContext(readFileSync(SCRIPT, "utf8"), globals, {
    filename: SCRIPT.pathname,
  });
}

test("draws a box as one rectangle, the layout's y upward", () => {
  const { context, calls } = recordingContext(100, 100);
  const globals = vm.createContext({ document: {} });

  runScript(globals, scriptInRoot({ boxes: [[10, 20, 40, 30]] }, context));

  assert.deepEqual(calls, [["fillRect", 10, 70, 30, 10]]);
});

test("defines no global name, and leaves the host's own alone", () => {
  const { context, calls } = recordingContext(100, 100);
  const host = { draw: "the host's" };
  const globals = vm.createContext({ document: {}, ledareGdsView: host });

  runScript(globals, scriptInRoot({ boxes: [[0, 0, 5, 5]] }, context));

  assert.deepEqual(calls, [["fillRect", 0, 95, 5, 5]]);
  assert.deepEqual(Object.keys(globals), ["document", "ledareGdsView"]);
  assert.equal(globals.ledareGdsView, host);
  assert.deepEqual(host, { draw: "the host's" });
});

test("each of two views in a page draws its own, from where it stands", () => {
  const first = recordingContext(100, 100);
  const second = recordingContext(50, 50);
  const globals = vm.createContext({ document: {} });

  runScript(globals, scriptInRoot({ boxes: [[0, 0, 5, 5]] }, first.context));
  runScript(globals, scriptInRoot({ boxes: [[1, 2, 3, 4]] }, second.context));

  assert.deepEqual(first.calls, [["fillRect", 0, 95, 5, 5]]);
  assert.deepEqual(second.calls, [["fillRect", 1, 46, 2, 2]]);
  assert.deepEqual(Object.keys(globals), ["document"]);
});
