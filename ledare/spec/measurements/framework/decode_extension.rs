// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.spec.measurements.framework._decode`: exposes the runner's Rust
//! decoder of a session's files (`spec_decode::results::simulation_result`),
//! fixture-view builder (`spec_decode::lookup::fixture_view`), and probe walk
//! (`spec_decode::lookup::probed`) to standalone Python callers
//! (`data_run.py`, `measured.py`, and tests), without pulling `spec_runner`
//! into the measurement types' own programs.
//!
//! It is private to the framework: `simulation_result` reads the plots of
//! the session's directory that it is given through maps of their files,
//! which is sound only while no other writer changes them, a promise that
//! Python can't make as Rust's `unsafe` does. So it reads each plot of a
//! private copy (`SessionFiles::copying`) but where its caller says that
//! the directory is one that the framework itself made and keeps as it is
//! (`in_place`), which its one caller, decode.py, says of its `_Owned`
//! directories alone.

#[pyo3::pymodule]
mod _decode {
    use buffa::Message;
    use circuit_rust_proto::ledare::Package;
    use pdk_rust_proto::ledare::Pdk;
    use preparation_rust_proto::ledare::spec::PreparedSession;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use simulation_rust_proto::ledare::Simulation;
    use spec_decode::compile;
    use spec_decode::lookup::{Lookup, fixture_view as rust_fixture_view, probed as rust_probed};
    use spec_decode::results::{SessionFiles, simulation_result as rust_simulation_result};

    fn refused(why: impl Into<String>) -> PyErr {
        PyValueError::new_err(why.into())
    }

    /// The message of `bytes`, which the build wrote or a Python object
    /// serialized in this process, to no limit of buffa's (`build_decode`).
    fn decode_msg<M: Message>(bytes: &[u8], what: &str) -> PyResult<M> {
        build_decode::decode(bytes).map_err(|e| refused(format!("{what} doesn't decode: {e}")))
    }

    /// The PDK's descriptor and its simulator's configuration, of their
    /// bytes, both or neither.
    fn process(
        pdk: Option<&[u8]>,
        simulation: Option<&[u8]>,
    ) -> PyResult<Option<(Pdk, Simulation)>> {
        match (pdk, simulation) {
            (None, None) => Ok(None),
            (Some(pdk), Some(simulation)) => Ok(Some((
                decode_msg::<Pdk>(pdk, "Pdk")?,
                decode_msg::<Simulation>(simulation, "Simulation")?,
            ))),
            _ => Err(refused(
                "a PDK's descriptor goes with its simulator's configuration",
            )),
        }
    }

    /// Decodes the session's files in the directory `result`, where the
    /// kernel wrote them (`kernel.execute`), for `session` using `fixture`,
    /// optional `pdk` and `simulation` bytes, and `probes`, returning a serialized
    /// `protocol::SimulationResult`: each plot read of a private copy of
    /// its file, but where `in_place` says that `result` is a directory that
    /// the framework itself made and keeps as it is until this returns.
    #[pyfunction]
    #[pyo3(signature = (session, result, fixture, pdk=None, simulation=None, probes=vec![], in_place=false))]
    #[allow(clippy::too_many_arguments)]
    fn simulation_result<'py>(
        py: Python<'py>,
        session: &[u8],
        result: std::path::PathBuf,
        fixture: &[u8],
        pdk: Option<&[u8]>,
        simulation: Option<&[u8]>,
        probes: Vec<String>,
        in_place: bool,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let session = decode_msg::<PreparedSession>(session, "PreparedSession")?;
        let fixture = decode_msg::<compile::Fixture>(fixture, "Fixture")?;
        let process = process(pdk, simulation)?;
        let lookup = Lookup::for_fixture(
            &fixture,
            process.as_ref().map(|(pdk, simulation)| (pdk, simulation)),
            &probes,
        )
        .map_err(refused)?;
        let files = if in_place {
            // SAFETY: decode.py, this private module's only caller, says
            // `in_place` of a directory that the framework itself made and
            // keeps as it is until this returns (its `_Owned`); the
            // session's files and all that is read of them are gone before
            // this returns.
            unsafe { SessionFiles::read(&result) }
        } else {
            SessionFiles::copying(&result)
        }
        .map_err(|why| refused(why.to_string()))?;
        let decoded = rust_simulation_result(&session, &files, &lookup)
            .map_err(|why| refused(why.to_string()))?;
        Ok(PyBytes::new(py, &decoded.encode_to_vec()))
    }

    /// Walks `package` (serialized `ledare.Package`) to resolve `probe` with
    /// optional `pdk` and `simulation` bytes, returning `(inside, net,
    /// vector)`.
    #[pyfunction]
    #[pyo3(signature = (package, probe, pdk=None, simulation=None))]
    fn probed(
        package: &[u8],
        probe: &str,
        pdk: Option<&[u8]>,
        simulation: Option<&[u8]>,
    ) -> PyResult<(Vec<String>, String, String)> {
        let package = decode_msg::<Package>(package, "Package")?;
        let process = process(pdk, simulation)?;
        let found = rust_probed(
            &package,
            probe,
            process.as_ref().map(|(pdk, simulation)| (pdk, simulation)),
        )
        .map_err(refused)?;
        Ok((found.inside, found.net, found.vector))
    }

    /// Builds a serialized `protocol::FixtureView` for `fixture` with optional
    /// `pdk` and `simulation` bytes and `probes`.
    #[pyfunction]
    #[pyo3(signature = (fixture, pdk=None, simulation=None, probes=vec![]))]
    fn fixture_view<'py>(
        py: Python<'py>,
        fixture: &[u8],
        pdk: Option<&[u8]>,
        simulation: Option<&[u8]>,
        probes: Vec<String>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let fixture = decode_msg::<compile::Fixture>(fixture, "Fixture")?;
        let process = process(pdk, simulation)?;
        let view = rust_fixture_view(
            &fixture,
            process.as_ref().map(|(pdk, simulation)| (pdk, simulation)),
            &probes,
        )
        .map_err(refused)?;
        Ok(PyBytes::new(py, &view.encode_to_vec()))
    }
}
