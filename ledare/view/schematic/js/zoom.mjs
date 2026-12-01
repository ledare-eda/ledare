// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Zoom and pan controller for the interactive schematic view: the drawing in
// a frame that scrolls natively, so that a trackpad's pan keeps its inertia
// and stops at the drawing's edges, as the layout view's scroller does; at its
// fit the frame doesn't scroll, and a wheel scrolls the host page.

import { addListener, clearListeners } from "../../common/js/listeners.mjs";
import {
  BUTTON_ZOOM,
  COMPACT_WIDTH,
  focusHostWithoutScroll,
  isEditableKeyTarget,
  keyTargetsViewOrPage,
  ownsKeyEvent,
  wheelZoomFactor,
} from "../../common/js/viewport.mjs";

// Below it, the intents are a strip above the inspector.
const NARROW_WIDTH = 520;
// How far the view zooms in, in times its fit, and how wide or tall its
// drawing may grow, in CSS pixels.
const MAX_ZOOM = 16;
const MAX_SIDE = 40000;
// How far a mouse moves before its press is a drag, not a click.
const DRAG_SLOP = 3;

// The union of the boxes, [x, y, width, height], of the tags that a
// host's annotations draw in `notes` (notes.mjs), each tag's rect and its
// leader, in the drawing's user units; null where there are none.
export function notesExtent(notes) {
  if (!notes) return null;
  let box = null;
  const add = (x0, y0, x1, y1) => {
    if (![x0, y0, x1, y1].every(Number.isFinite)) return;
    box = box
      ? [
          Math.min(box[0], x0, x1),
          Math.min(box[1], y0, y1),
          Math.max(box[2], x0, x1),
          Math.max(box[3], y0, y1),
        ]
      : [
          Math.min(x0, x1),
          Math.min(y0, y1),
          Math.max(x0, x1),
          Math.max(y0, y1),
        ];
  };
  const num = (el, name) => Number(el.getAttribute(name));
  for (const r of notes.querySelectorAll("g.note > rect")) {
    const x = num(r, "x");
    const y = num(r, "y");
    add(x, y, x + num(r, "width"), y + num(r, "height"));
  }
  for (const l of notes.querySelectorAll("g.note > line"))
    add(num(l, "x1"), num(l, "y1"), num(l, "x2"), num(l, "y2"));
  return box && [box[0], box[1], box[2] - box[0], box[3] - box[1]];
}

// The box that a view fits in its frame of `width` x `height` CSS pixels
// whose top `inset` pixels a breadcrumb's row keeps: the drawing's `box`
// joined with its annotations' `extent`, fitted whole into the frame below
// the row and centred there; as a view box of the frame's own proportion,
// which at the fit fills the frame, so that the zoom works from it as from
// any drawing's. The drawing's `box` itself where nothing is inset.
export function insetBox(box, extent, width, height, inset) {
  if (!(inset > 0) || !(width > 0) || !(height > inset)) return box;
  const x0 = extent ? Math.min(box[0], extent[0]) : box[0];
  const y0 = extent ? Math.min(box[1], extent[1]) : box[1];
  const x1 = extent
    ? Math.max(box[0] + box[2], extent[0] + extent[2])
    : box[0] + box[2];
  const y1 = extent
    ? Math.max(box[1] + box[3], extent[1] + extent[3])
    : box[1] + box[3];
  const bw = Math.max(x1 - x0, 1e-6);
  const bh = Math.max(y1 - y0, 1e-6);
  const scale = Math.min(width / bw, (height - inset) / bh);
  const w = width / scale;
  const h = height / scale;
  return [
    x0 - (w - bw) / 2,
    y0 - inset / scale - ((height - inset) / scale - bh) / 2,
    w,
    h,
  ];
}

export function viewBoxOf(svg) {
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

function isInteractiveKeyTarget(event) {
  const target =
    (typeof event.composedPath === "function" && event.composedPath()[0]) ||
    event.target;
  return !!(
    target &&
    typeof target.closest === "function" &&
    target.closest("button, a[href], select")
  );
}

export function zoomer(view) {
  const { root, sr, win, doc, scroller } = view;
  let content = scroller.querySelector(".content");
  let svg = view.svg;
  // In the bar, or over the drawing's corner in a view without a bar.
  const zoomOut = sr.querySelector(".seg.zoom > .zoom-out");
  const fitButton = sr.querySelector(".seg.zoom > .fit");
  const zoomIn = sr.querySelector(".seg.zoom > .zoom-in");
  let [vx, vy, vw, vh] = viewBoxOf(svg);
  // The pixels at the frame's top that a breadcrumb's row keeps at the fit,
  // or what measures them at each fit (`setInset`), and each drawing's own
  // view box, as its file wrote it,
  // which an inset fit widens for its drawing, marks and notes alike.
  let inset = 0;
  const ownBox = (el) => {
    if (el._ownBox === undefined) el._ownBox = el.getAttribute("viewBox");
    return el._ownBox;
  };
  const cleanups = [];
  const state = {
    // CSS pixels per user unit of the drawing.
    scale: 0,
    fitScale: 0,
    fitted: true,
    // The frame's size, which the fit is of.
    width: 0,
    height: 0,
    // Last visible scroll offsets, retained because browsers immediately zero
    // `scroller.scrollLeft`/`scrollTop` when an ancestor becomes `display: none`
    // before `ResizeObserver` runs.
    scrollLeft: 0,
    scrollTop: 0,
    // Last visible camera preserved while hidden (e.g., an inactive tab panel
    // delivering a 0x0 ResizeObserver notification) so returning restores zoom
    // and pan instead of resetting to Fit.
    hiddenCamera: null,
    // A mouse's press, and whether it became a drag.
    press: null,
    dragged: false,
    pinch: null,
    // An active Safari trackpad pinch (`GestureEvent`), tracked by its
    // previous cumulative `event.scale`.
    gesture: null,
    // Active touch points on the scroller, so Safari's GestureEvents that fire
    // alongside a two-finger touch pinch on iOS don't zoom a second time.
    touches: 0,
    // Last non-touch pointer position over the scroller, as a fallback focal
    // point if a Safari GestureEvent omits client coordinates.
    pointer: null,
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

  function visibleScroll() {
    if (scroller.clientWidth > 0 && scroller.clientHeight > 0) {
      state.scrollLeft = scroller.scrollLeft;
      state.scrollTop = scroller.scrollTop;
    }
    return [state.scrollLeft, state.scrollTop];
  }

  function setScroll(left, top) {
    scroller.scrollLeft = left;
    scroller.scrollTop = top;
    if (scroller.clientWidth > 0 && scroller.clientHeight > 0) {
      state.scrollLeft = scroller.scrollLeft;
      state.scrollTop = scroller.scrollTop;
    } else {
      state.scrollLeft = Math.max(0, left);
      state.scrollTop = Math.max(0, top);
    }
  }

  // The point of the drawing, in its user units, at a point of the frame.
  function worldAt(px, py) {
    const [, , ox, oy] = offsets();
    const [scrollLeft, scrollTop] = visibleScroll();
    return [
      vx + (scrollLeft + px - ox) / state.scale,
      vy + (scrollTop + py - oy) / state.scale,
    ];
  }

  // Scrolls so that the drawing's point (wx, wy) is at (px, py).
  function place(wx, wy, px, py) {
    const [, , ox, oy] = offsets();
    setScroll(
      ox + (wx - vx) * state.scale - px,
      oy + (wy - vy) * state.scale - py,
    );
  }

  function syncControls() {
    const atFit = state.fitted || state.scale <= state.fitScale * 1.001;
    const atMax = state.scale >= maxScale() / 1.001;
    if (zoomOut) zoomOut.disabled = atFit;
    if (fitButton) fitButton.disabled = atFit;
    // Unmeasured, it may still zoom in: it measures itself then.
    if (zoomIn) zoomIn.disabled = state.fitScale > 0 && atMax;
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

  // The view box of the drawing shown, its marks and its notes: their own,
  // or, where a breadcrumb's row is kept, the drawing and its annotations
  // fitted below it (`insetBox`); the zoom's world after it.
  function frame() {
    const own = ownBox(svg);
    const layers = Array.from(content.querySelectorAll(":scope > svg"));
    const top = typeof inset === "function" ? inset() : inset;
    if (!(top > 0)) {
      if (svg.getAttribute("viewBox") !== own)
        for (const layer of layers)
          layer.setAttribute("viewBox", ownBox(layer));
      [vx, vy, vw, vh] = viewBoxOf(svg);
      return;
    }
    const box = viewBoxOf({ getAttribute: () => own });
    const extent = notesExtent(content.querySelector(":scope > svg.notes"));
    const framed = insetBox(box, extent, state.width, state.height, top);
    const text = framed.map((v) => Number(v.toFixed(3))).join(" ");
    for (const layer of layers) {
      ownBox(layer);
      layer.setAttribute("viewBox", text);
    }
    [vx, vy, vw, vh] = viewBoxOf(svg);
  }

  function fit() {
    // The frame's size, then the view box framed in it, then its scale.
    measure();
    frame();
    measure();
    const changed =
      !state.fitted || state.scale !== state.fitScale || !!state.hiddenCamera;
    state.scale = state.fitScale;
    state.fitted = true;
    state.hiddenCamera = null;
    content.style.width = "100%";
    content.style.height = "100%";
    setScroll(0, 0);
    syncControls();
    return changed;
  }

  // As the layout view's `zoom`: by `factor` about the frame's point
  // (px, py), within the fit and the most, the fit itself where a zoom
  // out reaches it.
  function zoom(factor, px, py) {
    // A view mounted before it was laid out, as a copy that a host places
    // in a pane that it has yet to show, measures itself at its first.
    if (!(state.fitScale > 0)) resize();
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
    syncControls();
    place(wx, wy, px, py);
    return true;
  }

  // As the layout view's `pinchTransform`: by `factor` about where the
  // fingers were, (fromX, fromY), to where they are, (toX, toY).
  function pinch(factor, fromX, fromY, toX, toY) {
    if (!(state.fitScale > 0)) resize();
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
    syncControls();
    place(wx, wy, toX, toY);
    return true;
  }

  function centre() {
    return [state.width / 2, state.height / 2];
  }

  // After the frame's size changes: the same zoom of its fit about the
  // same point of the drawing at its centre, as the layout view's
  // `captureCamera` and `applyCamera` keep it. Zero-size observations (when an
  // ancestor panel hides the view) preserve the last visible camera instead of
  // resetting to Fit.
  function resize() {
    const nextWidth = scroller.clientWidth;
    const nextHeight = scroller.clientHeight;
    if (!(nextWidth > 0 && nextHeight > 0)) {
      if (!state.fitted && state.fitScale > 0 && !state.hiddenCamera) {
        state.hiddenCamera = snapshot();
      }
      measure();
      if (!state.hiddenCamera) fit();
      return;
    }
    const width = root.clientWidth;
    root.classList.toggle("compact", width > 0 && width < COMPACT_WIDTH);
    root.classList.toggle("narrow", width > 0 && width < NARROW_WIDTH);
    const restored = state.hiddenCamera;
    state.hiddenCamera = null;
    const [scrollLeft, scrollTop] = visibleScroll();
    const before = restored
      ? restored
      : state.fitted || !(state.fitScale > 0)
        ? null
        : {
            ratio: state.scale / state.fitScale,
            centre: worldAt(...centre()),
            width: state.width,
            height: state.height,
            scale: state.scale,
            scrollLeft,
            scrollTop,
          };
    measure();
    if (!before || !(state.fitScale > 0)) {
      fit();
      return;
    }
    if (
      restored &&
      state.width === before.width &&
      state.height === before.height
    ) {
      state.scale = Math.min(
        maxScale(),
        Math.max(state.fitScale, before.scale),
      );
      state.fitted = state.scale <= state.fitScale * 1.001;
      if (state.fitted) {
        fit();
        return;
      }
      layout();
      setScroll(before.scrollLeft, before.scrollTop);
      syncControls();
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
    if (before.centre) place(before.centre[0], before.centre[1], ...centre());
    syncControls();
  }

  function framePoint(event) {
    const box = scroller.getBoundingClientRect();
    return [event.clientX - box.left, event.clientY - box.top];
  }

  const onWheel = (event) => {
    if (!event.ctrlKey && !event.metaKey) return;
    event.preventDefault();
    // If Safari is already driving this pinch through GestureEvent, don't
    // zoom a second time from a synthetic Ctrl-wheel emitted alongside it.
    if (state.gesture && event.ctrlKey && !event.metaKey) return;
    zoom(wheelZoomFactor(event), ...framePoint(event));
  };
  addListener(cleanups, scroller, "wheel", onWheel, { passive: false });
  addListener(
    cleanups,
    scroller,
    "scroll",
    () => {
      visibleScroll();
    },
    { passive: true },
  );

  // A mouse pans by dragging; a click that didn't drag reaches the
  // panel's selection. One finger scrolls natively; two pinch.
  const onPointerDown = (event) => {
    if (event.pointerType !== "mouse" || event.button !== 0) return;
    state.gesture = null;
    state.touches = 0;
    focusHostWithoutScroll(root, doc);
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
    setScroll(scroller.scrollLeft - dx, scroller.scrollTop - dy);
  };
  const onPointerUp = () => {
    if (!state.press) return;
    state.press = null;
    scroller.classList.remove("dragging");
  };
  addListener(cleanups, scroller, "pointerdown", onPointerDown);
  addListener(
    cleanups,
    scroller,
    "pointermove",
    (event) => {
      if (
        event.pointerType !== "touch" &&
        Number.isFinite(event.clientX) &&
        Number.isFinite(event.clientY)
      ) {
        state.pointer = { clientX: event.clientX, clientY: event.clientY };
      }
    },
    { passive: true },
  );
  addListener(
    cleanups,
    scroller,
    "pointerleave",
    () => {
      state.pointer = null;
    },
    { passive: true },
  );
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
    state.touches = event.touches.length;
    state.gesture = null;
    if (event.touches.length === 2) seedPinch(event.touches);
    else state.pinch = null;
  };
  const onTouchMove = (event) => {
    state.touches = event.touches.length;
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
    state.touches = event.touches.length;
    if (event.touches.length === 2) seedPinch(event.touches);
    else state.pinch = null;
  };
  const onTouchCancel = (event) => {
    state.touches = event.touches ? event.touches.length : 0;
    state.pinch = null;
  };
  const onWinTouchEnd = (event) => {
    if (!root.isConnected) {
      view.destroy();
      return;
    }
    state.touches = event.touches ? event.touches.length : 0;
    if (state.touches < 2) state.pinch = null;
  };
  addListener(cleanups, scroller, "touchstart", onTouchStart, {
    passive: true,
  });
  addListener(cleanups, scroller, "touchmove", onTouchMove, {
    passive: false,
  });
  addListener(cleanups, scroller, "touchend", onTouchEnd, { passive: true });
  addListener(cleanups, scroller, "touchcancel", onTouchCancel, {
    passive: true,
  });
  // A touch that started outside the scroller delivers its final touchend or
  // touchcancel there, never on the scroller; track window-level releases so
  // `state.touches` cannot stay nonzero after a mixed-target pinch.
  addListener(cleanups, win, "touchend", onWinTouchEnd, {
    capture: true,
    passive: true,
  });
  addListener(cleanups, win, "touchcancel", onWinTouchEnd, {
    capture: true,
    passive: true,
  });

  // Safari reports trackpad pinch-to-zoom through proprietary GestureEvents
  // (`gesturestart`/`gesturechange`/`gestureend`, with cumulative `scale`)
  // rather than synthetic `Ctrl`-wheel events. Zoom on those over the drawing
  // when no touch contact is active (on iOS Safari both fire together, and
  // `touchmove` already handles the pinch and pan), and prevent default across
  // the shadow root so pinching chrome never zooms the host page.
  const gestureScale = (event) =>
    typeof event.scale === "number" &&
    Number.isFinite(event.scale) &&
    event.scale > 0
      ? event.scale
      : 0;
  const gesturePoint = (event) => {
    if (
      Number.isFinite(event.clientX) &&
      Number.isFinite(event.clientY) &&
      (event.clientX !== 0 || event.clientY !== 0)
    ) {
      return framePoint(event);
    }
    if (state.pointer) return framePoint(state.pointer);
    if (
      Number.isFinite(event.pageX) &&
      Number.isFinite(event.pageY) &&
      (event.pageX !== 0 || event.pageY !== 0)
    ) {
      return framePoint({
        clientX: event.pageX - (win.scrollX || 0),
        clientY: event.pageY - (win.scrollY || 0),
      });
    }
    if (Number.isFinite(event.clientX) && Number.isFinite(event.clientY)) {
      return framePoint(event);
    }
    return centre();
  };
  const onGestureStart = (event) => {
    if (event.cancelable) event.preventDefault();
    if (state.pinch || state.touches > 0) {
      state.gesture = null;
      return;
    }
    state.gesture = { scale: gestureScale(event) || 1 };
  };
  const onGestureChange = (event) => {
    if (event.cancelable) event.preventDefault();
    if (state.pinch || state.touches > 0 || !state.gesture) {
      state.gesture = null;
      return;
    }
    const scale = gestureScale(event);
    if (!(scale > 0)) return;
    const prev = state.gesture.scale;
    state.gesture.scale = scale;
    zoom(scale / prev, ...gesturePoint(event));
  };
  const onGestureEnd = (event) => {
    if (event && event.cancelable) event.preventDefault();
    state.gesture = null;
  };
  addListener(cleanups, scroller, "gesturestart", onGestureStart, {
    passive: false,
  });
  addListener(cleanups, scroller, "gesturechange", onGestureChange, {
    passive: false,
  });
  addListener(cleanups, scroller, "gestureend", onGestureEnd, {
    passive: false,
  });
  addListener(
    cleanups,
    win,
    "gestureend",
    () => {
      if (!root.isConnected) {
        view.destroy();
        return;
      }
      state.gesture = null;
    },
    { capture: true },
  );
  addListener(cleanups, win, "blur", () => {
    if (!root.isConnected) {
      view.destroy();
      return;
    }
    state.gesture = null;
    state.pinch = null;
    state.touches = 0;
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
  for (const type of ["gesturestart", "gesturechange", "gestureend"]) {
    addListener(
      cleanups,
      sr,
      type,
      (event) => {
        if (event.cancelable) event.preventDefault();
      },
      { passive: false },
    );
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
    if (isEditableKeyTarget(event)) return;
    if (!ownsKeyEvent(event, root, doc)) return;
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    let handled = true;
    if (event.key === "+" || event.key === "=") zoom(BUTTON_ZOOM, ...centre());
    else if (event.key === "-" || event.key === "_")
      zoom(1 / BUTTON_ZOOM, ...centre());
    else if (event.key === "0") fit();
    else if (event.key === "Escape") handled = view.escape();
    else if (
      event.key === "Enter" &&
      !isInteractiveKeyTarget(event) &&
      keyTargetsViewOrPage(event, root, doc)
    )
      handled = view.enter();
    else if (
      event.key === "Backspace" &&
      keyTargetsViewOrPage(event, root, doc)
    )
      handled = view.up();
    else handled = false;
    if (handled) event.preventDefault();
  };
  addListener(cleanups, win, "keydown", onKeyDown);

  function snapshot() {
    if (state.hiddenCamera && !(state.fitScale > 0)) {
      return { ...state.hiddenCamera };
    }
    const [scrollLeft, scrollTop] = visibleScroll();
    return {
      fitted: state.fitted,
      scale: state.scale,
      width: state.width,
      height: state.height,
      scrollLeft,
      scrollTop,
      ratio: state.fitScale > 0 ? state.scale / state.fitScale : 1,
      centre: state.fitScale > 0 ? worldAt(...centre()) : null,
    };
  }

  // Refreshes the retained visible scroll offsets right before a host hides the
  // view (e.g., switching tabs synchronously after a scroll before browsers
  // zero scroll offsets on `display: none`). Does not create `hiddenCamera`
  // until `resize()` actually observes a zero-size frame, so a same-frame
  // hide-and-show round trip never leaves a stale snapshot behind.
  function capture() {
    visibleScroll();
  }

  function setTarget(nextContent, nextSvg, saved = null) {
    if (!nextContent || !nextSvg) return;
    content = nextContent;
    svg = nextSvg;
    [vx, vy, vw, vh] = viewBoxOf(svg);
    state.hiddenCamera = null;
    // Fitted, it is framed anew (`fit`); restored, as it was left.
    state.press = null;
    state.dragged = false;
    state.pinch = null;
    state.gesture = null;
    state.touches = 0;
    scroller.classList.remove("dragging");
    measure();
    if (!saved || saved.fitted || !(state.fitScale > 0)) {
      fit();
      return;
    }
    if (state.width === saved.width && state.height === saved.height) {
      state.scale = Math.min(maxScale(), Math.max(state.fitScale, saved.scale));
      state.fitted = state.scale <= state.fitScale * 1.001;
      if (state.fitted) {
        fit();
        return;
      }
      layout();
      setScroll(saved.scrollLeft, saved.scrollTop);
      syncControls();
      return;
    }
    state.scale = Math.min(
      maxScale(),
      Math.max(state.fitScale, state.fitScale * saved.ratio),
    );
    state.fitted = state.scale <= state.fitScale * 1.001;
    if (state.fitted) {
      fit();
      return;
    }
    layout();
    if (saved.centre) place(saved.centre[0], saved.centre[1], ...centre());
    syncControls();
  }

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
    snapshot,
    capture,
    setTarget,
    // The pixels at the frame's top that a breadcrumb's row keeps at the
    // fit, or a function that measures them at each fit (`frame`).
    setInset(px) {
      inset = px;
    },
    // The host's annotations changed: a fit that counts them is taken anew.
    notesChanged() {
      if (state.fitted && inset) fit();
    },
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
