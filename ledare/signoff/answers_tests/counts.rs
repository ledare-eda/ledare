// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off report's shortfalls that a sweep counts in its `signoff`
//! column (`answers_reading counts`; proposals/done/layout_in_rust.md, Decided
//! 18, step 16i-15b), as the target's `known_violations` keys them, nothing
//! listed: each finding that falls short (`answers_reading::falls_short`),
//! by its hazard and its item, "tap_distance: M3", once each, in the order
//! first found, of the answers' code, which the tests' program of a
//! layout's checks doesn't carry:
//!
//! ```text
//! answers_reading counts --check=signoff --report=<path> --out=<path>
//! ```
//!
//! The report a file of its own, by its path, of its known fields alone, as
//! Python's protobuf reads it, and the keys written to `--out` as a
//! `Shortfalls` (reading_tests/shortfalls.proto). What it raises, it raises
//! in Python's class and words, its traceback's last line.

use std::collections::HashSet;
use std::io::Write;
use std::path::Path;

use buffa::{DecodeOptions, Message};
use report_rust_proto::ledare::SignoffReport;
use shortfalls_rust_proto::ledare::Shortfalls;
use tests_program::command::{Arguments, Option_, Program};
use tests_program::files::{Raised, bytes_of};

use crate::drc::DESCRIPTORS;

#[cfg(test)]
#[path = "counts_tests.rs"]
mod tests;

/// The mode's command, which answers_reading.py has none of.
pub const COMMAND: &str = "counts";

/// The checks whose shortfalls the mode counts, by their keys.
pub const CHECKS: [&str; 1] = ["signoff"];

/// The mode's parser, apart from answers_reading.py's.
pub const COUNTS: Program = Program {
    commands: &[COMMAND],
    options,
};

fn options(_: &str) -> Vec<Option_> {
    vec![
        Option_::help(),
        Option_::stored("--check", true),
        Option_::stored("--report", true),
        Option_::stored("--out", true),
    ]
}

/// The sign-off report's findings that fall short, each by its hazard and
/// item, once.
pub fn keys(report: &SignoffReport) -> Vec<String> {
    let mut seen = HashSet::new();
    report
        .findings
        .iter()
        .filter(|finding| answers_reading::falls_short(finding))
        .filter(|finding| seen.insert((finding.hazard.as_str(), finding.item.as_str())))
        .map(|finding| format!("{}: {}", finding.hazard, finding.item))
        .collect()
}

/// The mode (`counts`): `--check`'s report at `--report` read, and its keys
/// written to `--out`. It prints nothing.
pub fn counts(args: &Arguments, _out: &mut dyn Write) -> Result<bool, Raised> {
    let check = args.one("--check");
    if !CHECKS.contains(&check) {
        return Err(Raised::new(
            "ValueError",
            format!(
                "--check={check}: not one of the checks whose shortfalls a sweep counts: {}",
                CHECKS.join(", ")
            ),
        ));
    }
    let bytes = bytes_of(Path::new(args.one("--report")))?;
    let undecoded = || {
        Raised::new(
            "google.protobuf.message.DecodeError",
            "Error parsing message with type 'ledare.SignoffReport'",
        )
    };
    let known = report_files::known_fields(DESCRIPTORS, "ledare.SignoffReport", &bytes)
        .map_err(|_| undecoded())?;
    let report: SignoffReport = DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(&known)
        .map_err(|_| undecoded())?;
    let written = Shortfalls {
        keys: keys(&report),
        ..Default::default()
    }
    .encode_to_vec();
    let out = Path::new(args.one("--out"));
    std::fs::write(out, written)
        .map_err(|error| Raised::from(report_files::os_error(&error, out)))?;
    Ok(true)
}
