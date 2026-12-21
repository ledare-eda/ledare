// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Entry point for Ledare's unified interactive layout viewer
// (Logical / Proportional / Mask / Interface), bundled by esbuild into one
// inline zero-global browser IIFE.
//
// Canvas 2D rendering, zoom/pan/fit, readout, and mode switching run in plain
// script so headless PNG rendering and hosts without Alpine work untouched.
// The sidebar's tabs and lists, 2-column inspector, compact swatch tooltip,
// and `ledare:select` cross-probing live in an Alpine component mounted from
// `<template class="chrome">` once Alpine is present.

import { mountAlpineTemplate } from "../../common/js/alpine.mjs";
import { addListener, clearListeners } from "../../common/js/listeners.mjs";
import { attachShadow, findMountHost } from "../../common/js/shadow.mjs";
import {
  BUTTON_ZOOM,
  bindTrackpadPinch,
  focusHostWithoutScroll,
  isEditableKeyTarget,
  ownsKeyEvent,
  wheelZoomFactor,
} from "../../common/js/viewport.mjs";
import { decode } from "./decode.mjs";
import {
  applyFit,
  canPan,
  panBounds,
  pinchTransform,
  refreshReadout,
  relaxCarryBounds,
  syncAnimCam,
  syncControls,
  translate,
  viewportAnchor,
  zoom,
} from "./camera.mjs";
import { repelLabels } from "./labels.mjs";
import { syncLegend } from "./legend.mjs";
import { applyFocus } from "./focus.mjs";
import { draw, hitTest, requestDraw } from "./draw_scene.mjs";
import {
  focusToSelectionIdentity,
  makeSelectionFocus,
  sameFocus,
} from "./interface_model.mjs";
import {
  announceSelection,
  applyHostOptions,
  chromeComponent,
  devicePoint,
  hideSwatchTip,
  inspectorFocusState,
  notifyHostFocusCleared,
  resize,
  restoreFocusFromInspector,
  revealSelectionIfOffscreen,
  setMode,
  syncChrome,
  syncInspectorLock,
} from "./chrome.mjs";

function mount(root) {
  const doc = root.ownerDocument;
  const win = doc.defaultView || globalThis;
  const sr = attachShadow(root) || root;
  const dataNode = root.querySelector(
    ':scope > script[type="application/json"]',
  );
  if (!dataNode) return;
  const data = decode(JSON.parse(dataNode.textContent || "{}"));
  const shell = sr.querySelector(".shell");
  const body = sr.querySelector(".body");
  const frame = sr.querySelector(".frame");
  const canvas = sr.querySelector("canvas");
  const scroller = sr.querySelector(".scroller");
  const spacer = sr.querySelector(".spacer");
  const bar = sr.querySelector(".bar");
  const legend = sr.querySelector(".legend");
  const titleBadge = sr.querySelector(".title-badge");
  const readout = sr.querySelector(".readout");
  const declBanner = sr.querySelector(".decl-banner");
  const btnInterface = sr.querySelector(".mode-interface");
  const btnLogical = sr.querySelector(".mode-logical");
  const btnProp = sr.querySelector(".mode-prop");
  const btnMask = sr.querySelector(".mode-mask");
  const zoomOut = sr.querySelector(".zoom-out");
  const fitBtn = sr.querySelector(".fit");
  const zoomIn = sr.querySelector(".zoom-in");

  if (titleBadge) {
    titleBadge.textContent = data.pdk
      ? `${data.title} · ${data.pdk}`
      : data.title;
    if (!titleBadge.textContent) titleBadge.style.display = "none";
  }
  const maskOnly =
    !data.hasLogical &&
    !data.hasProp &&
    !data.hasInterface &&
    Boolean(data.mask);
  const interfaceOnly =
    data.hasInterface && !data.hasLogical && !data.hasProp && !data.mask;
  if (maskOnly) {
    root.classList.add("mask-only");
    if (
      data.devices.length === 0 &&
      data.nets.length === 0 &&
      data.ports.length === 0 &&
      data.statements.length === 0
    ) {
      root.classList.add("no-tabs", "no-inspector");
    }
  }
  if (interfaceOnly) {
    root.classList.add("interface-only");
  }
  if (data.initialMode === "interface") {
    root.classList.add("mode-interface");
  }
  if (btnInterface) {
    btnInterface.classList.toggle("hidden", !data.hasInterface);
    btnInterface.disabled = !data.hasInterface;
    btnInterface.classList.toggle("active", data.initialMode === "interface");
    if (!data.hasInterface) {
      btnInterface.title = "No physical interface supplied";
    }
  }
  if (btnLogical) {
    btnLogical.classList.toggle("active", data.initialMode === "logical");
    if (!data.hasLogical) {
      btnLogical.disabled = true;
      btnLogical.title = "No routing diagram supplied";
    }
  }
  if (btnProp) {
    btnProp.classList.toggle("active", data.initialMode === "prop");
    if (!data.hasProp) {
      btnProp.disabled = true;
      btnProp.title = "No lowered data supplied";
    }
  }
  if (btnMask) {
    btnMask.classList.toggle("active", data.initialMode === "mask");
    if (!data.mask) {
      btnMask.disabled = true;
      btnMask.title = "No GDS supplied";
    }
  }

  const startT = data.initialMode === "logical" ? 0 : 1;
  // Keep programmatic focus scoping on `.shell` inside the shadow root rather
  // than `tabindex="-1"` on the shadow host (which excludes the shadow tree
  // from sequential Tab navigation in Chromium).
  if (shell && !shell.hasAttribute("tabindex")) shell.tabIndex = -1;
  const defaultTab = interfaceOnly
    ? data.interface?.declarationOnly ||
      !data.interface?.hasGeometry ||
      (data.interface?.ports || []).length === 0
      ? "interface"
      : "ports"
    : "layers";
  const view = {
    root,
    sr,
    shell,
    body,
    sidebar: null,
    swatchTip: null,
    inspector: null,
    inspectorLocked: false,
    inspectorUnlockGen: 0,
    hostOptions: { hideTitle: false, slimInspector: false },
    chrome: null,
    tipTarget: null,
    tipLayer: null,
    window: win,
    data,
    canvas,
    context: canvas.getContext("2d"),
    scroller,
    spacer,
    bar,
    legend,
    legendStamp: null,
    titleBadge,
    readout,
    declBanner,
    btnInterface,
    btnLogical,
    btnProp,
    btnMask,
    zoomOut,
    fitBtn,
    zoomIn,
    patterns: new Map(),
    maskPatterns: new Map(),
    scratch: null,
    ratio: win.devicePixelRatio || 1,
    mode: data.initialMode,
    modeT: startT,
    targetT: startT,
    animFrom: 0,
    animStart: null,
    animGen: 0,
    animating: false,
    animCam: null,
    animRafId: null,
    drawRafId: null,
    destroyed: false,
    destroy: null,
    scale: 1,
    fitScale: 1,
    x: 0,
    y: 0,
    stippleX: 0,
    stippleY: 0,
    fitted: true,
    carryBounds: null,
    pendingReveal: null,
    pendingSelectionReveal: null,
    morphOverlay: null,
    childLabelMorph: null,
    panelOpen: false,
    dragging: false,
    dragStart: null,
    dragMoved: false,
    scrollMaxX: 0,
    scrollMaxY: 0,
    syncedLeft: 0,
    syncedTop: 0,
    lastPointer: null,
    activeTab: defaultTab,
    hover: null,
    focusedLayer: null,
    hoverHit: false,
    pinned: null,
    pending: false,
    hitTargets: [],
    railTagBoxes: [],
    lastOverlayTags: [],
    childLabelBoxes: [],
    childAttachmentBoxes: [],
  };

  const cleanups = [];
  let ro = null;
  let densityCleanup = null;

  root._layoutView = {
    view,
    setMode: (mode, instant) => setMode(view, mode, instant),
    pin: (focus) => {
      if (view.destroyed) return;
      const wasSet = view.pinned?.kind === "set";
      view.pinned = focus;
      syncChrome(view);
      if (wasSet && focus?.kind !== "set") notifyHostFocusCleared(view);
      draw(view);
    },
    select: (identity) => {
      if (view.destroyed) return false;
      const wasSet = view.pinned?.kind === "set";
      if (!identity) {
        view.hover = null;
        view.pinned = null;
        syncChrome(view);
        if (wasSet) notifyHostFocusCleared(view);
        draw(view);
        return true;
      }
      const focusObj = makeSelectionFocus(identity);
      const matched = Boolean(
        focusObj && view.data.ifaceIndex?.byId.has(focusObj.id),
      );
      view.hover = null;
      view.pinned = matched ? focusObj : null;
      if (matched) revealSelectionIfOffscreen(view, focusObj);
      syncChrome(view);
      if (wasSet) notifyHostFocusCleared(view);
      draw(view);
      return matched;
    },
    getSelection: () => {
      const sel = focusToSelectionIdentity(view.pinned, view.data);
      return sel ? { ...sel } : null;
    },
    focus: (spec, options) => applyFocus(view, spec, options),
    configure: (options) => applyHostOptions(view, options),
    panBounds: () => panBounds(view),
    hitTest: (px, py, options) => hitTest(view, px, py, null, options),
    zoom: (factor, px, py) => {
      if (view.destroyed) return false;
      const ok = zoom(view, factor, px, py);
      if (ok) draw(view);
      return ok;
    },
    translate: (dx, dy) => {
      if (view.destroyed) return false;
      const ok = translate(view, dx, dy);
      if (ok) draw(view);
      return ok;
    },
    repelLabels,
    destroy: () => {
      if (view.destroy) view.destroy();
    },
  };

  if (btnInterface) {
    addListener(cleanups, btnInterface, "click", () =>
      setMode(view, "interface", false),
    );
  }
  if (btnLogical) {
    addListener(cleanups, btnLogical, "click", () =>
      setMode(view, "logical", false),
    );
  }
  if (btnProp) {
    addListener(cleanups, btnProp, "click", () => setMode(view, "prop", false));
  }
  if (btnMask) {
    addListener(cleanups, btnMask, "click", () => setMode(view, "mask", false));
  }

  const zoomAnchor = () =>
    view.fitted ? viewportAnchor(view) : [canvas.width / 2, canvas.height / 2];
  if (zoomIn) {
    addListener(cleanups, zoomIn, "click", () => {
      const [ax, ay] = zoomAnchor();
      if (zoom(view, BUTTON_ZOOM, ax, ay)) {
        requestDraw(view);
      }
    });
  }
  if (zoomOut) {
    addListener(cleanups, zoomOut, "click", () => {
      const [ax, ay] = zoomAnchor();
      if (zoom(view, 1 / BUTTON_ZOOM, ax, ay)) {
        requestDraw(view);
      }
    });
  }
  if (fitBtn) {
    addListener(cleanups, fitBtn, "click", () => {
      if (applyFit(view)) requestDraw(view);
    });
  }

  const surfaces = scroller ? [scroller, canvas] : [canvas];
  let pinch = null;
  let touches = 0;
  const trackpad = bindTrackpadPinch(cleanups, {
    win,
    shadow: sr,
    surface: frame,
    point: (event) => devicePoint(view, event),
    centre: () => [canvas.width / 2, canvas.height / 2],
    lastPointer: () => view.lastPointer,
    hasTouch: () => touches > 0 || pinch !== null,
    zoom: (factor, px, py) => {
      if (zoom(view, factor, px, py)) requestDraw(view);
    },
  });
  if (scroller) {
    addListener(cleanups, scroller, "scroll", () => {
      const left = scroller.scrollLeft;
      const top = scroller.scrollTop;
      const leftChanged = left !== view.syncedLeft;
      const topChanged = top !== view.syncedTop;
      if (!leftChanged && !topChanged) return;
      view.syncedLeft = left;
      view.syncedTop = top;
      const b = panBounds(view);
      let nx = view.x;
      let ny = view.y;
      if (leftChanged && view.scrollMaxX > 0 && b.rangeX > 0) {
        const clamped = Math.min(view.scrollMaxX, Math.max(0, left));
        nx = b.maxX - (clamped / view.scrollMaxX) * b.rangeX;
      }
      if (topChanged && view.scrollMaxY > 0 && b.rangeY > 0) {
        const clamped = Math.min(view.scrollMaxY, Math.max(0, top));
        ny = b.maxY - (clamped / view.scrollMaxY) * b.rangeY;
      }
      const actualX = nx - view.x;
      const actualY = ny - view.y;
      if (Math.abs(actualX) <= 1e-6 && Math.abs(actualY) <= 1e-6) return;
      view.stippleX += actualX;
      view.stippleY += actualY;
      view.x = nx;
      view.y = ny;
      view.fitted = false;
      relaxCarryBounds(view);
      syncAnimCam(view);
      refreshReadout(view);
      requestDraw(view);
    });
  }

  const onWheel = (event) => {
    if (!event.ctrlKey && !event.metaKey) return;
    event.preventDefault();
    if (trackpad.consumesWheel(event)) return;
    const factor = wheelZoomFactor(event);
    const [px, py] = devicePoint(view, event);
    if (zoom(view, factor, px, py)) requestDraw(view);
  };

  // Prevent mobile browser pinch-to-zoom on surrounding chrome (toolbar,
  // sidebar, legend, inspector) while preserving pinch-zoom inside the stage.
  addListener(
    cleanups,
    sr,
    "touchmove",
    (event) => {
      if (
        event.touches.length > 1 &&
        !surfaces.some((s) => s.contains(event.target))
      ) {
        event.preventDefault();
      }
    },
    { passive: false },
  );
  const handleSurfaceTap = (clientX, clientY) => {
    if (view.mode === "mask") return;
    const box = view.canvas.getBoundingClientRect();
    const px = (clientX - box.left) * view.ratio;
    const py = (clientY - box.top) * view.ratio;
    // What a click pins is what the pointer shows hovered, and where it
    // shows nothing, the click-only target under it.
    const hit = hitTest(view, px, py, view.hover);
    const wasSet = view.pinned?.kind === "set";
    if (hit && sameFocus(view.pinned, hit)) {
      view.pinned = null;
    } else {
      view.pinned = hit;
    }
    syncChrome(view);
    if (wasSet) {
      notifyHostFocusCleared(view);
      if (view.pinned) announceSelection(view);
    } else {
      announceSelection(view);
    }
    requestDraw(view);
  };

  const seedPinch = (points) => {
    const [t0, t1] = points;
    const [x0, y0] = devicePoint(view, t0);
    const [x1, y1] = devicePoint(view, t1);
    pinch = {
      dist: Math.max(1, Math.hypot(x1 - x0, y1 - y0)),
      midX: (x0 + x1) * 0.5,
      midY: (y0 + y1) * 0.5,
    };
  };
  // Leave 1-finger touches untouched so native scrolling (and the host chat
  // scroll view on mobile) behaves cleanly with zero jump; handle 2-finger
  // pinch-zoom and 2-finger 2D pan directly.
  const onTouchStart = (event) => {
    touches = event.touches.length;
    trackpad.cancel();
    if (touches === 2) {
      seedPinch(event.touches);
    } else {
      pinch = null;
    }
  };
  const onTouchMove = (event) => {
    touches = event.touches.length;
    if (touches > 2) {
      if (event.cancelable) event.preventDefault();
      return;
    }
    if (touches !== 2 || !pinch) return;
    if (event.cancelable) event.preventDefault();
    const [t0, t1] = event.touches;
    const [x0, y0] = devicePoint(view, t0);
    const [x1, y1] = devicePoint(view, t1);
    const dist = Math.max(1, Math.hypot(x1 - x0, y1 - y0));
    const midX = (x0 + x1) * 0.5;
    const midY = (y0 + y1) * 0.5;
    const factor = dist / pinch.dist;
    if (pinchTransform(view, factor, pinch.midX, pinch.midY, midX, midY)) {
      requestDraw(view);
    }
    pinch = { dist, midX, midY };
  };
  const onTouchEnd = (event) => {
    touches = event.touches.length;
    if (touches === 2) {
      seedPinch(event.touches);
    } else {
      pinch = null;
    }
  };
  const onTouchCancel = (event) => {
    touches = event.touches?.length ?? 0;
    pinch = null;
  };
  // The last touch of a mixed-target pinch can end outside the drawing.
  const onWindowTouchEnd = (event) => {
    touches = event.touches?.length ?? 0;
    if (touches < 2) pinch = null;
  };
  for (const type of ["touchend", "touchcancel"]) {
    addListener(cleanups, win, type, onWindowTouchEnd, {
      capture: true,
      passive: true,
    });
  }
  addListener(cleanups, win, "blur", () => {
    trackpad.cancel();
    touches = 0;
    pinch = null;
  });

  const onMouseDown = (event) => {
    if (event.button !== 0) return;
    trackpad.cancel();
    focusHostWithoutScroll(shell || root, doc);
    view.dragging = true;
    view.dragMoved = false;
    view.dragStart = { x: event.clientX, y: event.clientY };
    if (canPan(view)) {
      for (const s of surfaces) s.style.cursor = "grabbing";
    }
  };
  // Pan once per event (surface sees it before window so readout reflects
  // the layout point now under the pointer).
  let panned = null;
  const pan = (event) => {
    if (!root.isConnected) {
      destroy();
      return;
    }
    if (!view.dragging || !view.dragStart || event === panned) return;
    panned = event;
    const dx = (event.clientX - view.dragStart.x) * view.ratio;
    const dy = (event.clientY - view.dragStart.y) * view.ratio;
    if (Math.hypot(dx, dy) > 2) view.dragMoved = true;
    view.dragStart = { x: event.clientX, y: event.clientY };
    if (translate(view, dx, dy)) requestDraw(view);
  };
  const onMouseUp = () => {
    if (!root.isConnected) {
      destroy();
      return;
    }
    if (!view.dragging) return;
    view.dragging = false;
    view.dragStart = null;
    syncControls(view);
  };
  addListener(cleanups, win, "mousemove", pan);
  addListener(cleanups, win, "mouseup", onMouseUp);
  const onMouseEnter = () => {
    if (view.hover && view.hover.kind === "layer") {
      view.hover = null;
      hideSwatchTip(view);
      syncChrome(view);
      requestDraw(view);
    }
  };
  const onMouseMove = (event) => {
    view.lastPointer = { clientX: event.clientX, clientY: event.clientY };
    pan(event);
    refreshReadout(view);
    if (view.dragging) return;
    if (view.mode === "mask") {
      view.hoverHit = false;
      if (view.hover && view.hover.kind === "entity") {
        view.hover = null;
        syncChrome(view);
        requestDraw(view);
      }
      syncControls(view);
      return;
    }
    const [px, py] = devicePoint(view, event);
    const hit = hitTest(view, px, py, view.hover, { hover: true });
    // The cursor says what a click would pin, a click-only target too.
    view.hoverHit = hit !== null || hitTest(view, px, py, view.hover) !== null;
    syncControls(view);
    const same =
      (hit === null && view.hover === null) ||
      (hit !== null && view.hover !== null && sameFocus(hit, view.hover));
    if (!same) {
      view.hover = hit;
      syncChrome(view);
      requestDraw(view);
    }
  };
  const onMouseLeave = () => {
    view.lastPointer = null;
    view.hoverHit = false;
    refreshReadout(view);
    syncControls(view);
    if (
      view.hover &&
      (view.hover.kind === "entity" || view.hover.kind === "selection")
    ) {
      view.hover = null;
      syncChrome(view);
      requestDraw(view);
    }
  };
  const onClick = (event) => {
    if (view.dragMoved) {
      view.dragMoved = false;
      return;
    }
    handleSurfaceTap(event.clientX, event.clientY);
  };

  for (const surface of surfaces) {
    addListener(cleanups, surface, "wheel", onWheel, { passive: false });
    addListener(cleanups, surface, "touchstart", onTouchStart, {
      passive: true,
    });
    addListener(cleanups, surface, "touchmove", onTouchMove, {
      passive: false,
    });
    addListener(cleanups, surface, "touchend", onTouchEnd, { passive: true });
    addListener(cleanups, surface, "touchcancel", onTouchCancel, {
      passive: true,
    });
    addListener(cleanups, surface, "mousedown", onMouseDown);
    addListener(cleanups, surface, "mouseenter", onMouseEnter);
    addListener(cleanups, surface, "mousemove", onMouseMove);
    addListener(cleanups, surface, "mouseleave", onMouseLeave);
    addListener(cleanups, surface, "click", onClick);
  }

  const onKeyDown = (event) => {
    if (!root.isConnected) {
      destroy();
      return;
    }
    if (isEditableKeyTarget(event)) return;
    if (!ownsKeyEvent(event, root, doc)) return;
    if (event.key === "Escape" && view.pinned) {
      event.preventDefault();
      const focusState = inspectorFocusState(view);
      const wasSet = view.pinned.kind === "set";
      view.pinned = null;
      syncChrome(view);
      restoreFocusFromInspector(view, focusState);
      if (wasSet) {
        notifyHostFocusCleared(view);
      } else {
        announceSelection(view);
      }
      requestDraw(view);
    } else if (
      (event.key === "i" || event.key === "I" || event.key === "4") &&
      data.hasInterface
    ) {
      setMode(view, "interface", false);
    } else if (event.key === "1" && data.hasLogical) {
      setMode(view, "logical", false);
    } else if (event.key === "2" && data.hasProp) {
      setMode(view, "prop", false);
    } else if (event.key === "3" && data.mask) {
      setMode(view, "mask", false);
    } else if (event.key === "0") {
      if (applyFit(view)) requestDraw(view);
    }
  };
  addListener(cleanups, win, "keydown", onKeyDown);

  const onViewportChange = () => {
    if (!root.isConnected) {
      destroy();
      return;
    }
    // A canvas laid out anew is blank until it is drawn: drawn here, before
    // the frame is shown, it never shows blank while the stage changes size
    // (as it does through the drawer's opening and shutting).
    if (resize(view)) draw(view);
    else requestDraw(view);
  };
  if (typeof win.ResizeObserver === "function") {
    ro = new win.ResizeObserver(onViewportChange);
    ro.observe(root);
    ro.observe(canvas);
  } else {
    addListener(cleanups, win, "resize", onViewportChange);
  }
  const watchDensity = () => {
    if (view.destroyed || typeof win.matchMedia !== "function") return;
    const ratio = win.devicePixelRatio || 1;
    const query = win.matchMedia(`(resolution: ${ratio}dppx)`);
    const changed = () => {
      query.removeEventListener("change", changed);
      densityCleanup = null;
      if (!root.isConnected || view.destroyed) {
        destroy();
        return;
      }
      onViewportChange();
      watchDensity();
    };
    densityCleanup = () => {
      query.removeEventListener("change", changed);
    };
    query.addEventListener("change", changed);
  };
  watchDensity();

  const alpine = mountAlpineTemplate({
    root,
    sr,
    doc,
    win,
    cleanups,
    selector: ".body > template.chrome",
    attach: (chromeEl) => {
      // Bound on the element itself so no global name is leaked.
      chromeEl.ledareLayoutChrome = () => chromeComponent(view);
    },
    onMounted: (chromeEl) => {
      root.classList.add("chrome-ready");
      view.sidebar = chromeEl.querySelector(".sidebar");
      view.swatchTip = chromeEl.querySelector(".swatch-tip");
      view.inspector = chromeEl.querySelector(".inspector");
      syncInspectorLock(view);
    },
  });

  function destroy() {
    if (view.destroyed) return;
    view.destroyed = true;
    view.animGen += 1;
    view.animating = false;
    view.animCam = null;
    view.pending = false;
    if (typeof win.cancelAnimationFrame === "function") {
      if (view.drawRafId !== null) win.cancelAnimationFrame(view.drawRafId);
      if (view.animRafId !== null) win.cancelAnimationFrame(view.animRafId);
    }
    view.drawRafId = null;
    view.animRafId = null;
    hideSwatchTip(view);
    clearListeners(cleanups);
    alpine.destroy();
    view.chrome = null;
    view.sidebar = null;
    view.swatchTip = null;
    view.inspector = null;
    view.inspectorLocked = false;
    if (ro) {
      ro.disconnect();
      ro = null;
    }
    if (densityCleanup) {
      densityCleanup();
      densityCleanup = null;
    }
    view.patterns.clear();
    view.maskPatterns.clear();
    view.scratch = null;
    delete root._layoutView;
  }
  view.destroy = destroy;

  // The legend's row is settled before the stage is measured for the fit.
  syncLegend(view);
  resize(view);
  applyFit(view);
  draw(view);
}

/* global __ledareHost, __ledareHostId */
const explicitHost = typeof __ledareHost !== "undefined" ? __ledareHost : null;
const hostId = typeof __ledareHostId === "string" ? __ledareHostId : null;
const root = findMountHost(
  document,
  "layout-view",
  "_layoutView",
  explicitHost,
  hostId,
);
if (root) {
  mount(root);
}
