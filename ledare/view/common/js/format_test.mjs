// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Numbers and units as the page writes them, held to the Rust's own
// writing of a shared table (display_table.rs, `TABLE`).
// Of format.mjs, in Node.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import {
  article,
  capital,
  eng,
  num,
  prefixOf,
  sig,
  unprefixed,
  withUnit,
} from "./format.mjs";

// Each row: the value, its unit as the reader reads it, its four
// significant digits, with a true minus, and its figure.
const TABLE = fs
  .readFileSync(path.join(import.meta.dirname, "display_table.tsv"), "utf8")
  .trim()
  .split("\n")
  .map((line) => line.split("\t"));

test("a figure's digits and its engineering form are the Rust's, row for row", () => {
  assert.ok(TABLE.length >= 20);
  for (const [value, unit, digits, number, figure] of TABLE) {
    const v = Number(value);
    assert.equal(sig(v), digits, value);
    assert.equal(num(v), number, value);
    // A ratio takes no prefix: its number alone, as the Rust writes it.
    assert.equal(eng(v, unit), figure, `${value} ${unit}`);
  }
});

test("what isn't a finite number is written as nothing; the exponent's edges", () => {
  for (const v of [null, undefined, NaN, Infinity, -Infinity])
    assert.equal(sig(v), "");
  assert.deepEqual([1e-4, 1e-5, 1234567, 12345678, -0.00012346].map(sig), [
    "0.0001",
    "1e-5",
    "1234567",
    "1.235e7",
    "-0.0001235",
  ]);
  assert.equal(num(-1e-5), "−1e−5");
});

test("a scale's prefix is its largest value's, f to G", () => {
  assert.deepEqual(
    [1e-16, 1e-13, 0, -1, 999, 1000, 4.2e6, 5e12].map(prefixOf),
    [
      [-15, "f"],
      [-15, "f"],
      [0, ""],
      [0, ""],
      [0, ""],
      [3, "k"],
      [6, "M"],
      [9, "G"],
    ],
  );
  // On a shared scale a value takes the scale's prefix.
  assert.equal(eng(0.25, "V", 2000), "0.00025 kV");
  assert.equal(eng(12, "dB", 1e6), "12 dB");
  assert.equal(eng(-3, "°", 100), "−3°");
  assert.equal(eng(0.05, "LSB", 0.05), "0.05 LSB");
  assert.equal(eng(-0.0025, "LSB", 0.05), "−0.0025 LSB");
  assert.equal(eng(0.5, "%", 0.5), "0.5 %");
  assert.equal(eng(50, "ppm", 50), "50 ppm");
  assert.equal(eng(0.97, "V/V"), "0.97 V/V");
  assert.equal(eng(0.9803, "V/V"), "0.9803 V/V");
  assert.equal(eng(1.34e-9, "V/V"), "1.34e−9 V/V");
  assert.equal(eng(-1.662e-10, "V/V"), "−1.662e−10 V/V");
  assert.equal(eng(0.03125, "V/V"), "0.03125 V/V");
  assert.equal(eng(0.975, "A/A", 1.0), "0.975 A/A");
  assert.equal(eng(50, "mV/V"), "50 mV/V");
});

test("a unit's prefix and what it prefixes; units that take none", () => {
  const cases = {
    µV: [-6, "V"],
    uA: [-6, "A"],
    mV: [-3, "V"],
    kHz: [3, "Hz"],
    GHz: [9, "Hz"],
    fF: [-15, "F"],
    V: [0, "V"],
    m: [0, "m"],
    "m^2": [0, "m^2"],
    min: [0, "min"],
    mol: [0, "mol"],
    dB: [0, "dB"],
    "°C": [0, "°C"],
    LSB: [0, "LSB"],
    "%": [0, "%"],
    ppm: [0, "ppm"],
    sq: [0, "sq"],
    Hz: [0, "Hz"],
    "": [0, ""],
  };
  for (const [unit, expected] of Object.entries(cases))
    assert.deepEqual(unprefixed(unit), expected, unit);
  assert.deepEqual(unprefixed(undefined), [0, ""]);
});

test("a unit after a space, degrees against the number, a ratio none", () => {
  assert.equal(withUnit("5", "V"), "5 V");
  assert.equal(withUnit("5", "°"), "5°");
  assert.equal(withUnit("5", "1"), "5");
  assert.equal(withUnit("5", ""), "5");
  assert.equal(article("output"), "an ");
  assert.equal(article("gain"), "a ");
  assert.equal(capital("gain"), "Gain");
  assert.equal(capital(""), "");
});

test("a unit's own prefix is chosen anew, never stacked; a ratio is its number alone", () => {
  assert.equal(eng(0.001, "mV"), "1 µV");
  assert.equal(eng(2000, "mV"), "2 V");
  assert.equal(eng(1000, "ns"), "1 µs");
  assert.equal(eng(0.5, "mV", 2000), "0.0005 V");
  assert.equal(eng(5, "1"), "5");
  assert.equal(eng(-2e7, "1"), "−2e7");
  // A prefix and a power: the number in its unit, as a prefix anew would
  // misstate the power.
  assert.equal(eng(277200, "µm²"), "277200 µm²");
  assert.equal(eng(5e6, "V/s"), "5 MV/s");
});
