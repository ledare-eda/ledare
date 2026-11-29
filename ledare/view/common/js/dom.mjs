// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Building a view's elements: `el`, an element of a tag, `svg:` of SVG's
// namespace, with its attributes and its children.

export const SVG_NS = "http://www.w3.org/2000/svg";

// An element of `tag`, with `attrs`, each left out where it is null,
// undefined or false, and its children, text or elements, nested arrays
// flattened and nothing of null, undefined or false.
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
