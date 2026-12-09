// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The page and the command line read a selector alike: on a Rust-encoded
// view whose labels hold each of the selectors' delimiters
// (select_fixture.rs), every selector names on the page the key that
// select.rs's `resolve` gives it, and the page opens, keeps and follows
// such a line by its escaped name.
// Of js/selectors.mjs and js/context.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import {
  cells,
  chosen,
  click,
  load,
  pane,
  row,
  rows,
  tick,
  unitView,
  view,
  viewOf,
} from "./testing.mjs";

const read = (name) =>
  fs.readFileSync(path.join(import.meta.dirname, name), "utf8");
const html = read("select_fixture.html");
const matches = Array.from(
  html.matchAll(/<script type="application\/json">([\s\S]*?)<\/script>/g),
);
const DATA = JSON.parse(matches[matches.length - 1][1]);
// Each selector and the key that the command line resolves it to, or
// none.
const TABLE = read("select_fixture.txt")
  .split("\n")
  .filter(Boolean)
  .map((line) => {
    const [selector, key] = line.split("\t");
    return [selector, key || null];
  });

test("the page's rows are the labels' escaped names", async () => {
  const dom = await load(view("p", "", true, DATA));
  const root = viewOf(dom.window.document, "p");
  assert.deepEqual(rows(root).sort(), [
    "odd%3Aname/gain",
    "offsets/a%2Fb",
    "offsets/p%2525q",
    "offsets/p%25q",
    "offsets/systematic_offset",
    "offsets/systematic_offset%401",
    "offsets/systematic_offset%40hot",
    "offsets/x%3Ay",
    "offsets/δ%2F2",
  ]);
});

test("a focus on a label that holds @ opens its own line, and the hash keeps it escaped", async () => {
  {
    const dom = await load(
      view("p", "result:offsets/systematic_offset%40hot", true, DATA),
    );
    const root = viewOf(dom.window.document, "p");
    assert.equal(chosen(root), "offsets/systematic_offset%40hot");
    assert.equal(
      dom.window.location.hash,
      "#result:offsets/systematic_offset%40hot",
    );
  }
  {
    // The label systematic_offset@1, at its first condition, beside the
    // line systematic_offset, whose second condition its words would be
    // written raw.
    const dom = await load(
      view("p", "", true, DATA),
      "#result:offsets/systematic_offset%401@0",
    );
    const root = viewOf(dom.window.document, "p");
    assert.equal(chosen(root), "offsets/systematic_offset%401");
    assert.equal(
      pane(root).querySelector(".rdetail .pick[data-cond]").dataset.cond,
      "0",
    );
  }
  {
    const dom = await load(
      view("p", "", true, DATA),
      "#result:offsets/systematic_offset@1",
    );
    const root = viewOf(dom.window.document, "p");
    assert.equal(chosen(root), "offsets/systematic_offset");
  }
  {
    // A line chosen by its row: the hash names it escaped, and a hash
    // that the browser writes of it, its non-ASCII letters encoded too,
    // opens it again.
    const dom = await load(view("p", "", true, DATA));
    const root = viewOf(dom.window.document, "p");
    await click(dom, cells(row(root, "offsets/δ%2F2"))[0]);
    assert.equal(chosen(root), "offsets/δ%2F2");
    assert.equal(
      decodeURIComponent(dom.window.location.hash),
      "#result:offsets/δ/2",
    );
    await click(dom, cells(row(root, "offsets/a%2Fb"))[0]);
    assert.equal(dom.window.location.hash, "#result:offsets/a%2Fb");
    dom.window.location.hash = "#result:offsets/%CE%B4%2F2";
    await tick(dom);
    assert.equal(chosen(root), "offsets/δ%2F2");
  }
});

// The same selectors as the command line's, on the fixture's data.
unitView(DATA);
const { resolve } = await import("./js/selectors.mjs");

test("every selector names on the page the key that the command line gives it", () => {
  assert.ok(TABLE.length > 200, String(TABLE.length));
  // Of the labels' lines, every one named.
  for (const label of [
    "systematic_offset%40hot",
    "systematic_offset%401",
    "a%2Fb",
    "x%3Ay",
    "p%25q",
    "p%2525q",
    "δ%2F2",
  ])
    assert.ok(
      TABLE.some(([, key]) => key === "result:offsets/" + label),
      label,
    );
  for (const [selector, key] of TABLE)
    assert.equal(resolve(selector), key, JSON.stringify(selector));
});
