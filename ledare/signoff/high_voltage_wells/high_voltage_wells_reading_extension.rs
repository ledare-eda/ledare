//! `ledare.signoff.high_voltage_wells._high_voltage_wells_reading`: the
//! crate `high_voltage_wells_reading`'s verdict and summary, which
//! high_voltage_wells_reading.py gives until the tests' program is Rust
//! (proposals/layout_in_rust.md, step 16i-15, where this binding goes). A
//! judge's binding, which no action's program loads. The report is given as
//! its bytes; the verdict comes back with its marks, which the Python sets
//! on its own message, as the Python's verdict marked it.

#[pyo3::pymodule]
mod _high_voltage_wells_reading {
    use high_voltage_wells_report_rust_proto::ledare::HighVoltageWellsReport;
    use pool_reading::Listed;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;

    fn report(bytes: &[u8]) -> PyResult<HighVoltageWellsReport> {
        buffa::DecodeOptions::new()
            .with_element_memory_limit(usize::MAX)
            .decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("the report doesn't decode: {e}")))
    }

    /// The str of `bytes`, decoded as they were encoded.
    fn text<'py>(py: Python<'py>, bytes: &[u8]) -> PyResult<Bound<'py, PyAny>> {
        PyBytes::new(py, bytes).call_method1("decode", ("utf-8", "surrogatepass"))
    }

    /// The target's entries, each `(name, why, at_most)`, its strs' code
    /// points.
    type Entries = Vec<(Vec<u8>, Vec<u8>, Option<f64>)>;

    fn known(known: Entries) -> Vec<(Vec<u8>, Listed)> {
        known
            .into_iter()
            .map(|(name, why, at_most)| (name, Listed { why, at_most }))
            .collect()
    }

    /// The verdict's problems, why the report is unchecked where the
    /// opt-out marks it, and each listed net's entry, by its finding.
    type Judged<'py> = (
        Vec<Bound<'py, PyAny>>,
        Option<Bound<'py, PyAny>>,
        Vec<(usize, Bound<'py, PyAny>)>,
    );

    /// `high_voltage_wells_reading.judge`, of the report's bytes and the
    /// code points of the strs, `encode("utf-8", "surrogatepass")`: the
    /// target, the opt-out's reason and each entry's name and why.
    #[pyfunction]
    fn judge<'py>(
        py: Python<'py>,
        bytes: &[u8],
        target: Vec<u8>,
        no_check: Vec<u8>,
        entries: Entries,
    ) -> PyResult<Judged<'py>> {
        let found = report(bytes)?;
        let (verdict, marks) =
            high_voltage_wells_reading::judge(&found, &target, &no_check, &known(entries));
        let verdict = verdict
            .iter()
            .map(|w| text(py, w))
            .collect::<PyResult<_>>()?;
        let unchecked = marks.unchecked.map(|w| text(py, &w)).transpose()?;
        let known = marks
            .known
            .iter()
            .map(|(at, why)| Ok((*at, text(py, why)?)))
            .collect::<PyResult<_>>()?;
        Ok((verdict, unchecked, known))
    }

    /// `high_voltage_wells_reading.summary`, of the report's bytes: the
    /// summary, or its rule's voltage's QuantityError's words where it
    /// doesn't convert, which the Python raises.
    #[pyfunction]
    fn summary(bytes: &[u8]) -> PyResult<(Option<String>, Option<String>)> {
        Ok(match high_voltage_wells_reading::summary(&report(bytes)?) {
            Ok(text) => (Some(text), None),
            Err(words) => (None, Some(words)),
        })
    }
}
