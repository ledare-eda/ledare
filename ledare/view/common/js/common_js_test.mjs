// Pure unit tests for ledare/view/common/js helpers (no jsdom needed).

import assert from "node:assert/strict";
import test from "node:test";

import { mountAlpineTemplate } from "./alpine.mjs";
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
  const sharedScript = {
    parentElement: sharedViews,
    textContent: "this.ledareSchematicViews = { ok: true };",
  };
  const benchScript = {
    parentElement: benchView,
    textContent: "this._benchView = true;",
  };
  const outer = {
    ownerDocument: {
      defaultView: {
        Function: function FakeFunction(code) {
          return function invoke() {
            ran.push({ host: this, code });
            if (this === sharedViews) this.ledareSchematicViews = { ok: true };
            if (this === benchView) this._benchView = true;
          };
        },
      },
    },
    querySelectorAll(sel) {
      if (sel === ".ledare-view") return [codeView, benchView];
      if (sel === "script:not([type])") {
        return [
          sharedScript,
          benchScript,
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
    [sharedViews, benchView],
    "descendants ran in document order, outer script skipped",
  );
  assert.deepEqual(sharedViews.ledareSchematicViews, { ok: true });
  assert.equal(benchView._benchView, true);

  // Idempotent on second call (already mounted children are not re-executed).
  activateEmbeddedViews(outer);
  assert.equal(ran.length, 2);
});
