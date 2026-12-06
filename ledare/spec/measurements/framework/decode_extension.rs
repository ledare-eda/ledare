// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.spec.measurements.framework._decode`: exposes the runner's Rust
//! decoder of a session's files (`spec_decode::results::simulation_result`),
//! fixture-view builder (`spec_decode::lookup::fixture_view`), and probe walk
//! (`spec_decode::lookup::probed`) to standalone Python callers
//! (`data_run.py`, `measured.py`, and tests), without pulling `spec_runner`
//! into the measurement types' own programs.
//!
//! A session's results name each analysis's plot and each series its vector
//! there, as a spec check's extractions do (`named`); and for a caller in the
//! type's own process, which removes the session's files once they are
//! decoded, the vectors that they name too, read of the very plot that the
//! decoder opened and found their positions in, as a program reads a plot
//! (`waveforms_read`), for the measurement API's `_plots.MemoryPlots` to hold
//! (`held`): so that a result holds no value in either case, and what a type
//! reads in process is what its program would read of the files.
//!
//! It is private to the framework: it reads the plots of the session's
//! directory that it is given through maps of their files, which is sound
//! only while no other writer changes them, a promise that Python can't make
//! as Rust's `unsafe` does. So it reads each plot of a private copy
//! (`SessionFiles::copying`) but where its caller says that the directory is
//! one that the framework itself made and keeps as it is (`in_place`), which
//! its one caller, decode.py, says of its `_Owned` directories alone.

#[pyo3::pymodule]
mod _decode {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use buffa::Message;
    use circuit_rust_proto::ledare::Package;
    use measurement_plots::copy_values;
    use preparation_rust_proto::ledare::spec::PreparedSession;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use spec_decode::compile;
    use spec_decode::lookup::{Lookup, fixture_view as rust_fixture_view, probed as rust_probed};
    use spec_decode::protocol;
    use spec_decode::results::{
        SessionFiles, Unread, simulation_result as rust_simulation_result,
        simulation_result_reading,
    };
    use waveforms_read::{Series, Values, Waveforms};

    /// A plot's vectors that results name, as `_plots.MemoryPlots` takes
    /// them: whether its session simulated with the models that deal
    /// mismatch, its session's and its file's names, its points, and each
    /// vector's position and its real and imaginary parts' bytes, as
    /// `_plots.Plot.vector` gives them.
    type Held<'py> = (
        bool,
        String,
        String,
        u64,
        Vec<(usize, Bound<'py, PyBytes>, Bound<'py, PyBytes>)>,
    );

    fn refused(why: impl Into<String>) -> PyErr {
        PyValueError::new_err(why.into())
    }

    /// The message of `bytes`, which the build wrote or a Python object
    /// serialized in this process, to no limit of buffa's (`build_decode`).
    fn decode_msg<M: Message>(bytes: &[u8], what: &str) -> PyResult<M> {
        build_decode::decode(bytes).map_err(|e| refused(format!("{what} doesn't decode: {e}")))
    }

    /// What the decoder is given of a session: its plan, its files in the
    /// directory `result`, where the kernel wrote them (`kernel.execute`),
    /// and the lookup of `fixture`'s and `probes`' vectors. Each plot is
    /// read of a private copy of its file, but where `in_place` says that
    /// `result` is a directory that the framework itself made and keeps as
    /// it is until this returns.
    fn given(
        session: &[u8],
        result: &Path,
        fixture: &[u8],
        probes: &[String],
        in_place: bool,
    ) -> PyResult<(PreparedSession, SessionFiles, Lookup)> {
        let session = decode_msg::<PreparedSession>(session, "PreparedSession")?;
        let fixture = decode_msg::<compile::Fixture>(fixture, "Fixture")?;
        let lookup = Lookup::for_fixture(&fixture, probes).map_err(refused)?;
        let files = if in_place {
            // SAFETY: decode.py, this private module's only caller, says
            // `in_place` of a directory that the framework itself made and
            // keeps as it is until this returns (its `_Owned`); the
            // session's files and all that is read of them are gone before
            // this returns.
            unsafe { SessionFiles::read(result) }
        } else {
            SessionFiles::copying(result)
        }
        .map_err(|why| refused(why.to_string()))?;
        Ok((session, files, lookup))
    }

    /// The serialized `protocol::SimulationResult` of the session's files
    /// in the directory `result` (`given`), each analysis naming its plot
    /// there and each series its vector, for a caller that keeps the files
    /// for a type's program.
    #[pyfunction]
    #[pyo3(signature = (session, result, fixture, probes=vec![], in_place=false))]
    fn named<'py>(
        py: Python<'py>,
        session: &[u8],
        result: PathBuf,
        fixture: &[u8],
        probes: Vec<String>,
        in_place: bool,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let (session, files, lookup) = given(session, &result, fixture, &probes, in_place)?;
        let decoded = rust_simulation_result(&session, &files, &lookup)
            .map_err(|why| refused(why.to_string()))?;
        Ok(PyBytes::new(py, &decoded.encode_to_vec()))
    }

    /// The bytes of `series`' values, each its native-endian float64, as
    /// `_plots` gives them.
    fn bytes<'py>(py: Python<'py>, series: &Series) -> PyResult<Bound<'py, PyBytes>> {
        PyBytes::new_with(py, series.len() * 8, |into| {
            copy_values(series, into).map_err(PyValueError::new_err)
        })
    }

    /// Every vector that `analysis`' series name, each once, in order.
    fn named_vectors(analysis: &protocol::AnalysisResult) -> PyResult<BTreeSet<usize>> {
        let mut series: Vec<&protocol::Series> = Vec::new();
        series.extend(analysis.sweep.as_option());
        for named in analysis.voltages.iter().chain(&analysis.currents) {
            series.extend(named.values.as_option());
        }
        for probed in &analysis.probes {
            series.extend(probed.values.as_option());
        }
        series.extend(analysis.output_noise.as_option());
        series.extend(analysis.input_noise.as_option());
        series
            .into_iter()
            .map(|found| {
                found
                    .vector
                    .map(|index| index as usize)
                    .ok_or_else(|| refused("a decoded series names no vector"))
            })
            .collect()
    }

    /// The vectors that `analysis` names of `plot`, the plot that it was
    /// decoded of, as `_plots.MemoryPlots` holds them.
    fn held_of<'py>(
        py: Python<'py>,
        analysis: &protocol::AnalysisResult,
        plot: &Waveforms,
    ) -> PyResult<Held<'py>> {
        let place = analysis
            .plot
            .as_option()
            .ok_or_else(|| refused("a decoded analysis names no plot"))?;
        let mut vectors = Vec::new();
        for index in named_vectors(analysis)? {
            let read = plot.vector(index).map_err(|error| refused(error.0))?;
            vectors.push(match read {
                Values::Real(real) => (index, bytes(py, &real)?, PyBytes::new(py, b"")),
                Values::Complex { real, imaginary } => {
                    (index, bytes(py, &real)?, bytes(py, &imaginary)?)
                }
            });
        }
        Ok((
            place.mismatch_models,
            place.session.clone(),
            place.file.clone(),
            place.points,
            vectors,
        ))
    }

    /// The serialized `protocol::SimulationResult` of the session's files
    /// in the directory `result` (`given`), each analysis naming its plot
    /// there, and of each plot the vectors that it names, read of the very
    /// plot that the decoder opened and found their positions in, once, as
    /// it reads it, in place or of a private copy as `in_place` says: each
    /// its position and its parts' bytes, for `_plots.MemoryPlots` to hold,
    /// so that the caller may remove the files once this returns.
    #[pyfunction]
    #[pyo3(signature = (session, result, fixture, probes=vec![], in_place=false))]
    fn held<'py>(
        py: Python<'py>,
        session: &[u8],
        result: PathBuf,
        fixture: &[u8],
        probes: Vec<String>,
        in_place: bool,
    ) -> PyResult<(Bound<'py, PyBytes>, Vec<Held<'py>>)> {
        let (session, files, lookup) = given(session, &result, fixture, &probes, in_place)?;
        let mut held = Vec::new();
        // What reading a plot raised, which stops the decoder, and is raised
        // in its place.
        let mut failed: Option<PyErr> = None;
        let decoded = simulation_result_reading(&session, &files, &lookup, |analysis, plot| {
            match held_of(py, analysis, plot) {
                Ok(found) => {
                    held.push(found);
                    Ok(())
                }
                Err(error) => {
                    failed = Some(error);
                    Err(Unread::Data(String::new()))
                }
            }
        });
        if let Some(error) = failed {
            return Err(error);
        }
        let decoded = decoded.map_err(|why| refused(why.to_string()))?;
        Ok((PyBytes::new(py, &decoded.encode_to_vec()), held))
    }

    /// Walks `package` (serialized `ledare.Package`) to resolve `probe`,
    /// returning `(inside, net, vector)`.
    #[pyfunction]
    fn probed(package: &[u8], probe: &str) -> PyResult<(Vec<String>, String, String)> {
        let package = decode_msg::<Package>(package, "Package")?;
        let found = rust_probed(&package, probe).map_err(refused)?;
        Ok((found.inside, found.net, found.vector))
    }

    /// Builds a serialized `protocol::FixtureView` for `fixture` with
    /// `probes`.
    #[pyfunction]
    #[pyo3(signature = (fixture, probes=vec![]))]
    fn fixture_view<'py>(
        py: Python<'py>,
        fixture: &[u8],
        probes: Vec<String>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let fixture = decode_msg::<compile::Fixture>(fixture, "Fixture")?;
        let view = rust_fixture_view(&fixture, &probes).map_err(refused)?;
        Ok(PyBytes::new(py, &view.encode_to_vec()))
    }
}
