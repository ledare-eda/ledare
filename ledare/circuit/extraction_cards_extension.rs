// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.circuit._extraction_cards`: the card writer of an extraction's
//! typed result (extraction_cards.rs) for the block under test
//! (ledare/layout/extracted.py, `of_extraction`), which writes its module's
//! text of the message as the extraction writes its SPICE text and the
//! deck compiler takes its cards (decisions/netlists_and_simulation.md,
//! "Code that reads an extracted netlist reads its typed result, ...").

#[pyo3::pymodule]
mod _extraction_cards {
    use buffa::Message;
    use extraction_rust_proto::ledare::Extraction;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;

    /// The SPICE text of `extraction`, a serialized `ledare.Extraction`, as
    /// the extraction writes it (`extraction_cards::text`): ValueError of a
    /// message that doesn't decode, or that no text of the grammar is of.
    #[pyfunction]
    fn text(extraction: &[u8]) -> PyResult<String> {
        let message = Extraction::decode_from_slice(extraction).map_err(|error| {
            PyValueError::new_err(format!("the extraction doesn't decode: {error}"))
        })?;
        extraction_cards::text(&message).map_err(|refused| PyValueError::new_err(refused.0))
    }
}
