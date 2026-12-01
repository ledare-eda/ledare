// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Updates the golden files of what layout code draws, after a change that
//! is meant to draw something else, as golden_update.py did: finds the tests
//! under //..., or under the patterns it is given, tagged "layout_golden"
//! with `bazel query`, builds them all at once, and runs each with
//! `bazel run <test> -- --update`, which writes its golden file into the
//! source tree (see "Changing what layout code draws" in docs/layout.md).
//! `bazel run` refuses a sharded test, and an update needs every entry, so
//! its commands run with --test_sharding_strategy=disabled.
//!
//! Each update appends the path of the file it wrote to a file of the
//! tool's (`--written`), and the tool ends by formatting exactly those
//! files, with `bazel run //:format -- <paths>`, into the form they are
//! checked in, so that a file whose entries didn't change shows no diff. An
//! update that fails, or that records no file in `--written`, stops the
//! tool, naming its test, and the tool still formats those written before
//! it. So a runner of a test tagged "layout_golden" takes block_golden.py's
//! flags (`parser`), `--written` among them, or records the files it
//! writes as they do.
//!
//! The build goes on past a test that fails to build (`--keep_going`), as a
//! block's own golden test does when its layout action can't draw the layout
//! (decisions/specs.md, "Area, power and delay"): the tool updates every
//! test that built, then names those that didn't, each with the actions
//! that failed it and the last line of what they printed, such as the
//! layout's error, read from the build's events, and exits nonzero.
//!
//!     bazel run //ledare/layout:golden_update [-- <patterns> <bazel options>]
//!
//! Target patterns, such as //blocks/strongarm/..., update the golden tests
//! under them only, and a pattern after `-`, such as -//blocks/strongarm/...,
//! takes away those under it, in order, as Bazel reads patterns; one that
//! starts with `-` first takes them away from //.... The options, such as
//! --local_resources=cpu=4, are passed to the `bazel build` and `bazel run`
//! commands it runs. Any other argument that starts with `-` is an option,
//! so an option gives its value after `=`. It runs the `bazel` on the PATH,
//! or the one $BAZEL names (say, bazelisk).
//!
//! It does what golden_update.py did where things go wrong too: what Python
//! raised (a file that isn't UTF-8, a build's event that isn't JSON or isn't
//! the shape that it reads, a `bazel` that can't be started) stops it, its
//! traceback's last line on its errors and the status 1; it prints as
//! Python's `print` did, a line at a time to a terminal and otherwise when it
//! ends, after what its commands printed; it reads `$BAZEL` and the paths
//! that it is given as their bytes; and it makes its directories where
//! Python's `tempfile` did, absolute.

use std::collections::{BTreeMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fmt::Write as _;
use std::io::ErrorKind;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use golden::{Raised, os_raised, read_text};
use serde_json::Value;

#[cfg(test)]
#[path = "golden_update_tests.rs"]
mod tests;

/// The golden tests under an expression of patterns.
fn query(expression: &str) -> String {
    format!("attr(tags, \"\\blayout_golden\\b\", tests({expression}))")
}

/// The query expression of `patterns` in order, a pattern after `-` taking
/// away what those before it give; of none, or one that starts with `-`,
/// from //... first.
fn expression(patterns: &[String]) -> String {
    let mut patterns: Vec<&str> = patterns.iter().map(String::as_str).collect();
    if patterns.first().is_none_or(|p| p.starts_with('-')) {
        patterns.insert(0, "//...");
    }
    let mut found = patterns[0].to_string();
    for pattern in &patterns[1..] {
        match pattern.strip_prefix('-') {
            Some(away) => {
                let _ = write!(found, " - {away}");
            }
            None => {
                let _ = write!(found, " + {pattern}");
            }
        }
    }
    found
}

/// A sharded test runs as one, drawing every entry; given to the build too,
/// so that the runs reuse its analysis.
const UNSHARDED: &str = "--test_sharding_strategy=disabled";

fn raised(class: &'static str, words: impl Into<String>) -> Raised {
    Raised {
        class,
        words: words.into(),
    }
}

/// A refusal of the tool's own, of what Python's would have read otherwise
/// than this does, which no build writes.
fn refused(words: impl Into<String>) -> Raised {
    raised("golden_update", words)
}

/// What a build of the golden tests gave, from its events: the tests that
/// built, and for each that didn't, in the targets' order, why, a line per
/// failed action that it depends on.
#[derive(Debug, Default, PartialEq, Eq)]
struct Built {
    built: HashSet<String>,
    failed: Vec<(String, Vec<String>)>,
}

/// `value` as one key, its objects' keys sorted, as Python's
/// `json.dumps(sort_keys=True)` makes one of an event's id.
fn keyed(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<&String, String> =
                map.iter().map(|(k, v)| (k, keyed(v))).collect();
            let fields: Vec<String> = (sorted.iter())
                .map(|(k, v)| format!("{}:{v}", Value::String((*k).clone())))
                .collect();
            format!("{{{}}}", fields.join(","))
        }
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(keyed).collect();
            format!("[{}]", items.join(","))
        }
        other => other.to_string(),
    }
}

/// Whether Python's `Path.exists` finds a file at `path`: whether `stat`
/// does, following links.
fn exists(path: &Path) -> bool {
    std::fs::metadata(path).is_ok()
}

/// The text of the file at `path` as Python's `Path.read_text` reads it
/// (`golden::read_text`), or none where `Path.exists` finds no file there;
/// what Python raised of one that can't be read or isn't UTF-8.
fn text_of(path: &Path) -> Result<Option<String>, Raised> {
    if !exists(path) {
        return Ok(None);
    }
    let bytes = std::fs::read(path).map_err(|error| os_raised(&error, path))?;
    read_text(bytes).map(Some)
}

/// The name of the Python type that `json.loads` makes of `value`.
fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(number) if number.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

/// The AttributeError of calling `method` of `value`, which hasn't it.
fn attribute(value: &Value, method: &str) -> Raised {
    raised(
        "AttributeError",
        format!("'{}' object has no attribute '{method}'", type_name(value)),
    )
}

/// `value.get(key)`, as Python's dict gives it; the AttributeError of a
/// value that isn't a dict.
fn get<'v>(value: &'v Value, key: &str) -> Result<Option<&'v Value>, Raised> {
    match value {
        Value::Object(map) => Ok(map.get(key)),
        other => Err(attribute(other, "get")),
    }
}

/// `key in value`, as Python's `in` reads it: among a dict's keys, a list's
/// items, a str's substrings; the TypeError of another.
fn contains(value: &Value, key: &str) -> Result<bool, Raised> {
    match value {
        Value::Object(map) => Ok(map.contains_key(key)),
        Value::Array(items) => Ok(items.iter().any(|item| item.as_str() == Some(key))),
        Value::String(text) => Ok(text.contains(key)),
        other => Err(raised(
            "TypeError",
            format!("argument of type '{}' is not iterable", type_name(other)),
        )),
    }
}

/// Whether Python reads `value` as true.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

/// The TypeError of a list or a dict made a set's member or a dict's key.
fn hashable(value: Option<&Value>) -> Result<(), Raised> {
    match value {
        Some(other @ (Value::Array(_) | Value::Object(_))) => Err(raised(
            "TypeError",
            format!("unhashable type: '{}'", type_name(other)),
        )),
        _ => Ok(()),
    }
}

/// The most that the scanner nests, serde_json's own limit, so that it
/// never recurses deeper.
const DEEPEST: usize = 128;

/// How CPython 3.12's `json.loads` (its C scanner, `_json.c`) reads a text,
/// as far as the scanner follows it: whole, or refused in the words of its
/// JSONDecodeError (`python_json_error`); or nested past `DEEPEST`, where
/// the scanner stops.
#[derive(Debug, PartialEq, Eq)]
enum Reading {
    Reads,
    Refuses(String),
    Deep,
}

/// The words of the JSONDecodeError that CPython 3.12's `json.loads` raises
/// of `text`, or none where it reads it: its message, line, column and
/// character, in characters (`reading`).
#[cfg(test)]
fn python_json_error(text: &str) -> Option<String> {
    match reading(text) {
        Reading::Refuses(words) => Some(words),
        _ => None,
    }
}

/// How CPython 3.12's `json.loads` reads `text` (`Reading`).
fn reading(text: &str) -> Reading {
    let s: Vec<char> = text.chars().collect();
    let words = |message: &str, at: usize| {
        let before = &s[..at.min(s.len())];
        let line = before.iter().filter(|c| **c == '\n').count() + 1;
        let column = match before.iter().rposition(|c| *c == '\n') {
            Some(newline) => at - newline,
            None => at + 1,
        };
        format!("{message}: line {line} column {column} (char {at})")
    };
    if s.first() == Some(&'\u{feff}') {
        return Reading::Refuses(words("Unexpected UTF-8 BOM (decode using utf-8-sig)", 0));
    }
    let start = skip(&s, 0);
    match value(&s, start, 0) {
        Ok(end) => {
            let end = skip(&s, end);
            if end == s.len() {
                Reading::Reads
            } else {
                Reading::Refuses(words("Extra data", end))
            }
        }
        Err(Stop::At(at)) => Reading::Refuses(words("Expecting value", at)),
        Err(Stop::Error(message, at)) => Reading::Refuses(words(message, at)),
        Err(Stop::Deep) => Reading::Deep,
    }
}

/// Why the scanner stopped: no value where one was expected (Python's
/// StopIteration, read as "Expecting value"), an error of its own, or
/// nesting past `DEEPEST`.
enum Stop {
    At(usize),
    Error(&'static str, usize),
    Deep,
}

/// `at` past the JSON whitespace there.
fn skip(s: &[char], mut at: usize) -> usize {
    while at < s.len() && matches!(s[at], ' ' | '\t' | '\n' | '\r') {
        at += 1;
    }
    at
}

fn literal(s: &[char], at: usize, word: &str) -> bool {
    let word: Vec<char> = word.chars().collect();
    s.len() >= at + word.len() && s[at..at + word.len()] == word[..]
}

/// The end of the value at `at`, `depth` containers deep
/// (`scan_once_unicode`).
fn value(s: &[char], at: usize, depth: usize) -> Result<usize, Stop> {
    let Some(&c) = s.get(at) else {
        return Err(Stop::At(at));
    };
    if matches!(c, '{' | '[') && depth >= DEEPEST {
        return Err(Stop::Deep);
    }
    match c {
        '"' => return string(s, at + 1),
        '{' => return object(s, at + 1, depth + 1),
        '[' => return array(s, at + 1, depth + 1),
        'n' if literal(s, at, "null") => return Ok(at + 4),
        't' if literal(s, at, "true") => return Ok(at + 4),
        'f' if literal(s, at, "false") => return Ok(at + 5),
        'N' if literal(s, at, "NaN") => return Ok(at + 3),
        'I' if literal(s, at, "Infinity") => return Ok(at + 8),
        '-' if literal(s, at, "-Infinity") => return Ok(at + 9),
        _ => {}
    }
    number(s, at)
}

/// The end of the number at `start` (`_match_number_unicode`).
fn number(s: &[char], start: usize) -> Result<usize, Stop> {
    let digit = |at: usize| s.get(at).is_some_and(char::is_ascii_digit);
    let mut at = start;
    if s[at] == '-' {
        at += 1;
        if at >= s.len() {
            return Err(Stop::At(start));
        }
    }
    match s[at] {
        '1'..='9' => {
            at += 1;
            while digit(at) {
                at += 1;
            }
        }
        '0' => at += 1,
        _ => return Err(Stop::At(start)),
    }
    if at + 1 < s.len() && s[at] == '.' && digit(at + 1) {
        at += 2;
        while digit(at) {
            at += 1;
        }
    }
    if at + 1 < s.len() && matches!(s[at], 'e' | 'E') {
        let exponent = at;
        at += 1;
        if at + 1 < s.len() && matches!(s[at], '-' | '+') {
            at += 1;
        }
        while digit(at) {
            at += 1;
        }
        if !digit(at - 1) {
            at = exponent;
        }
    }
    Ok(at)
}

/// The end of the string whose content starts at `end`
/// (`scanstring_unicode`, strict).
fn string(s: &[char], mut end: usize) -> Result<usize, Stop> {
    let begin = end - 1;
    let hex = |c: char| c.to_digit(16);
    loop {
        let mut next = end;
        while next < s.len() && !matches!(s[next], '"' | '\\') {
            if u32::from(s[next]) <= 0x1f {
                return Err(Stop::Error("Invalid control character at", next));
            }
            next += 1;
        }
        if next == s.len() {
            return Err(Stop::Error("Unterminated string starting at", begin));
        }
        let c = s[next];
        next += 1;
        if c == '"' {
            return Ok(next);
        }
        if next == s.len() {
            return Err(Stop::Error("Unterminated string starting at", begin));
        }
        if s[next] != 'u' {
            end = next + 1;
            if !matches!(s[next], '"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't') {
                return Err(Stop::Error("Invalid \\escape", end - 2));
            }
            continue;
        }
        next += 1;
        end = next + 4;
        if end >= s.len() {
            return Err(Stop::Error("Invalid \\uXXXX escape", next - 1));
        }
        let mut code = 0u32;
        for &digit in &s[next..end] {
            let Some(digit) = hex(digit) else {
                return Err(Stop::Error("Invalid \\uXXXX escape", end - 5));
            };
            code = code * 16 + digit;
        }
        next = end;
        // A high surrogate's low one, after it.
        if (0xD800..0xDC00).contains(&code)
            && end + 6 < s.len()
            && s[next] == '\\'
            && s[next + 1] == 'u'
        {
            next += 2;
            end += 6;
            let mut low = 0u32;
            for &digit in &s[next..end] {
                let Some(digit) = hex(digit) else {
                    return Err(Stop::Error("Invalid \\uXXXX escape", end - 5));
                };
                low = low * 16 + digit;
            }
            if !(0xDC00..0xE000).contains(&low) {
                end -= 6;
            }
        }
    }
}

/// The end of the object whose content starts at `at` (`_parse_object_unicode`).
fn object(s: &[char], at: usize, depth: usize) -> Result<usize, Stop> {
    let mut at = skip(s, at);
    if s.get(at) != Some(&'}') {
        loop {
            if s.get(at) != Some(&'"') {
                return Err(Stop::Error(
                    "Expecting property name enclosed in double quotes",
                    at,
                ));
            }
            at = skip(s, string(s, at + 1)?);
            if s.get(at) != Some(&':') {
                return Err(Stop::Error("Expecting ':' delimiter", at));
            }
            at = skip(s, value(s, skip(s, at + 1), depth)?);
            if s.get(at) == Some(&'}') {
                break;
            }
            if s.get(at) != Some(&',') {
                return Err(Stop::Error("Expecting ',' delimiter", at));
            }
            at = skip(s, at + 1);
        }
    }
    Ok(at + 1)
}

/// The end of the array whose content starts at `at` (`_parse_array_unicode`).
fn array(s: &[char], at: usize, depth: usize) -> Result<usize, Stop> {
    let mut at = skip(s, at);
    if s.get(at) != Some(&']') {
        loop {
            at = skip(s, value(s, at, depth)?);
            if s.get(at) == Some(&']') {
                break;
            }
            if s.get(at) != Some(&',') {
                return Err(Stop::Error("Expecting ',' delimiter", at));
            }
            at = skip(s, at + 1);
        }
    }
    Ok(at + 1)
}

/// `line` read as Python's `json.loads` reads it: serde_json's value, which
/// is Python's where serde_json reads it; the JSONDecodeError of what Python
/// refuses, in its words; and a refusal of the tool's own of what Python
/// reads and serde_json doesn't (a NaN, a lone surrogate, a number past a
/// double), which no build writes, and of nesting past `DEEPEST`, which
/// Python reads to its recursion limit.
fn json(line: &str) -> Result<Value, Raised> {
    serde_json::from_str(line).map_err(|error| match reading(line) {
        Reading::Refuses(words) => raised("json.decoder.JSONDecodeError", words),
        Reading::Reads => refused(format!(
            "a build event that Python's json reads and serde_json doesn't: {error}"
        )),
        Reading::Deep => refused(format!(
            "a build event nested past {DEEPEST} levels, which serde_json doesn't read and \
             Python reads to its recursion limit"
        )),
    })
}

/// The lines of the events of the file at `path`, a JSON value a line,
/// none if there is no file, as golden_update.py's `_events` read them
/// before it read each (`json`), in turn; what Python raised.
fn event_lines(path: &Path) -> Result<Vec<String>, Raised> {
    let Some(text) = text_of(path)? else {
        return Ok(Vec::new());
    };
    Ok((python_format::splitlines(&text).into_iter())
        .filter(|line| !line.trim_matches(python_format::is_space).is_empty())
        .map(str::to_string)
        .collect())
}

/// The path of a `file:` URI, as Python's `unquote(urlparse(uri).path)`
/// gives it: past its authority, before its query or fragment, its
/// percent-escapes decoded as UTF-8, an invalid byte as U+FFFD.
fn file_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file:")?;
    let rest = match rest.strip_prefix("//") {
        Some(authority) => &authority[authority.find('/').unwrap_or(authority.len())..],
        None => rest,
    };
    let path = &rest[..rest.find(['?', '#']).unwrap_or(rest.len())];
    let mut bytes = Vec::with_capacity(path.len());
    let raw = path.as_bytes();
    let mut k = 0;
    while k < raw.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (
            raw[k],
            raw.get(k + 1).copied().and_then(hex),
            raw.get(k + 2).copied().and_then(hex),
        ) {
            (b'%', Some(high), Some(low)) => {
                bytes.push((high * 16 + low) as u8);
                k += 3;
            }
            (byte, _, _) => {
                bytes.push(byte);
                k += 1;
            }
        }
    }
    Some(PathBuf::from(String::from_utf8_lossy(&bytes).into_owned()))
}

/// The last line that isn't blank of the file at `uri`, stripped, or "",
/// as golden_update.py's `_last_line` read it: its bytes past UTF-8 as
/// U+FFFD; what Python raised of a file that can't be read.
fn last_line(uri: &str) -> Result<String, Raised> {
    let Some(path) = file_path(uri) else {
        return Ok(String::new());
    };
    // Python's `Path("")` is the working directory.
    let path = if path.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        path
    };
    if !exists(&path) {
        return Ok(String::new());
    }
    let bytes = std::fs::read(&path).map_err(|error| os_raised(&error, &path))?;
    let text = String::from_utf8_lossy(&bytes)
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    Ok((python_format::splitlines(&text).into_iter().rev())
        .map(|line| line.trim_matches(python_format::is_space))
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .to_string())
}

/// Which of `targets` the build whose events (`--build_event_json_file`)
/// are at `path` built, and why each of the others didn't: each failed
/// action that its completion names as a cause, by its target and
/// mnemonic, with the last line of its stderr (the layout's error, for a
/// layout action), or Bazel's message for it. Each event is read as
/// golden_update.py's `built` read it, with what Python raised of one of
/// another shape; an action's label or type that isn't a string, which
/// Python would have printed, is refused.
fn built(path: &Path, targets: &[String]) -> Result<Built, Raised> {
    let empty = Value::Object(Default::default());
    let mut actions: BTreeMap<String, String> = BTreeMap::new();
    let mut causes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut result = Built::default();
    // Each event read and taken in turn, as Python's generator gave them,
    // so that the first that it can't take stops it.
    for line in event_lines(path)? {
        let event = json(&line)?;
        let id = get(&event, "id")?.unwrap_or(&empty);
        if contains(id, "actionCompleted")? && contains(&event, "action")? {
            let action = get(&event, "action")?.unwrap_or(&empty);
            let stderr = get(action, "stderr")?.unwrap_or(&empty);
            let uri = match get(stderr, "uri")? {
                None => "",
                Some(Value::String(uri)) => uri.as_str(),
                Some(other) => return Err(attribute(other, "startswith")),
            };
            let mut why = last_line(uri)?;
            if why.is_empty() {
                let detail = get(action, "failureDetail")?.unwrap_or(&empty);
                let message = match get(detail, "message")? {
                    None => "",
                    Some(Value::String(message)) => message.as_str(),
                    Some(other) => return Err(attribute(other, "splitlines")),
                };
                why = (python_format::splitlines(message).first())
                    .copied()
                    .unwrap_or_default()
                    .to_string();
            }
            let named = |field: &str, default: &str| -> Result<String, Raised> {
                Ok(match get(action, field)? {
                    None => default.to_string(),
                    Some(Value::String(text)) => text.clone(),
                    Some(other) => {
                        return Err(refused(format!(
                            "a build event's action whose {field} is a {}, not a str",
                            type_name(other)
                        )));
                    }
                })
            };
            let line = format!(
                "{} ({}) failed: {why}",
                named("label", "?")?,
                named("type", "an action")?
            );
            actions.insert(keyed(id), line);
        }
        let completed = match get(id, "targetCompleted")? {
            None | Some(Value::Null) => continue,
            Some(completed) => completed,
        };
        if contains(completed, "aspect")? {
            continue;
        }
        let label_value = get(completed, "label")?;
        // A label that isn't a str names no target.
        let label: Option<String> = match label_value {
            None => Some(String::new()),
            Some(Value::String(label)) => Some(label.clone()),
            Some(_) => None,
        };
        let done = get(&event, "completed")?.unwrap_or(&empty);
        if get(done, "success")?.is_some_and(truthy) {
            hashable(label_value)?;
            result.built.extend(label);
            continue;
        }
        let mut found = Vec::new();
        match get(&event, "children")? {
            None | Some(Value::String(_)) => {}
            Some(Value::Array(children)) => {
                for child in children {
                    if contains(child, "actionCompleted")? {
                        found.push(keyed(child));
                    }
                }
            }
            Some(Value::Object(_)) => {
                return Err(refused(
                    "a build event whose children are a dict, not a list".to_string(),
                ));
            }
            Some(other) => {
                return Err(raised(
                    "TypeError",
                    format!("'{}' object is not iterable", type_name(other)),
                ));
            }
        }
        hashable(label_value)?;
        if let Some(label) = label {
            causes.insert(label, found);
        }
    }
    for target in targets {
        if result.built.contains(target) {
            continue;
        }
        let found: Vec<String> = (causes.get(target).into_iter().flatten())
            .filter_map(|cause| actions.get(cause).cloned())
            .collect();
        let why = if found.is_empty() {
            vec!["failed to build: see the build's output above".to_string()]
        } else {
            found
        };
        // Python's dict keeps a target's first place and its last reasons.
        match result.failed.iter_mut().find(|(t, _)| t == target) {
            Some(known) => known.1 = why,
            None => result.failed.push((target.clone(), why)),
        }
    }
    Ok(result)
}

/// What a test's runner needs, for golden_update to know what it wrote.
const RUNNER: &str = "  a golden test's runner takes block_golden.py's flags \
                      (block_golden.parser()),\n  and with --update --written=<file> appends each \
                      path it writes to it";

/// The lines of the file at `path` that aren't blank; none if there is no
/// file; what Python raised of one that can't be read or isn't UTF-8.
fn lines(path: &Path) -> Result<Vec<String>, Raised> {
    Ok(text_of(path)?
        .map(|text| {
            (python_format::splitlines(&text).into_iter())
                .filter(|line| !line.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default())
}

/// The paths, a line each, that the updates appended to the file at `path`,
/// once each, in order.
fn written(path: &Path) -> Result<Vec<String>, Raised> {
    let mut seen = HashSet::new();
    Ok((lines(path)?.into_iter())
        .filter(|line| seen.insert(line.clone()))
        .collect())
}

fn files(count: usize) -> String {
    format!("{count} file{}", if count == 1 { "" } else { "s" })
}

fn tests(count: usize) -> String {
    format!("{count} test{}", if count == 1 { "" } else { "s" })
}

/// `path` as Python's `os.path.abspath` makes it: joined to `cwd` where it
/// is relative, then `os.path.normpath`'s, its `.` and empty parts dropped,
/// each `..` taking away the part before it, a leading `//` kept.
fn abspath(path: &Path, cwd: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };
    let bytes = joined.as_os_str().as_bytes();
    let initial = if bytes.starts_with(b"//") && !bytes.starts_with(b"///") {
        2
    } else {
        usize::from(bytes.starts_with(b"/"))
    };
    let mut parts: Vec<&[u8]> = Vec::new();
    for part in bytes.split(|b| *b == b'/') {
        match part {
            b"" | b"." => {}
            b".." if initial == 0 && parts.last().is_none_or(|p| *p == b"..") => parts.push(part),
            b".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    let mut normal = b"/".repeat(initial);
    normal.extend(parts.join(&b'/'));
    if normal.is_empty() {
        normal.push(b'.');
    }
    PathBuf::from(OsString::from_vec(normal))
}

/// Eight characters as Python's `tempfile` names a file of, of its letters,
/// digits and `_`, each call's its own.
fn name() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static CALLS: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let mut state = nanos
        ^ (u64::from(std::process::id()) << 32)
        ^ CALLS
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let letters = b"abcdefghijklmnopqrstuvwxyz0123456789_";
    (0..8)
        .map(|_| {
            // splitmix64
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            char::from(letters[(z % letters.len() as u64) as usize])
        })
        .collect()
}

/// The directory in which Python's `tempfile.TemporaryDirectory` makes one,
/// as `tempfile.gettempdir` chooses it: the first of $TMPDIR, $TEMP and $TMP
/// (each where it is set), /tmp, /var/tmp, /usr/tmp and the working
/// directory `cwd`, each made absolute but `.`, in which a file can be made,
/// written and removed; the FileNotFoundError of none.
fn temporary_root(
    variable: &dyn Fn(&str) -> Option<OsString>,
    cwd: &Path,
) -> Result<PathBuf, Raised> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt;
    let mut candidates: Vec<OsString> = (["TMPDIR", "TEMP", "TMP"].into_iter())
        .filter_map(variable)
        .filter(|value| !value.is_empty())
        .collect();
    candidates.extend(["/tmp", "/var/tmp", "/usr/tmp"].map(OsString::from));
    candidates.push(cwd.as_os_str().to_owned());
    for candidate in &candidates {
        let directory = if candidate.as_os_str() == OsStr::new(".") {
            PathBuf::from(".")
        } else {
            abspath(Path::new(candidate), cwd)
        };
        for _ in 0..100 {
            let probe = directory.join(name());
            match std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&probe)
            {
                Ok(mut file) => {
                    let wrote = file.write_all(b"blat");
                    drop(file);
                    if std::fs::remove_file(&probe).is_ok() && wrote.is_ok() {
                        return Ok(directory);
                    }
                    break;
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(_) => break,
            }
        }
    }
    let listed: Vec<String> = (candidates.iter())
        .map(|c| ledare_literals::quoted(&c.to_string_lossy()))
        .collect();
    Err(raised(
        "FileNotFoundError",
        format!(
            "[Errno 2] No usable temporary directory found in [{}]",
            listed.join(", ")
        ),
    ))
}

/// A new directory in `root`, as Python's `tempfile.mkdtemp` makes one:
/// `tmp` and eight characters, made at once of its owner's alone, mode 0700
/// as the umask leaves it, a name that is taken tried again, its path made
/// absolute in `cwd`; what Python raised.
fn mkdtemp(root: &Path, cwd: &Path) -> Result<PathBuf, Raised> {
    use std::os::unix::fs::DirBuilderExt;
    for _ in 0..10_000 {
        let path = root.join(format!("tmp{}", name()));
        match std::fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => return Ok(abspath(&path, cwd)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(os_raised(&error, &path)),
        }
    }
    Err(raised(
        "FileExistsError",
        "[Errno 17] No usable temporary directory name found",
    ))
}

/// A command of bazel's that failed: what it was, and its status, Python's
/// returncode, a signal's negated.
struct Failed {
    command: String,
    status: i32,
}

/// What stopped the tool: a command that failed, which Python's
/// `CalledProcessError` reported, or what else Python raised, which it let
/// through.
enum Ended {
    Failed(Failed),
    Raised(Raised),
}

impl From<Raised> for Ended {
    fn from(raised: Raised) -> Ended {
        Ended::Raised(raised)
    }
}

/// How the tool runs bazel: which, in which workspace, with which variables
/// set besides its own.
struct Bazel<'a> {
    program: &'a OsStr,
    workspace: &'a Path,
    variables: &'a [(String, String)],
}

impl Bazel<'_> {
    fn command_line(&self, command: &[String]) -> String {
        std::iter::once(self.program.to_string_lossy().into_owned())
            .chain(command.iter().cloned())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// `command` run, as Python's `subprocess.run` ran it: its input and
    /// its errors the tool's, and its output the tool's unless `capture`;
    /// its status and, where captured, what it printed, as Python's text
    /// mode read it (`golden::read_text`); what Python raised of a program
    /// that can't be started or output that isn't UTF-8.
    fn run(&self, command: &[String], capture: bool) -> Result<(i32, String), Raised> {
        let mut process = Command::new(self.program);
        process.args(command).current_dir(self.workspace);
        process.envs(self.variables.iter().map(|(k, v)| (k, v)));
        // `output` captures what isn't set otherwise.
        process
            .stdin(Stdio::inherit())
            .stderr(Stdio::inherit())
            .stdout(if capture {
                Stdio::piped()
            } else {
                Stdio::inherit()
            });
        let done = process
            .output()
            .map_err(|error| os_raised(&error, Path::new(self.program)))?;
        let status = match done.status.code() {
            Some(code) => code,
            None => {
                use std::os::unix::process::ExitStatusExt;
                -done.status.signal().unwrap_or(1)
            }
        };
        let printed = if capture {
            read_text(done.stdout)?
        } else {
            String::new()
        };
        Ok((status, printed))
    }

    /// `command` run, the CalledProcessError of a status but 0, as Python's
    /// `check=True` raised it.
    fn check(&self, command: &[String], capture: bool) -> Result<String, Ended> {
        let (status, printed) = self.run(command, capture)?;
        if status != 0 {
            return Err(Ended::Failed(Failed {
                command: self.command_line(command),
                status,
            }));
        }
        Ok(printed)
    }
}

/// The tool on `argv`, in `workspace` (`BUILD_WORKSPACE_DIRECTORY`), by the
/// bazel that `program` names, its runs given `variables` besides their
/// own: its exit status, what it prints written into `out` as it goes; what
/// Python raised and let through.
fn update(
    argv: &[String],
    workspace: Option<&Path>,
    program: &OsStr,
    variables: &[(String, String)],
    out: &mut dyn std::io::Write,
) -> Result<i32, Raised> {
    let Some(workspace) = workspace else {
        let _ = writeln!(
            out,
            "Run it with bazel run, which says where the source tree is."
        );
        return Ok(2);
    };
    let bazel = Bazel {
        program,
        workspace,
        variables,
    };
    let patterns: Vec<String> = (argv.iter())
        .filter(|a| a.starts_with("-//") || !a.starts_with('-'))
        .cloned()
        .collect();
    let options: Vec<String> = (argv.iter())
        .filter(|a| a.starts_with('-') && !a.starts_with("-//"))
        .cloned()
        .collect();
    match run(&bazel, &patterns, &options, out) {
        Ok(status) => Ok(status),
        Err(Ended::Failed(failed)) => {
            let _ = writeln!(out, "{} failed", failed.command);
            Ok(failed.status)
        }
        Err(Ended::Raised(raised)) => Err(raised),
    }
}

/// The query, the build and the updates, then the format of what they
/// wrote, however the updates ended, as Python's `try` and `finally` did:
/// the format's own end in place of theirs.
fn run(
    bazel: &Bazel<'_>,
    patterns: &[String],
    options: &[String],
    out: &mut dyn std::io::Write,
) -> Result<i32, Ended> {
    let expression = expression(patterns);
    let found = bazel.check(&["query".to_string(), query(&expression)], true)?;
    let targets: Vec<String> = (found.split(python_format::is_space))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect();
    if targets.is_empty() {
        let _ = writeln!(out, "No golden tests found under {expression}.");
        return Ok(1);
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let root = temporary_root(&|name| std::env::var_os(name), &cwd)?;
    // Build them all at once, past those that fail to build, then update one
    // after the other those that built.
    let directory = mkdtemp(&root, &cwd)?;
    let events = directory.join("build_events.json");
    let mut build: Vec<String> = vec![
        "build".into(),
        "--keep_going".into(),
        format!("--build_event_json_file={}", events.display()),
        UNSHARDED.into(),
    ];
    build.extend(options.iter().cloned());
    build.extend(targets.iter().cloned());
    let status = bazel.run(&build, false).map(|(status, _)| status);
    let result = match &status {
        Ok(_) => built(&events, &targets),
        Err(_) => Ok(Built::default()),
    };
    let _ = std::fs::remove_dir_all(&directory);
    let (status, result) = (status?, result?);
    if status != 0 && result.built.is_empty() {
        let _ = writeln!(out, "{} failed", bazel.command_line(&build));
        for (target, why) in &result.failed {
            let _ = writeln!(out, "  {target}: {}", why.join("; "));
        }
        return Ok(status);
    }
    let updated: Vec<String> = (targets.iter())
        .filter(|t| result.built.contains(*t))
        .cloned()
        .collect();
    let directory = mkdtemp(&root, &cwd)?;
    let file = directory.join("written");
    let tried = updates(bazel, options, &updated, &file, out);
    // Finally the files written, formatted, before their directory goes.
    let formatted = written(&file)
        .map_err(Ended::from)
        .and_then(|paths| format(bazel, options, &paths, out));
    let _ = std::fs::remove_dir_all(&directory);
    formatted?;
    if let Some(status) = tried? {
        return Ok(status);
    }
    let _ = writeln!(out, "Updated the golden files of {}:", tests(updated.len()));
    for target in &updated {
        let _ = writeln!(out, "  {target}");
    }
    if result.failed.is_empty() {
        return Ok(0);
    }
    let _ = writeln!(
        out,
        "Didn't update the golden files of {}, which failed to build:",
        tests(result.failed.len())
    );
    for (target, why) in &result.failed {
        let _ = writeln!(out, "  {target}:");
        for line in why {
            let _ = writeln!(out, "    {line}");
        }
    }
    Ok(if status != 0 { status } else { 1 })
}

/// Each of `updated` run with `--update`, which appends what it wrote to
/// `file`: none where every one did, or the status of the one that recorded
/// nothing; the end of the one that failed.
fn updates(
    bazel: &Bazel<'_>,
    options: &[String],
    updated: &[String],
    file: &Path,
    out: &mut dyn std::io::Write,
) -> Result<Option<i32>, Ended> {
    for target in updated {
        let recorded = lines(file)?.len();
        let mut command: Vec<String> = vec!["run".into(), UNSHARDED.into()];
        command.extend(options.iter().cloned());
        command.push(target.clone());
        command.extend([
            "--".into(),
            "--update".into(),
            format!("--written={}", file.display()),
        ]);
        if let Err(ended) = bazel.check(&command, false) {
            if matches!(ended, Ended::Failed(_)) {
                let _ = writeln!(
                    out,
                    "{target} failed to update. If it refused --written (unrecognized \
                     arguments):\n{RUNNER}"
                );
            }
            return Err(ended);
        }
        if lines(file)?.len() == recorded {
            let _ = writeln!(out, "{target} recorded no file it wrote in --written:");
            let _ = writeln!(out, "{RUNNER}");
            return Ok(Some(1));
        }
    }
    Ok(None)
}

/// `paths`, the files that the updates wrote, formatted, and said so.
fn format(
    bazel: &Bazel<'_>,
    options: &[String],
    paths: &[String],
    out: &mut dyn std::io::Write,
) -> Result<(), Ended> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut command: Vec<String> = vec!["run".into(), UNSHARDED.into()];
    command.extend(options.iter().cloned());
    command.push("//:format".into());
    command.push("--".into());
    command.extend(paths.iter().cloned());
    bazel.check(&command, false)?;
    let _ = writeln!(out, "Formatted {}:", files(paths.len()));
    for path in paths {
        let _ = writeln!(out, "  {path}");
    }
    Ok(())
}

fn main() -> ExitCode {
    use std::io::{IsTerminal, Write as _};
    let argv: Vec<String> = (std::env::args_os().skip(1))
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let workspace = std::env::var_os("BUILD_WORKSPACE_DIRECTORY")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    // The variable's bytes, as Python's `os.environ` gives them to a process.
    let program = std::env::var_os("BAZEL").unwrap_or_else(|| OsString::from("bazel"));
    // As Python's `print`: a line at a time to a terminal, else held until
    // the end, after what the commands printed.
    let stdout = std::io::stdout();
    let mut out: Box<dyn std::io::Write> = if stdout.is_terminal() {
        Box::new(stdout.lock())
    } else {
        Box::new(std::io::BufWriter::with_capacity(8192, stdout.lock()))
    };
    let result = update(&argv, workspace.as_deref(), &program, &[], &mut *out);
    match result {
        Ok(status) => {
            let _ = out.flush();
            ExitCode::from(status as u8)
        }
        Err(raised) => {
            // What `print` held comes before the traceback, as Python's
            // runner flushes it before it prints one (`flush_io`).
            let _ = out.flush();
            eprintln!("{raised}");
            ExitCode::FAILURE
        }
    }
}
