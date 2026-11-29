// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Pure unit tests for ledare/view/common/js helpers (no jsdom needed).

import assert from "node:assert/strict";
import test from "node:test";

import { mountAlpineTemplate } from "./alpine.mjs";
import {
  DEFAULT_FOLD_DURATION,
  DEFAULT_FOLD_EASING,
  animateHeightTo,
  createDetailsController,
  createSlideController,
  foldTiming,
  freezeElement,
  parseCssDurationMs,
  prefersReducedMotion,
} from "./fold.mjs";
import { addListener, clearListeners } from "./listeners.mjs";
import { announceProbe, matchesProbe, probeGroupOf } from "./probe.mjs";
import {
  activateEmbeddedViews,
  closestAcrossShadows,
  containsAcrossShadows,
  deepActiveElement,
  findMountHost,
  hasMultipleMatchesAcrossShadows,
} from "./shadow.mjs";
import { findTipTarget, hideTip, placeTip, tipStyle } from "./tip.mjs";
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
  assert.equal(
    isEditableKeyTarget({
      target: { tagName: "INPUT", type: "checkbox" },
      composedPath: () => [{ tagName: "INPUT", type: "checkbox" }],
    }),
    false,
  );
  assert.equal(
    isEditableKeyTarget({
      target: { tagName: "INPUT", type: "text" },
      composedPath: () => [{ tagName: "INPUT", type: "text" }],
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

test("findMountHost binds activation to the exact host across separate or shared Shadow Roots and never guesses among duplicate IDs", () => {
  const mkHost = (id) => ({
    id,
    classList: { contains: (c) => c === "schematic-view" },
  });
  const first = mkHost("view-1");
  const second = mkHost("view-2");
  const sr1 = {
    querySelectorAll: (sel) =>
      sel === ".ledare-view.schematic-view" ? [first] : [],
  };
  const sr2 = {
    querySelectorAll: (sel) =>
      sel === ".ledare-view.schematic-view" ? [second] : [],
  };
  const doc = {
    currentScript: null,
    querySelectorAll: (sel) =>
      sel === "*" ? [{ shadowRoot: sr1 }, { shadowRoot: sr2 }] : [],
  };

  // Distinct hostIds: activating only the second mounts ONLY `second`, never `first`.
  assert.equal(
    findMountHost(doc, "schematic-view", "_schematicView", null, "view-2"),
    second,
  );
  // Missing hostId refuses to guess when `document.currentScript` is null.
  assert.equal(
    findMountHost(doc, "schematic-view", "_schematicView", null, null),
    null,
  );

  // Two identical copies with the SAME deterministic `id` in separate Shadow Roots,
  // and also inside ONE shared Shadow Root: bare hostId ALWAYS refuses to guess,
  // regardless of mounted state or script tags.
  const dup1 = mkHost("same-id");
  const dup2 = mkHost("same-id");
  const separateDupDoc = {
    currentScript: null,
    querySelectorAll: (sel) =>
      sel === "*"
        ? [
            {
              shadowRoot: {
                querySelectorAll: (s) =>
                  s === ".ledare-view.schematic-view" ? [dup1] : [],
              },
            },
            {
              shadowRoot: {
                querySelectorAll: (s) =>
                  s === ".ledare-view.schematic-view" ? [dup2] : [],
              },
            },
          ]
        : [],
  };
  const sharedDupDoc = {
    currentScript: null,
    querySelectorAll: (sel) =>
      sel === "*"
        ? [
            {
              shadowRoot: {
                querySelectorAll: (s) =>
                  s === ".ledare-view.schematic-view" ? [dup1, dup2] : [],
              },
            },
          ]
        : [],
  };
  for (const dupDoc of [separateDupDoc, sharedDupDoc]) {
    delete dup2._schematicView;
    assert.equal(
      findMountHost(
        dupDoc,
        "schematic-view",
        "_schematicView",
        null,
        "same-id",
      ),
      null,
    );
    // Explicit host binding (`new Function(...).call(dup2)`) mounts ONLY `dup2`.
    assert.equal(
      findMountHost(
        dupDoc,
        "schematic-view",
        "_schematicView",
        dup2,
        "same-id",
      ),
      dup2,
    );
    // Repeat activation after `dup2` is mounted is a no-op under both paths.
    dup2._schematicView = {};
    assert.equal(
      findMountHost(
        dupDoc,
        "schematic-view",
        "_schematicView",
        dup2,
        "same-id",
      ),
      null,
    );
    assert.equal(
      findMountHost(
        dupDoc,
        "schematic-view",
        "_schematicView",
        null,
        "same-id",
      ),
      null,
    );
  }

  // Light-DOM `document.currentScript` returns its direct parentElement once.
  doc.currentScript = { parentElement: first };
  assert.equal(
    findMountHost(doc, "schematic-view", "_schematicView", null, "view-2"),
    first,
  );
  first._schematicView = {};
  assert.equal(
    findMountHost(doc, "schematic-view", "_schematicView", null, "view-2"),
    null,
  );
});

test("mountAlpineTemplate handles Alpine-before, Alpine-after, x-ignore, and destroy", () => {
  const makeStub = (alpineReady, alpineStarted, ignored = false) => {
    const events = [];
    const docListeners = new Map();
    const doc = {
      importNode: (content) => content,
      addEventListener: (type, fn) => {
        if (!docListeners.has(type)) docListeners.set(type, []);
        docListeners.get(type).push(fn);
      },
      removeEventListener: (type, fn) => {
        const list = docListeners.get(type) || [];
        const i = list.indexOf(fn);
        if (i >= 0) list.splice(i, 1);
      },
      emit: (type) => {
        for (const fn of [...(docListeners.get(type) || [])]) fn();
      },
    };
    const child = { _x_dataStack: null };
    let replaced = false;
    const template = {
      content: { firstElementChild: child },
      replaceWith: () => {
        replaced = true;
        events.push("replace");
      },
    };
    const sr = {
      querySelector: () => (replaced ? null : template),
    };
    const win = {};
    const makeAlpine = (started) => ({
      initTree: (el) => {
        events.push(`initTree:${started}`);
        if (started) el._x_dataStack = [{}];
      },
      destroyTree: () => {
        events.push("destroyTree");
      },
    });
    if (alpineReady) win.Alpine = makeAlpine(alpineStarted);
    const root = {
      isConnected: true,
      closest: (sel) => (ignored && sel === "[x-ignore]" ? {} : null),
    };
    const cleanups = [];
    const ctrl = mountAlpineTemplate({
      root,
      sr,
      doc,
      win,
      cleanups,
      selector: "template.chrome",
      attach: (el) => {
        el.attached = true;
        events.push("attach");
      },
      onMounted: () => events.push("mounted"),
    });
    return { events, doc, win, child, cleanups, ctrl, makeAlpine };
  };

  // Case 1: Alpine already started -> mounts and initializes once immediately.
  {
    const s = makeStub(true, true);
    assert.deepEqual(s.events, [
      "attach",
      "replace",
      "mounted",
      "initTree:true",
    ]);
    assert.equal(s.ctrl.el, s.child);
    s.ctrl.destroy();
    assert.deepEqual(s.events.at(-1), "destroyTree");
  }

  // Case 2: Alpine loaded but not yet started -> mounts now, initializes on alpine:init.
  {
    const s = makeStub(true, false);
    assert.deepEqual(s.events, [
      "attach",
      "replace",
      "mounted",
      "initTree:false",
    ]);
    s.win.Alpine = s.makeAlpine(true);
    s.doc.emit("alpine:init");
    assert.deepEqual(s.events, [
      "attach",
      "replace",
      "mounted",
      "initTree:false",
      "initTree:true",
    ]);
  }

  // Case 3: Alpine arrives later -> waits for alpine:init, then mounts once.
  {
    const s = makeStub(false, false);
    assert.deepEqual(s.events, []);
    assert.equal(s.ctrl.el, null);
    s.win.Alpine = s.makeAlpine(true);
    s.doc.emit("alpine:init");
    assert.deepEqual(s.events, [
      "attach",
      "replace",
      "mounted",
      "initTree:true",
    ]);
  }

  // Case 4: x-ignore ancestor (direct or across an outer Shadow Root) -> template left untouched in BOTH Alpine orders.
  for (const [ready, started] of [
    [true, true],
    [false, false],
  ]) {
    const s = makeStub(ready, started, true);
    s.win.Alpine = s.makeAlpine(true);
    s.doc.emit("alpine:init");
    assert.deepEqual(s.events, []);
    assert.equal(s.ctrl.el, null);

    // Outer shadow host carrying `x-ignore`.
    const outerHost = {
      closest: (sel) => (sel === "[x-ignore]" ? outerHost : null),
    };
    const events = [];
    const docListeners = new Map();
    const doc = {
      importNode: (c) => c,
      addEventListener: (t, fn) => {
        if (!docListeners.has(t)) docListeners.set(t, []);
        docListeners.get(t).push(fn);
      },
      removeEventListener: () => {},
    };
    const win = ready ? { Alpine: s.makeAlpine(started) } : {};
    const ctrl = mountAlpineTemplate({
      root: {
        isConnected: true,
        closest: () => null,
        getRootNode: () => ({ host: outerHost }),
      },
      sr: {
        querySelector: () => ({
          content: { firstElementChild: {} },
          replaceWith: () => events.push("replace"),
        }),
      },
      doc,
      win,
      cleanups: [],
      selector: "template.chrome",
      attach: () => events.push("attach"),
    });
    win.Alpine = s.makeAlpine(true);
    for (const fn of docListeners.get("alpine:init") || []) fn();
    assert.deepEqual(events, []);
    assert.equal(ctrl.el, null);
  }
});

test("probe helpers require matching non-empty group and distinct source", () => {
  const root = { id: "v1", dataset: { probeGroup: "//a:ota@sky130A" } };
  assert.equal(probeGroupOf(root), "//a:ota@sky130A");
  assert.equal(
    probeGroupOf(
      {
        id: "v2",
        dataset: {},
        closest: () => ({ dataset: { probeGroup: "host-grp" } }),
      },
      "fallback",
    ),
    "host-grp",
  );
  // Also resolves `[data-probe-group]` across an outer Shadow Root.
  assert.equal(
    probeGroupOf(
      {
        id: "v2b",
        dataset: {},
        closest: () => null,
        getRootNode: () => ({
          host: { closest: () => ({ dataset: { probeGroup: "outer-grp" } }) },
        }),
      },
      "fallback",
    ),
    "outer-grp",
  );
  assert.equal(probeGroupOf({ id: "v3", dataset: {} }, "fb"), "fb");

  const sent = [];
  const win = {
    CustomEvent: class {
      constructor(type, init) {
        this.type = type;
        this.detail = init.detail;
      }
    },
    dispatchEvent: (ev) => sent.push(ev),
  };
  announceProbe(win, root, {
    kind: "net",
    name: "vdd",
    group: "//a:ota@sky130A",
  });
  assert.equal(sent.length, 1);
  assert.deepEqual(sent[0].detail, {
    kind: "net",
    name: "vdd",
    source: "v1",
    group: "//a:ota@sky130A",
  });
  // Ungrouped views never broadcast.
  announceProbe(win, root, { kind: "net", name: "vdd", group: "" });
  assert.equal(sent.length, 1);

  assert.equal(
    matchesProbe(
      root,
      { source: "v2", group: "//a:ota@sky130A", kind: "net" },
      "//a:ota@sky130A",
    ),
    true,
  );
  assert.equal(
    matchesProbe(
      root,
      { source: "v1", group: "//a:ota@sky130A", kind: "net" },
      "//a:ota@sky130A",
    ),
    false,
  );
  assert.equal(
    matchesProbe(
      root,
      { source: "v2", group: "//b:ota@sky130A", kind: "net" },
      "//a:ota@sky130A",
    ),
    false,
  );
  assert.equal(
    matchesProbe(root, { source: "v2", group: "", kind: "net" }, ""),
    false,
  );

  // Per-instance identity: two distinct DOM nodes sharing the same `root.id`
  // cross-probe each other, while self-events are still ignored and
  // `JSON.stringify(detail)` preserves the plain schema.
  const copy = { id: "v1", dataset: { probeGroup: "//a:ota@sky130A" } };
  const realDetail = sent[0].detail;
  assert.equal(matchesProbe(root, realDetail, "//a:ota@sky130A"), false);
  assert.equal(matchesProbe(copy, realDetail, "//a:ota@sky130A"), true);
  assert.deepEqual(JSON.parse(JSON.stringify(realDetail)), {
    kind: "net",
    name: "vdd",
    source: "v1",
    group: "//a:ota@sky130A",
  });
});

test("activateEmbeddedViews upgrades shadow templates and mounts nested scripts in document order", () => {
  const ran = [];
  const makeClassList = (names) => {
    const set = new Set(names);
    return { contains: (name) => set.has(name) };
  };
  let tplRemoved = false;
  const tpl = {
    content: "shadow-content",
    remove() {
      tplRemoved = true;
    },
  };
  const codeView = {
    shadowRoot: null,
    querySelector(sel) {
      return sel === ":scope > template[shadowrootmode]" && !tplRemoved
        ? tpl
        : null;
    },
    attachShadow() {
      const sr = { appended: [] };
      sr.appendChild = (node) => sr.appended.push(node);
      this.shadowRoot = sr;
      return sr;
    },
  };
  const sharedViews = {
    classList: makeClassList(["schematic-views"]),
    ledareSchematicViews: null,
  };
  const benchView = {
    classList: makeClassList(["ledare-view", "bench-view"]),
    _benchView: false,
    shadowRoot: {},
    querySelector() {
      return null;
    },
  };
  const parametersView = {
    classList: makeClassList(["ledare-view", "parameters-view"]),
    _parametersView: false,
    shadowRoot: {},
    querySelector() {
      return null;
    },
  };
  const signoffView = {
    classList: makeClassList(["ledare-view", "signoff-view"]),
    _signoffView: false,
    shadowRoot: {},
    querySelector() {
      return null;
    },
  };
  const sharedScript = {
    parentElement: sharedViews,
    textContent: "this.ledareSchematicViews = { ok: true };",
  };
  const benchScript = {
    parentElement: benchView,
    textContent: "this._benchView = true;",
  };
  const parametersScript = {
    parentElement: parametersView,
    textContent: "this._parametersView = true;",
  };
  const signoffScript = {
    parentElement: signoffView,
    textContent: "this._signoffView = true;",
  };
  const outer = {
    ownerDocument: {
      defaultView: {
        Function: function FakeFunction(code) {
          return function invoke() {
            ran.push({ host: this, code });
            if (this === sharedViews) this.ledareSchematicViews = { ok: true };
            if (this === benchView) this._benchView = true;
            if (this === parametersView) this._parametersView = true;
            if (this === signoffView) this._signoffView = true;
          };
        },
      },
    },
    querySelectorAll(sel) {
      if (sel === ".ledare-view") {
        return [codeView, benchView, parametersView, signoffView];
      }
      if (sel === "script:not([type])") {
        return [
          sharedScript,
          benchScript,
          parametersScript,
          signoffScript,
          { parentElement: outer, textContent: "outer" },
        ];
      }
      return [];
    },
  };

  activateEmbeddedViews(outer);
  assert.ok(codeView.shadowRoot, "code-view template upgraded");
  assert.deepEqual(codeView.shadowRoot.appended, ["shadow-content"]);
  assert.equal(tplRemoved, true);
  assert.deepEqual(
    ran.map((r) => r.host),
    [sharedViews, benchView, parametersView, signoffView],
    "descendants ran in document order, outer script skipped",
  );
  assert.deepEqual(sharedViews.ledareSchematicViews, { ok: true });
  assert.equal(benchView._benchView, true);
  assert.equal(parametersView._parametersView, true);
  assert.equal(signoffView._signoffView, true);

  // Idempotent on second call (already mounted children are not re-executed).
  activateEmbeddedViews(outer);
  assert.equal(ran.length, 4);
});

test("foldTiming reads shared CSS custom properties and falls back cleanly", () => {
  assert.equal(DEFAULT_FOLD_DURATION, 180);
  assert.equal(DEFAULT_FOLD_EASING, "ease-out");
  assert.equal(parseCssDurationMs("180ms"), 180);
  assert.equal(parseCssDurationMs("0.25s"), 250);
  assert.equal(parseCssDurationMs("0ms"), 0);
  assert.equal(parseCssDurationMs(""), 180);
  assert.equal(parseCssDurationMs("bogus"), 180);

  const el = {};
  assert.deepEqual(foldTiming(el, {}), { duration: 180, easing: "ease-out" });
  const customWin = {
    getComputedStyle: () => ({
      getPropertyValue: (name) =>
        name === "--lv-fold-duration"
          ? " 240ms "
          : name === "--lv-fold-easing"
            ? " cubic-bezier(0.2, 0, 0, 1) "
            : "",
    }),
  };
  assert.deepEqual(foldTiming(el, customWin), {
    duration: 240,
    easing: "cubic-bezier(0.2, 0, 0, 1)",
  });
  assert.equal(prefersReducedMotion(null), true);
  assert.equal(
    prefersReducedMotion({ matchMedia: () => ({ matches: true }) }),
    true,
  );
  assert.equal(
    prefersReducedMotion({ matchMedia: () => ({ matches: false }) }),
    false,
  );
});

test("fold controllers animate height with shared timing and snap under reduced motion", async () => {
  function makeClassList(initial = []) {
    const set = new Set(initial);
    return {
      add: (c) => set.add(c),
      remove: (c) => set.delete(c),
      contains: (c) => set.has(c),
      toggle: (c, force) => {
        if (force === undefined) {
          if (set.has(c)) set.delete(c);
          else set.add(c);
        } else if (force) set.add(c);
        else set.delete(c);
      },
    };
  }
  function makeEl(height, initialClasses = []) {
    const listeners = new Map();
    return {
      style: {},
      classList: makeClassList(initialClasses),
      open: false,
      firstElementChild: { getBoundingClientRect: () => ({ height }) },
      offsetHeight: height,
      getBoundingClientRect() {
        return { height: this.open ? height : 28 };
      },
      querySelectorAll: () => [],
      addEventListener(type, fn) {
        listeners.set(type, fn);
      },
      removeEventListener(type) {
        listeners.delete(type);
      },
      emitTransitionEnd() {
        const fn = listeners.get("transitionend");
        if (fn) fn({ target: this, propertyName: "height" });
      },
    };
  }

  const timers = [];
  const win = {
    matchMedia: () => ({ matches: false }),
    getComputedStyle: () => ({
      getPropertyValue: (n) =>
        n === "--lv-fold-duration"
          ? "180ms"
          : n === "--lv-fold-easing"
            ? "ease-out"
            : "",
    }),
    queueMicrotask: (fn) => Promise.resolve().then(fn),
    setTimeout: (fn, ms) => {
      const id = timers.length + 1;
      timers.push({ id, fn, ms, cleared: false });
      return id;
    },
    clearTimeout: (id) => {
      const t = timers.find((x) => x.id === id);
      if (t) t.cleared = true;
    },
  };

  // Slide open + finish via transitionend.
  let finished = 0;
  const slider = createSlideController({
    getWin: () => win,
    getReflowRoot: () => ({ offsetHeight: 0 }),
    onFinish: () => {
      finished += 1;
    },
  });
  const wrap = makeEl(120, ["shut"]);
  wrap.getBoundingClientRect = () => ({ height: 0 });
  slider.slide(wrap, true);
  await Promise.resolve();
  await Promise.resolve();
  assert.equal(wrap.style.transition, "height 180ms ease-out");
  assert.equal(wrap.style.height, "120px");
  assert.equal(wrap.classList.contains("shut"), false);
  wrap.emitTransitionEnd();
  assert.equal(wrap.style.transition, "");
  assert.equal(wrap.style.height, "");
  assert.equal(finished, 1);

  // Details open and close.
  const detailsCtrl = createDetailsController({ getWin: () => win });
  const det = makeEl(140);
  let prevented = false;
  assert.equal(
    detailsCtrl.toggle(det, { preventDefault: () => (prevented = true) }),
    true,
  );
  assert.equal(prevented, true);
  assert.equal(det.open, true);
  assert.equal(det.style.transition, "height 180ms ease-out");
  det.emitTransitionEnd();
  assert.equal(det.style.transition, "");
  assert.equal(det.open, true);

  assert.equal(detailsCtrl.toggle(det, { preventDefault: () => {} }), false);
  assert.equal(det.open, true);
  assert.equal(det.classList.contains("closing"), true);
  assert.equal(det.style.transition, "height 180ms ease-out");
  det.emitTransitionEnd();
  assert.equal(det.open, false);
  assert.equal(det.classList.contains("closing"), false);

  // animateHeightTo normal + reduced motion.
  const box = makeEl(200);
  let boxDone = 0;
  animateHeightTo(box, 80, 200, {
    win,
    onFinish: () => {
      boxDone += 1;
    },
  });
  assert.equal(box.style.transition, "height 180ms ease-out");
  assert.equal(box.style.height, "200px");
  box.emitTransitionEnd();
  assert.equal(box.style.transition, "");
  assert.equal(boxDone, 1);

  const reducedWin = { ...win, matchMedia: () => ({ matches: true }) };
  animateHeightTo(box, 200, 80, {
    win: reducedWin,
    onFinish: () => {
      boxDone += 1;
    },
  });
  assert.equal(box.style.transition, "");
  assert.equal(boxDone, 2);

  // freezeElement strips x-* attributes, caller-named dropAttrs, and marks inert.
  const attrs = new Map([
    ["x-show", "open"],
    ["data-row", "r1"],
    ["data-keep", "yes"],
    ["class", "dcontent"],
  ]);
  const clone = {
    attributes: [
      { name: "x-show" },
      { name: "data-row" },
      { name: "data-keep" },
      { name: "class" },
    ],
    removeAttribute: (n) => attrs.delete(n),
    setAttribute: (n, v) => attrs.set(n, v),
    classList: makeClassList(["dcontent"]),
    querySelectorAll: () => [],
  };
  const appended = [];
  freezeElement(
    { cloneNode: () => clone },
    { appendChild: (n) => appended.push(n) },
    { dropAttrs: ["data-row"] },
  );
  assert.equal(appended.length, 1);
  assert.equal(attrs.has("x-show"), false);
  assert.equal(attrs.has("data-row"), false);
  assert.equal(attrs.get("data-keep"), "yes");
  assert.equal(attrs.get("inert"), "");
  assert.equal(attrs.get("aria-hidden"), "true");
  assert.equal(clone.classList.contains("frozen"), true);
});

test("tip helpers scope data-tip to the owning shadow root and clamp within the viewport", () => {
  const sr = { id: "own" };
  const otherSr = { id: "nested" };
  const ownTarget = { getRootNode: () => sr };
  const nestedTarget = { getRootNode: () => otherSr };
  assert.equal(
    findTipTarget({ target: { closest: () => ownTarget } }, sr),
    ownTarget,
  );
  assert.equal(
    findTipTarget({ target: { closest: () => nestedTarget } }, sr),
    null,
  );
  assert.equal(findTipTarget({ target: { closest: () => null } }, sr), null);

  const tip = { on: false, text: "", x: 0, y: 0 };
  const win = { innerWidth: 400, innerHeight: 300 };
  const tipEl = { offsetWidth: 120, offsetHeight: 40 };

  // Above placement (spec view default): clamps x to viewport right edge,
  // places above cursor using tipH (100 - 40 - 10 = 50) so wrapped tips do not
  // cover the hovered cell.
  placeTip(tip, "hello", { clientX: 350, clientY: 100 }, tipEl, win);
  assert.equal(tip.on, true);
  assert.equal(tip.text, "hello");
  assert.equal(tip.x, 276);
  assert.equal(tip.y, 50);
  assert.deepEqual(tipStyle(tip), {
    display: "block",
    left: "276px",
    top: "50px",
  });

  // Above placement flips below when near top edge, and clamps inside short
  // viewports when neither above nor below fits.
  placeTip(tip, "tall", { clientX: 20, clientY: 20 }, tipEl, win);
  assert.equal(tip.y, 34);
  placeTip(
    tip,
    "tall",
    { clientX: 20, clientY: 30 },
    { offsetWidth: 120, offsetHeight: 80 },
    { innerWidth: 390, innerHeight: 100 },
  );
  assert.equal(tip.y, 16);

  // Below placement flips above when near bottom edge.
  placeTip(tip, "long", { clientX: 20, clientY: 270 }, tipEl, win, {
    placement: "below",
  });
  assert.equal(tip.x, 32);
  assert.equal(tip.y, 220);

  hideTip(tip);
  assert.equal(tip.on, false);
  assert.equal(tipStyle(tip).display, "none");
});

test("placeTip measures via a temporary clone without mutating tipEl.style and clamps to clientWidth", () => {
  const appended = [];
  let removed = 0;
  const parent = {
    appendChild(node) {
      appended.push(node);
    },
    removeChild() {
      removed += 1;
    },
  };
  let clonesCreated = 0;
  const frozenStyle = Object.freeze({ left: "100px", top: "20px" });
  const tipEl = {
    style: frozenStyle,
    parentNode: parent,
    offsetWidth: 0,
    offsetHeight: 0,
    cloneNode() {
      clonesCreated += 1;
      const attrs = new Map([
        ["x-text", "tip.text"],
        ["x-bind:style", "tipStyle()"],
      ]);
      const clone = {
        style: { cssText: "" },
        textContent: "",
        removeAttribute(name) {
          attrs.delete(name);
        },
        setAttribute(name, val) {
          attrs.set(name, val);
        },
        getBoundingClientRect() {
          // Simulate natural unconstrained width at left: 0 (275.4 px -> 276).
          return { width: 275.4, height: 56.2 };
        },
        remove() {
          removed += 1;
        },
        _attrs: attrs,
      };
      return clone;
    },
  };
  const win = {
    innerWidth: 728,
    innerHeight: 900,
    document: { documentElement: { clientWidth: 713, clientHeight: 900 } },
  };
  const tip = { on: false, text: "", x: 0, y: 0 };

  // First hover near right edge: clamps against clientWidth (713, not innerWidth 728):
  // 713 - 276 - 4 = 433. Never mutates frozen tipEl.style.
  placeTip(tip, "52 other items", { clientX: 610, clientY: 395 }, tipEl, win, {
    placement: "below",
  });
  assert.equal(tip.x, 433);
  assert.equal(tip.y, 409);
  assert.equal(clonesCreated, 1);
  assert.equal(appended.length, 1);
  assert.equal(removed, 1, "temporary clone is removed synchronously");
  assert.equal(appended[0]._attrs.has("x-text"), false);
  assert.equal(appended[0]._attrs.has("x-bind:style"), false);
  assert.equal(appended[0]._attrs.get("x-ignore"), "");
  assert.equal(appended[0]._attrs.get("aria-hidden"), "true");
  assert.equal(tipEl.style.left, "100px", "bound tipEl.style untouched");

  // 1 px pointer move over the same target hits cache and keeps exact same x.
  placeTip(tip, "52 other items", { clientX: 611, clientY: 395 }, tipEl, win, {
    placement: "below",
  });
  assert.equal(tip.x, 433);
  assert.equal(clonesCreated, 1, "cached size reused on repeated moves");

  // Non-edge pointer: sits at clientX + 12 from frame 1 and +1 on 1 px move.
  placeTip(tip, "short", { clientX: 241, clientY: 120 }, tipEl, win, {
    placement: "below",
  });
  assert.equal(tip.x, 253);
  placeTip(tip, "short", { clientX: 242, clientY: 120 }, tipEl, win, {
    placement: "below",
  });
  assert.equal(tip.x, 254);

  // Clones with swatch include the real `.tip-swatch` + `<span>` markup so
  // both width and extra wrapped height at the 38ch cap are measured accurately.
  const createdNodes = [];
  const docStub = {
    createElement(tag) {
      const node = {
        tagName: tag.toUpperCase(),
        className: "",
        textContent: "",
        attrs: new Map(),
        setAttribute(k, v) {
          this.attrs.set(k, v);
        },
      };
      createdNodes.push(node);
      return node;
    },
  };
  const swatchTipEl = {
    ownerDocument: docStub,
    style: frozenStyle,
    parentNode: parent,
    offsetWidth: 0,
    offsetHeight: 0,
    cloneNode() {
      clonesCreated += 1;
      const children = [];
      const attrs = new Map();
      return {
        style: { cssText: "" },
        textContent: "",
        children,
        appendChild(child) {
          children.push(child);
          return child;
        },
        removeAttribute(name) {
          attrs.delete(name);
        },
        setAttribute(name, val) {
          attrs.set(name, val);
        },
        getBoundingClientRect() {
          const hasSwatchChild = children.some(
            (c) => c.tagName === "I" && c.className === "tip-swatch",
          );
          // Simulate a long curve name at the 38ch cap: adding the swatch wraps
          // it onto a second line (height 27 -> 43, width 276 -> 292).
          return hasSwatchChild
            ? { width: 291.2, height: 43 }
            : { width: 275.4, height: 27 };
        },
        remove() {
          removed += 1;
        },
        _attrs: attrs,
      };
    },
  };
  const longLabel = "2.762 µs: last-period average 4.89 mA";
  // Without swatch: single line (h = 27) above pointer at y = 200 -> top = 163.
  placeTip(tip, longLabel, { clientX: 610, clientY: 200 }, swatchTipEl, win, {
    placement: "above",
  });
  assert.ok(!tip.swatch);
  assert.equal(tip.x, 713 - 276 - 4);
  assert.equal(tip.y, 200 - 27 - 10);
  // With swatch: clone carries `<i class="tip-swatch" aria-hidden="true">` +
  // `<span>`, so measured height is 43 and tip shifts up above the pointer.
  placeTip(tip, longLabel, { clientX: 610, clientY: 200 }, swatchTipEl, win, {
    placement: "above",
    swatch: "var(--chart-3)",
  });
  assert.equal(tip.swatch, "var(--chart-3)");
  assert.equal(tip.x, 713 - 292 - 4);
  assert.equal(tip.y, 200 - 43 - 10);
  assert.ok(
    createdNodes.some(
      (n) =>
        n.tagName === "I" &&
        n.className === "tip-swatch" &&
        n.attrs.get("aria-hidden") === "true",
    ),
  );
  assert.ok(
    createdNodes.some(
      (n) => n.tagName === "SPAN" && n.textContent === longLabel,
    ),
  );
  // Omitting swatch after a swatched tip clears `tip.swatch`.
  placeTip(tip, "short", { clientX: 241, clientY: 120 }, swatchTipEl, win);
  assert.equal(tip.swatch, "");
});
