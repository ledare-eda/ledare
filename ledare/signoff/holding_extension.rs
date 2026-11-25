//! `ledare.signoff._holding`: the tolerance and the holding of the crate
//! `signoff_holding`, which holding.py gives, an extension of its own,
//! which the programs of the checks that read the pool and their judges
//! load, so that no judge loads a measuring crate
//! (proposals/layout_in_rust.md, step 14a; Decided 15). Its quantities are
//! the Python objects given, a float, a numpy array or its scalar, and their
//! arithmetic is Python's own (`PyNumber_Add`, `PyObject_RichCompare`, ...),
//! so that each result is of the type and has the bits that holding.py's
//! operators gave, and each error is the one that they raised, in their
//! order.

#[pyo3::pymodule]
mod _holding {
    use pyo3::basic::CompareOp;
    use pyo3::prelude::*;
    use pyo3::types::PyFloat;
    use signoff_holding::Quantity;

    /// A Python object as the rule's quantity.
    struct Object<'py>(Bound<'py, PyAny>);

    impl<'py> Quantity for Object<'py> {
        type Truth = Bound<'py, PyAny>;
        type Error = PyErr;

        fn float(&self, value: f64) -> PyResult<Self> {
            Ok(Object(PyFloat::new(self.0.py(), value).into_any()))
        }

        fn int(&self, n: usize) -> PyResult<Self> {
            Ok(Object(n.into_pyobject(self.0.py())?.into_any()))
        }

        fn magnitude(&self) -> PyResult<Self> {
            self.0.abs().map(Object)
        }

        fn plus(&self, other: &Self) -> PyResult<Self> {
            self.0.add(&other.0).map(Object)
        }

        fn times(&self, other: &Self) -> PyResult<Self> {
            self.0.mul(&other.0).map(Object)
        }

        fn divided_by(&self, other: &Self) -> PyResult<Self> {
            self.0.div(&other.0).map(Object)
        }

        fn exceeds(&self, other: &Self) -> PyResult<Bound<'py, PyAny>> {
            self.0.rich_compare(&other.0, CompareOp::Gt)
        }

        fn holds(truth: &Bound<'py, PyAny>) -> PyResult<bool> {
            truth.is_truthy()
        }
    }

    /// How far beyond its figure a quantity of `values` may be and still
    /// meet it, at `reltol` and in `unit`, whose `absolute` is read after
    /// the values' magnitudes, as holding.py read it.
    #[pyfunction]
    fn tolerance<'py>(
        reltol: Bound<'py, PyAny>,
        unit: Bound<'py, PyAny>,
        values: Vec<Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let values: Vec<Object<'py>> = values.into_iter().map(Object).collect();
        let absolute = || unit.getattr("absolute").map(Object);
        Ok(signoff_holding::tolerance(&Object(reltol), &values, absolute)?.0)
    }

    /// `value` held to `limit`, where `beyond` is the most that it is
    /// beyond its tolerance: the limit, their ratio, and whether it is
    /// over.
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn held<'py>(
        value: Bound<'py, PyAny>,
        limit: Bound<'py, PyAny>,
        beyond: Bound<'py, PyAny>,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>, Bound<'py, PyAny>)> {
        let held = signoff_holding::held(&Object(value), Object(limit), &Object(beyond))?;
        Ok((held.limit.0, held.ratio.0, held.over))
    }
}
