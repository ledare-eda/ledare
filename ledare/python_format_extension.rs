// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare._python_format`: the crate `python_format`'s formats of a float,
//! and the crate `ledare_literals`'s, for python_format_test.py, which holds
//! them to Python's.

#[pyo3::pymodule]
mod _python_format {
    use pyo3::prelude::*;

    /// `value` as Python's ".{precision}g" writes it (`format_general`).
    #[pyfunction]
    fn format_general(value: f64, precision: usize) -> String {
        python_format::format_general(value, precision)
    }

    /// `value` as Python's "g" writes it (`format_g`).
    #[pyfunction]
    fn format_g(value: f64) -> String {
        python_format::format_g(value)
    }

    /// `value` as Ledare's literal, as Python's `repr` writes it too
    /// (`ledare_literals::float`).
    #[pyfunction]
    fn float(value: f64) -> String {
        ledare_literals::float(value)
    }
}
