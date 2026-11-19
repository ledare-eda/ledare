//! The expectation core's part of what a spec check's report holds beside
//! its measurements (proposals/measurements.md, step 3; decisions/specs.md,
//! "The expectation core is the crate `expectations`, ..."): a report's
//! summaries and the one check of a label's units (`summaries`), and the
//! report written in protobuf's text format, as Python's protobuf writes it
//! (`text_format`), on spec_report.proto's messages, which reports.py
//! reaches through `ledare.spec._reports`, for the runner, which writes
//! reports, and their readers, and the runner of specs as data is to use as
//! it is. It is a crate of its own beside `expectations`, whose order of
//! measurements it ranks by, as spec.py, block code's spec library, links
//! `expectations` through its extension and may not carry the report's
//! types (decisions/verification.md, "A report is in a file that only its
//! readers load"), and apart from `reading`, which merges reports, so that a
//! change to how reports are read reruns no planning. It computes as
//! reports.py did, to the bit, and refuses in its words.

pub mod summaries;
pub mod text_format;

// Python's `repr` of a float, which a report's doubles are written in:
// `expectations`' own module, compiled into this crate too, as the crate
// keeps it private, and making it public would change the extension that
// every layout action's program carries, `_expectations`, and so rerun
// them. The words' slice, which brings Python's formats to one crate,
// makes it that crate's (proposals/measurements.md, step 3, the seventh
// slice).
#[path = "python_float.rs"]
mod python_float;

use std::fmt;

use buffa::{DecodeError, DecodeOptions};
use spec_report_rust_proto::ledare::SpecReport;

/// A report from its bytes, as Python's protobuf reads them: within
/// protobuf's 2 GiB, and without buffa's default budget of the memory that
/// its repeated fields expand into, 32 MiB, which a merge of a check's
/// shards, a report that the runner wrote, passes at some 100,000
/// measurements.
pub fn decoded(bytes: &[u8]) -> Result<SpecReport, DecodeError> {
    DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(bytes)
}

/// Why a report can't be summarized, in the words that reports.py raised.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}
