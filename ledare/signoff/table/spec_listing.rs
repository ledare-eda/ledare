// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the block's BUILD.bazel and its exceptions file say of its spec's
//! tests, as ledare/spec/reading.py reads them for the table: what its spec
//! checks leave out (`unsimulated`, of its `--unsimulated` lines) and the
//! expectations whose shortfalls after layout it accepts (`expectations_of`,
//! of its `postlayout` entries). table.py reads each lazily, where a line
//! needs it, the spec's and the resistors' size guideline's, so their
//! callers read them there, that a refusal comes where the Python's came.

use ledare_literals::quoted;
use listing::{Dict, Entry};
use python_format::is_space;
use reading::words::UNSIMULATED;

#[cfg(test)]
#[path = "spec_listing_tests.rs"]
mod tests;

/// The key under which a block lists its spec's shortfalls after layout
/// (spec/reading.py's `POSTLAYOUT`).
pub const POSTLAYOUT: &str = "postlayout";

/// Why the block accepts each expectation's shortfall after layout, by the
/// spec's method and the expectation's label, in the order first listed.
pub type Expectations = Vec<((String, String), String)>;

/// What a target's spec checks leave out, from its `--unsimulated` lines,
/// "<kind>|<why>": why, by kind, each kind once where first named, its
/// reason the last (`unsimulated`); the ValueError's words of a line of no
/// kind of `UNSIMULATED`, or without why.
pub fn unsimulated(lines: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut found: Vec<(String, String)> = Vec::new();
    for line in lines {
        let (kind, why) = line.split_once('|').unwrap_or((line, ""));
        let known = UNSIMULATED.iter().any(|(name, _)| *name == kind);
        if !known || !line.contains('|') || why.chars().all(is_space) {
            let mut kinds: Vec<&str> = UNSIMULATED.iter().map(|(name, _)| *name).collect();
            kinds.sort_unstable();
            return Err(format!(
                "--unsimulated={line} isn't <kind>|<why>, of a kind of {}",
                kinds.join(", ")
            ));
        }
        match found.iter_mut().find(|(name, _)| name == kind) {
            Some((_, reason)) => *reason = why.to_string(),
            None => found.push((kind.to_string(), why.to_string())),
        }
    }
    Ok(found)
}

/// The block's `postlayout` entries, by item, "<test>: <label>", as the
/// spec's method, `test_` and the test, and the expectation's label, with
/// why, each once where first named (`expectations_of`); the ValueError's
/// words of an item that isn't a test and an expectation.
pub fn expectations_of(entries: &Dict<Entry>) -> Result<Expectations, String> {
    let mut listed: Expectations = Vec::new();
    for (named, entry) in &entries.items {
        let Some((test, label)) = signoff_checks::item_keys::split_expectation_raw(named) else {
            return Err(format!(
                "{POSTLAYOUT} item {} isn't a test and an expectation, \"delay: energy\"",
                quoted(named)
            ));
        };
        let key = (format!("test_{test}"), label.to_string());
        match listed.iter_mut().find(|(found, _)| *found == key) {
            Some((_, why)) => *why = entry.why.clone(),
            None => listed.push((key, entry.why.clone())),
        }
    }
    Ok(listed)
}
