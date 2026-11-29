// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.signoff._numpy`: the crate `signoff_numpy`'s operations, for
//! numpy_test.py alone, which holds them to NumPy's own bits.

#[pyo3::pymodule]
mod _numpy {
    use pyo3::prelude::*;

    /// `np.sum` of `values`.
    #[pyfunction]
    fn sum(values: Vec<f64>) -> f64 {
        signoff_numpy::sum(&values)
    }

    /// `np.max` of `values`, None of none.
    #[pyfunction]
    fn max(values: Vec<f64>) -> Option<f64> {
        signoff_numpy::max(&values)
    }

    /// `np.argmax` of `values`, None of none.
    #[pyfunction]
    fn argmax(values: Vec<f64>) -> Option<usize> {
        signoff_numpy::argmax(&values)
    }

    /// `np.maximum(a, b)`.
    #[pyfunction]
    fn maximum(a: f64, b: f64) -> f64 {
        signoff_numpy::maximum(a, b)
    }

    /// `np.add(a, b)`.
    #[pyfunction]
    fn add(a: f64, b: f64) -> f64 {
        signoff_numpy::add(a, b)
    }

    /// `np.subtract(a, b)`.
    #[pyfunction]
    fn subtract(a: f64, b: f64) -> f64 {
        signoff_numpy::subtract(a, b)
    }

    /// `np.multiply(a, b)`.
    #[pyfunction]
    fn multiply(a: f64, b: f64) -> f64 {
        signoff_numpy::multiply(a, b)
    }

    /// `np.divide(a, b)`.
    #[pyfunction]
    fn divide(a: f64, b: f64) -> f64 {
        signoff_numpy::divide(a, b)
    }
}
