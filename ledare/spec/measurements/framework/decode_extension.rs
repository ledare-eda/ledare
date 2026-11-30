// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.spec.measurements.framework._decode`: exposes the runner's Rust raw-plot
//! decoder (`spec_decode::results::simulation_result`), fixture-view builder
//! (`spec_decode::lookup::fixture_view`), and probe walk
//! (`spec_decode::lookup::probed`) to standalone Python callers (`data_run.py`,
//! `measured.py`, and tests), without pulling `spec_runner` or `rawfile` into
//! the measurement types' own programs.

#[pyo3::pymodule]
mod _decode {
    use buffa::Message;
    use circuit_rust_proto::ledare::Package;
    use pdk_rust_proto::ledare::Pdk;
    use preparation_rust_proto::ledare::spec::PreparedSession;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use session_rust_proto::ledare::sim::SessionResult;
    use spec_decode::lookup::{Lookup, fixture_view as rust_fixture_view, probed as rust_probed};
    use spec_decode::protocol;
    use spec_decode::results::simulation_result as rust_simulation_result;

    fn refused(why: impl Into<String>) -> PyErr {
        PyValueError::new_err(why.into())
    }

    fn decode_msg<M: Message>(bytes: &[u8], what: &str) -> PyResult<M> {
        M::decode_from_slice(bytes).map_err(|e| refused(format!("{what} doesn't decode: {e}")))
    }

    /// Decodes a solver `SessionResult` for `session` using `fixture`,
    /// optional `pdk` bytes, and `probes`, returning a serialized
    /// `protocol::SimulationResult`.
    #[pyfunction]
    #[pyo3(signature = (session, result, fixture, pdk=None, probes=vec![]))]
    fn simulation_result<'py>(
        py: Python<'py>,
        session: &[u8],
        result: &[u8],
        fixture: &[u8],
        pdk: Option<&[u8]>,
        probes: Vec<String>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let session = decode_msg::<PreparedSession>(session, "PreparedSession")?;
        let result = decode_msg::<SessionResult>(result, "SessionResult")?;
        let fixture = decode_msg::<protocol::Fixture>(fixture, "Fixture")?;
        let pdk = pdk
            .map(|bytes| decode_msg::<Pdk>(bytes, "Pdk"))
            .transpose()?;
        let lookup = Lookup::for_fixture(&fixture, pdk.as_ref(), &probes).map_err(refused)?;
        let decoded = rust_simulation_result(&session, &result, &lookup).map_err(refused)?;
        Ok(PyBytes::new(py, &decoded.encode_to_vec()))
    }

    /// Walks `package` (serialized `ledare.Package`) to resolve `probe` with
    /// optional `pdk` bytes, returning `(inside, net, vector)`.
    #[pyfunction]
    #[pyo3(signature = (package, probe, pdk=None))]
    fn probed(
        package: &[u8],
        probe: &str,
        pdk: Option<&[u8]>,
    ) -> PyResult<(Vec<String>, String, String)> {
        let package = decode_msg::<Package>(package, "Package")?;
        let pdk = pdk
            .map(|bytes| decode_msg::<Pdk>(bytes, "Pdk"))
            .transpose()?;
        let found = rust_probed(&package, probe, pdk.as_ref()).map_err(refused)?;
        Ok((found.inside, found.net, found.vector))
    }

    /// Builds a serialized `protocol::FixtureView` for `fixture` with optional
    /// `pdk` bytes and `probes`.
    #[pyfunction]
    #[pyo3(signature = (fixture, pdk=None, probes=vec![]))]
    fn fixture_view<'py>(
        py: Python<'py>,
        fixture: &[u8],
        pdk: Option<&[u8]>,
        probes: Vec<String>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let fixture = decode_msg::<protocol::Fixture>(fixture, "Fixture")?;
        let pdk = pdk
            .map(|bytes| decode_msg::<Pdk>(bytes, "Pdk"))
            .transpose()?;
        let view = rust_fixture_view(&fixture, pdk.as_ref(), &probes).map_err(refused)?;
        Ok(PyBytes::new(py, &view.encode_to_vec()))
    }
}
