// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the view opens with: a selector, `--focus` or the page's URL hash,
//! names one thing of the one view.
//!
//! - `results`, the table, its tightest line chosen;
//! - `<test>/<label>` or `result:<test>/<label>`, a line, its worst
//!   condition chosen;
//! - `test/label@<condition>` or `result:test/label@<condition>`, a line and
//!   its condition: by its index among its test's, `@3`, by words that it
//!   alone has, `@ss,125` (a corner, a passive corner, a temperature in °C,
//!   a supply as a scale, `1.1x`, an axis as `name=value`), or `@worst`,
//!   its line's worst after layout where the view shows that, else before it;
//! - `test:<test>`, a test, its heading row open;
//! - `how:<test>/<label>`, a line under its "How it is measured";
//! - `rest`, the table with "What the results rest on" open.
//!
//! The selectors of the sections that the view no longer has name the
//! nearest thing of it (docs/internal/decisions/specs.md): `expect:` a line;
//! `measurement:<name>` and `fixture:<name>`, the first line in the spec's
//! order that the measurement or the fixture measures, under "How it is
//! measured"; `state:`, `activity:` and `overview`, `rest`; `list:spec` and
//! `list:bench`, `results`; and a bare `<name>` the first of a test, a
//! measurement, a fixture, a DC state and an activity of that name. The
//! script resolves the hash by the same rule (js/selectors.mjs, `resolve`).
//!
//! A row's name in a selector writes percent-encoded each character of it
//! that a selector reads otherwise (`escape`), as the view's keys do: a
//! label holds none (decisions/specs.md, "An expectation's label is ASCII
//! letters, ..."), but a key that only the run knows, which `{}` expands,
//! may. A selector is split at its delimiters as written, then its row's
//! name and its condition percent-decoded (`unescape`), as the script's
//! `decodeURIComponent` does; a test's, a measurement's and a fixture's
//! names are the format's, which hold none of them.

use std::fmt::Write as _;

use crate::proto::BenchView;

/// Whether a row's name writes `c` escaped (`escape`): a selector's
/// delimiters, `/`, `@` and `:`, the escape's `%`, and whitespace and
/// control characters, which a selector's ends are trimmed of, as the
/// script's `\s` and `\p{Cc}` read them (js/context.mjs, `escapeName`).
fn escaped(c: char) -> bool {
    matches!(c, '%' | '/' | '@' | ':') || c.is_whitespace() || c.is_control() || c == '\u{feff}'
}

/// A row's name as a selector and a key write it: each character that it
/// escapes (`escaped`) percent-encoded, its UTF-8 bytes in capitals, as the
/// script's `encodeURIComponent` writes it (js/context.mjs, `escapeName`).
pub fn escape(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if escaped(c) {
            let mut bytes = [0u8; 4];
            for byte in c.encode_utf8(&mut bytes).bytes() {
                let _ = write!(out, "%{byte:02X}");
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// `part`, a row's name or a condition of a selector, percent-decoded, or
/// as written where it is no percent-encoding of UTF-8 text, as the
/// script's `decodeURIComponent` leaves it (js/context.mjs,
/// `unescapeName`).
fn unescape(part: &str) -> String {
    let mut bytes = Vec::with_capacity(part.len());
    let mut rest = part.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        if first == b'%' {
            let Some(byte) = after
                .get(..2)
                .and_then(|hex| std::str::from_utf8(hex).ok())
                .filter(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()))
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
            else {
                return part.to_string();
            };
            bytes.push(byte);
            rest = &after[2..];
        } else {
            bytes.push(first);
            rest = after;
        }
    }
    String::from_utf8(bytes).unwrap_or_else(|_| part.to_string())
}

/// The key of the row `name` of `test`, as the view's keys and the page's
/// rows have it (js/context.mjs, `keyOf`): its name escaped.
pub(crate) fn line_key(test: &str, name: &str) -> String {
    format!("{test}/{}", escape(name))
}

/// The test and the key of the line that `written`, `test/row` of a
/// selector, names, its row's name decoded, or none of no test.
fn line_of(written: &str) -> Option<(&str, String)> {
    let (test, row) = written
        .split_once('/')
        .filter(|(test, _)| !test.is_empty())?;
    Some((test, line_key(test, &unescape(row))))
}

/// The number that `text` writes, as a selector's condition writes one:
/// digits, signed, with a point and an exponent or without, and nothing
/// else (js/selectors.mjs, `number`).
pub(crate) fn number(text: &str) -> Option<f64> {
    let bytes = text.as_bytes();
    let digits = |at: usize| {
        bytes[at..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let mut at = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let whole = digits(at);
    at += whole;
    let mut fraction = 0;
    if bytes.get(at) == Some(&b'.') {
        fraction = digits(at + 1);
        at += 1 + fraction;
    }
    if whole + fraction == 0 {
        return None;
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        at += 1 + usize::from(matches!(bytes.get(at + 1), Some(b'+' | b'-')));
        let exponent = digits(at);
        if exponent == 0 {
            return None;
        }
        at += exponent;
    }
    (at == bytes.len()).then(|| text.parse().ok()).flatten()
}

/// Every key of `view`: `results`, `rest`, each test's, and each line's,
/// at each of its conditions and under "How it is measured".
pub fn keys(view: &BenchView) -> Vec<String> {
    let mut keys = crate::results_html::keys(view);
    keys.push("rest".to_string());
    for test in &view.tests {
        keys.push(format!("test:{}", test.name));
    }
    let lines: Vec<String> = keys
        .iter()
        .filter_map(|k| k.strip_prefix("result:"))
        .filter(|k| !k.contains('@'))
        .map(|line| format!("how:{line}"))
        .collect();
    keys.extend(lines);
    keys
}

/// The first line, in the spec's order, that reads a measure of the
/// measurement `name`, or of a measurement on the fixture `fixture`: of a
/// check's lines, by the expectation that each is of
/// (`results::line_expectation`), else of the spec's rows
/// (`results_html::bench_rows`), each by its key (`line_key`).
fn first_line_of(view: &BenchView, reads: &dyn Fn(&str) -> bool) -> Option<String> {
    let checks: Vec<&crate::proto::Results> =
        [view.extracted.as_option(), view.schematic.as_option()]
            .into_iter()
            .flatten()
            .collect();
    for test in &view.tests {
        let measured = |measures: &[String]| {
            test.measures
                .iter()
                .any(|m| measures.contains(&m.name) && reads(&m.instance))
        };
        if checks.is_empty() {
            for row in crate::results_html::bench_rows(test) {
                if measured(row.measures) {
                    return Some(line_key(&test.name, &row.name));
                }
            }
            continue;
        }
        for line in checks
            .iter()
            .flat_map(|results| results.lines.iter())
            .filter(|l| l.test == test.name)
        {
            if crate::results::line_expectation(test, line).is_some_and(|e| measured(&e.measures)) {
                return Some(line_key(&test.name, crate::results_html::row_name(line)));
            }
        }
    }
    None
}

/// The index of the condition of `test` that `named` names: its index,
/// digits alone, `3`, or words, split at `,`, trimmed and in small letters,
/// that one condition alone has each of, `ss,125`: a corner, a passive
/// corner, a temperature in °C, a number (`number`) and `°c`, `c`, `°` or
/// nothing after it (`125`, `-40C`, `27 °C`), a supply as a scale of the
/// nominal, a number and `x` (`1.1x`), and an axis of the block's own as
/// `name=value` with the value as the view writes it (`iin=5 uA`), as the
/// script reads them (js/selectors.mjs, `conditionIndex`).
fn condition_index(view: &BenchView, test: &str, named: &str) -> Option<usize> {
    let conditions = crate::summary::conditions_of(view, test);
    if !named.is_empty() && named.bytes().all(|b| b.is_ascii_digit()) {
        return named
            .parse::<usize>()
            .ok()
            .filter(|index| *index < conditions.len());
    }
    let words: Vec<String> = named
        .to_lowercase()
        .split(',')
        .map(|w| w.trim().to_string())
        .filter(|w| !w.is_empty())
        .collect();
    let matches = |c: &crate::proto::Condition, word: &str| {
        // A temperature in °C, its unit or none after it, `125`, `-40c`
        // or `27 °c`; a supply as a scale, `1.1x`.
        let degrees = word
            .strip_suffix("°c")
            .or_else(|| word.strip_suffix('c'))
            .or_else(|| word.strip_suffix('°'))
            .unwrap_or(word)
            .trim();
        word == c.corner
            || (!c.passive_corner.is_empty() && word == c.passive_corner)
            || number(degrees).is_some_and(|t| t == c.temperature_c)
            || word
                .strip_suffix('x')
                .and_then(|s| number(s.trim()))
                .is_some_and(|s| (s - c.supply_scale).abs() < 1e-9)
            || c.swept.iter().any(|swept| {
                let value = swept
                    .value
                    .as_option()
                    .map(|v| v.text.to_lowercase())
                    .unwrap_or_default();
                word == format!("{}={}", swept.name.to_lowercase(), value)
                    || word == format!("{}={}", swept.name.to_lowercase(), value.replace(' ', ""))
            })
    };
    let found: Vec<usize> = conditions
        .iter()
        .enumerate()
        .filter(|(_, c)| words.iter().all(|w| matches(c, w)))
        .map(|(i, _)| i)
        .collect();
    match found.as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}

/// The key that `selector` names in `view`, or why it names none: split
/// at its delimiters as written, a leading `#`, its prefix's `:`, its
/// line's `/` and its condition's `@`, then its row's name and its
/// condition decoded.
pub fn resolve(view: &BenchView, selector: &str) -> Result<String, String> {
    let keys = keys(view);
    // Its ends trimmed of whitespace, as the script's `trim()` reads it:
    // Unicode's, but for U+0085, and U+FEFF.
    let selector =
        selector.trim_matches(|c: char| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}');
    let selector = selector.strip_prefix('#').unwrap_or(selector);
    if keys.iter().any(|key| key == selector) {
        return Ok(selector.to_string());
    }
    let (prefix, name) = match selector.find(':') {
        Some(at) if at > 0 => (&selector[..at], &selector[at + 1..]),
        _ => ("", selector),
    };
    // A cell of the results: `test/row@condition`, `@worst` its line's.
    if let ("" | "result" | "expect", Some((written, named))) = (prefix, name.split_once('@')) {
        if let Some((test, line)) = line_of(written) {
            let named = unescape(named);
            let index = if named == "worst" {
                [view.extracted.as_option(), view.schematic.as_option()]
                    .into_iter()
                    .flatten()
                    .flat_map(|r| r.lines.iter())
                    // By its row's key, its id where a label is several
                    // rows', as the page names it (`row_name`).
                    .find(|l| line_key(&l.test, crate::results_html::row_name(l)) == line)
                    .and_then(|l| usize::try_from(l.worst).ok())
            } else {
                condition_index(view, test, &named)
            };
            if let Some(index) = index {
                let key = format!("result:{line}@{index}");
                if keys.contains(&key) {
                    return Ok(key);
                }
            }
        }
        return Err(format!(
            "{selector:?} names no condition of a line: name it by its index, @3, by words that it alone has, @ss,125, or @worst"
        ));
    }
    // The selectors of the sections that the view had: the nearest thing.
    let measurement = |name: &str| {
        first_line_of(view, &|instance| instance == name).map(|line| format!("how:{line}"))
    };
    let fixture = |name: &str| {
        first_line_of(view, &|instance| {
            view.measurements.iter().any(|m| {
                m.name == instance && m.fixture.as_option().is_some_and(|f| f.fixture == name)
            })
        })
        .map(|line| format!("how:{line}"))
    };
    let line = |of: &str| {
        line_of(name)
            .map(|(_, line)| format!("{of}:{line}"))
            .filter(|k| keys.contains(k))
    };
    let found = match prefix {
        "result" | "expect" => line("result"),
        "how" => line("how"),
        "test" => Some(format!("test:{name}")).filter(|k| keys.contains(k)),
        "measurement" => measurement(name),
        "fixture" => fixture(name),
        "state" | "activity" => Some("rest".to_string()),
        "list" if name == "spec" || name == "bench" => Some("results".to_string()),
        "" if name == "overview" => Some("rest".to_string()),
        "" if name.contains('/') => line("result"),
        "" => {
            let test = format!("test:{name}");
            if keys.contains(&test) {
                Some(test)
            } else if view.measurements.iter().any(|m| m.name == name) {
                measurement(&name)
            } else if view.fixtures.iter().any(|f| f.name == name) {
                fixture(&name)
            } else if view.dc_states.iter().any(|h| h.name == name)
                || view.activities.iter().any(|h| h.name == name)
            {
                Some("rest".to_string())
            } else {
                None
            }
        }
        _ => None,
    };
    found.ok_or_else(|| {
        format!(
            "{selector:?} names nothing of the view: name a line as test/label, a test as test:<name>, how:test/label, results or rest"
        )
    })
}

#[cfg(test)]
#[path = "select_tests.rs"]
mod tests;
