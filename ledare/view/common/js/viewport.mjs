// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Shared viewport interaction constants and helpers across Ledare's views
// (schematic_view and layout_view): compact breakpoint, trackpad/wheel zoom
// calibration, button zoom step, focus-safe keyboard scoping, and gesture
// guards.

import { addListener } from "./listeners.mjs";
import {
  closestAcrossShadows,
  containsAcrossShadows,
  deepActiveElement,
  hasMultipleMatchesAcrossShadows,
} from "./shadow.mjs";

export const COMPACT_WIDTH = 860;
export const WHEEL_ZOOM = 0.005;
export const LINE_PIXELS = 16;
export const BUTTON_ZOOM = 1.35;
export const VIEW_SELECTOR = ".ledare-view, .layout-view, .schematic-view";

/**
 * Computes the multiplicative zoom factor for a Ctrl/Cmd+wheel event,
 * normalizing line-based scroll deltas to CSS pixels.
 */
export function wheelZoomFactor(event) {
  const lines = event.deltaMode === 1 ? LINE_PIXELS : 1;
  return Math.exp(-event.deltaY * lines * WHEEL_ZOOM);
}

// Safari reports a trackpad pinch as cumulative GestureEvent scale values.
// The drawing takes incremental zoom steps, while gestures on its chrome
// also prevent page zoom. Touch events already drive the pinch on iOS.
export function bindTrackpadPinch(
  cleanups,
  { win, shadow, surface, point, centre, lastPointer, hasTouch, zoom },
) {
  let scale = 0;
  const cancel = () => {
    scale = 0;
  };
  const prevent = (event) => {
    if (event.cancelable) event.preventDefault();
  };
  const inDrawing = (event) => surface.contains(event.target);
  const validScale = (event) =>
    Number.isFinite(event.scale) && event.scale > 0 ? event.scale : 0;
  const anchor = (event) => {
    const hasClient =
      Number.isFinite(event.clientX) && Number.isFinite(event.clientY);
    if (hasClient && (event.clientX !== 0 || event.clientY !== 0)) {
      return point(event);
    }
    const pointer = lastPointer();
    if (pointer) return point(pointer);
    if (
      Number.isFinite(event.pageX) &&
      Number.isFinite(event.pageY) &&
      (event.pageX !== 0 || event.pageY !== 0)
    ) {
      return point({
        clientX: event.pageX - (win.scrollX || 0),
        clientY: event.pageY - (win.scrollY || 0),
      });
    }
    return hasClient ? point(event) : centre();
  };

  const options = { capture: true, passive: false };
  addListener(
    cleanups,
    shadow,
    "gesturestart",
    (event) => {
      prevent(event);
      scale = inDrawing(event) && !hasTouch() ? validScale(event) || 1 : 0;
    },
    options,
  );
  addListener(
    cleanups,
    shadow,
    "gesturechange",
    (event) => {
      prevent(event);
      if (!inDrawing(event)) return;
      if (hasTouch()) {
        cancel();
        return;
      }
      const next = validScale(event);
      if (!scale || !next) return;
      const factor = next / scale;
      scale = next;
      zoom(factor, ...anchor(event));
    },
    options,
  );
  addListener(
    cleanups,
    shadow,
    "gestureend",
    (event) => {
      prevent(event);
      cancel();
    },
    options,
  );
  addListener(cleanups, win, "gestureend", cancel, { capture: true });

  return {
    cancel,
    // Some hosts also emit a synthetic Ctrl-wheel for the same pinch.
    consumesWheel: (event) => scale > 0 && event.ctrlKey && !event.metaKey,
  };
}

const NON_EDITABLE_INPUT_TYPES = new Set([
  "button",
  "checkbox",
  "color",
  "file",
  "hidden",
  "image",
  "radio",
  "range",
  "reset",
  "submit",
]);

/**
 * Returns whether a keydown event targets an editable input/textarea,
 * checking `composedPath()` so fields inside a Shadow Root are detected.
 * Non-text `<input>` controls (such as layer visibility checkboxes) are not
 * editable text fields and still allow viewer keyboard shortcuts.
 */
export function isEditableKeyTarget(event) {
  const target =
    (typeof event.composedPath === "function" && event.composedPath()[0]) ||
    event.target;
  if (!target) return false;
  if (target.tagName === "TEXTAREA" || target.isContentEditable) return true;
  if (target.tagName === "INPUT") {
    const type =
      typeof target.type === "string" ? target.type.toLowerCase() : "";
    return !NON_EDITABLE_INPUT_TYPES.has(type);
  }
  return false;
}

function viewFromEvent(event, selector) {
  if (event && typeof event.composedPath === "function") {
    for (const node of event.composedPath()) {
      if (
        node &&
        typeof node.matches === "function" &&
        node.matches(selector)
      ) {
        return node;
      }
    }
  }
  return closestAcrossShadows(event ? event.target : null, selector);
}

/**
 * Returns whether a window-level keydown event belongs to `root` among all
 * Ledare views on the page (counting every viewer type and traversing open
 * Shadow DOM boundaries via `composedPath()` and `shadowRoot.activeElement`
 * so focus in a nested or sibling view never leaks keyboard shortcuts into an
 * unfocused view).
 */
export function ownsKeyEvent(event, root, doc, selector = VIEW_SELECTOR) {
  const targetView = viewFromEvent(event, selector);
  if (targetView) return targetView === root;
  const activeView = closestAcrossShadows(deepActiveElement(doc), selector);
  if (activeView) return activeView === root;
  return !hasMultipleMatchesAcrossShadows(doc, selector);
}

/**
 * Returns whether a keydown event's target is inside `root` or is no element
 * of the page's own: the body, where nothing has the focus. A key that a
 * page's control would otherwise get, as `Backspace`, is a view's only
 * then, also for the page's one view, which `ownsKeyEvent` gives every key.
 */
export function keyTargetsViewOrPage(event, root, doc) {
  const target =
    (typeof event.composedPath === "function" && event.composedPath()[0]) ||
    event.target;
  if (!target || target.nodeType !== 1) return true;
  if (target === doc.body || target === doc.documentElement) return true;
  return containsAcrossShadows(root, target);
}

/**
 * Moves keyboard focus to `root` without scrolling the host page when
 * focus is not already inside `root` (including any nested open Shadow Roots).
 */
export function focusHostWithoutScroll(root, doc) {
  const active = deepActiveElement(doc);
  if (
    typeof root.focus === "function" &&
    !containsAcrossShadows(root, active)
  ) {
    try {
      root.focus({ preventScroll: true });
    } catch {
      root.focus();
    }
  }
}
