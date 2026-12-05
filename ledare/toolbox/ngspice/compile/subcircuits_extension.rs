// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.toolbox.ngspice.compile._subcircuits`: every module of a circuit
//! as a subcircuit, the reference netlist that LVS compares a layout with, by
//! the deck compiler's writer of SPICE
//! (`sim_compile::spice_writer::subcircuits`), the one writer of it, which
//! `//ledare/toolbox/lvs:reference_netlist` runs for every layout's action,
//! and which ledare/layout/reference_netlist.py's `netlist` wraps for a
//! test's or a tool's process. An extension of its
//! own, so that what imports it loads nothing of the deck compiler's protocol.
//! A package and a PDK cross as their messages' bytes; an error, a module that
//! can't be manufactured or a message that doesn't decode, is a `ValueError`
//! with the writer's words.

#[pyo3::pymodule]
mod _subcircuits {
    use buffa::Message;
    use circuit_rust_proto::ledare::Package;
    use pdk_rust_proto::ledare::Pdk;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;

    /// The SPICE text of every module of `package`, a `ledare.Package`'s
    /// bytes, as a subcircuit, of the PDK whose descriptor `pdk` holds, a
    /// `ledare.Pdk`'s bytes.
    #[pyfunction]
    fn subcircuits(package: &[u8], pdk: &[u8]) -> PyResult<String> {
        let package = Package::decode_from_slice(package)
            .map_err(|e| PyValueError::new_err(format!("the circuit doesn't decode: {e}")))?;
        let pdk = Pdk::decode_from_slice(pdk).map_err(|e| {
            PyValueError::new_err(format!("the PDK's descriptor doesn't decode: {e}"))
        })?;
        sim_compile::spice_writer::subcircuits(&package, &pdk, None).map_err(PyValueError::new_err)
    }
}
