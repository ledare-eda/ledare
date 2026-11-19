//! `ledare.spec._expectations`: the expectation core, of the crate
//! `expectations` (proposals/measurements.md, step 3), an extension of its
//! own, which spec.py and reports.py import, so that specs import neither
//! the layout's `_core` nor the quantities' extension through it. A
//! measurement crosses as `ledare.Measurement`'s bytes, a quantity as
//! `ledare.Quantity`'s, a statistic of Monte Carlo samples as
//! `ledare.Statistic`'s (expectations.proto), and a measurement's place
//! among several as its index. An error is a `ValueError` with the crate's
//! words, as spec.py raised it, or of a quantity the caller's
//! `QuantityError`, which an expectation takes when it is made.

#[pyo3::pymodule]
mod _expectations {
    use buffa::{EnumValue, Message};
    use expectations::order;
    use expectations::recording::{self, Refusal};
    use expectations::values::Given;
    use measurement_rust_proto::ledare::Measurement;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyType};

    fn decoded<M: Message>(bytes: &[u8], what: &str) -> PyResult<M> {
        M::decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("{what} doesn't decode: {e}")))
    }

    fn decoded_all(encoded: Vec<Bound<'_, PyBytes>>) -> PyResult<Vec<Measurement>> {
        encoded
            .iter()
            .map(|bytes| decoded(bytes.as_bytes(), "a measurement"))
            .collect()
    }

    /// Whether `measurements`, `ledare.Measurement`'s bytes, of one label,
    /// are ranked by margin, as any records no relative margin.
    #[pyfunction]
    fn by_margin(measurements: Vec<Bound<'_, PyBytes>>) -> PyResult<bool> {
        Ok(order::by_margin(&decoded_all(measurements)?))
    }

    /// The index of the worst of `measurements`, `ledare.Measurement`'s
    /// bytes, of one label; raises for none, as Python's `min` does.
    #[pyfunction]
    fn worst(measurements: Vec<Bound<'_, PyBytes>>) -> PyResult<usize> {
        order::worst(&decoded_all(measurements)?)
            .ok_or_else(|| PyValueError::new_err("min() iterable argument is empty"))
    }

    /// The index of the worst of `measurements`, ranked by margin where
    /// `by_margin`, else by relative margin; raises for none.
    #[pyfunction]
    fn least(measurements: Vec<Bound<'_, PyBytes>>, by_margin: bool) -> PyResult<usize> {
        order::least(&decoded_all(measurements)?, by_margin)
            .ok_or_else(|| PyValueError::new_err("min() iterable argument is empty"))
    }

    // Recording a measurement (`recording`): an expectation's values cross
    // as `("quantity", bytes)` or `("statistic", bytes)`, its limit's
    // bounds as quantities, and the measurement that it records as
    // `ledare.Measurement`'s bytes, but its test and condition, which
    // spec.py's recording gives.

    /// A value as spec.py gives it: `("quantity", bytes)`, a
    /// `ledare.Quantity`'s, or `("statistic", bytes)`, a
    /// `ledare.Statistic`'s.
    struct Crossing(Given);

    impl<'py> FromPyObject<'_, 'py> for Crossing {
        type Error = PyErr;

        fn extract(value: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
            let (kind, bytes): (String, Bound<'py, PyBytes>) = value.extract()?;
            let bytes = bytes.as_bytes();
            match kind.as_str() {
                "quantity" => Ok(Crossing(Given::Quantity(decoded(bytes, "a quantity")?))),
                "statistic" => Ok(Crossing(Given::Statistic(decoded(bytes, "a statistic")?))),
                _ => Err(PyValueError::new_err(format!(
                    "a value is a \"quantity\" or a \"statistic\", not {kind:?}"
                ))),
            }
        }
    }

    /// Python's error for an expectation that can't be stated: `error`,
    /// the caller's `QuantityError`, of a quantity, else a `ValueError`.
    fn raised(error: &Bound<'_, PyType>, refusal: Refusal) -> PyErr {
        match refusal {
            Refusal::Quantity(words) => PyErr::from_type(error.clone(), words),
            Refusal::Value(failure) => PyValueError::new_err(failure.to_string()),
        }
    }

    /// An expectation labelled `label` of `values`, each `(key, value)`, of
    /// several where `every`, else of one, named by nothing, `""`, whose
    /// limit holds `holds`, a `ledare.Holds` number
    /// (`recording::Expectation`): it raises `error`, the caller's
    /// `QuantityError`, for a quantity that isn't whole or doesn't convert,
    /// here and as its limit is made.
    #[pyclass(frozen)]
    struct Expectation {
        expectation: recording::Expectation,
        error: Py<PyType>,
    }

    impl Expectation {
        fn made(&self, py: Python<'_>, made: Result<recording::Made, Refusal>) -> PyResult<Made> {
            made.map(Made)
                .map_err(|refusal| raised(self.error.bind(py), refusal))
        }
    }

    #[pymethods]
    impl Expectation {
        #[new]
        fn new(
            label: &str,
            every: bool,
            values: Vec<(String, Crossing)>,
            holds: i32,
            error: &Bound<'_, PyType>,
        ) -> PyResult<Self> {
            let values = values
                .into_iter()
                .map(|(key, Crossing(given))| (key, given))
                .collect();
            let expectation =
                recording::Expectation::new(label, every, values, EnumValue::from(holds))
                    .map_err(|refusal| raised(error, refusal))?;
            Ok(Expectation {
                expectation,
                error: error.clone().unbind(),
            })
        }

        /// At least `limit`, `ledare.Quantity`'s bytes.
        fn at_least(&self, py: Python<'_>, limit: &[u8]) -> PyResult<Made> {
            let limit = decoded(limit, "a limit")?;
            self.made(py, self.expectation.at_least(&limit))
        }

        /// At most `limit`, `ledare.Quantity`'s bytes.
        fn at_most(&self, py: Python<'_>, limit: &[u8]) -> PyResult<Made> {
            let limit = decoded(limit, "a limit")?;
            self.made(py, self.expectation.at_most(&limit))
        }

        /// From `low` to `high`, `ledare.Quantity`'s bytes.
        fn between(&self, py: Python<'_>, low: &[u8], high: &[u8]) -> PyResult<Made> {
            let (low, high) = (decoded(low, "a limit")?, decoded(high, "a limit")?);
            self.made(py, self.expectation.between(&low, &high))
        }

        /// Within `tolerance` of `target`, `ledare.Quantity`'s bytes.
        fn within(&self, py: Python<'_>, target: &[u8], tolerance: &[u8]) -> PyResult<Made> {
            let (target, tolerance) = (decoded(target, "a limit")?, decoded(tolerance, "a limit")?);
            self.made(py, self.expectation.within(&target, &tolerance))
        }

        /// Within `fraction` of `target`, `ledare.Quantity`'s bytes.
        fn within_relative(&self, py: Python<'_>, target: &[u8], fraction: f64) -> PyResult<Made> {
            let target = decoded(target, "a limit")?;
            self.made(py, self.expectation.within_relative(&target, fraction))
        }
    }

    /// An expectation with its limit, its values in the limit's unit,
    /// waiting to be recorded (`recording::Made`).
    #[pyclass(frozen)]
    struct Made(recording::Made);

    #[pymethods]
    impl Made {
        /// The measurement that it records, `ledare.Measurement`'s bytes,
        /// all but its test and condition; raises a ValueError where it
        /// can't be recorded.
        fn record<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyBytes>> {
            let measurement = self
                .0
                .record()
                .map_err(|failure| PyValueError::new_err(failure.to_string()))?;
            Ok(PyBytes::new(py, &measurement.encode_to_vec()))
        }
    }

    /// A functional check labelled `label` of `values`, each `(key, 1.0)`
    /// for true or `(key, 0.0)` for false, of several where `every`, else
    /// of one, named by nothing, `""`.
    #[pyfunction]
    fn functional(label: &str, every: bool, values: Vec<(String, f64)>) -> Made {
        Made(recording::Made::functional(label, every, values))
    }
}
