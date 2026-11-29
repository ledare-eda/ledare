// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Safe JSON serialization for inline `<script type="application/json">`
//! elements using `serde` and `serde_json`.

use std::io;

use serde::Serialize;
use serde_json::ser::{CompactFormatter, Formatter, Serializer};

/// Maximum exact consecutive integer representable in IEEE-754 `f64` (`2^53 - 1`).
const MAX_SAFE_INT_F64: f64 = 9_007_199_254_740_991.0;

/// Replaces non-finite `f64` values (`NaN`, `±Infinity`) with `0.0` so
/// serialized geometry coordinates stay numeric (`0`) rather than `serde_json`'s
/// default `null`.
#[must_use]
pub fn finite(value: f64) -> f64 {
    if value.is_finite() { value } else { 0.0 }
}

/// Applies [`finite`] element-wise to a 2-element coordinate pair.
#[must_use]
pub fn finite_pair(pair: [f64; 2]) -> [f64; 2] {
    [finite(pair[0]), finite(pair[1])]
}

/// Applies [`finite`] element-wise to a 4-element bounding box or segment.
#[must_use]
pub fn finite_rect(rect: [f64; 4]) -> [f64; 4] {
    [
        finite(rect[0]),
        finite(rect[1]),
        finite(rect[2]),
        finite(rect[3]),
    ]
}

/// Compact `serde_json` formatter that:
/// - escapes `<` as `\u003c` (and Unicode line/paragraph separators U+2028 /
///   U+2029) so no string or raw fragment can close an inline `<script>` tag;
/// - escapes backticks as `\u0060` and `url(` openings (ASCII case-insensitive)
///   as `url\u0028` so host asset scanners (such as T3 Code's local-image
///   inliner) never misread serialized text as a local image path;
/// - normalizes `-0.0` to `0` and writes exact integer `f64` values without a
///   trailing `.0` so large geometry arrays stay compact.
///
/// Note that `serde_json` converts raw non-finite floats to `null` before
/// calling `write_f64`; geometry serializers sanitize coordinates with
/// [`finite`], [`finite_pair`], or [`finite_rect`] so invalid floats emit `0`.
struct ScriptJsonFormatter;

fn write_script_safe_bytes<W: ?Sized + io::Write>(
    writer: &mut W,
    fragment: &str,
) -> io::Result<()> {
    let bytes = fragment.as_bytes();
    let mut start = 0;
    for (index, character) in fragment.char_indices() {
        let escaped = match character {
            '<' => "\\u003c",
            '`' => "\\u0060",
            '(' if index >= 3 && bytes[index - 3..index].eq_ignore_ascii_case(b"url") => "\\u0028",
            '\u{2028}' => "\\u2028",
            '\u{2029}' => "\\u2029",
            _ => continue,
        };
        if index > start {
            writer.write_all(&bytes[start..index])?;
        }
        writer.write_all(escaped.as_bytes())?;
        start = index + character.len_utf8();
    }
    if start < bytes.len() {
        writer.write_all(&bytes[start..])?;
    }
    Ok(())
}

impl Formatter for ScriptJsonFormatter {
    fn write_f64<W>(&mut self, writer: &mut W, value: f64) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        let normalized = value + 0.0;
        if normalized.fract() == 0.0 && normalized.abs() <= MAX_SAFE_INT_F64 {
            #[expect(clippy::cast_possible_truncation)]
            let int = normalized as i64;
            return CompactFormatter.write_i64(writer, int);
        }
        CompactFormatter.write_f64(writer, normalized)
    }

    fn write_string_fragment<W>(&mut self, writer: &mut W, fragment: &str) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        write_script_safe_bytes(writer, fragment)
    }

    fn write_raw_fragment<W>(&mut self, writer: &mut W, fragment: &str) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        // `<`, backticks, `url(` openings, U+2028, and U+2029 can only legally
        // appear inside JSON string literals, so escaping them in raw JSON
        // preserves validity while guaranteeing no embedded raw payload can
        // terminate `<script>` or trigger host asset scanners.
        write_script_safe_bytes(writer, fragment)
    }
}

/// Serializes `value` to compact JSON safe to embed inside an HTML
/// `<script type="application/json">` element.
///
/// # Errors
///
/// Returns `serde_json::Error` if `value`'s [`Serialize`] implementation fails.
pub fn try_to_script_json<T: Serialize + ?Sized>(value: &T) -> Result<String, serde_json::Error> {
    let mut bytes = Vec::with_capacity(1024);
    let mut serializer = Serializer::with_formatter(&mut bytes, ScriptJsonFormatter);
    value.serialize(&mut serializer)?;
    // `serde_json` always emits valid UTF-8.
    Ok(String::from_utf8(bytes).expect("serde_json emits valid UTF-8"))
}

/// Serializes `value` to compact JSON safe to embed inside an HTML
/// `<script type="application/json">` element.
///
/// # Panics
///
/// Panics if `value`'s [`Serialize`] implementation returns an error (such as
/// a map with non-string keys).
#[must_use]
pub fn to_script_json<T: Serialize + ?Sized>(value: &T) -> String {
    try_to_script_json(value).expect("infallible viewer JSON serialization")
}

#[cfg(test)]
mod tests {
    use serde::Serialize;
    use serde_json::value::RawValue;

    use super::*;

    #[derive(Serialize)]
    struct Sample<'a> {
        text: &'a str,
        whole: f64,
        neg_zero: f64,
        frac: f64,
        nan: f64,
        inf: f64,
        raw: &'a RawValue,
    }

    #[test]
    fn escapes_script_breakers_and_normalizes_numbers() {
        let raw = RawValue::from_string(r#"{"nested":"</script>"}"#.to_owned()).unwrap();
        let out = to_script_json(&Sample {
            text: "a</script>b\u{2028}c\u{2029}d",
            whole: 42.0,
            neg_zero: -0.0,
            frac: 1.25,
            nan: f64::NAN,
            inf: f64::INFINITY,
            raw: &raw,
        });
        assert!(!out.contains('<'), "{out}");
        assert!(!out.contains('\u{2028}'), "{out}");
        assert!(!out.contains('\u{2029}'), "{out}");
        assert_eq!(
            out,
            r#"{"text":"a\u003c/script>b\u2028c\u2029d","whole":42,"neg_zero":0,"frac":1.25,"nan":null,"inf":null,"raw":{"nested":"\u003c/script>"}}"#
        );
        // Round-trips cleanly through standard JSON parsing.
        let parsed: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(parsed["text"], "a</script>b\u{2028}c\u{2029}d");
        assert_eq!(parsed["raw"]["nested"], "</script>");
        assert_eq!(parsed["whole"], 42);

        // Geometry float sanitizers convert NaN and ±Infinity to 0.
        assert_eq!(
            to_script_json(&finite_rect([
                f64::NAN,
                f64::INFINITY,
                f64::NEG_INFINITY,
                -0.0
            ])),
            "[0,0,0,0]"
        );
        assert_eq!(to_script_json(&finite_pair([f64::NAN, 1.5])), "[0,1.5]");
    }

    #[test]
    fn escapes_asset_scanner_sequences_and_round_trips() {
        let raw = RawValue::from_string(
            r#"{"nested":"`/assets/a.svg` and URL(/assets/b.svg)"}"#.to_owned(),
        )
        .unwrap();
        let text = "See `/assets/doc.svg`, url(/assets/one.svg), URL(/assets/two.svg), curl(ok)";
        let out = to_script_json(&serde_json::json!({
            "text": text,
            "raw": raw,
        }));
        assert!(!out.contains('`'), "{out}");
        assert!(!out.to_ascii_lowercase().contains("url("), "{out}");
        assert!(out.contains(r"\u0060/assets/doc.svg\u0060"), "{out}");
        assert!(out.contains(r"url\u0028/assets/one.svg)"), "{out}");
        assert!(out.contains(r"URL\u0028/assets/two.svg)"), "{out}");
        let parsed: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(parsed["text"], text);
        assert_eq!(
            parsed["raw"]["nested"],
            "`/assets/a.svg` and URL(/assets/b.svg)"
        );
    }
}
