// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Updating the page's elements: filling an element in place (`fillIn`) so
// that a click never replaces the node that it was on; a segmented control;
// and `el`, the views' shared element builder (common/js/dom.mjs).

import { el } from "../../common/js/dom.mjs";
import {
  descriptionOf,
  isFigure,
  update,
} from "../../common/figure/js/figure.mjs";
import { R } from "./state.mjs";

export { el };

// A segmented control of `key`, `current` its pressed value.
export function seg(key, options, current = R[key]) {
  return el(
    "span",
    { class: "rseg" },
    options.map(([value, text]) =>
      el(
        "button",
        {
          type: "button",
          "data-set": key,
          "data-v": value,
          "aria-pressed": String(current === value),
        },
        text,
      ),
    ),
  );
}

// The results pane updated in place to `fresh`, its new children: each
// node that stands where one of the same kind stood is kept and its
// attributes and text made the new one's, so that a click never replaces
// the element that it was on, under a pointer that hasn't moved, whose
// next wheel gesture a browser may latch to the node that it replaced.
// What holds state of its own is replaced whole: an embedded view's slot,
// a plot (its readout is of its node), a select, a canvas; and a
// disclosure keeps whether it is open. A figure that stands where a figure
// stood is drawn of the new one's description through the renderer
// (figure.mjs, `update`), which keeps its state on its host with what it
// draws, its caption open as its reader left it.
const whole = (node) =>
  node.nodeType === 1 &&
  node.matches(".slot, .layout-slot, svg, select, canvas, .schematic-view");
function morphNode(old, fresh) {
  if (old === fresh) return;
  if (isFigure(old) || isFigure(fresh)) {
    if (isFigure(old) && isFigure(fresh)) update(old, descriptionOf(fresh));
    else old.replaceWith(fresh);
    return;
  }
  if (old.nodeType !== fresh.nodeType || old.nodeName !== fresh.nodeName) {
    old.replaceWith(fresh);
    return;
  }
  if (old.nodeType !== 1) {
    if (old.nodeValue !== fresh.nodeValue) old.nodeValue = fresh.nodeValue;
    return;
  }
  // A node already in the page (the hover text's) moves as it is.
  if (fresh.isConnected || whole(old) || whole(fresh)) {
    old.replaceWith(fresh);
    return;
  }
  for (const a of Array.from(old.attributes))
    if (!fresh.hasAttribute(a.name) && a.name !== "open")
      old.removeAttribute(a.name);
  for (const a of Array.from(fresh.attributes))
    if (old.getAttribute(a.name) !== a.value) old.setAttribute(a.name, a.value);
  morphChildren(old, Array.from(fresh.childNodes));
}
function morphChildren(parent, fresh) {
  fresh.forEach((node, i) => {
    const have = parent.childNodes[i];
    if (!have) parent.appendChild(node);
    else morphNode(have, node);
  });
  while (parent.childNodes.length > fresh.length) parent.lastChild.remove();
}

// `target`'s children made `nodes`, in place.
export function fillIn(target, ...nodes) {
  morphChildren(
    target,
    nodes
      .flat(3)
      .filter((n) => n !== null && n !== undefined && n !== false)
      .map((n) =>
        typeof n === "string" || typeof n === "number"
          ? document.createTextNode(String(n))
          : n,
      ),
  );
}
