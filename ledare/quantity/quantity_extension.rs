// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.quantity._quantity`: quantities' units, of the crate
//! `quantity` (proposals/done/units.md, "The library"), an extension of its own,
//! so that specs don't import the layout's `_core`. Only quantity.py imports
//! it. Each function takes units as their expressions and calls the crate;
//! an error is a `ValueError` with the crate's words, which quantity.py
//! raises as its `QuantityError`.

#[pyo3::pymodule]
mod _quantity {
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;

    fn raised<T>(result: Result<T, quantity::Error>) -> PyResult<T> {
        result.map_err(|e| PyValueError::new_err(e.to_string()))
    }

    /// The dimension option's word for a field whose dimension differs
    /// from record to record.
    #[pyfunction]
    fn any_dimension() -> &'static str {
        quantity::ANY
    }

    /// Raises unless `unit` is a unit expression that the registry reads.
    #[pyfunction]
    fn check_unit(unit: &str) -> PyResult<()> {
        raised(quantity::check_unit(unit))
    }

    /// `value` in `unit` converted to `to`; raises for units of different
    /// dimensions, and for a negative value that a level would hold.
    #[pyfunction]
    fn convert(value: f64, unit: &str, to: &str) -> PyResult<f64> {
        raised(quantity::convert(value, unit, to))
    }

    /// `value` in `unit` where a figure on an axis in `to` draws it
    /// (`quantity::plotted`).
    #[pyfunction]
    fn plotted(value: f64, unit: &str, to: &str) -> PyResult<f64> {
        raised(quantity::plotted(value, unit, to))
    }

    /// Whether a value in `a` converts to `b`.
    #[pyfunction]
    fn same_dimension(a: &str, b: &str) -> PyResult<bool> {
        raised(quantity::same_dimension(a, b))
    }

    /// Raises unless `dimension` states a field's dimension and its kind:
    /// `any`, or a unit that the registry reads.
    #[pyfunction]
    fn check_dimension(dimension: &str) -> PyResult<()> {
        raised(quantity::check_dimension(dimension))
    }

    /// Raises unless `dimension` may be stated by a field of a measurement
    /// type's result: as `check_dimension`, but no level.
    #[pyfunction]
    fn check_result_dimension(dimension: &str) -> PyResult<()> {
        raised(quantity::check_result_dimension(dimension))
    }

    /// Raises unless a quantity in `unit` may stand in a field of
    /// `dimension`: a unit of the field's kind that converts to it.
    #[pyfunction]
    fn of_dimension(unit: &str, dimension: &str) -> PyResult<()> {
        raised(quantity::of_dimension(unit, dimension))
    }

    /// The unit of differences of values in `unit`: dB for a level, K for
    /// degC, `unit` itself for every other.
    #[pyfunction]
    fn difference_unit(unit: &str) -> PyResult<String> {
        raised(quantity::difference_unit(unit))
    }

    /// Whether 0 in `unit` is none of the quantity, so that a relative
    /// margin means something: false for levels and degC.
    #[pyfunction]
    fn has_true_zero(unit: &str) -> PyResult<bool> {
        raised(quantity::has_true_zero(unit))
    }

    /// The normative unit of `unit`'s values; raises for dB.
    #[pyfunction]
    fn normative(unit: &str) -> PyResult<String> {
        raised(quantity::normative(unit))
    }

    /// `value` in `unit` with the engineering prefix that a table writes it
    /// with, or as it is where none applies.
    #[pyfunction]
    fn with_prefix(value: f64, unit: &str) -> (f64, String) {
        quantity::with_prefix(value, unit)
    }

    /// What kind of unit `unit` is: "level", "slope", "absolute" or
    /// "linear".
    #[pyfunction]
    fn kind(unit: &str) -> PyResult<&'static str> {
        raised(quantity::kind(unit))
    }

    /// The product of the units `a` and `b`, as an expression.
    #[pyfunction]
    fn product(a: &str, b: &str) -> PyResult<String> {
        raised(quantity::product(a, b))
    }

    /// The quotient of the units `a` and `b`, as an expression.
    #[pyfunction]
    fn quotient(a: &str, b: &str) -> PyResult<String> {
        raised(quantity::quotient(a, b))
    }
}
