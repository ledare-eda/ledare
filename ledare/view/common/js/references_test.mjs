// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// What the views read of a reference (references.mjs), in Node: a placed
// block's device or net at one and two levels down, and the former
// spelling, which names nothing.
import assert from "node:assert/strict";
import test from "node:test";
import { holderOf } from "./references.mjs";

test("a placed block's device and net are held by their outermost instance", () => {
  assert.equal(holderOf("X1/M3", "device"), "X1");
  assert.equal(holderOf("X1/X3/M3", "device"), "X1");
  assert.equal(holderOf("X1/mid", "net"), "X1");
  assert.equal(holderOf("X1/X3/mid", "net"), "X1");
  assert.equal(holderOf("X1/X3/d[3]", "net"), "X1");
  assert.equal(holderOf("X1/X3/M1.d", "net"), "X1");
});

test("the block's own names and texts of no form have no holder", () => {
  for (const [text, kind] of [
    ["M3", "device"],
    ["mid", "net"],
    // The former spelling, at one and two levels down.
    ["X1:M3", "device"],
    ["X1/X3:M3", "device"],
    ["X1:mid", "net"],
    ["X1/X3:mid", "net"],
    // Of no other form: an empty part, a group, a pin where a device is
    // asked for, two dots.
    ["X1//M3", "device"],
    ["/M3", "device"],
    ["X1/", "device"],
    ["X1/M1+M2", "device"],
    ["X1/M1.d", "device"],
    ["X1/a.b.c", "net"],
  ]) {
    assert.equal(holderOf(text, kind), null, `${text} as a ${kind}`);
  }
});
