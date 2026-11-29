// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.spec._reports`: the expectation core's part of what a spec
//! check's report holds beside its measurements, of the crate `reports`
//! (proposals/done/measurements.md, step 3), an extension of its own, which
//! reports.py imports, so that spec.py's, `ledare.spec._expectations`, which
//! the checks carry, holds none of the report's types, and apart from
//! `ledare.spec._reading`, which the runner doesn't carry. A report crosses
//! as `ledare.SpecReport`'s bytes, both ways, and its text as a str, and a
//! label's problem as its test, its label and why. An error is a
//! `ValueError` with the crate's words, as reports.py raised it.

#[pyo3::pymodule]
mod _reports {
    use buffa::Message;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use reports::{summaries, text_format};
    use spec_report_rust_proto::ledare::SpecReport;

    fn decoded(bytes: &[u8]) -> PyResult<SpecReport> {
        reports::decoded(bytes)
            .map_err(|e| PyValueError::new_err(format!("a report doesn't decode: {e}")))
    }

    fn refused(error: reports::Error) -> PyErr {
        PyValueError::new_err(error.to_string())
    }

    /// `report`, `ledare.SpecReport`'s bytes, with a summary of each of its
    /// expectations from its measurements, sorted by test and label, but of
    /// a label that they record in more than one unit, or as quantities and
    /// numbers, which it records as its test's error instead, once; its
    /// bytes.
    #[pyfunction]
    fn summarize<'py>(py: Python<'py>, report: &[u8]) -> PyResult<Bound<'py, PyBytes>> {
        let mut report = decoded(report)?;
        summaries::summarize(&mut report).map_err(refused)?;
        Ok(PyBytes::new(py, &report.encode_to_vec()))
    }

    /// Each expectation of `report`, `ledare.SpecReport`'s bytes, whose
    /// measurements are in more than one unit, or are quantities and
    /// numbers, in the order in which they first name it: its test, its
    /// label, and why that fails it.
    #[pyfunction]
    fn unit_problems(report: &[u8]) -> PyResult<Vec<(String, String, String)>> {
        let report = decoded(report)?;
        Ok(summaries::unit_problems(&report.measurements)
            .into_iter()
            .map(|((test, label), why)| (test.to_owned(), label.to_owned(), why))
            .collect())
    }

    /// `report`, `ledare.SpecReport`'s bytes, in protobuf's text format, as
    /// Python's protobuf writes it (`text_format.MessageToString`).
    #[pyfunction]
    fn text(report: &[u8]) -> PyResult<String> {
        text_format::report(report)
            .map_err(|e| PyValueError::new_err(format!("a report doesn't decode: {e}")))
    }
}
