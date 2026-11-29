// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Numbers and units as the page writes them, the twin of the Rust
// `display` (display.rs): significant digits, SI prefixes, a unit's words.
// A table of the Rust's writing holds the two together (display_table.rs,
// format_test.mjs).

// A figure's text and its unit as the page writes them (display.rs's
// `figure`): the unit after a space, ° against the number.
export function withUnit(text, unit) {
  if (!unit || unit === "1") return text;
  if (unit === "°") return text + "°";
  return text + " " + unit;
}

// A number as the view writes a figure, four significant digits, as
// display.rs's `significant`.
export function sig(value) {
  if (value === null || value === undefined || !isFinite(value)) return "";
  if (value === 0) return "0";
  const magnitude = Math.floor(Math.log10(Math.abs(value)));
  const trim = (text) =>
    text.indexOf(".") >= 0 ? text.replace(/0+$/, "").replace(/\.$/, "") : text;
  if (magnitude < -4 || magnitude > 6) {
    const [mantissa, exponent] = value.toExponential(3).split("e");
    return trim(mantissa) + "e" + exponent.replace(/^\+/, "");
  }
  return trim(value.toFixed(Math.max(0, 3 - magnitude)));
}

// A number as the page writes it: `sig`'s, its minus sign a true one, as
// display.rs's `number`.
export const num = (value) => sig(value).replace(/-/g, "\u2212");

export const capital = (text) => text.charAt(0).toUpperCase() + text.slice(1);

// "a" or "an" before `word`.
export const article = (word) => (/^[aeiou]/i.test(word) ? "an " : "a ");

// A unit's prefix's power of ten and the unit that it prefixes: "µV" is
// [-6, "V"]; [0, unit] of one that takes none or names no prefix.
export function unprefixed(unit) {
  const powers = {
    f: -15,
    p: -12,
    n: -9,
    µ: -6,
    u: -6,
    m: -3,
    k: 3,
    M: 6,
    G: 9,
  };
  if (
    !unit ||
    unit.length < 2 ||
    /^(dB|°|mol|min|m\^|m$)|^(LSB|%|ppm|sq)(?:$|[^a-zA-Z])/.test(unit)
  )
    return [0, unit || ""];
  const p = unit.charAt(0);
  return p in powers ? [powers[p], unit.slice(1)] : [0, unit];
}

// The engineering prefix of a scale whose largest value is `top`, as a
// power of ten and its symbol.
export function prefixOf(top) {
  const prefixes = [
    [-15, "f"],
    [-12, "p"],
    [-9, "n"],
    [-6, "µ"],
    [-3, "m"],
    [0, ""],
    [3, "k"],
    [6, "M"],
    [9, "G"],
  ];
  if (!(top > 0)) return [0, ""];
  const power = Math.floor(Math.log10(top) / 3) * 3;
  return (
    prefixes.find((p) => p[0] === power) ||
    (power < 0 ? prefixes[0] : prefixes[8])
  );
}

// Whether `unit` is a ratio of two units of one dimension, as "V/V", "A/A" or
// "mV/V", which takes no new SI prefix (quantity::with_prefix: "mV/V" of "V/V"
// reads as another unit).
function isRatio(unit) {
  const slash = unit.indexOf("/");
  if (slash <= 0 || unit.indexOf("/", slash + 1) >= 0) return false;
  const [, numBase] = unprefixed(unit.slice(0, slash));
  const [, denBase] = unprefixed(unit.slice(slash + 1));
  return !!numBase && numBase === denBase;
}

// A value in engineering units, as display.rs's `engineering`: "1.2 MHz",
// "350 µV", the prefix chosen for `scale` (else the value itself), of a
// unit with a prefix of its own anew, "1 µV" of 0.001 mV; of a ratio, unit
// "1" or none, the number alone; of a unit that takes no prefix, dB,
// degrees, LSB, %, ppm, sq, a ratio of one dimension ("V/V", "A/A", "mV/V"),
// and of one with a prefix and a power, "µm²", where a prefix anew would
// misstate the power, the number and its unit.
export function eng(value, unit, scale) {
  const [given, base] = unprefixed(unit);
  if (
    !unit ||
    unit === "1" ||
    /^dB|^°|^(LSB|%|ppm|sq)(?:$|[^a-zA-Z])/.test(unit) ||
    isRatio(unit) ||
    (given !== 0 && /[²³^]/.test(base))
  )
    return unit === "°" ? num(value) + "°" : withUnit(num(value), unit);
  const k = Math.pow(10, given);
  const [power, symbol] = prefixOf(
    (scale === undefined ? Math.abs(value) : scale) * k,
  );
  return (
    num(Number(((value * k) / Math.pow(10, power)).toPrecision(4))) +
    " " +
    symbol +
    base
  );
}
