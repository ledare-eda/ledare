// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

//! `tools.pyo3._fixture`: an extension of `pyo3_module`'s own, which its
//! tests build in the configurations that the macro must work in.

#[pyo3::pymodule]
mod _fixture {
    use pyo3::prelude::*;

    /// `n` as given.
    #[pyfunction]
    fn echo(n: i64) -> i64 {
        n
    }
}
