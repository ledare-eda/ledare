// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.signoff.measure._step7a_parity`: step 7a's temporary parity
//! scaffold (proposals/measurement_api.md, step 7, 7a), which 7h removes:
//! what 7a adds to the crates for sign-off's measuring in Rust, called from
//! step7a_parity_test.py and framework_tests' step7a_calibration_parity_test,
//! which hold each to the Python that it is to replace: marks.rs's
//! `naming_error` and `naming_problem`, the symmetry crate's
//! `plan_calibrations`, and the deck compiler's requests with
//! `device_currents`. (The crate `estimates` is production's, through
//! ledare.pdk._estimates.) Messages cross as their bytes; a refusal is a
//! `ValueError` of its words, of the symmetry crate's its class's first.

#[pyo3::pymodule]
mod _step7a_parity {
    use std::collections::HashMap;

    use buffa::Message;
    use circuit_rust_proto::ledare::Package;
    use compile_rust_proto::ledare::sim as compile;
    use pdk_rust_proto::ledare::Pdk;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use signoff_symmetry::calibration::Request;
    use sim_compile::{adapt, deck, spice_writer::SpiceCache};
    use symmetry_readings_rust_proto::ledare::SymmetryReadings;

    fn decoded<M: Message + Default>(bytes: &[u8], what: &str) -> PyResult<M> {
        M::decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("{what} doesn't decode: {e}")))
    }

    /// marks.rs's `naming_error`.
    #[pyfunction]
    fn naming_error(spice: &str) -> Option<String> {
        extraction::marks::naming_error(spice)
    }

    /// marks.rs's `naming_problem`.
    #[pyfunction]
    fn naming_problem(spice: &str) -> Option<String> {
        extraction::marks::naming_problem(spice)
    }

    /// `report::plan_calibrations` of the circuit `package`'s bytes and of
    /// `readings`', each request as ("sigma", the unit's bytes, its
    /// current) or ("unit", the device's bytes, 0.0); refusing as
    /// "<class>: <words>".
    #[pyfunction]
    fn plan_calibrations<'py>(
        py: Python<'py>,
        package: Bound<'py, PyBytes>,
        readings: Bound<'py, PyBytes>,
        cells: HashMap<String, String>,
    ) -> PyResult<Vec<(&'static str, Bound<'py, PyBytes>, f64)>> {
        let package: Package = decoded(package.as_bytes(), "a circuit")?;
        let readings: SymmetryReadings = decoded(readings.as_bytes(), "readings")?;
        let found = signoff_symmetry::report::plan_calibrations(&package, &cells, &readings)
            .map_err(|raised| {
                PyValueError::new_err(format!("{}: {}", raised.class, raised.words))
            })?;
        Ok(found
            .into_iter()
            .map(|request| match request {
                Request::Sigma { unit, amperes } => ("sigma", PyBytes::new(py, &unit), amperes),
                Request::Unit { device } => ("unit", PyBytes::new(py, &device), 0.0),
            })
            .collect())
    }

    /// The request that the deck compiler compiles of `simulation`
    /// (`ledare.sim.Simulation`) of `fixture` (`ledare.sim.Fixture`) at
    /// `condition` (`ledare.sim.Condition`) on `pdk`, with the stress read
    /// back by `show`, as the Python's process does by default
    /// (`readback.SOURCE`): its `SessionRequest`'s bytes.
    #[pyfunction]
    fn compiled_request<'py>(
        py: Python<'py>,
        pdk: Bound<'py, PyBytes>,
        fixture: Bound<'py, PyBytes>,
        condition: Bound<'py, PyBytes>,
        simulation: Bound<'py, PyBytes>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let pdk: Pdk = decoded(pdk.as_bytes(), "a descriptor")?;
        let fixture: compile::Fixture = decoded(fixture.as_bytes(), "a fixture")?;
        let condition: compile::Condition = decoded(condition.as_bytes(), "a condition")?;
        let simulation: compile::Simulation = decoded(simulation.as_bytes(), "a simulation")?;
        let compiled = (|| {
            let fixture = adapt::extract_fixture(&fixture)?;
            let condition = adapt::condition_of(&condition)?;
            let simulation = adapt::simulation_of(&simulation)?;
            deck::compile_simulation(
                &fixture,
                &condition,
                &simulation,
                &pdk,
                Some(sim_compile::readback::Source::Shown),
                None,
                &mut SpiceCache::new(),
            )
        })()
        .map_err(PyValueError::new_err)?;
        Ok(PyBytes::new(py, &compiled.request.encode_to_vec()))
    }
}
