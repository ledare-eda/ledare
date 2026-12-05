// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.toolbox.ngspice.compile._compile`: exposes the Rust deck
//! compiler (`compile_protocol` on `sim_compile`) as a byte-in /
//! byte-out PyO3 extension for standalone Python callers (`data_run.py`,
//! `measured.py`, and tests), mirroring `decode_extension.rs` (`_decode`).

#[pyo3::pymodule]
mod _compile {
    use std::convert::Infallible;

    use buffa::Message;
    use compile_protocol::{
        CompileEachError, compile_each, encode_response_record,
        needs_cell_devices as rust_needs_cell_devices, pdk_name as rust_pdk_name,
    };
    use protocol_rust_proto::ledare::measurements::{CompileInputs, Responses};
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use sim_compile::deck;
    use sim_compile::readback;
    use simulation_rust_proto::ledare::Simulation;

    fn refused(why: impl Into<String>) -> PyErr {
        PyValueError::new_err(why.into())
    }

    fn decode_msg<M: Message>(bytes: &[u8], what: &str) -> Result<M, String> {
        build_decode::decode(bytes).map_err(|e| format!("{what} doesn't decode: {e}"))
    }

    /// Compiles `plans` (serialized `ledare.measurements.Responses`) against
    /// `compile_inputs` (serialized `ledare.measurements.CompileInputs`) into
    /// serialized `ledare.measurements.Responses`, using `read_back` (`"show"`)
    /// optional `cell_devices` (serialized `ledare.CellDevices`, required
    /// when any planned simulation contains a `Noise` analysis and
    /// `compile_inputs` names a PDK), and `simulation` (serialized
    /// `ledare.Simulation`, the PDK's simulator's configuration, required
    /// where `compile_inputs` names a PDK). Set `subset=True` for rounds
    /// after round 0.
    ///
    /// Raises `ValueError` on invalid `read_back`, undecodable protobufs,
    /// invalid call-id pairing, or missing `cell_devices` for a `Noise` plan.
    /// Per-call compilation errors are isolated in `Response.error`.
    #[pyfunction]
    #[pyo3(signature = (compile_inputs, plans, *, read_back="show", cell_devices=None, simulation=None, subset=false))]
    fn compile_bytes<'py>(
        py: Python<'py>,
        compile_inputs: &[u8],
        plans: &[u8],
        read_back: &str,
        cell_devices: Option<&[u8]>,
        simulation: Option<&[u8]>,
        subset: bool,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let (chunks, total_len) = py
            .detach(|| -> Result<(Vec<Vec<u8>>, usize), String> {
                let source = readback::named(read_back)?;
                let loaded_cell_devices = cell_devices.map(deck::load_cell_devices).transpose()?;
                let decoded_inputs = decode_msg::<CompileInputs>(compile_inputs, "CompileInputs")?;
                let decoded_simulation = simulation
                    .map(|bytes| decode_msg::<Simulation>(bytes, "Simulation"))
                    .transpose()?;
                let decoded_plans = decode_msg::<Responses>(plans, "Responses")?;

                let mut chunks: Vec<Vec<u8>> = Vec::with_capacity(decoded_plans.responses.len());
                let mut total_len: usize = 0;
                match compile_each(
                    &decoded_inputs,
                    decoded_simulation.as_ref(),
                    &decoded_plans,
                    source,
                    loaded_cell_devices.as_ref(),
                    subset,
                    |resp| -> Result<(), Infallible> {
                        let rec = encode_response_record(resp);
                        total_len += rec.len();
                        chunks.push(rec);
                        Ok(())
                    },
                ) {
                    Ok(()) => Ok((chunks, total_len)),
                    Err(CompileEachError::Protocol(err)) => Err(err),
                    Err(CompileEachError::Sink(never)) => match never {},
                }
            })
            .map_err(refused)?;

        PyBytes::new_with(py, total_len, |buf| {
            let mut offset = 0usize;
            for chunk in &chunks {
                let end = offset + chunk.len();
                buf[offset..end].copy_from_slice(chunk);
                offset = end;
            }
            Ok(())
        })
    }

    /// Returns whether any planned simulation in `plans` (serialized
    /// `ledare.measurements.Responses`) contains a `Noise` analysis and
    /// therefore requires the PDK's compiled `CellDevices` table.
    #[pyfunction]
    fn needs_cell_devices(plans: &[u8]) -> PyResult<bool> {
        let decoded = decode_msg::<Responses>(plans, "Responses").map_err(refused)?;
        Ok(rust_needs_cell_devices(&decoded))
    }

    /// Returns the PDK name from `compile_inputs` (serialized
    /// `ledare.measurements.CompileInputs`), or `None` if `pdk` is unset or
    /// unnamed.
    #[pyfunction]
    fn pdk_name(compile_inputs: &[u8]) -> PyResult<Option<String>> {
        let decoded =
            decode_msg::<CompileInputs>(compile_inputs, "CompileInputs").map_err(refused)?;
        Ok(rust_pdk_name(&decoded).map(str::to_string))
    }
}
