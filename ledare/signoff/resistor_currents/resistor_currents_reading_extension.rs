//! `ledare.signoff.resistor_currents._resistor_currents_reading`: the crate
//! `resistor_currents_reading`'s verdict and summary, of the check and of
//! its guideline, which resistor_currents_reading.py gives until the tests'
//! program is Rust (proposals/layout_in_rust.md, step 16i-15, where this
//! binding goes). A judge's binding, which no action's program loads. The
//! report is given as its bytes; the verdict comes back with its marks,
//! which the Python sets on its own message, as the Python's verdict marked
//! it.

#[pyo3::pymodule]
mod _resistor_currents_reading {
    use pool_reading::Listed;
    use pyo3::exceptions::{PyKeyError, PyValueError};
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use resistor_currents_report_rust_proto::ledare::ResistorCurrentsReport;

    fn report(bytes: &[u8]) -> PyResult<ResistorCurrentsReport> {
        buffa::DecodeOptions::new()
            .with_element_memory_limit(usize::MAX)
            .decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("the report doesn't decode: {e}")))
    }

    fn text<'py>(py: Python<'py>, bytes: &[u8]) -> PyResult<Bound<'py, PyAny>> {
        PyBytes::new(py, bytes).call_method1("decode", ("utf-8", "surrogatepass"))
    }

    /// The KeyError of a check that isn't one of the two, as `NAMES[check]`
    /// raised it, of the str itself.
    fn key_error(py: Python<'_>, check: &[u8]) -> PyErr {
        match text(py, check) {
            Ok(name) => PyKeyError::new_err(name.unbind()),
            Err(error) => error,
        }
    }

    /// The target's entries, each `(name, why, at_most)`, its strs' code
    /// points.
    type Entries = Vec<(Vec<u8>, Vec<u8>, Option<f64>)>;

    /// The verdict's problems, why the report is unchecked where the
    /// opt-out marks it, and each listed resistor's entry and its
    /// `at_most`, by its finding.
    type Judged<'py> = (
        Vec<Bound<'py, PyAny>>,
        Option<Bound<'py, PyAny>>,
        Vec<(usize, Bound<'py, PyAny>, f64)>,
    );

    /// `resistor_currents_reading.judge`, of the report's bytes and the
    /// code points of the strs, `encode("utf-8", "surrogatepass")`: the
    /// target, the opt-out's reason, each entry's name and why, and the
    /// check.
    #[pyfunction]
    fn judge<'py>(
        py: Python<'py>,
        bytes: &[u8],
        target: Vec<u8>,
        no_check: Vec<u8>,
        entries: Entries,
        check: Vec<u8>,
    ) -> PyResult<Judged<'py>> {
        let found = report(bytes)?;
        let known: Vec<(Vec<u8>, Listed)> = entries
            .into_iter()
            .map(|(name, why, at_most)| (name, Listed { why, at_most }))
            .collect();
        let (verdict, marks) =
            resistor_currents_reading::judge(&found, &target, &no_check, &known, &check)
                .map_err(|_| key_error(py, &check))?;
        let verdict = verdict
            .iter()
            .map(|w| text(py, w))
            .collect::<PyResult<_>>()?;
        let unchecked = marks.unchecked.map(|w| text(py, &w)).transpose()?;
        let known = marks
            .known
            .iter()
            .map(|(at, why, at_most)| Ok((*at, text(py, why)?, *at_most)))
            .collect::<PyResult<_>>()?;
        Ok((verdict, unchecked, known))
    }

    /// `resistor_currents_reading.summary`, of the report's bytes and the
    /// check's code points.
    #[pyfunction]
    fn summary(py: Python<'_>, bytes: &[u8], check: Vec<u8>) -> PyResult<String> {
        resistor_currents_reading::summary(&report(bytes)?, &check)
            .map_err(|_| key_error(py, &check))
    }
}
