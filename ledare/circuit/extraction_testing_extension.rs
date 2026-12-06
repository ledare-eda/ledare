// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.circuit._extraction_testing`, test-only: the typed result of an
//! extracted netlist that a test writes as text (extraction_testing.rs),
//! the text of a typed result (extraction_cards.rs's `text`) and the
//! vocabulary of a PDK's cells (magic_netlist.rs's `vocabulary`), for
//! Python's tests of the typed result's readers and of the PDKs' copies of
//! their models (extraction_testing.py).

#[pyo3::pymodule]
mod _extraction_testing {
    use std::collections::{BTreeMap, BTreeSet};

    use buffa::Message;
    use extraction_rust_proto::ledare::Extraction;
    use pdk_rust_proto::ledare::Pdk;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;

    /// The serialized `ledare.Extraction` of `text`, an extracted netlist
    /// with the extraction's marks, of the cells of `descriptor`'s classes,
    /// a serialized `ledare.Pdk`, its MOSFETs of `mosfet_parameters`, or of
    /// none; its ports in the order of `ports`, where they are its pins.
    /// ValueError of a descriptor that doesn't decode, or of a text that
    /// the message isn't of (`extraction_testing::extraction`).
    #[pyfunction]
    #[pyo3(signature = (text, descriptor, mosfet_parameters, ports=None))]
    fn extraction<'py>(
        py: Python<'py>,
        text: &str,
        descriptor: Option<&[u8]>,
        mosfet_parameters: Vec<String>,
        ports: Option<Vec<String>>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let pdk = descriptor
            .map(build_decode::decode::<Pdk>)
            .transpose()
            .map_err(|error| {
                PyValueError::new_err(format!("the descriptor doesn't decode: {error}"))
            })?;
        let vocabulary =
            magic_netlist::vocabulary(pdk.as_ref().map(|pdk| (pdk, &mosfet_parameters[..])))
                .map_err(PyValueError::new_err)?;
        let message = extraction_testing::extraction(text, &vocabulary, ports.as_deref())
            .map_err(PyValueError::new_err)?;
        Ok(PyBytes::new(py, &message.encode_to_vec()))
    }

    /// The cells and the parameters that an extracted netlist may give
    /// them of `descriptor`'s classes, a serialized `ledare.Pdk`, its
    /// MOSFETs of `mosfet_parameters` (`magic_netlist::vocabulary`): the
    /// subcircuits' and the diodes' models'. ValueError of a descriptor
    /// that doesn't decode, or of classes that the vocabulary refuses.
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn vocabulary(
        descriptor: &[u8],
        mosfet_parameters: Vec<String>,
    ) -> PyResult<(
        BTreeMap<String, BTreeSet<String>>,
        BTreeMap<String, BTreeSet<String>>,
    )> {
        let pdk = build_decode::decode::<Pdk>(descriptor).map_err(|error| {
            PyValueError::new_err(format!("the descriptor doesn't decode: {error}"))
        })?;
        let found = magic_netlist::vocabulary(Some((&pdk, &mosfet_parameters[..])))
            .map_err(PyValueError::new_err)?;
        Ok((found.subcircuits, found.models))
    }

    /// The text of `extraction`, a serialized `ledare.Extraction`, as the
    /// card writer writes it (`extraction_cards::text`), its marks and
    /// Magic's netlist. ValueError of a message that doesn't decode, or
    /// that no text of the grammar is of.
    #[pyfunction]
    fn text(extraction: &[u8]) -> PyResult<String> {
        let message = build_decode::decode::<Extraction>(extraction).map_err(|error| {
            PyValueError::new_err(format!("the extraction doesn't decode: {error}"))
        })?;
        extraction_cards::text(&message).map_err(|refused| PyValueError::new_err(refused.0))
    }
}
