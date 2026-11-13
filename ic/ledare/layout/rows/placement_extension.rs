//! `ic.ledare.layout.rows._placement`: the rows' placement's stages, as the
//! rows' port moves them to Rust (proposals/rows_in_rust.md, "The
//! extension"), which the routing lowering may not import. Where the stages
//! read the crates of the layout's core (`_core`), it links its own copy of
//! them: no Rust value crosses between the two extensions. Each function
//! converts Python's values and calls the crate that holds the logic, which
//! comes with its stage.

#[pyo3::pymodule]
mod _placement {
    use pyo3::prelude::*;

    /// `names` as given, as the stages name rows and devices: so that a
    /// test sees values cross the extension both ways before any stage
    /// moves.
    #[pyfunction]
    fn echo(names: Vec<String>) -> Vec<String> {
        names
    }
}
