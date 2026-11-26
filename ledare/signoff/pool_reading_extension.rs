//! `ledare.signoff._pool_reading`: the crate `pool_reading`'s words of its
//! verdicts on a target's opt-out, which pool_reading.py gives until the
//! tests' program is Rust (proposals/layout_in_rust.md, step 16i-15, where
//! this binding goes). A judge's binding, which no action's program loads
//! (decisions/verification.md, "No action's program contains a test's
//! judging code"). pool_reading.py keeps the verdicts' order of what they
//! read of a report, which may be a message of its own; the binding writes
//! each problem's words. Every str is given as `str.encode("utf-8",
//! "surrogatepass")` writes it, so that none raises in crossing, and each
//! problem's words come back decoded so.

#[pyo3::pymodule]
mod _pool_reading {
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;

    /// The str of `bytes`, decoded as they were encoded.
    fn text<'py>(py: Python<'py>, bytes: &[u8]) -> PyResult<Bound<'py, PyAny>> {
        PyBytes::new(py, bytes).call_method1("decode", ("utf-8", "surrogatepass"))
    }

    /// `pool_reading.declared_problem`.
    #[pyfunction]
    fn declared_problem<'py>(
        py: Python<'py>,
        target: &[u8],
        check: &[u8],
        reads: &[u8],
        no_check: &[u8],
        hooks: Vec<Vec<u8>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        text(
            py,
            &pool_reading::declared_problem(target, check, reads, no_check, &hooks),
        )
    }

    /// `pool_reading.undeclared_problem`.
    #[pyfunction]
    fn undeclared_problem<'py>(
        py: Python<'py>,
        target: &[u8],
        check: &[u8],
        refused: Option<(Vec<u8>, Vec<u8>)>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let refused = refused.as_ref().map(|(a, b)| (a.as_slice(), b.as_slice()));
        text(
            py,
            &pool_reading::undeclared_problem(target, check, refused),
        )
    }

    /// `pool_reading.absent_problem`.
    #[pyfunction]
    fn absent_problem<'py>(
        py: Python<'py>,
        item: &[u8],
        check: &[u8],
        cell: &[u8],
        absent: &[u8],
        pdk: &[u8],
    ) -> PyResult<Bound<'py, PyAny>> {
        text(
            py,
            &pool_reading::absent_problem(item, check, cell, absent, pdk),
        )
    }

    /// The crate's `first_upper`, `text[:1].upper() + text[1:]`, for
    /// pool_reading_test.py, which holds it to Python's.
    #[pyfunction]
    fn first_upper(text: &str) -> String {
        pool_reading::first_upper(text)
    }

    /// `pool_reading.unmeasured_problem`.
    #[pyfunction]
    fn unmeasured_problem<'py>(
        py: Python<'py>,
        item: &[u8],
        pdk: &[u8],
        unchecked: &[u8],
    ) -> PyResult<Bound<'py, PyAny>> {
        text(py, &pool_reading::unmeasured_problem(item, pdk, unchecked))
    }
}
