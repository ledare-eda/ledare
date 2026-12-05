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
    use circuit_rust_proto::ledare::Package;
    use pdk_rust_proto::ledare::Pdk;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use sim_compile::process::Process;
    use simulation_rust_proto::ledare::Simulation;

    /// The SPICE text of every module of `package`, a `ledare.Package`'s
    /// bytes, as a subcircuit, of the PDK whose descriptor `pdk` holds, a
    /// `ledare.Pdk`'s bytes, with its simulator's configuration,
    /// `simulation`, a `ledare.Simulation`'s bytes.
    #[pyfunction]
    fn subcircuits(package: &[u8], pdk: &[u8], simulation: &[u8]) -> PyResult<String> {
        let package = build_decode::decode::<Package>(package)
            .map_err(|e| PyValueError::new_err(format!("the circuit doesn't decode: {e}")))?;
        let pdk = build_decode::decode::<Pdk>(pdk).map_err(|e| {
            PyValueError::new_err(format!("the PDK's descriptor doesn't decode: {e}"))
        })?;
        let simulation = build_decode::decode::<Simulation>(simulation).map_err(|e| {
            PyValueError::new_err(format!(
                "the PDK's simulator's configuration doesn't decode: {e}"
            ))
        })?;
        let process = Process::new(pdk, simulation);
        sim_compile::spice_writer::subcircuits(&package, &process, None)
            .map_err(PyValueError::new_err)
    }
}
