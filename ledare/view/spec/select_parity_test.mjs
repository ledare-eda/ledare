// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The page and the command line read a selector alike: on a Rust-encoded
// view whose rows' names hold each character that a selector reads
// otherwise, as a key that only the run knows may put in a label
// (select_fixture.rs), every selector names on the page the key that
// select.rs's `resolve` gives it, its condition's words too, and the page
// opens, keeps and follows such a line by its escaped name.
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
// A field of the table as select_fixture.rs writes it on one line
// (`line_safe`).
const field = (text) =>
  text.replace(/\\(\\|t|n)/g, (_, c) =>
    c === "t" ? "\t" : c === "n" ? "\n" : "\\",
  );
// Each selector and the key that the command line resolves it to, or
// none.
const TABLE = read("select_fixture.txt")
  .split("\n")
  .filter(Boolean)
  .map((line) => {
    const [selector, key] = line.split("\t");
    return [field(selector), key ? field(key) : null];
  });

test("the page's rows are their names escaped", async () => {
  const dom = await load(view("p", "", true, DATA));
  const root = viewOf(dom.window.document, "p");
  assert.deepEqual(rows(root).sort(), [
    "offsets/offset_",
    "offsets/offset_#1.x",
    "offsets/offset_%20held%20",
    "offsets/offset_%401",
    "offsets/offset_%40hot",
    "offsets/offset_a%2Fb",
    "offsets/offset_bom%EF%BB%BF",
    "offsets/offset_nbsp%C2%A0",
    "offsets/offset_p%2525q",
    "offsets/offset_p%25q",
    "offsets/offset_tab%09here",
    "offsets/offset_x%3Ay",
    "offsets/offset_δ%2F2",
  ]);
});

test("a focus on a row whose key holds @ or space opens its own line, and the hash keeps it escaped", async () => {
  {
    const dom = await load(
      view("p", "result:offsets/offset_%40hot", true, DATA),
    );
    const root = viewOf(dom.window.document, "p");
    assert.equal(chosen(root), "offsets/offset_%40hot");
    assert.equal(dom.window.location.hash, "#result:offsets/offset_%40hot");
  }
  {
    // A key with spaces at its ends, which a focus's ends are trimmed of.
    const dom = await load(
      view("p", "result:offsets/offset_%20held%20", true, DATA),
    );
    const root = viewOf(dom.window.document, "p");
    assert.equal(chosen(root), "offsets/offset_%20held%20");
  }
  {
    // The row offset_@1, at its first condition, beside the row offset_,
    // whose second condition its words would be written raw.
    const dom = await load(
      view("p", "", true, DATA),
      "#result:offsets/offset_%401@0",
    );
    const root = viewOf(dom.window.document, "p");
    assert.equal(chosen(root), "offsets/offset_%401");
    assert.equal(
      pane(root).querySelector(".rdetail .pick[data-cond]").dataset.cond,
      "0",
    );
  }
  {
    const dom = await load(
      view("p", "", true, DATA),
      "#result:offsets/offset_@1",
    );
    const root = viewOf(dom.window.document, "p");
    assert.equal(chosen(root), "offsets/offset_");
    assert.equal(
      pane(root).querySelector(".rdetail .pick[data-cond]").dataset.cond,
      "1",
    );
  }
  {
    // A condition by its words as a URL's hash encodes them.
    const dom = await load(
      view("p", "", true, DATA),
      "#result:offsets/offset_@125%20%C2%B0C",
    );
    const root = viewOf(dom.window.document, "p");
    assert.equal(chosen(root), "offsets/offset_");
    assert.equal(
      pane(root).querySelector(".rdetail .pick[data-cond]").dataset.cond,
      "1",
    );
  }
  {
    // A line chosen by its row: the hash names it escaped, and a hash
    // that the browser writes of it, its non-ASCII letters encoded too,
    // opens it again.
    const dom = await load(view("p", "", true, DATA));
    const root = viewOf(dom.window.document, "p");
    await click(dom, cells(row(root, "offsets/offset_δ%2F2"))[0]);
    assert.equal(chosen(root), "offsets/offset_δ%2F2");
    assert.equal(
      decodeURIComponent(dom.window.location.hash),
      "#result:offsets/offset_δ/2",
    );
    await click(dom, cells(row(root, "offsets/offset_a%2Fb"))[0]);
    assert.equal(dom.window.location.hash, "#result:offsets/offset_a%2Fb");
    dom.window.location.hash = "#result:offsets/offset_%CE%B4%2F2";
    await tick(dom);
    assert.equal(chosen(root), "offsets/offset_δ%2F2");
  }
});

// The same selectors as the command line's, on the fixture's data.
unitView(DATA);
const { resolve } = await import("./js/selectors.mjs");

test("every selector names on the page the key that the command line gives it", () => {
  assert.ok(TABLE.length > 400, String(TABLE.length));
  // Of the rows, every one named, and conditions by their words.
  for (const key of [
    "result:offsets/offset_%40hot",
    "result:offsets/offset_%401",
    "result:offsets/offset_a%2Fb",
    "result:offsets/offset_x%3Ay",
    "result:offsets/offset_p%25q",
    "result:offsets/offset_p%2525q",
    "result:offsets/offset_δ%2F2",
    "result:offsets/offset_%20held%20",
    "result:offsets/offset_tab%09here",
    "result:offsets/offset_nbsp%C2%A0",
    "result:offsets/offset_bom%EF%BB%BF",
  ])
    assert.ok(
      TABLE.some(([, found]) => found === key),
      key,
    );
  const of = (selector) => TABLE.find(([s]) => s === selector)[1];
  assert.equal(of("offsets/offset_@125%20%C2%B0C"), "result:offsets/offset_@1");
  assert.equal(of("offsets/offset_@1.1 x"), "result:offsets/offset_@1");
  assert.equal(of("offsets/offset_@iin=5%20uA"), "result:offsets/offset_@0");
  assert.equal(of("offsets/offset_@0x7d"), null);
  for (const [selector, key] of TABLE)
    assert.equal(resolve(selector), key, JSON.stringify(selector));
});
