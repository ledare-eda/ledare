//! `ledare.spec._reading`: the expectation core's part of reading spec
//! checks' reports, of the crate `reading` (proposals/measurements.md, step
//! 3), an extension of its own, which reading.py imports, so that the
//! runner, which carries `ledare.spec._reports`, carries nothing of how
//! reports are read. A report crosses as `ledare.SpecReport`'s bytes, both
//! ways. An error is a `ValueError` with the crate's words, as reading.py
//! raised it.

#[pyo3::pymodule]
mod _reading {
    use buffa::Message;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use reading::merges;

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
            .map(|bytes| {
                reports::decoded(bytes.as_bytes())
                    .map_err(|e| PyValueError::new_err(format!("a report doesn't decode: {e}")))
            })
            .collect::<PyResult<Vec<_>>>()?;
        let merged = merges::merge(&reports).map_err(|e| PyValueError::new_err(e.to_string()))?;
        Ok(merged
            .iter()
            .map(|report| PyBytes::new(py, &report.encode_to_vec()))
            .collect())
    }
}
