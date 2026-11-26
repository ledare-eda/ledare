// The interactive schematic view's script (ledare/view/schematic): a script
// with no build step, inline in each view's root element, which defines no
// global name, so that several views share a page.
//
// The drawing's zoom and pan are plain script, which work without Alpine;
// the panel, the inspector and the intents, is an Alpine component, which
// the script mounts from its <template> once the host page's Alpine is there:
// at once where `window.Alpine` is, else on `alpine:init`, so that Alpine
// initializes it once, whether it starts before or after this script runs
// (decisions/schematics.md, "The schematic view is a fragment that its host
// supplies Alpine to, ...").
(function () {
  "use strict";

  // A copy of the layout view's (layout_view.js, `COMPACT_WIDTH`): below
  // it, the panel moves under the drawing.
  const COMPACT_WIDTH = 860;
  // Below it, the intents are a strip above the inspector.
  const NARROW_WIDTH = 520;
  // The layout view's zoom (layout_view.js, `onWheel` and the buttons):
  // a Ctrl or ⌘ wheel scales by exp(-deltaY × 0.005), a line of deltaY
  // counting 16 pixels, and a button by 1.35.
  const WHEEL_ZOOM = 0.005;
  const LINE_PIXELS = 16;
  const BUTTON_ZOOM = 1.35;
  // How far the view zooms in, in times its fit, and how wide or tall its
  // drawing may grow, in CSS pixels.
  const MAX_ZOOM = 16;
  const MAX_SIDE = 40000;
  // How far a mouse moves before its press is a drag, not a click.
  const DRAG_SLOP = 3;

  const current = document.currentScript;
  const host = current && current.parentElement;
  if (host && host.classList.contains("schematic-view")) mount(host);

  function addListener(bag, target, type, fn, opts) {
    target.addEventListener(type, fn, opts);
    bag.push(() => target.removeEventListener(type, fn, opts));
  }

  function clearListeners(bag) {
    while (bag.length > 0) bag.pop()();
  }

  function attachShadow(host) {
    if (host.shadowRoot) return host.shadowRoot;
    const tpl = host.querySelector(":scope > template[shadowrootmode]");
    if (!tpl) return null;
    const sr = host.attachShadow({ mode: "open" });
    sr.appendChild(tpl.content);
    tpl.remove();
    return sr;
  }

  function mount(root) {
    const doc = root.ownerDocument;
    const win = doc.defaultView || globalThis;
    const sr = attachShadow(root) || root;
    const dataNode = root.querySelector(
      ':scope > script[type="application/json"]',
    );
    const scroller = sr.querySelector(".frame > .scroller");
    const svg = scroller && scroller.querySelector("svg.schematic");
    if (!dataNode || !svg) return;
    const view = {
      root,
      sr,
      doc,
      win,
      svg,
      scroller,
      data: JSON.parse(dataNode.textContent),
      zoom: null,
      panel: null,
      // What the panel answers, once it is mounted.
      escape: () => false,
      cleanups: [],
      destroyed: false,
    };
    view.zoom = zoomer(view);
    view.destroy = () => {
      if (view.destroyed) return;
      view.destroyed = true;
      clearListeners(view.cleanups);
      if (
        view.panel &&
        win.Alpine &&
        typeof win.Alpine.destroyTree === "function"
      ) {
        win.Alpine.destroyTree(view.panel);
      }
      view.zoom.destroy();
    };
    root._schematicView = view;

    const initPanel = () => {
      if (!view.panel || view.destroyed || !root.isConnected) return;
      if (
        !view.panel._x_dataStack &&
        win.Alpine &&
        typeof win.Alpine.initTree === "function"
      ) {
        win.Alpine.initTree(view.panel);
      }
    };
    const mountPanel = () => {
      if (view.destroyed || !root.isConnected) return;
      if (!view.panel) {
        const template = sr.querySelector(".body > template.panes");
        if (!template) return;
        const content = doc.importNode(template.content, true);
        const panes = content.querySelector(".panes");
        if (!panes) return;
        // What the panel's `x-data` calls: no global name, a property of its
        // own element. Inside a Shadow Root, Alpine's body observer doesn't
        // walk the shadow tree automatically, so we call `initTree` directly.
        panes.ledareSchematicView = () => component(view);
        view.panel = panes;
        template.replaceWith(content);
      }
      initPanel();
    };
    if (win.Alpine) {
      mountPanel();
      if (view.panel && !view.panel._x_dataStack) {
        addListener(view.cleanups, doc, "alpine:init", initPanel, {
          once: true,
        });
      }
    } else {
      addListener(view.cleanups, doc, "alpine:init", mountPanel, {
        once: true,
      });
    }
  }

  // ---------------------------------------------------------------------
  // Zoom and pan: the drawing in a frame that scrolls natively, so that a
  // trackpad's pan keeps its inertia and stops at the drawing's edges, as
  // the layout view's scroller does; at its fit the frame doesn't scroll,
  // and a wheel scrolls the host page.
  // ---------------------------------------------------------------------

  function viewBoxOf(svg) {
    const numbers = (svg.getAttribute("viewBox") || "")
      .trim()
      .split(/[\s,]+/)
      .map(Number);
    if (numbers.length !== 4 || numbers.some((n) => !Number.isFinite(n))) {
      return [0, 0, 1, 1];
    }
    return [
      numbers[0],
      numbers[1],
      Math.max(numbers[2], 1e-6),
      Math.max(numbers[3], 1e-6),
    ];
  }

  function zoomer(view) {
    const { root, sr, win, doc, scroller, svg } = view;
    const content = scroller.querySelector(".content");
    const zoomOut = sr.querySelector(".bar .zoom-out");
    const fitButton = sr.querySelector(".bar .fit");
    const zoomIn = sr.querySelector(".bar .zoom-in");
    const [vx, vy, vw, vh] = viewBoxOf(svg);
    const cleanups = [];
    const state = {
      // CSS pixels per user unit of the drawing.
      scale: 0,
      fitScale: 0,
      fitted: true,
      // The frame's size, which the fit is of.
      width: 0,
      height: 0,
      // A mouse's press, and whether it became a drag.
      press: null,
      dragged: false,
      pinch: null,
    };

    function maxScale() {
      return Math.max(
        state.fitScale,
        Math.min(state.fitScale * MAX_ZOOM, MAX_SIDE / Math.max(vw, vh)),
      );
    }

    // The drawing's offset in its content, where the frame is wider or
    // taller than it.
    function offsets() {
      const width = Math.max(state.width, vw * state.scale);
      const height = Math.max(state.height, vh * state.scale);
      return [
        width,
        height,
        (width - vw * state.scale) / 2,
        (height - vh * state.scale) / 2,
      ];
    }

    function layout() {
      const [width, height] = offsets();
      content.style.width = `${width}px`;
      content.style.height = `${height}px`;
    }

    // The point of the drawing, in its user units, at a point of the frame.
    function worldAt(px, py) {
      const [, , ox, oy] = offsets();
      return [
        vx + (scroller.scrollLeft + px - ox) / state.scale,
        vy + (scroller.scrollTop + py - oy) / state.scale,
      ];
    }

    // Scrolls so that the drawing's point (wx, wy) is at (px, py).
    function place(wx, wy, px, py) {
      const [, , ox, oy] = offsets();
      scroller.scrollLeft = ox + (wx - vx) * state.scale - px;
      scroller.scrollTop = oy + (wy - vy) * state.scale - py;
    }

    function syncControls() {
      const atFit = state.fitted || state.scale <= state.fitScale * 1.001;
      const atMax = state.scale >= maxScale() / 1.001;
      if (zoomOut) zoomOut.disabled = atFit;
      if (fitButton) fitButton.disabled = atFit;
      if (zoomIn) zoomIn.disabled = atMax || state.fitScale <= 0;
      scroller.classList.toggle("pannable", !atFit);
    }

    function measure() {
      state.width = scroller.clientWidth;
      state.height = scroller.clientHeight;
      state.fitScale =
        state.width > 0 && state.height > 0
          ? Math.min(state.width / vw, state.height / vh)
          : 0;
    }

    function fit() {
      const changed = !state.fitted || state.scale !== state.fitScale;
      state.scale = state.fitScale;
      state.fitted = true;
      content.style.width = "100%";
      content.style.height = "100%";
      scroller.scrollLeft = 0;
      scroller.scrollTop = 0;
      syncControls();
      return changed;
    }

    // As the layout view's `zoom`: by `factor` about the frame's point
    // (px, py), within the fit and the most, the fit itself where a zoom
    // out reaches it.
    function zoom(factor, px, py) {
      if (!(factor > 0) || !(state.fitScale > 0)) return false;
      const most = maxScale();
      const raw = state.scale * factor;
      let target = Number.isFinite(raw)
        ? Math.min(most, Math.max(state.fitScale, raw))
        : most;
      if (factor < 1 && target <= state.fitScale * 1.001) return fit();
      if (factor > 1 && target >= most / 1.001) target = most;
      if (Math.abs(target / state.scale - 1) <= 1e-9) return false;
      const [wx, wy] = worldAt(px, py);
      state.scale = target;
      state.fitted = false;
      layout();
      place(wx, wy, px, py);
      syncControls();
      return true;
    }

    // As the layout view's `pinchTransform`: by `factor` about where the
    // fingers were, (fromX, fromY), to where they are, (toX, toY).
    function pinch(factor, fromX, fromY, toX, toY) {
      if (!(factor > 0) || !(state.fitScale > 0)) return false;
      const most = maxScale();
      const raw = state.scale * factor;
      let target = Number.isFinite(raw)
        ? Math.min(most, Math.max(state.fitScale, raw))
        : most;
      if (factor < 1 && target <= state.fitScale * 1.001) return fit();
      if (factor > 1 && target >= most / 1.001) target = most;
      const [wx, wy] = worldAt(fromX, fromY);
      state.scale = target;
      state.fitted = false;
      layout();
      place(wx, wy, toX, toY);
      syncControls();
      return true;
    }

    function centre() {
      return [state.width / 2, state.height / 2];
    }

    // After the frame's size changes: the same zoom of its fit about the
    // same point of the drawing at its centre, as the layout view's
    // `captureCamera` and `applyCamera` keep it.
    function resize() {
      const width = root.clientWidth;
      root.classList.toggle("compact", width > 0 && width < COMPACT_WIDTH);
      root.classList.toggle("narrow", width > 0 && width < NARROW_WIDTH);
      const before =
        state.fitted || !(state.fitScale > 0)
          ? null
          : {
              ratio: state.scale / state.fitScale,
              at: worldAt(...centre()),
            };
      measure();
      if (!before || !(state.fitScale > 0)) {
        fit();
        return;
      }
      state.scale = Math.min(
        maxScale(),
        Math.max(state.fitScale, state.fitScale * before.ratio),
      );
      state.fitted = state.scale <= state.fitScale * 1.001;
      if (state.fitted) {
        fit();
        return;
      }
      layout();
      place(before.at[0], before.at[1], ...centre());
      syncControls();
    }

    function framePoint(event) {
      const box = scroller.getBoundingClientRect();
      return [event.clientX - box.left, event.clientY - box.top];
    }

    const onWheel = (event) => {
      if (!event.ctrlKey && !event.metaKey) return;
      event.preventDefault();
      const lines = event.deltaMode === 1 ? LINE_PIXELS : 1;
      const factor = Math.exp(-event.deltaY * lines * WHEEL_ZOOM);
      zoom(factor, ...framePoint(event));
    };
    addListener(cleanups, scroller, "wheel", onWheel, { passive: false });

    // A mouse pans by dragging; a click that didn't drag reaches the
    // panel's selection. One finger scrolls natively; two pinch.
    const onPointerDown = (event) => {
      if (event.pointerType !== "mouse" || event.button !== 0) return;
      if (
        typeof root.focus === "function" &&
        !root.contains(doc.activeElement)
      ) {
        try {
          root.focus({ preventScroll: true });
        } catch {
          root.focus();
        }
      }
      state.press = { x: event.clientX, y: event.clientY };
      state.dragged = false;
    };
    const onPointerMove = (event) => {
      if (!state.press) return;
      if (!root.isConnected) {
        view.destroy();
        return;
      }
      const dx = event.clientX - state.press.x;
      const dy = event.clientY - state.press.y;
      if (!state.dragged && Math.hypot(dx, dy) < DRAG_SLOP) return;
      if (!state.dragged) {
        state.dragged = true;
        scroller.classList.add("dragging");
      }
      state.press = { x: event.clientX, y: event.clientY };
      scroller.scrollLeft -= dx;
      scroller.scrollTop -= dy;
    };
    const onPointerUp = () => {
      if (!state.press) return;
      state.press = null;
      scroller.classList.remove("dragging");
    };
    addListener(cleanups, scroller, "pointerdown", onPointerDown);
    addListener(cleanups, win, "pointermove", onPointerMove);
    addListener(cleanups, win, "pointerup", onPointerUp);
    addListener(cleanups, win, "pointercancel", onPointerUp);

    const seedPinch = (touches) => {
      const [x0, y0] = framePoint(touches[0]);
      const [x1, y1] = framePoint(touches[1]);
      state.pinch = {
        dist: Math.max(1, Math.hypot(x1 - x0, y1 - y0)),
        midX: (x0 + x1) / 2,
        midY: (y0 + y1) / 2,
      };
    };
    const onTouchStart = (event) => {
      if (event.touches.length === 2) seedPinch(event.touches);
      else state.pinch = null;
    };
    const onTouchMove = (event) => {
      if (event.touches.length > 2) {
        if (event.cancelable) event.preventDefault();
        return;
      }
      if (event.touches.length !== 2 || !state.pinch) return;
      if (event.cancelable) event.preventDefault();
      const [x0, y0] = framePoint(event.touches[0]);
      const [x1, y1] = framePoint(event.touches[1]);
      const dist = Math.max(1, Math.hypot(x1 - x0, y1 - y0));
      const midX = (x0 + x1) / 2;
      const midY = (y0 + y1) / 2;
      pinch(
        dist / state.pinch.dist,
        state.pinch.midX,
        state.pinch.midY,
        midX,
        midY,
      );
      state.pinch = { dist, midX, midY };
    };
    const onTouchEnd = (event) => {
      if (event.touches.length === 2) seedPinch(event.touches);
      else state.pinch = null;
    };
    addListener(cleanups, scroller, "touchstart", onTouchStart, {
      passive: true,
    });
    addListener(cleanups, scroller, "touchmove", onTouchMove, {
      passive: false,
    });
    addListener(cleanups, scroller, "touchend", onTouchEnd, { passive: true });
    addListener(cleanups, scroller, "touchcancel", () => (state.pinch = null), {
      passive: true,
    });
    // A copy of the layout view's: no page zoom from a pinch on the view's
    // chrome, nor from Safari's gestures.
    addListener(
      cleanups,
      sr,
      "touchmove",
      (event) => {
        if (event.touches.length > 1 && !scroller.contains(event.target)) {
          event.preventDefault();
        }
      },
      { passive: false },
    );
    for (const type of ["gesturestart", "gesturechange"]) {
      addListener(cleanups, sr, type, (event) => event.preventDefault(), {
        passive: false,
      });
    }

    if (zoomIn) {
      addListener(cleanups, zoomIn, "click", () =>
        zoom(BUTTON_ZOOM, ...centre()),
      );
    }
    if (zoomOut) {
      addListener(cleanups, zoomOut, "click", () =>
        zoom(1 / BUTTON_ZOOM, ...centre()),
      );
    }
    if (fitButton) addListener(cleanups, fitButton, "click", () => fit());

    // Keys, as the layout view scopes them: to the view that the key's
    // target or the focus is in, or to the page's only view.
    const onKeyDown = (event) => {
      if (!root.isConnected) {
        view.destroy();
        return;
      }
      const target =
        (typeof event.composedPath === "function" && event.composedPath()[0]) ||
        event.target;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.isContentEditable)
      ) {
        return;
      }
      const viewOf = (el) =>
        el && typeof el.closest === "function"
          ? el.closest(".schematic-view")
          : null;
      const targetView = viewOf(event.target);
      if (targetView && targetView !== root) return;
      const activeView = viewOf(doc.activeElement);
      if (activeView && activeView !== root) return;
      if (
        !targetView &&
        !activeView &&
        doc.querySelectorAll(".schematic-view").length > 1
      ) {
        return;
      }
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      let handled = true;
      if (event.key === "+" || event.key === "=")
        zoom(BUTTON_ZOOM, ...centre());
      else if (event.key === "-" || event.key === "_")
        zoom(1 / BUTTON_ZOOM, ...centre());
      else if (event.key === "0") fit();
      else if (event.key === "Escape") handled = view.escape();
      else handled = false;
      if (handled) event.preventDefault();
    };
    addListener(cleanups, win, "keydown", onKeyDown);

    let observer = null;
    if (typeof win.ResizeObserver === "function") {
      observer = new win.ResizeObserver(() => {
        if (!root.isConnected) {
          view.destroy();
          return;
        }
        resize();
      });
      observer.observe(root);
      observer.observe(scroller);
    } else {
      addListener(cleanups, win, "resize", resize);
    }
    resize();

    return {
      state,
      zoom,
      pinch,
      fit,
      resize,
      worldAt,
      maxScale,
      // Whether the press that ends in this click dragged, which the click
      // then doesn't select by.
      takeDrag() {
        const dragged = state.dragged;
        state.dragged = false;
        return dragged;
      },
      destroy() {
        clearListeners(cleanups);
        if (observer) observer.disconnect();
        observer = null;
      },
    };
  }

  // ---------------------------------------------------------------------
  // The panel: an Alpine component over the drawing. Every property is
  // declared, as a component that a host's own Alpine component holds
  // shares any property that it doesn't declare.
  // ---------------------------------------------------------------------

  // The part or net that a drawing's element names, nearest it.
  function named(svg, target) {
    const el =
      target && typeof target.closest === "function"
        ? target.closest("[data-part], [data-net]")
        : null;
    if (!el || !svg.contains(el)) return null;
    if (el.dataset.net !== undefined && !el.dataset.part) {
      return { kind: "net", name: el.dataset.net };
    }
    return { kind: "part", name: el.dataset.part };
  }

  function same(a, b) {
    return a === b || (!!a && !!b && a.kind === b.kind && a.name === b.name);
  }

  // The drawing's elements of each net and each part, which a paint marks.
  function indexDrawing(svg) {
    const nets = new Map();
    const parts = new Map();
    const add = (map, key, el) => {
      if (!map.has(key)) map.set(key, []);
      map.get(key).push(el);
    };
    svg
      .querySelectorAll(
        ".wire[data-net], .junction[data-net], .label[data-net], .flag[data-net], .pin-target[data-net]",
      )
      .forEach((el) => add(nets, el.dataset.net, el));
    svg
      .querySelectorAll(".part[data-part]")
      .forEach((el) => add(parts, el.dataset.part, el));
    return { nets, parts };
  }

  // What the panel says of a link of its inspector, or of a row.
  function linked(el) {
    if (!el) return null;
    if (el.dataset.net !== undefined)
      return { kind: "net", name: el.dataset.net };
    if (el.dataset.part !== undefined)
      return { kind: "part", name: el.dataset.part };
    if (el.dataset.intent !== undefined)
      return { kind: "intent", name: el.dataset.intent };
    return null;
  }

  function component(view) {
    const { svg, root, sr, win, data } = view;
    const marks = sr.querySelector("svg.marks");
    const index = indexDrawing(svg);
    const cleanups = [];
    let marked = [];
    let shownMarks = [];

    return {
      // What the pointer is on in the drawing or the list of intents,
      // which the inspector shows.
      hover: null,
      // What the pointer is on among the inspector's links, which the
      // drawing marks and the inspector doesn't follow, so that it stays.
      peeked: null,
      // What is selected: a part, a net or an intent, by kind and name (an
      // intent's name is its index in the file's list).
      sel: null,

      init() {
        addListener(cleanups, svg, "pointerover", (event) => {
          const hit = named(svg, event.target);
          if (!same(hit, this.hover)) this.hover = hit;
        });
        addListener(cleanups, svg, "pointerleave", () => {
          if (this.hover && this.hover.kind !== "intent") this.hover = null;
        });
        addListener(cleanups, view.scroller, "click", (event) => {
          if (view.zoom.takeDrag()) return;
          this.select(named(svg, event.target));
        });
        addListener(cleanups, win, "ledare:select", (event) =>
          this.follow(event.detail),
        );
        view.escape = () => {
          if (!this.sel) return false;
          this.sel = null;
          this.announce();
          return true;
        };
      },

      destroy() {
        clearListeners(cleanups);
        view.escape = () => false;
      },

      // What the inspector shows: what is pointed at, else what is
      // selected, else the block.
      get focus() {
        return this.hover || this.sel;
      },

      shows(el) {
        const focus = this.focus;
        if (!focus) return el.dataset.kind === "idle";
        return el.dataset.kind === focus.kind && el.dataset.name === focus.name;
      },

      pinned(el) {
        return (
          !!this.sel &&
          this.sel.kind === "intent" &&
          this.sel.name === el.dataset.intent
        );
      },

      point(el) {
        this.hover = el ? linked(el) : null;
      },

      pin(el) {
        const it = linked(el);
        this.sel = same(it, this.sel) ? null : it;
        this.announce();
      },

      // Selects `it`, a part or a net, or nothing; again, nothing.
      select(it) {
        this.sel = !it || same(it, this.sel) ? null : it;
        this.announce();
      },

      jump(event) {
        const button =
          event.target.closest && event.target.closest("button.jump");
        if (!button) return;
        this.peeked = null;
        this.hover = null;
        const it = linked(button);
        if (it) {
          this.sel = it;
          this.announce();
        }
      },

      peek(event) {
        const button =
          event && event.target.closest
            ? event.target.closest("button.jump")
            : null;
        const it = button ? linked(button) : null;
        if (!same(it, this.peeked)) this.peeked = it;
      },

      // Tells the page's other views what is selected, as `ledare:select`
      // on the window, a part's or a net's name, or nothing.
      announce() {
        const sel = this.sel && this.sel.kind !== "intent" ? this.sel : null;
        win.dispatchEvent(
          new win.CustomEvent("ledare:select", {
            detail: {
              kind: sel ? sel.kind : null,
              name: sel ? sel.name : null,
              source: root.id,
            },
          }),
        );
      },

      // Follows another view's selection, where this drawing has what it
      // names.
      follow(detail) {
        if (!detail || detail.source === root.id) return;
        if (!detail.kind) {
          if (this.sel && this.sel.kind !== "intent") this.sel = null;
          return;
        }
        const known =
          (detail.kind === "part" && data.parts.includes(detail.name)) ||
          (detail.kind === "net" && data.nets.includes(detail.name));
        if (known) this.sel = { kind: detail.kind, name: detail.name };
      },

      // Marks the drawing: what is selected, what is pointed at, and an
      // intent's parts, nets and marks, each in its colour. The rest stays
      // as it is drawn: dimming it made the drawing's overlapping lines
      // show through each other, and the colours are plain enough.
      paint() {
        const sel = this.sel;
        const hover = this.hover;
        const peeked = this.peeked;
        for (const el of marked) {
          el.classList.remove("is-sel", "is-hover", "is-intent");
        }
        for (const el of shownMarks) el.classList.remove("on");
        marked = [];
        shownMarks = [];
        const mark = (els, cls) => {
          for (const el of els || []) {
            el.classList.add(cls);
            marked.push(el);
          }
        };
        const intent = (name) => {
          const it = data.intents[Number(name)];
          if (!it || !it.present) return;
          for (const part of it.parts) mark(index.parts.get(part), "is-intent");
          for (const net of it.nets) mark(index.nets.get(net), "is-intent");
          const g =
            marks &&
            marks.querySelector(`:scope > g[data-intent="${Number(name)}"]`);
          if (g) {
            g.classList.add("on");
            shownMarks.push(g);
          }
        };
        if (sel) {
          if (sel.kind === "part") mark(index.parts.get(sel.name), "is-sel");
          else if (sel.kind === "net") mark(index.nets.get(sel.name), "is-sel");
          else if (sel.kind === "intent") intent(sel.name);
        }
        for (const it of [hover, peeked]) {
          if (!it) continue;
          if (it.kind === "intent") intent(it.name);
          else if (it.kind === "part")
            mark(index.parts.get(it.name), "is-hover");
          else if (it.kind === "net") mark(index.nets.get(it.name), "is-hover");
        }
      },
    };
  }
})();
