//! `ic.ledare.layout._core`: the layout's geometric core, as the rows' port
//! moves it to Rust (proposals/rows_in_rust.md, "The extension"): the
//! rules, the spacing, the devices' drawing, the tap distance and the rows'
//! gaps and facing (`rows:placed`), which the routing lowering may import.
//! Each function converts Python's values and calls the crate that holds
//! the logic, which comes with its piece: the rules (`Tech`) first.

#[pyo3::pymodule]
mod _core {
    use pyo3::prelude::*;

    /// `lengths` as given, in whole nm, as every length that crosses the
    /// extension is: so that a test sees values cross it both ways before
    /// any piece moves.
    #[pyfunction]
    fn echo(lengths: Vec<i64>) -> Vec<i64> {
        lengths
    }
}
