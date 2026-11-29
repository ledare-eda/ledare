// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.signoff._hazards`: the catalogue's hazards of the crate
//! `signoff_hazards`, which hazards.py gives, an extension of its own, so
//! that the catalogue's judging (catalogue.py) reads the hazards as the
//! sign-off report's crate does without loading that crate
//! (proposals/layout_in_rust.md, step 14a; Decided 15).

#[pyo3::pymodule]
mod _hazards {
    use pyo3::prelude::*;

    /// Each hazard of the catalogue, by its field's name, in the
    /// catalogue's order: each field whose message has an `answer`.
    #[pyfunction]
    fn hazards() -> Vec<&'static str> {
        signoff_hazards::hazards().collect()
    }
}
