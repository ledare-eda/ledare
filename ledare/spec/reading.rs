// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The expectation core's part of reading spec checks' reports
//! (proposals/done/measurements.md, step 3; decisions/specs.md, "The expectation
//! core is the crate `expectations`, ..."): the merge of a check's shards
//! (`merges`), and the words in which the spec test and the tables describe
//! a report (`words`), on spec_report.proto's messages, which reading.py
//! reaches through `ledare.spec._reading`, and the runner of specs as data
//! is to use as it is. It is a crate of its own beside `reports`, whose
//! summaries it makes, as the runner, which plans simulations and writes
//! reports, carries `reports` and nothing of how reports are read, so that
//! a change to it reruns no planning. It computes as reading.py and
//! reports.py did, to the bit, and refuses and writes in their words.

pub mod merges;
pub mod words;

use std::fmt;

/// Why reports can't be merged, in the words that reading.py and
/// reports.py raised.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Error(String);

impl From<reports::Error> for Error {
    fn from(error: reports::Error) -> Self {
        Error(error.to_string())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}
