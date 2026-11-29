// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The requests that a case sends the lowering's program, in their order:
//! each that the case sends itself (`Asked::ask`), and each that a
//! production function of the drawing sends while the case runs it
//! (`Asked::sent_by`), recorded by the lowering's cases' stand-in of the
//! program that hands each on to it (`lowering_cases::record_lowered_requests`,
//! the one that every case records through, under its one lock). The cases
//! of rows that the renaming test lowers renamed keep them (paths, requests,
//! room_of and stated, rows_cases' `cases`), and requests_tests.rs holds a
//! replay's requests to the drawing's own by them, in count and in order.

use lowering_cases::{record_lowered_requests, result_of};
use lowering_rust_proto::ledare::lowering;

use crate::RowsDir;

/// The requests that a case sent the lowering's program, in their order.
#[derive(Default)]
pub struct Asked(pub Vec<lowering::LoweringRequest>);

impl Asked {
    /// `request` run through the lowering's program, as lowered.py's
    /// `result_of` ran it, and kept.
    pub fn ask(&mut self, request: lowering::LoweringRequest) -> lowering::Result {
        let result = result_of(&request);
        self.0.push(request);
        result
    }

    /// What `run` gives, each request that it sends the lowering's program
    /// kept, in its order, through the stand-in in a directory of its own
    /// (`record_lowered_requests`).
    pub fn sent_by<T>(&mut self, run: impl FnOnce() -> T) -> T {
        let work = RowsDir::new();
        let (out, sent) = record_lowered_requests(&work.0, run);
        self.0.extend(sent);
        out
    }
}
