// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.toolbox.ngspice.compile._netlister`: the deck compiler's netlister
//! (`sim_compile::netlister::circuit`) for Ledare's tests, which hold what it
//! writes of a circuit to what LVS, ngspice or a layout's units make of it: a
//! package's SPICE text, subcircuits and then its top module, without a
//! title, analyses or models; of a Monte Carlo sample, the units of each
//! draw that it deals, in their order; and the devices that ngspice builds of
//! it, given the PDK's file of its subcircuit cells' devices. Test-only: no
//! program of Ledare's runs
//! it, as the deck compiler compiles a whole deck (netlister_testing.py wraps
//! it). A message crosses as its bytes; an error is a `ValueError` with the
//! netlister's words.

#[pyo3::pymodule]
mod _netlister {
    use std::collections::HashMap;

    use buffa::Message;
    use card_format_rust_proto::ledare::toolbox::spice::CardFormat;
    use circuit_rust_proto::ledare::Package;
    use pdk_rust_proto::ledare::Pdk;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use sim_compile::deck::load_cell_devices;
    use sim_compile::mismatch::Dealer;
    use sim_compile::netlister::{CircuitContext, circuit as rust_circuit};
    use sim_compile::process::Process;
    use simulation_rust_proto::ledare::toolbox::ngspice::Simulation;

    /// The SPICE text of `package`, a `ledare.Package`'s bytes, on the PDK
    /// whose descriptor `pdk` holds, a `ledare.Pdk`'s bytes, with its
    /// simulator's configuration, `simulation`, a
    /// `ledare.toolbox.ngspice.Simulation`'s bytes, and its cards' facts,
    /// `cards`, a `ledare.toolbox.spice.CardFormat`'s bytes, or on none, each
    /// module of `stress_scales` at its scale of Ledare's estimate of each
    /// finger's stress; with `deal`, as a Monte Carlo sample's, and each
    /// draw's units; with `cell_devices`, a `ledare.CellDevices`' bytes, the
    /// devices that ngspice builds of it, by the names that it gives them.
    #[pyfunction]
    #[pyo3(signature = (package, pdk, simulation = None, cards = None, *, deal = false, cell_devices = None, stress_scales = None))]
    fn circuit(
        package: &[u8],
        pdk: Option<&[u8]>,
        simulation: Option<&[u8]>,
        cards: Option<&[u8]>,
        deal: bool,
        cell_devices: Option<&[u8]>,
        stress_scales: Option<HashMap<String, f64>>,
    ) -> PyResult<(String, Vec<Vec<String>>, Vec<String>)> {
        let package = Package::decode_from_slice(package)
            .map_err(|e| PyValueError::new_err(format!("the circuit doesn't decode: {e}")))?;
        let pdk = match (pdk, simulation, cards) {
            (Some(pdk), Some(simulation), Some(cards)) => Some(Process::new(
                Pdk::decode_from_slice(pdk).map_err(|e| {
                    PyValueError::new_err(format!("the PDK's descriptor doesn't decode: {e}"))
                })?,
                Simulation::decode_from_slice(simulation).map_err(|e| {
                    PyValueError::new_err(format!(
                        "the PDK's simulator's configuration doesn't decode: {e}"
                    ))
                })?,
                CardFormat::decode_from_slice(cards).map_err(|e| {
                    PyValueError::new_err(format!("the PDK's cards' facts don't decode: {e}"))
                })?,
            )),
            (None, None, None) => None,
            _ => {
                return Err(PyValueError::new_err(
                    "a PDK's descriptor goes with its simulator's configuration and its cards' \
                     facts",
                ));
            }
        };
        let cells = match cell_devices {
            Some(bytes) => Some(load_cell_devices(bytes).map_err(PyValueError::new_err)?),
            None => None,
        };
        let mut dealer = Dealer::default();
        let mut devices = Vec::new();
        let text = {
            let mut context = CircuitContext {
                dealer: if deal { Some(&mut dealer) } else { None },
                stress_scales: stress_scales.as_ref(),
                cell_devices: cells.as_ref(),
                devices: if cells.is_some() {
                    Some(&mut devices)
                } else {
                    None
                },
                ..Default::default()
            };
            rust_circuit(&package, pdk.as_ref(), &mut context).map_err(PyValueError::new_err)?
        };
        let draws = dealer.draws.into_iter().map(|draw| draw.units).collect();
        Ok((text, draws, devices))
    }
}
