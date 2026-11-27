// Numbers and units as the page writes them, the twin of the Rust
// `display` (display.rs): significant digits, SI prefixes, a unit's words.

// A figure's text and its unit as the page writes them (display.rs's
// `figure`): the unit after a space, ° against the number.
export function withUnit(text, unit) {
  if (!unit || unit === "1") return text;
  if (unit === "°") return text + "°";
  return text + " " + unit;
}

// A number as the view writes a figure, four significant digits, as
// fill.rs's `significant`.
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
  if (!unit || unit.length < 2 || /^(dB|°|mol|min|m\^|m$)/.test(unit))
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

// A value in engineering units: "1.2 MHz", "350 µV"; of a unit that takes
// no prefix, dB and degrees, the number and its unit.
export function eng(value, unit, scale) {
  if (!unit || /^dB|^°/.test(unit))
    return unit === "°" ? num(value) + "°" : withUnit(num(value), unit);
  const [power, symbol] = prefixOf(
    scale === undefined ? Math.abs(value) : scale,
  );
  return (
    num(Number((value / Math.pow(10, power)).toPrecision(4))) +
    " " +
    symbol +
    unit
  );
}
