// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Shared hover tooltip helpers for Shadow DOM views (`[data-tip]` + `.tip`).
//
// Used by the spec/bench view and the sign-off view so shadow-root scoping,
// viewport clamping, and `.tip` style formatting live in one place.

// Returns the closest `[data-tip]` ancestor of `event.target` that belongs to
// Shadow Root `sr` (ignoring targets inside nested embedded viewers), or null.
export function findTipTarget(event, sr) {
  const target =
    event && event.target && typeof event.target.closest === "function"
      ? event.target.closest("[data-tip]")
      : null;
  if (!target) return null;
  if (
    sr &&
    typeof target.getRootNode === "function" &&
    target.getRootNode() !== sr
  ) {
    return null;
  }
  return target;
}

// Measures the natural rendered size of `text` (including the `.tip-swatch`
// markup when `hasSwatch` is set) in a temporary hidden clone of `tipEl`
// positioned at `left: 0; top: 0` so right-edge placement never squeezes the
// box, wrapped multi-line height accounts for the swatch, and Alpine's bound
// styles on `tipEl` are never mutated. Cached per `(text, vw, hasSwatch)` on
// `tipEl` so pointer movement over the same target does zero DOM work and keeps
// a completely stable width and height.
function measureTip(tipEl, text, vw, hasSwatch = false, win = null) {
  if (!tipEl) return { w: 0, h: 0 };
  if (
    typeof tipEl.cloneNode === "function" &&
    tipEl.parentNode &&
    typeof tipEl.parentNode.appendChild === "function"
  ) {
    const cached = tipEl._lvTipSize;
    if (
      cached &&
      cached.text === text &&
      cached.vw === vw &&
      cached.hasSwatch === hasSwatch
    ) {
      return cached;
    }
    const clone = tipEl.cloneNode(false);
    if (typeof clone.removeAttribute === "function") {
      clone.removeAttribute("x-text");
      clone.removeAttribute("x-bind:style");
      clone.removeAttribute(":style");
      clone.removeAttribute("x-show");
    }
    if (typeof clone.setAttribute === "function") {
      clone.setAttribute("x-ignore", "");
      clone.setAttribute("aria-hidden", "true");
    }
    clone.style.cssText =
      "display:block;visibility:hidden;left:0;top:0;pointer-events:none;z-index:-1;";
    const doc = tipEl.ownerDocument || (win && win.document) || null;
    if (
      hasSwatch &&
      doc &&
      typeof doc.createElement === "function" &&
      typeof clone.appendChild === "function"
    ) {
      const swatchEl = doc.createElement("i");
      swatchEl.className = "tip-swatch";
      if (typeof swatchEl.setAttribute === "function")
        swatchEl.setAttribute("aria-hidden", "true");
      const textEl = doc.createElement("span");
      textEl.textContent = text;
      clone.appendChild(swatchEl);
      clone.appendChild(textEl);
    } else {
      clone.textContent = text;
    }
    tipEl.parentNode.appendChild(clone);
    const rect =
      typeof clone.getBoundingClientRect === "function"
        ? clone.getBoundingClientRect()
        : null;
    const w = Math.ceil((rect && rect.width) || clone.offsetWidth || 0);
    const h = Math.ceil((rect && rect.height) || clone.offsetHeight || 0);
    if (typeof clone.remove === "function") {
      clone.remove();
    } else if (typeof tipEl.parentNode.removeChild === "function") {
      tipEl.parentNode.removeChild(clone);
    }
    const measured = { text, vw, hasSwatch, w, h };
    tipEl._lvTipSize = measured;
    return measured;
  }
  return {
    w: tipEl.offsetWidth || 0,
    h: tipEl.offsetHeight || 0,
  };
}

// Updates reactive tooltip state `tip` (`{ on, text, swatch?, x, y }`) for
// `text` near pointer `event`, clamped inside `win`'s layout viewport using
// `tipEl`'s natural rendered dimensions (measured without writing to
// `tipEl.style`). `placement` defaults to `"above"` (above the cursor,
// flipping below when near the top edge); `"below"` places below the cursor
// and flips above when near the bottom edge. Optional `swatch` sets a CSS
// colour string for an inline swatch (cleared when omitted).
export function placeTip(
  tip,
  text,
  event,
  tipEl,
  win,
  { placement = "above", swatch = "" } = {},
) {
  tip.text = text;
  if ("swatch" in tip || swatch) tip.swatch = swatch || "";
  tip.on = true;
  const docEl = win && win.document && win.document.documentElement;
  const vw = (docEl && docEl.clientWidth) || (win && win.innerWidth) || 800;
  const vh = (docEl && docEl.clientHeight) || (win && win.innerHeight) || 600;
  const { w: tipW, h: tipH } = measureTip(tipEl, text, vw, !!swatch, win);
  const maxX = Math.max(4, vw - tipW - 4);
  tip.x = Math.max(4, Math.min(event.clientX + 12, maxX));
  if (placement === "below") {
    let y = event.clientY + 14;
    if (tipH > 0 && y + tipH + 4 > vh) {
      y = Math.max(4, event.clientY - tipH - 10);
    }
    tip.y = Math.max(4, y);
  } else {
    let y = tipH > 0 ? event.clientY - tipH - 10 : event.clientY - 30;
    if (y < 4) {
      const below = event.clientY + 14;
      y =
        tipH > 0 && below + tipH + 4 > vh ? Math.max(4, vh - tipH - 4) : below;
    }
    tip.y = Math.max(4, y);
  }
}

// Hides `tip` without mutating coordinates if already hidden.
export function hideTip(tip) {
  if (tip.on) tip.on = false;
}

// Inline style object for `<div class="tip">` bound to `tip`.
export function tipStyle(tip) {
  return {
    display: tip.on ? "block" : "none",
    left: `${tip.x}px`,
    top: `${tip.y}px`,
  };
}
