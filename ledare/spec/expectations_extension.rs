//! `ledare.spec._expectations`: the expectation core, of the crate
//! `expectations` (proposals/measurements.md, step 3), an extension of its
//! own, which spec.py imports, so that specs import neither the layout's
//! `_core` nor the quantities' extension through it, nor carry the report's
//! types, which `ledare.spec._reports` reads. A quantity crosses as
//! `ledare.Quantity`'s bytes, a statistic of Monte Carlo samples as
//! `ledare.Statistic`'s (expectations.proto), and the measurement that an
//! expectation records as `ledare.Measurement`'s; several values (`every`,
//! `each`) stay the crate's values, which spec.py holds. An error is a
//! `ValueError` or a `TypeError` with the crate's words, as spec.py raised
//! it, or of a quantity the caller's `QuantityError`, which an expectation
//! takes when it is made.

#[pyo3::pymodule]
mod _expectations {
    use buffa::{EnumValue, Message};
    use expectations::recording::{self, Refusal};
    use expectations::values::Given;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyType};

    fn decoded<M: Message>(bytes: &[u8], what: &str) -> PyResult<M> {
        M::decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("{what} doesn't decode: {e}")))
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

    /// An expectation waiting for its limit, which `expectation` makes
    /// (`recording::Expectation`): it raises `error`, the caller's
    /// `QuantityError`, for a quantity that doesn't convert as its limit
    /// is made.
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

    // Several values in one statement (`several`), and what an expectation
    // holds: a value crosses as `("condition", bool)`, a condition, numpy's
    // bools among them, as `("refused", words)`, what spec.py refused,
    // naming its Python type, or as a value that a limit holds
    // (`Crossing`); several values (`every`, `each`) as the crate's values,
    // which spec.py holds; a limit of `each`'s values as `("same", bound)`
    // or `("own", [(name, bound), ...])`, a bound as `("quantity", bytes)`
    // or `("refused", words)`; and every key's limit made as a list of
    // `Made`, which spec.py records in their order.

    use expectations::several::{self, Checked, Fault, Offered, PerKey, Stated};
    use pyo3::exceptions::{PyRuntimeError, PyTypeError};
    use pyo3::intern;

    /// Python's error for a statement that can't be stated: a TypeError
    /// for what is of a type that it doesn't take, a refusal as `raised`
    /// raises it, of a quantity as `error`, the caller's `QuantityError`,
    /// and Python's own as it was raised.
    fn faulted(error: &Bound<'_, PyType>, fault: Fault) -> PyErr {
        match fault {
            Fault::Refused(refusal) => raised(error, refusal),
            fault => unstated(fault),
        }
    }

    /// Python's error for several values that can't be stated, or a
    /// functional check, which read no quantity: a TypeError, or a
    /// ValueError.
    fn unstated(fault: Fault) -> PyErr {
        match fault {
            Fault::Type(words) => PyTypeError::new_err(words),
            Fault::Refused(refusal) => PyValueError::new_err(refusal.to_string()),
            Fault::Raised(error) => match error.downcast::<PyErr>() {
                Ok(error) => *error,
                Err(_) => PyRuntimeError::new_err("an error of no Python's"),
            },
        }
    }

    /// A value as spec.py gives it: `("condition", bool)`, `("refused",
    /// words)`, or a value that a limit holds (`Crossing`).
    struct OfferedCrossing(Offered);

    impl<'py> FromPyObject<'_, 'py> for OfferedCrossing {
        type Error = PyErr;

        fn extract(value: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
            let (kind, payload): (String, Bound<'py, PyAny>) = value.extract()?;
            Ok(OfferedCrossing(match kind.as_str() {
                "condition" => Offered::Condition(payload.extract()?),
                "refused" => Offered::Refused(payload.extract()?),
                _ => Offered::Given(Crossing::extract(value)?.0),
            }))
        }
    }

    /// What an expectation holds, or a key's value of `each`: an `Every`,
    /// or one value (`OfferedCrossing`).
    struct StatedCrossing(Stated);

    impl<'py> FromPyObject<'_, 'py> for StatedCrossing {
        type Error = PyErr;

        fn extract(value: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
            if let Ok(every) = value.cast::<Every>() {
                return Ok(StatedCrossing(Stated::Every(every.get().0.clone())));
            }
            Ok(StatedCrossing(Stated::One(
                OfferedCrossing::extract(value)?.0,
            )))
        }
    }

    /// What `expect_true` checks: an `Every`, an `Each`, or a condition.
    struct CheckedCrossing(Checked);

    impl<'py> FromPyObject<'_, 'py> for CheckedCrossing {
        type Error = PyErr;

        fn extract(value: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
            if let Ok(every) = value.cast::<Every>() {
                return Ok(CheckedCrossing(Checked::Every(every.get().0.clone())));
            }
            if value.cast::<Each>().is_ok() {
                return Ok(CheckedCrossing(Checked::Each));
            }
            Ok(CheckedCrossing(Checked::One(value.extract()?)))
        }
    }

    /// A limit of `each`'s values as spec.py gives it, `("same", bound)`
    /// or `("own", [(name, bound), ...])`, each bound read by `bound`.
    fn by_key<'py, T>(
        limit: &Bound<'py, PyAny>,
        bound: impl Fn(&Bound<'py, PyAny>) -> PyResult<T>,
    ) -> PyResult<PerKey<T>> {
        let (kind, payload): (String, Bound<'py, PyAny>) = limit.extract()?;
        match kind.as_str() {
            "same" => Ok(PerKey::Same(bound(&payload)?)),
            "own" => {
                let own: Vec<(String, Bound<'py, PyAny>)> = payload.extract()?;
                let own = own
                    .into_iter()
                    .map(|(name, one)| Ok((name, bound(&one)?)))
                    .collect::<PyResult<_>>()?;
                Ok(PerKey::Own(own))
            }
            _ => Err(PyValueError::new_err(format!(
                "a limit by key is \"same\" or \"own\", not {kind:?}"
            ))),
        }
    }

    /// A bound as spec.py gives it: `("quantity", bytes)`,
    /// `ledare.Quantity`'s, or `("refused", words)`.
    fn bound(value: &Bound<'_, PyAny>) -> PyResult<several::Bound> {
        let (kind, payload): (String, Bound<'_, PyAny>) = value.extract()?;
        match kind.as_str() {
            "quantity" => Ok(several::Bound::Quantity(decoded(
                payload.cast::<PyBytes>()?.as_bytes(),
                "a limit",
            )?)),
            "refused" => Ok(several::Bound::Refused(payload.extract()?)),
            _ => Err(PyValueError::new_err(format!(
                "a bound is a \"quantity\" or \"refused\", not {kind:?}"
            ))),
        }
    }

    /// A fraction as spec.py gives it, any Python value, read as a float
    /// as PyO3 reads `within_relative`'s argument where its key's limit is
    /// made: Python's error of one that isn't a number, "must be real
    /// number, not str", is raised as it is, with PyO3's note of the
    /// argument, which a traceback prints.
    fn fraction(fraction: &Bound<'_, PyAny>) -> Result<f64, Fault> {
        fraction.extract::<f64>().map_err(|error| {
            let py = fraction.py();
            let note = intern!(py, "while processing 'fraction'");
            // As PyO3 notes it, which a failure to note leaves unnoted.
            let _ = error
                .value(py)
                .call_method1(intern!(py, "add_note"), (note,));
            Fault::Raised(Box::new(error))
        })
    }

    /// Several values, every one of which an expectation holds to its
    /// limit (`several::Every`), as `every` made them.
    #[pyclass(frozen)]
    struct Every(several::Every);

    /// Values that expectations hold to their limits one by one
    /// (`several::Each`), as `each` made them.
    #[pyclass(frozen)]
    struct Each(several::Each);

    /// Every one of `values`, each as `OfferedCrossing` reads it, by
    /// `names`, a mapping's keys, or with none by their positions counted
    /// from `start` (`several::Every`).
    #[pyfunction]
    fn every(
        names: Option<Vec<String>>,
        start: i64,
        values: Vec<OfferedCrossing>,
    ) -> PyResult<Every> {
        let values = values
            .into_iter()
            .map(|OfferedCrossing(value)| value)
            .collect();
        several::Every::new(names, start, values)
            .map(Every)
            .map_err(unstated)
    }

    /// Each of `values`, each as `StatedCrossing` reads it, by `names`, a
    /// mapping's keys, or with none by their positions counted from
    /// `start` (`several::Each`).
    #[pyfunction]
    fn each(names: Option<Vec<String>>, start: i64, values: Vec<StatedCrossing>) -> PyResult<Each> {
        let values = values
            .into_iter()
            .map(|StatedCrossing(value)| value)
            .collect();
        several::Each::new(names, start, values)
            .map(Each)
            .map_err(unstated)
    }

    /// An expectation labelled `label` of `value`, as `StatedCrossing`
    /// reads it, whose limit holds `holds`, a `ledare.Holds` number
    /// (`several::expectation`): it raises `error`, the caller's
    /// `QuantityError`, for a quantity that isn't whole or doesn't convert,
    /// here and as its limit is made.
    #[pyfunction]
    fn expectation(
        label: &str,
        value: StatedCrossing,
        holds: i32,
        error: &Bound<'_, PyType>,
    ) -> PyResult<Expectation> {
        let expectation = several::expectation(label, value.0, EnumValue::from(holds))
            .map_err(|fault| faulted(error, fault))?;
        Ok(Expectation {
            expectation,
            error: error.clone().unbind(),
        })
    }

    /// The expectations of `each`'s values, each labelled by its key in
    /// `label`'s `{}`, whose limits hold `holds`, a `ledare.Holds` number
    /// (`several::Expectations`): it raises `error`, the caller's
    /// `QuantityError`, for a quantity that isn't whole or doesn't convert,
    /// here and as their limits are made. A limit is by key, as `by_key`
    /// reads it, and each method gives every key's limit made.
    #[pyclass(frozen)]
    struct Expectations {
        expectations: several::Expectations,
        error: Py<PyType>,
    }

    impl Expectations {
        fn made(
            &self,
            py: Python<'_>,
            made: Result<Vec<recording::Made>, Fault>,
        ) -> PyResult<Vec<Made>> {
            made.map(|made| made.into_iter().map(Made).collect())
                .map_err(|fault| faulted(self.error.bind(py), fault))
        }
    }

    #[pymethods]
    impl Expectations {
        #[new]
        fn new(
            each: &Bound<'_, Each>,
            label: &str,
            holds: i32,
            error: &Bound<'_, PyType>,
        ) -> PyResult<Self> {
            let expectations =
                several::Expectations::new(&each.get().0, label, EnumValue::from(holds))
                    .map_err(|fault| faulted(error, fault))?;
            Ok(Expectations {
                expectations,
                error: error.clone().unbind(),
            })
        }

        /// At least `limit`, by key.
        fn at_least(&self, py: Python<'_>, limit: &Bound<'_, PyAny>) -> PyResult<Vec<Made>> {
            let limit = by_key(limit, bound)?;
            self.made(py, self.expectations.at_least(&limit))
        }

        /// At most `limit`, by key.
        fn at_most(&self, py: Python<'_>, limit: &Bound<'_, PyAny>) -> PyResult<Vec<Made>> {
            let limit = by_key(limit, bound)?;
            self.made(py, self.expectations.at_most(&limit))
        }

        /// From `low` to `high`, by key.
        fn between(
            &self,
            py: Python<'_>,
            low: &Bound<'_, PyAny>,
            high: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<Made>> {
            let (low, high) = (by_key(low, bound)?, by_key(high, bound)?);
            self.made(py, self.expectations.between(&low, &high))
        }

        /// Within `tolerance` of `target`, by key.
        fn within(
            &self,
            py: Python<'_>,
            target: &Bound<'_, PyAny>,
            tolerance: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<Made>> {
            let (target, tolerance) = (by_key(target, bound)?, by_key(tolerance, bound)?);
            self.made(py, self.expectations.within(&target, &tolerance))
        }

        /// Within `fraction` of `target`, by key, each fraction any value,
        /// which `fraction` reads where its key's limit is made.
        fn within_relative(
            &self,
            py: Python<'_>,
            target: &Bound<'_, PyAny>,
            fraction: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<Made>> {
            let target = by_key(target, bound)?;
            let fractions = by_key(fraction, |one| Ok(one.clone()))?;
            self.made(
                py,
                self.expectations
                    .within_relative(&target, &fractions, |one| self::fraction(one)),
            )
        }
    }

    /// A functional check labelled `label` of `checked`, as
    /// `CheckedCrossing` reads it (`several::functional`).
    #[pyfunction]
    fn functional(label: &str, checked: CheckedCrossing) -> PyResult<Made> {
        several::functional(label, checked.0)
            .map(Made)
            .map_err(unstated)
    }
}
