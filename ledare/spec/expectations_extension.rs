//! `ledare.spec._expectations`: the expectation core, of the crate
//! `expectations` (proposals/measurements.md, step 3), an extension of its
//! own, which spec.py and reports.py import, so that specs import neither
//! the layout's `_core` nor the quantities' extension through it. A limit
//! crosses as `ledare.Limit`'s bytes, both ways, and a measurement as
//! `ledare.Measurement`'s; a value as a float, a statistic of Monte Carlo
//! samples as its bounds, a pair of floats, and a value's place among
//! several as its index. An error is a `ValueError` with the crate's words,
//! as spec.py raised it.

#[pyo3::pymodule]
mod _expectations {
    use buffa::Message;
    use expectations::limits::{self, Figure};
    use expectations::order;
    use measurement_rust_proto::ledare::{Limit, Measurement};
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyTuple};

    fn encoded<'py>(py: Python<'py>, limit: &Limit) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &limit.encode_to_vec())
    }

    fn made<'py>(
        py: Python<'py>,
        limit: Result<Limit, expectations::Error>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        limit
            .map(|limit| encoded(py, &limit))
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }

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

    /// A value, a float, or a statistic's bounds, `(lower, upper)`.
    struct Checked(Figure);

    impl<'py> FromPyObject<'_, 'py> for Checked {
        type Error = PyErr;

        fn extract(value: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
            if value.is_instance_of::<PyTuple>() {
                let (lower, upper): (f64, f64) = value.extract()?;
                return Ok(Checked(Figure::Bounds { lower, upper }));
            }
            Ok(Checked(Figure::Value(value.extract()?)))
        }
    }

    /// A limit that `bound` bounds from below, `ledare.Limit`'s bytes.
    #[pyfunction]
    fn at_least(py: Python<'_>, bound: f64) -> Bound<'_, PyBytes> {
        encoded(py, &limits::at_least(bound))
    }

    /// A limit that `bound` bounds from above, `ledare.Limit`'s bytes.
    #[pyfunction]
    fn at_most(py: Python<'_>, bound: f64) -> Bound<'_, PyBytes> {
        encoded(py, &limits::at_most(bound))
    }

    /// The range from `low` to `high`, `ledare.Limit`'s bytes; raises for
    /// an empty one.
    #[pyfunction]
    fn between(py: Python<'_>, low: f64, high: f64) -> PyResult<Bound<'_, PyBytes>> {
        made(py, limits::between(low, high))
    }

    /// The range within `tolerance` of `target`; raises for an empty one.
    #[pyfunction]
    fn within(py: Python<'_>, target: f64, tolerance: f64) -> PyResult<Bound<'_, PyBytes>> {
        made(py, limits::within(target, tolerance))
    }

    /// The range within `fraction` of `target`; raises for an empty one.
    #[pyfunction]
    fn within_relative(py: Python<'_>, target: f64, fraction: f64) -> PyResult<Bound<'_, PyBytes>> {
        made(py, limits::within_relative(target, fraction))
    }

    /// Of `figures`, every one of which `limit`, `ledare.Limit`'s bytes,
    /// holds, each a value or a statistic's bounds, `(lower, upper)`, the
    /// one nearest failing: its index, the figure that the limit checks of
    /// it, its margin and relative margin, and whether it passed. Raises
    /// for no figures.
    #[pyfunction]
    fn measure(limit: &[u8], figures: Vec<Checked>) -> PyResult<(usize, f64, f64, f64, bool)> {
        let limit: Limit = decoded(limit, "a limit")?;
        let figures: Vec<Figure> = figures.into_iter().map(|Checked(f)| f).collect();
        let found = limits::measure(&figures, &limit)
            .ok_or_else(|| PyValueError::new_err("no figures to measure"))?;
        let margins = found.margins;
        Ok((
            found.index,
            found.value,
            margins.margin,
            margins.relative,
            margins.passed(),
        ))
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
}
