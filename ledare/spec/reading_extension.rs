// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.spec._reading`: the expectation core's part of reading spec
//! checks' reports, of the crate `reading` (proposals/done/measurements.md, step
//! 3), an extension of its own, which reading.py imports, so that the
//! runner, which carries `ledare.spec._reports`, carries nothing of how
//! reports are read. A report crosses as `ledare.SpecReport`'s bytes, both
//! ways, a measurement, a limit, a condition and a mismatch as their
//! messages' bytes, what a target lists as pairs and strs, and the words as
//! strs; the summary is printed line by line through the caller's `print`.
//! An error is a `ValueError` with the crate's words, as reading.py raised
//! it, of a quantity the caller's `QuantityError`, and of an empty list's
//! last item Python's `IndexError`.

#[pyo3::pymodule]
mod _reading {
    use std::collections::{HashMap, HashSet};

    use buffa::Message;
    use measurement_rust_proto::ledare::{Condition, Limit, Measurement};
    use pyo3::exceptions::{PyIndexError, PyKeyError, PyValueError};
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyType};
    use reading::merges;
    use reading::words::{self, Fault, Listed};
    use spec_report_rust_proto::ledare::{ChosenMismatch, SpecReport};

    /// The reports of each check of `reports`, `ledare.SpecReport`'s bytes,
    /// its shards' combined, each a report's bytes; raises where a check's
    /// shards have different LVS reports, or where their summaries can't
    /// give a label's worst of all.
    #[pyfunction]
    fn merge<'py>(
        py: Python<'py>,
        reports: Vec<Bound<'py, PyBytes>>,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let reports = reports
            .iter()
            .map(|bytes| report(bytes.as_bytes()))
            .collect::<PyResult<Vec<_>>>()?;
        let merged = merges::merge(&reports).map_err(|e| PyValueError::new_err(e.to_string()))?;
        Ok(merged
            .iter()
            .map(|report| PyBytes::new(py, &report.encode_to_vec()))
            .collect())
    }

    fn report(bytes: &[u8]) -> PyResult<SpecReport> {
        reports::decoded(bytes)
            .map_err(|e| PyValueError::new_err(format!("a report doesn't decode: {e}")))
    }

    /// A message of `what` from its bytes, which Python serialized in this
    /// process (`build_decode`): a `Measurement` of `worst(...)` holds a member
    /// for each value.
    fn decoded<M: Message + Default>(bytes: &[u8], what: &str) -> PyResult<M> {
        build_decode::decode(bytes)
            .map_err(|e| PyValueError::new_err(format!("{what} doesn't decode: {e}")))
    }

    /// The Python error of `fault`: `error`, the caller's `QuantityError`,
    /// of a quantity, else as `listed` raises it.
    fn raised(error: &Bound<'_, PyType>, fault: Fault) -> PyErr {
        match fault {
            Fault::Quantity(refusal) => match error.call1((refusal.to_string(),)) {
                Ok(made) => PyErr::from_value(made),
                Err(failed) => failed,
            },
            fault => listed(fault),
        }
    }

    /// The Python error of `fault` of words that read no quantity: an
    /// `IndexError` of an empty list's last item, and a `KeyError` of a
    /// kind that isn't one.
    fn listed(fault: Fault) -> PyErr {
        match fault {
            Fault::Index => PyIndexError::new_err("list index out of range"),
            Fault::Key(key) => PyKeyError::new_err(key),
            Fault::Quantity(refusal) => PyValueError::new_err(refusal.to_string()),
        }
    }

    /// A target's entries, by test and label, why each.
    type Entries = Vec<((String, String), String)>;

    /// `measurement`'s value with its unit, and of a statistic and of
    /// several values what it is.
    #[pyfunction]
    fn describe_value(measurement: &[u8]) -> PyResult<String> {
        let measurement: Measurement = decoded(measurement, "a measurement")?;
        Ok(words::describe_value(&measurement))
    }

    /// `measurement`'s margin, raising `error` of a unit that the registry
    /// doesn't read.
    #[pyfunction]
    fn describe_margin(measurement: &[u8], error: &Bound<'_, PyType>) -> PyResult<String> {
        let measurement: Measurement = decoded(measurement, "a measurement")?;
        words::describe_margin(&measurement).map_err(|fault| raised(error, fault))
    }

    /// `limit`'s bounds.
    #[pyfunction]
    fn describe_limit(limit: &[u8]) -> PyResult<String> {
        let limit: Limit = decoded(limit, "a limit")?;
        Ok(words::describe_limit(&limit))
    }

    /// `condition` as a report records it, raising `error` where its
    /// temperature or its supply lacks its value or its unit, or doesn't
    /// convert.
    #[pyfunction]
    fn describe_condition(condition: &[u8], error: &Bound<'_, PyType>) -> PyResult<String> {
        let condition: Condition = decoded(condition, "a condition")?;
        words::describe_condition(&condition).map_err(|fault| raised(error, fault))
    }

    /// The cap on `report`'s supplies, or None where it lowers no test's;
    /// an `IndexError` where a capped test states no scale.
    #[pyfunction]
    fn describe_supply_cap(report: &[u8]) -> PyResult<Option<String>> {
        words::describe_supply_cap(&self::report(report)?).map_err(listed)
    }

    /// The cap on the supplies of each PDK of `reports`, its reports'
    /// capped tests and measurements merged, a sentence a PDK whose cap
    /// lowers a test's supply or a measurement's own.
    #[pyfunction]
    fn describe_supply_caps(reports: Vec<Vec<u8>>) -> PyResult<Vec<String>> {
        let reports = reports
            .iter()
            .map(|found| self::report(found))
            .collect::<PyResult<Vec<_>>>()?;
        words::describe_supply_caps(&reports).map_err(listed)
    }

    /// The words of how far a result that rests on `chosen` may be trusted.
    #[pyfunction]
    fn resting(chosen: &[u8]) -> PyResult<String> {
        let chosen: ChosenMismatch = decoded(chosen, "a mismatch")?;
        Ok(words::resting(&chosen))
    }

    /// Each mismatch of Ledare's choosing that `report` rests on, a
    /// sentence each, with whose call it is, of those of `swept` a sweep's
    /// file's, with why, by `reasons`.
    #[pyfunction]
    fn describe_chosen(
        report: &[u8],
        reasons: HashMap<String, String>,
        swept: HashSet<String>,
    ) -> PyResult<Vec<String>> {
        Ok(words::describe_chosen(
            &self::report(report)?,
            &reasons,
            &swept,
        ))
    }

    /// Each of Ledare's estimates of a finger's stress that `report`'s
    /// extracted fingers take, a sentence each.
    #[pyfunction]
    fn describe_stressed(
        report: &[u8],
        reasons: HashMap<String, String>,
        swept: HashSet<String>,
        counted: bool,
    ) -> PyResult<Vec<String>> {
        Ok(words::describe_stressed(
            &self::report(report)?,
            &reasons,
            &swept,
            counted,
        ))
    }

    /// What a target's spec checks may leave out, each kind and the tables'
    /// words of its tests.
    #[pyfunction]
    fn unsimulated_kinds() -> Vec<(&'static str, &'static str)> {
        words::UNSIMULATED.to_vec()
    }

    /// What the spec checks leave out, `left_out`, by kind, why each, a
    /// sentence a reason; raises `KeyError` of a kind that isn't one.
    #[pyfunction]
    fn describe_unsimulated(left_out: Vec<(String, String)>) -> PyResult<Vec<String>> {
        words::describe_unsimulated(&left_out).map_err(listed)
    }

    /// The blocks below `report`'s whose extractions its simulations have,
    /// a sentence, or None.
    #[pyfunction]
    fn describe_extractions(report: &[u8]) -> PyResult<Option<String>> {
        Ok(words::describe_extractions(&self::report(report)?))
    }

    /// Each test that `report` leaves to the check after layout, a line
    /// each.
    #[pyfunction]
    fn describe_left_to_layout(report: &[u8]) -> PyResult<Vec<String>> {
        Ok(words::describe_left_to_layout(&self::report(report)?))
    }

    /// Each test of `report` whose post-layout check ran a stated subset
    /// of conditions or fewer Monte Carlo samples, a line each.
    #[pyfunction]
    fn describe_postlayout_subsets(report: &[u8]) -> PyResult<Vec<String>> {
        Ok(words::describe_postlayout_subsets(&self::report(report)?))
    }

    /// The spec test's last line of a check that the spec's `run_only`
    /// marks narrow, the whole `report`, whether the marked tests that ran
    /// and `selected` (every one where none) `passed`, or None where it
    /// marks none.
    #[pyfunction]
    fn run_only_verdict(
        report: &[u8],
        passed: bool,
        selected: Vec<String>,
    ) -> PyResult<Option<String>> {
        Ok(words::run_only_verdict(
            &self::report(report)?,
            passed,
            &selected,
        ))
    }

    /// What fails `report` of what its target takes of Ledare's estimates.
    #[pyfunction]
    fn estimate_problems(report: &[u8]) -> PyResult<Vec<String>> {
        Ok(words::estimate_problems(&self::report(report)?))
    }

    /// What fails in `report`, raising `error` of a condition that can't
    /// be written.
    #[pyfunction]
    fn failures(report: &[u8], error: &Bound<'_, PyType>) -> PyResult<Vec<String>> {
        words::failures(&self::report(report)?).map_err(|fault| raised(error, fault))
    }

    /// An expectation as `known_violation` lists it.
    #[pyfunction]
    fn item(test: &str, label: &str) -> String {
        words::item(test, label)
    }

    /// What fails `report` by the expectations whose shortfalls its target
    /// accepts, `listed`, of the methods `tests` where they are any.
    #[pyfunction]
    fn problems(
        report: &[u8],
        listed: Entries,
        tests: Vec<String>,
        error: &Bound<'_, PyType>,
    ) -> PyResult<Vec<String>> {
        let listed: Listed = listed.into_iter().collect();
        words::problems(&self::report(report)?, &listed, &tests)
            .map_err(|fault| raised(error, fault))
    }

    /// Prints the spec test's summary of `report` through `print`, a line
    /// a call, each as it is made, raising where a line can't be made after
    /// printing those before it.
    #[pyfunction]
    fn print_summary(
        report: &[u8],
        listed: Entries,
        reasons: HashMap<String, String>,
        error: &Bound<'_, PyType>,
        print: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        let listed: Listed = listed.into_iter().collect();
        let report = self::report(report)?;
        let mut printed = Ok(());
        let made = words::print_summary(&report, &listed, &reasons, &mut |line| {
            if printed.is_ok() {
                printed = print.call1((line,)).map(|_| ());
            }
        });
        printed?;
        made.map_err(|fault| raised(error, fault))
    }
}
