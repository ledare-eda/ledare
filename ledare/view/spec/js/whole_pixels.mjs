// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The whole-pixel padding of a view of its natural height.

import { listen, root, win } from "./context.mjs";

// A view of its natural height ends on a whole pixel of its page: its
// bottom padded up to the next one, as its text's lines may leave it at
// a fraction, which a host that fits its frame to the content's height
// in whole pixels would leave as a scroll range of less than a pixel,
// whose first wheel gesture in each direction it would spend on it. Kept
// so after every change of its content's size, which its padding isn't,
// by one ResizeObserver on the root: the browser calls it after every
// layout that changes the root's size, before it paints, and again after
// any later change, so the padding is the last thing done after any
// change, whatever made it and whenever it ends (an animation, a view
// placed, a copy removed); no change of the script's computes it on a
// timer of its own, which could run before a layout that it should
// follow. Where there is no ResizeObserver, the script's changes compute
// it after them (`wholeSoon`).
const natural = !!root && root.dataset.natural === "1";
function wholePixels() {
  if (!natural || !root.isConnected) return;
  const pad = parseFloat(root.style.paddingBottom) || 0;
  const scrolled = win.scrollY || win.pageYOffset || 0;
  const bottom = root.getBoundingClientRect().bottom + scrolled - pad;
  const need = Math.ceil(bottom - 1e-4) - bottom;
  const next = need > 1e-4 ? need : 0;
  if (Math.abs(next - pad) > 1e-5)
    root.style.paddingBottom = next ? next + "px" : "";
}
const follows = natural && typeof win.ResizeObserver === "function";
// The root's size followed, of a view of its natural height.
export function listenSize() {
  if (natural) {
    if (follows) new win.ResizeObserver(() => wholePixels()).observe(root);
    else listen("resize", wholePixels);
  }
}

// Where no ResizeObserver keeps the page's whole pixel (`follows`), it
// is kept once a change of the script's is done, not in the middle of
// Alpine's update, on a timer.
let wholeQueued = false;
export function wholeSoon() {
  if (follows || wholeQueued) return;
  wholeQueued = true;
  win.setTimeout(() => {
    wholeQueued = false;
    wholePixels();
  }, 0);
}
