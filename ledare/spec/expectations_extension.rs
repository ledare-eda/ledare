// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.spec._expectations`: the expectation core's statistics of Monte
//! Carlo samples, of the crate `expectations` (proposals/done/measurements.md,
//! step 3), an extension of its own, which spec.py imports, so that a check
//! that computes them imports neither the layout's `_core` nor the
//! quantities' extension through it, nor carries the report's types, which
//! `ledare.spec._reports` reads. A sample crosses as `ledare.Quantity`'s
//! bytes, and a statistic's estimate as the crate's value, `Estimate`, which
//! spec.py makes of its `Estimate`'s fields for each operation; and the
//! gradients at which a spec's `gradients(...)` measures as floats. An error
//! is a `ValueError` or a `TypeError` with the crate's words, of an
//! estimate's arithmetic also a `ZeroDivisionError`, or of a quantity the
//! caller's `QuantityError`, which an estimate takes when it is made.

#[pyo3::pymodule]
mod _expectations {
    use buffa::Message;
    use pyo3::exceptions::{PyTypeError, PyValueError};
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyType};

    /// A message of `what` from its bytes, which Python serialized in this
    /// process (`build_decode`).
    fn decoded<M: Message>(bytes: &[u8], what: &str) -> PyResult<M> {
        build_decode::decode(bytes)
            .map_err(|e| PyValueError::new_err(format!("{what} doesn't decode: {e}")))
    }

    // Statistics of Monte Carlo samples and their arithmetic
    // (`statistics`, `estimates`): samples cross as `ledare.Quantity`'s
    // bytes, an estimate as the crate's value, which spec.py makes of an
    // `Estimate`'s fields for each operation and reads the result's fields
    // of, and a quantity that one is shifted, multiplied or divided by as
    // its bytes. An
    // error is a TypeError, a ValueError or a ZeroDivisionError in the
    // crate's words, or of a quantity the caller's `QuantityError`, which a
    // statistic is given, and an estimate when it is made, which passes it on
    // to those that it makes.

    use expectations::estimates;
    use expectations::quantiles as table;
    use expectations::statistics;
    use expectations_rust_proto::ledare::Statistic;
    use pyo3::exceptions::PyZeroDivisionError;
    use quantity::evaluator::Ratio;
    use quantity_rust_proto::ledare::Quantity;

    /// The one-sided confidence of every statistic's bounds.
    #[pymodule_export]
    const CONFIDENCE: f64 = table::CONFIDENCE;

    /// The most samples of which a statistic is bounded, of whose degrees
    /// the crate holds scipy's quantiles.
    #[pymodule_export]
    const MOST_SAMPLES: usize = table::MOST_SAMPLES;

    /// Python's error for arithmetic or a statistic refused: `error`, the
    /// caller's `QuantityError`, of a quantity.
    fn undefined(error: &Bound<'_, PyType>, refusal: estimates::Refusal) -> PyErr {
        match refusal {
            estimates::Refusal::Type(words) => PyTypeError::new_err(words),
            estimates::Refusal::Value(words) => PyValueError::new_err(words),
            estimates::Refusal::Quantity(words) => PyErr::from_type(error.clone(), words),
            refusal @ estimates::Refusal::ZeroDivision => {
                PyZeroDivisionError::new_err(refusal.to_string())
            }
        }
    }

    /// Samples as Python gives them, `ledare.Quantity`'s bytes each.
    fn quantities(samples: &[Bound<'_, PyBytes>]) -> PyResult<Vec<Quantity>> {
        samples
            .iter()
            .map(|sample| decoded(sample.as_bytes(), "a sample"))
            .collect()
    }

    /// A statistic of Monte Carlo samples (`estimates::Estimate`), which
    /// raises `error`, the caller's `QuantityError`, of a quantity, and
    /// gives it to the estimates that its arithmetic makes.
    #[pyclass(frozen)]
    struct Estimate {
        value: estimates::Estimate,
        error: Py<PyType>,
    }

    impl Estimate {
        fn of(
            error: &Bound<'_, PyType>,
            made: Result<estimates::Estimate, estimates::Refusal>,
        ) -> PyResult<Estimate> {
            made.map(|value| Estimate {
                value,
                error: error.clone().unbind(),
            })
            .map_err(|refusal| undefined(error, refusal))
        }

        fn made(
            &self,
            py: Python<'_>,
            made: Result<estimates::Estimate, estimates::Refusal>,
        ) -> PyResult<Estimate> {
            Estimate::of(self.error.bind(py), made)
        }
    }

    #[pymethods]
    impl Estimate {
        /// The estimate of these fields, `ledare.Statistic`'s, unchecked.
        // As many arguments as the statistic has fields, as `Estimate`
        // takes them.
        #[allow(clippy::too_many_arguments)]
        #[new]
        fn new(
            estimate: f64,
            lower: f64,
            upper: f64,
            samples: i32,
            confidence: f64,
            spread: bool,
            unit: String,
            difference: bool,
            error: &Bound<'_, PyType>,
        ) -> Self {
            let statistic = Statistic {
                estimate,
                lower,
                upper,
                samples,
                confidence,
                spread,
                unit,
                difference,
                ..Default::default()
            };
            Estimate {
                value: estimates::Estimate(statistic),
                error: error.clone().unbind(),
            }
        }

        #[getter]
        fn estimate(&self) -> f64 {
            self.value.0.estimate
        }

        #[getter]
        fn lower(&self) -> f64 {
            self.value.0.lower
        }

        #[getter]
        fn upper(&self) -> f64 {
            self.value.0.upper
        }

        #[getter]
        fn samples(&self) -> i32 {
            self.value.0.samples
        }

        #[getter]
        fn confidence(&self) -> f64 {
            self.value.0.confidence
        }

        #[getter]
        fn spread(&self) -> bool {
            self.value.0.spread
        }

        #[getter]
        fn unit(&self) -> &str {
            &self.value.0.unit
        }

        #[getter]
        fn difference(&self) -> bool {
            self.value.0.difference
        }

        /// Whether it is a geometric statistic, which spec.py's `Estimate`
        /// makes none of: only `geometric_mean` and `geometric_sigma` here
        /// give one, which statistics_scipy_test holds to numpy's and
        /// scipy's.
        #[getter]
        fn geometric(&self) -> bool {
            self.value.0.geometric
        }

        /// To the power `power` (`raised`).
        fn raised(&self, py: Python<'_>, power: f64) -> PyResult<Estimate> {
            self.made(py, self.value.raised(power))
        }

        /// Scaled by `factor`.
        fn scaled(&self, py: Python<'_>, factor: f64) -> PyResult<Estimate> {
            self.made(py, self.value.scaled(factor))
        }

        /// Divided by `divisor`, a number.
        fn over(&self, py: Python<'_>, divisor: f64) -> PyResult<Estimate> {
            self.made(py, self.value.over(divisor))
        }

        /// Negated.
        fn negated(&self, py: Python<'_>) -> PyResult<Estimate> {
            self.made(py, self.value.negated())
        }

        /// Times `factor`, `ledare.Quantity`'s bytes.
        fn multiplied(&self, py: Python<'_>, factor: &[u8]) -> PyResult<Estimate> {
            let factor: Quantity = decoded(factor, "a factor")?;
            self.made(py, self.value.multiplied(&factor))
        }

        /// Divided by `divisor`, `ledare.Quantity`'s bytes.
        fn divided(&self, py: Python<'_>, divisor: &[u8]) -> PyResult<Estimate> {
            let divisor: Quantity = decoded(divisor, "a divisor")?;
            self.made(py, self.value.divided(&divisor))
        }

        /// Converted into `unit`.
        fn converted(&self, py: Python<'_>, unit: &str) -> PyResult<Estimate> {
            self.made(py, self.value.converted(unit))
        }

        /// Plus `offset`, `ledare.Quantity`'s bytes.
        fn plus(&self, py: Python<'_>, offset: &[u8]) -> PyResult<Estimate> {
            let offset: Quantity = decoded(offset, "an offset")?;
            self.made(py, self.value.plus(&offset))
        }

        /// Less `offset`, `ledare.Quantity`'s bytes.
        fn minus(&self, py: Python<'_>, offset: &[u8]) -> PyResult<Estimate> {
            let offset: Quantity = decoded(offset, "an offset")?;
            self.made(py, self.value.minus(&offset))
        }

        /// Plus `offset`, a number.
        fn plus_number(&self, py: Python<'_>, offset: f64) -> PyResult<Estimate> {
            self.made(py, self.value.plus_number(offset))
        }

        /// Its absolute value.
        fn absolute(&self, py: Python<'_>) -> PyResult<Estimate> {
            self.made(py, self.value.absolute())
        }
    }

    /// `samples`, `ledare.Quantity`'s bytes, as numbers in one unit, and
    /// that unit, their normative unit, of the statistic named `statistic`
    /// (`statistics::samples`).
    #[pyfunction]
    fn samples(
        samples: Vec<Bound<'_, PyBytes>>,
        statistic: &str,
        error: &Bound<'_, PyType>,
    ) -> PyResult<(Vec<f64>, String)> {
        statistics::samples(&quantities(&samples)?, statistic)
            .map_err(|refusal| undefined(error, refusal))
    }

    /// The standard deviation of `samples`, `ledare.Quantity`'s bytes, in
    /// their normative unit, with its bounds (`statistics::sigma`).
    #[pyfunction]
    fn sigma(samples: Vec<Bound<'_, PyBytes>>, error: &Bound<'_, PyType>) -> PyResult<Estimate> {
        Estimate::of(error, statistics::sigma(&quantities(&samples)?))
    }

    /// The mean of `samples`, `ledare.Quantity`'s bytes, in their normative
    /// unit, with its bounds (`statistics::mean`).
    #[pyfunction]
    fn mean(samples: Vec<Bound<'_, PyBytes>>, error: &Bound<'_, PyType>) -> PyResult<Estimate> {
        Estimate::of(error, statistics::mean(&quantities(&samples)?))
    }

    /// The geometric mean of `samples`, `ledare.Quantity`'s bytes, with its
    /// bounds (`statistics::geometric_mean`), which no Python spec computes:
    /// statistics_scipy_test holds it to numpy's and scipy's. Python says
    /// no ratio of samples in dB, which only a typed expression says.
    #[pyfunction]
    fn geometric_mean(
        samples: Vec<Bound<'_, PyBytes>>,
        error: &Bound<'_, PyType>,
    ) -> PyResult<Estimate> {
        Estimate::of(
            error,
            statistics::geometric_mean(&quantities(&samples)?, Ratio::Unsaid),
        )
    }

    /// The geometric standard deviation of `samples`, `ledare.Quantity`'s
    /// bytes, a factor, with its bounds (`statistics::geometric_sigma`), as
    /// `geometric_mean`.
    #[pyfunction]
    fn geometric_sigma(
        samples: Vec<Bound<'_, PyBytes>>,
        error: &Bound<'_, PyType>,
    ) -> PyResult<Estimate> {
        Estimate::of(
            error,
            statistics::geometric_sigma(&quantities(&samples)?, Ratio::Unsaid),
        )
    }

    /// The quantiles of `degrees` degrees of freedom that the crate holds,
    /// the chi-square's exceeded with probability 1 - `CONFIDENCE` and
    /// with `CONFIDENCE`, and Student's t's below which `CONFIDENCE` of it
    /// lies; None of none, or of more than it holds.
    #[pyfunction]
    fn quantiles(degrees: usize) -> Option<(f64, f64, f64)> {
        table::of(degrees).map(|q| (q.chi_square_high, q.chi_square_low, q.student_t))
    }

    // The gradients at which a spec's `gradients(...)` measures, by which
    // the runner divides a measurement's parts odd in them, as floats.

    use expectations::gradients;

    /// The gradient of threshold at which `gradients(...)` measures, in V/m.
    #[pymodule_export]
    const THRESHOLD_GRADIENT: f64 = gradients::THRESHOLD_GRADIENT;

    /// The gradient of current factor at which `gradients(...)` measures, as
    /// a fraction per metre.
    #[pymodule_export]
    const CURRENT_FACTOR_GRADIENT: f64 = gradients::CURRENT_FACTOR_GRADIENT;
}
