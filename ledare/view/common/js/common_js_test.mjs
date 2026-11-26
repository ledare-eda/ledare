// Pure unit tests for ledare/view/common/js helpers (no jsdom needed).

import assert from "node:assert/strict";
import test from "node:test";

import { addListener, clearListeners } from "./listeners.mjs";
import {
  closestAcrossShadows,
  containsAcrossShadows,
  deepActiveElement,
  hasMultipleMatchesAcrossShadows,
} from "./shadow.mjs";
import {
  BUTTON_ZOOM,
  COMPACT_WIDTH,
  LINE_PIXELS,
  VIEW_SELECTOR,
  WHEEL_ZOOM,
  focusHostWithoutScroll,
  isEditableKeyTarget,
  ownsKeyEvent,
  wheelZoomFactor,
} from "./viewport.mjs";

test("wheelZoomFactor scales pixel and line deltas identically to viewer feel", () => {
  assert.equal(COMPACT_WIDTH, 860);
  assert.equal(BUTTON_ZOOM, 1.35);
  assert.equal(
    wheelZoomFactor({ deltaY: -100, deltaMode: 0 }),
    Math.exp(100 * WHEEL_ZOOM),
  );
  assert.equal(
    wheelZoomFactor({ deltaY: 2, deltaMode: 1 }),
    Math.exp(-2 * LINE_PIXELS * WHEEL_ZOOM),
  );
});

test("isEditableKeyTarget checks composedPath first for shadow-DOM inputs", () => {
  assert.equal(
    isEditableKeyTarget({
      target: { tagName: "DIV" },
      composedPath: () => [{ tagName: "INPUT" }, { tagName: "DIV" }],
    }),
    true,
  );
  assert.equal(
    isEditableKeyTarget({
      target: { tagName: "BUTTON" },
      composedPath: () => [{ tagName: "BUTTON" }],
    }),
    false,
  );
  assert.equal(
    isEditableKeyTarget({
      target: { tagName: "DIV", isContentEditable: true },
    }),
    true,
  );
});

test("addListener and clearListeners unregister every listener in LIFO order", () => {
  const calls = [];
  const target = {
    addEventListener(type, fn, opts) {
      calls.push(["add", type, fn, opts]);
    },
    removeEventListener(type, fn, opts) {
      calls.push(["remove", type, fn, opts]);
    },
  };
  const bag = [];
  const a = () => {};
  const b = () => {};
  addListener(bag, target, "keydown", a, { passive: false });
  addListener(bag, target, "click", b, undefined);
  assert.equal(bag.length, 2);
  clearListeners(bag);
  assert.equal(bag.length, 0);
  assert.deepEqual(
    calls.map((c) => [c[0], c[1]]),
    [
      ["add", "keydown"],
      ["add", "click"],
      ["remove", "click"],
      ["remove", "keydown"],
    ],
  );
});

test("ownsKeyEvent scopes keyboard events across mixed viewer types", () => {
  const schematicRoot = {
    id: "sch-1",
    closest: (sel) => (sel === VIEW_SELECTOR ? schematicRoot : null),
  };
  const layoutRoot = {
    id: "lay-1",
    closest: (sel) => (sel === VIEW_SELECTOR ? layoutRoot : null),
  };
  const doc = {
    activeElement: schematicRoot,
    querySelectorAll: (sel) =>
      sel === VIEW_SELECTOR ? [schematicRoot, layoutRoot] : [],
  };
  // Focus in schematic -> schematic owns keydown, layout does not.
  assert.equal(
    ownsKeyEvent({ target: schematicRoot }, schematicRoot, doc),
    true,
  );
  assert.equal(ownsKeyEvent({ target: schematicRoot }, layoutRoot, doc), false);
  // Even a window-targeted event (no closest view) respects activeElement.
  assert.equal(ownsKeyEvent({ target: {} }, schematicRoot, doc), true);
  assert.equal(ownsKeyEvent({ target: {} }, layoutRoot, doc), false);
  // Neither view focused on a mixed-view page -> neither claims the fallback.
  doc.activeElement = {};
  assert.equal(ownsKeyEvent({ target: {} }, schematicRoot, doc), false);
  assert.equal(ownsKeyEvent({ target: {} }, layoutRoot, doc), false);
  // Single view on page -> unfocused fallback works.
  doc.querySelectorAll = (sel) => (sel === VIEW_SELECTOR ? [layoutRoot] : []);
  assert.equal(ownsKeyEvent({ target: {} }, layoutRoot, doc), true);
});

test("ownsKeyEvent resolves focus and composedPath across an outer Shadow Root", () => {
  const outerHost = {
    id: "host-card",
    closest: (sel) => (sel === "[x-ignore]" ? outerHost : null),
    matches: () => false,
    shadowRoot: null,
  };
  const outerShadow = {
    host: outerHost,
    activeElement: null,
    querySelectorAll: (sel) => (sel === VIEW_SELECTOR ? [nestedLayout] : []),
  };
  outerHost.shadowRoot = outerShadow;

  const nestedLayout = {
    id: "lay-nested",
    matches: (sel) => sel === VIEW_SELECTOR,
    closest: (sel) => (sel === VIEW_SELECTOR ? nestedLayout : null),
    getRootNode: () => outerShadow,
  };
  const innerBtn = {
    matches: () => false,
    closest: () => null,
    getRootNode: () => ({ host: nestedLayout }),
  };
  const docSchematic = {
    id: "sch-doc",
    matches: (sel) => sel === VIEW_SELECTOR,
    closest: (sel) => (sel === VIEW_SELECTOR ? docSchematic : null),
    getRootNode: () => doc,
  };
  const doc = {
    activeElement: outerHost,
    querySelectorAll: (sel) => (sel === VIEW_SELECTOR ? [docSchematic] : []),
  };
  outerShadow.activeElement = nestedLayout;

  assert.equal(closestAcrossShadows(nestedLayout, "[x-ignore]"), outerHost);
  assert.equal(closestAcrossShadows(innerBtn, VIEW_SELECTOR), nestedLayout);
  assert.equal(deepActiveElement(doc), nestedLayout);

  // Retargeted window keydown originating inside the nested layout viewer:
  // `event.target` is retargeted to `outerHost`, while `composedPath()` sees
  // `innerBtn` and `nestedLayout`.
  const retargetedEvent = {
    target: outerHost,
    composedPath: () => [innerBtn, nestedLayout, outerShadow, outerHost, doc],
  };
  assert.equal(ownsKeyEvent(retargetedEvent, nestedLayout, doc), true);
  assert.equal(ownsKeyEvent(retargetedEvent, docSchematic, doc), false);

  // Window-targeted synthetic keydown falls back to `deepActiveElement(doc)`.
  const syntheticEvent = { target: {}, composedPath: () => [] };
  assert.equal(ownsKeyEvent(syntheticEvent, nestedLayout, doc), true);
  assert.equal(ownsKeyEvent(syntheticEvent, docSchematic, doc), false);

  // Unfocused nested layout does not steal shortcuts when a document view exists.
  doc.activeElement = {};
  outerShadow.activeElement = null;
  doc.querySelectorAll = (sel) =>
    sel === VIEW_SELECTOR
      ? [docSchematic]
      : sel === "*"
        ? [outerHost, docSchematic]
        : [];
  outerShadow.querySelectorAll = (sel) =>
    sel === VIEW_SELECTOR ? [nestedLayout] : sel === "*" ? [nestedLayout] : [];
  assert.equal(ownsKeyEvent(syntheticEvent, nestedLayout, doc), false);
  assert.equal(ownsKeyEvent(syntheticEvent, docSchematic, doc), false);

  // Two viewers in two SEPARATE open Shadow Roots with an outside button
  // focused: neither viewer may claim the unfocused fallback.
  const cardB = { id: "host-card-b", shadowRoot: null };
  const shadowB = {
    host: cardB,
    activeElement: null,
    querySelectorAll: (sel) =>
      sel === VIEW_SELECTOR
        ? [nestedSchematic]
        : sel === "*"
          ? [nestedSchematic]
          : [],
  };
  cardB.shadowRoot = shadowB;
  const nestedSchematic = {
    id: "sch-nested",
    matches: (sel) => sel === VIEW_SELECTOR,
    closest: (sel) => (sel === VIEW_SELECTOR ? nestedSchematic : null),
    getRootNode: () => shadowB,
  };
  const outsideBtn = { id: "outside-btn", closest: () => null };
  const sepDoc = {
    activeElement: outsideBtn,
    querySelectorAll: (sel) =>
      sel === "*" ? [outerHost, cardB, outsideBtn] : [],
  };
  assert.equal(hasMultipleMatchesAcrossShadows(sepDoc, VIEW_SELECTOR), true);
  assert.equal(
    ownsKeyEvent({ target: outsideBtn }, nestedLayout, sepDoc),
    false,
  );
  assert.equal(
    ownsKeyEvent({ target: outsideBtn }, nestedSchematic, sepDoc),
    false,
  );

  // A sole viewer inside one open Shadow Root still owns unfocused shortcuts.
  const singleDoc = {
    activeElement: outsideBtn,
    querySelectorAll: (sel) => (sel === "*" ? [outerHost, outsideBtn] : []),
  };
  assert.equal(
    hasMultipleMatchesAcrossShadows(singleDoc, VIEW_SELECTOR),
    false,
  );
  assert.equal(
    ownsKeyEvent({ target: outsideBtn }, nestedLayout, singleDoc),
    true,
  );
});

test("focusHostWithoutScroll preserves focus inside deeper nested Shadow Roots", () => {
  let focusedHost = 0;
  const subShadow = { host: null, activeElement: null };
  const deepBtn = {
    getRootNode: () => subShadow,
  };
  subShadow.activeElement = deepBtn;

  const viewerShadow = { host: null, activeElement: null };
  const subWidget = {
    shadowRoot: subShadow,
    getRootNode: () => viewerShadow,
  };
  subShadow.host = subWidget;
  viewerShadow.activeElement = subWidget;

  const viewerHost = {
    shadowRoot: viewerShadow,
    contains: () => false,
    focus: () => {
      focusedHost += 1;
    },
  };
  viewerShadow.host = viewerHost;

  const doc = { activeElement: viewerHost };
  assert.equal(deepActiveElement(doc), deepBtn);
  assert.equal(containsAcrossShadows(viewerHost, deepBtn), true);

  focusHostWithoutScroll(viewerHost, doc);
  assert.equal(
    focusedHost,
    0,
    "starting a pan must not steal focus from a nested shadow control",
  );

  // When focus is outside the viewer, focus moves to the viewer host.
  doc.activeElement = { id: "outside" };
  assert.equal(containsAcrossShadows(viewerHost, doc.activeElement), false);
  focusHostWithoutScroll(viewerHost, doc);
  assert.equal(focusedHost, 1);
});
