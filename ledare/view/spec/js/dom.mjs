// Building and updating the page's elements: `el`, and filling an element
// in place (`fillIn`) so that a click never replaces the node that it was
// on; a segmented control.

import { SVG_NS } from "./context.mjs";
import { R } from "./state.mjs";

// An element of `tag`, with `attrs` and its children, text or elements.
export function el(tag, attrs, ...children) {
  const svg = tag.indexOf("svg:") === 0;
  const node = svg
    ? document.createElementNS(SVG_NS, tag.slice(4))
    : document.createElement(tag);
  for (const [name, value] of Object.entries(attrs || {})) {
    if (value === null || value === undefined || value === false) continue;
    node.setAttribute(name, String(value));
  }
  for (const child of children.flat(3)) {
    if (child === null || child === undefined || child === false) continue;
    node.appendChild(
      typeof child === "string" || typeof child === "number"
        ? document.createTextNode(String(child))
        : child,
    );
  }
  return node;
}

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
// disclosure keeps whether it is open.
const whole = (node) =>
  node.nodeType === 1 &&
  node.matches(".slot, .layout-slot, svg, select, canvas, .schematic-view");
function morphNode(old, fresh) {
  if (old === fresh) return;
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
