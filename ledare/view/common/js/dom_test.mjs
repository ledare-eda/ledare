// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Building a view's elements.
// Of dom.mjs, in jsdom.
import assert from "node:assert/strict";
import test from "node:test";
import { JSDOM } from "jsdom";

import { SVG_NS, el } from "./dom.mjs";

globalThis.document = new JSDOM("<!DOCTYPE html>").window.document;

test("an element of a tag, its attributes written as text, those of no value left out", () => {
  const node = el("div", {
    class: "a",
    width: 12,
    open: "",
    hidden: false,
    title: null,
    lang: undefined,
  });
  assert.equal(node.tagName, "DIV");
  assert.equal(node.namespaceURI, "http://www.w3.org/1999/xhtml");
  assert.equal(node.getAttribute("class"), "a");
  assert.equal(node.getAttribute("width"), "12");
  assert.equal(node.getAttribute("open"), "");
  for (const name of ["hidden", "title", "lang"])
    assert.ok(!node.hasAttribute(name), name);
  assert.equal(el("p", null).attributes.length, 0);
});

test("an svg: tag is of SVG's namespace, its attributes as given", () => {
  const node = el("svg:line", { x1: 1.5, "data-tip": "a tip" });
  assert.equal(node.namespaceURI, SVG_NS);
  assert.equal(node.localName, "line");
  assert.equal(node.getAttribute("x1"), "1.5");
  assert.equal(node.getAttribute("data-tip"), "a tip");
});

test("children are text, numbers or elements, nested arrays flattened, nothing of null, undefined or false", () => {
  const inner = el("b", {}, "bold");
  const node = el("p", {}, "a ", [inner, [null, [" ", 3]]], undefined, false);
  assert.equal(node.childNodes.length, 4);
  assert.equal(node.textContent, "a bold 3");
  assert.equal(node.childNodes[1], inner);
});
