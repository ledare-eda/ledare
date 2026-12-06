// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.spec.measurements.framework._decode`: exposes the runner's Rust
//! reader of a stage's results (`spec_decode::stages`), fixture-view builder
//! (`spec_decode::lookup::fixture_view`), and probe walk
//! (`spec_decode::lookup::probed`) to standalone Python callers
//! (`data_run.py`, `measured.py`, and tests), without pulling `spec_runner`
//! into the measurement types' own programs.
//!
//! A session's results name each analysis's plot and each series its vector
//! there, as a spec check's extractions do; and for a caller in the type's
//! own process, which removes the sessions' files once they are decoded, the
//! vectors that they name too, read of the very plot that the reader opened
//! and found their positions in, as a program reads a plot
//! (`waveforms_read`), for the measurement API's `_plots.MemoryPlots` to
//! hold (`hold`): so that a result holds no value in either case, and what a
//! type reads in process is what its program would read of the files.
//!
//! It is private to the framework: `simulation_results` reads the plots of
//! the sessions' directories that it is given through maps of their files,
//! which is sound only while no other writer changes them, a promise that
//! Python can't make as Rust's `unsafe` does. So it reads each plot of a
//! private copy (`Stages::session`, copying) but where its caller says that
//! the directories are ones that the framework itself made and keeps as they
//! are (`in_place`), which its one caller, sessions.py, says of the
//! directories that it gives the in-process adapter alone.

#[pyo3::pymodule]
mod _decode {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use buffa::Message;
    use circuit_rust_proto::ledare::Package;
    use measurement_plots::copy_values;
    use pyo3::exceptions::{PyOSError, PyValueError};
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use simulations_rust_proto::ledare::sim::StageSimulations;
    use spec_decode::lookup::{Lookup, fixture_view as rust_fixture_view, probed as rust_probed};
    use spec_decode::results::Unread;
    use spec_decode::stages::{self, Stages, decoded_reading, read_backs, refusal};
    use spec_decode::{compile, protocol};
    use waveforms_read::{Series, Values, Waveforms};

    /// A plot's vectors that results name, as `_plots.MemoryPlots` takes
    /// them: the set of models that its session simulated with, its
    /// session's and its file's names, its points, and each vector's
    /// position and its real and imaginary parts' bytes, as
    /// `_plots.Plot.vector` gives them.
    type Held<'py> = (
        String,
        String,
        String,
        u64,
        Vec<(usize, Bound<'py, PyBytes>, Bound<'py, PyBytes>)>,
    );

    fn refused(why: impl Into<String>) -> PyErr {
        PyValueError::new_err(why.into())
    }

    /// The data's refusal, a `ValueError`, or the machine's, an `OSError`,
    /// which says nothing of the session.
    fn unread(why: Unread) -> PyErr {
        match why {
            Unread::Data(why) => PyValueError::new_err(why),
            Unread::Io(why) => PyOSError::new_err(why),
        }
    }

    /// The message of `bytes`, which the build wrote or a Python object
    /// serialized in this process, to no limit of buffa's (`build_decode`).
    fn decode_msg<M: Message>(bytes: &[u8], what: &str) -> PyResult<M> {
        build_decode::decode(bytes).map_err(|e| refused(format!("{what} doesn't decode: {e}")))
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
            place.set.clone(),
            place.session.clone(),
            place.file.clone(),
            place.points,
            vectors,
        ))
    }

    /// What `simulation_results` returns: the results, the vectors held, and
    /// the refusal, if any.
    type Decoded<'py> = (Vec<Bound<'py, PyBytes>>, Vec<Held<'py>>, Option<String>);

    /// Each simulation's decoded result, or a read-back's refusal, of one
    /// stage compiled by a PDK's compile program and solved by its solve
    /// program in process (ledare/sim/kernel.py): of `compiled`, the stage's
    /// index, and `simulations`, its file of simulations, from `results`,
    /// each set's directory of sessions, by the set's name. Of each
    /// simulation, in the file's order: where its session's read-backs, of
    /// every seed that the session simulated, found what its netlist states
    /// otherwise, or couldn't be read (`stages::read_backs`), the refusal of
    /// the session named by its member's key, as the call `invocation`'s
    /// (`readback.ReadbackError`'s words), and then no later simulation's;
    /// otherwise, its `SimulationResult`'s bytes, each analysis naming its
    /// plot, by its member's set, its session's directory's name and its
    /// file's, and each series its vector there, found by its bindings'
    /// labels of its fixture's names and its probes (`stages::decoded`). So
    /// it returns `(results, held, refusal)`: the results of the simulations
    /// before the first refused; where `hold`, the vectors that they name,
    /// read of the very plot that their positions were found in, once, for
    /// `_plots.MemoryPlots` to hold, so that the caller may remove the files
    /// once this returns, and none otherwise; and that refusal, or None.
    /// Each plot is read of a private copy of its file, but where `in_place`
    /// says that `results` are directories that the framework itself made
    /// and keeps as they are until this returns. Raises `ValueError` where a
    /// result doesn't decode or isn't its simulation's, and `OSError` where a
    /// file can't be read.
    #[pyfunction]
    #[pyo3(signature = (compiled, simulations, results, invocation, in_place=false, hold=false))]
    fn simulation_results<'py>(
        py: Python<'py>,
        compiled: PathBuf,
        simulations: PathBuf,
        results: Vec<(String, PathBuf)>,
        invocation: &str,
        in_place: bool,
        hold: bool,
    ) -> PyResult<Decoded<'py>> {
        // SAFETY: sessions.py, this private module's only caller, says
        // `in_place` of directories that the framework itself made and keeps
        // as they are until this returns; otherwise each plot is read of a
        // private copy (`copying`). The stages, their sessions and all that
        // is read of them are gone before this returns, but the vectors held,
        // which are copies.
        let stages =
            unsafe { Stages::read(&[compiled], &[simulations], results) }.map_err(unread)?;
        let count = stages
            .simulations()
            .first()
            .map_or(0, |file| file.simulations.len());
        let mut found = Vec::with_capacity(count);
        let mut held = Vec::new();
        for position in 0..count {
            let position = u32::try_from(position).expect("a stage's simulations fit in u32");
            let simulated = stages.simulated(0, position).map_err(unread)?;
            let session = stages
                .session(simulated.member, !in_place)
                .map_err(unread)?;
            let label = format!("{invocation}: session {}", simulated.member.key);
            let problems = match read_backs(simulated.member, &session) {
                Ok(problems) => problems,
                Err(Unread::Data(why)) => {
                    return Ok((found, held, Some(format!("{label}: {why}"))));
                }
                Err(why) => return Err(unread(why)),
            };
            if let Some(why) = refusal(&problems, &label) {
                return Ok((found, held, Some(why)));
            }
            let lookup = Lookup::for_fixture(simulated.fixture, &simulated.simulation.probes)
                .map_err(refused)?;
            // What reading a plot raised, which stops the reader, and is
            // raised in its place.
            let mut failed: Option<PyErr> = None;
            let result = decoded_reading(&simulated, &session, &lookup, |analysis, plot| {
                if hold {
                    match held_of(py, analysis, plot) {
                        Ok(vectors) => held.push(vectors),
                        Err(error) => {
                            failed = Some(error);
                            return Err(Unread::Data(String::new()));
                        }
                    }
                }
                Ok(())
            });
            if let Some(error) = failed {
                return Err(error);
            }
            let result = result.map_err(unread)?;
            found.push(PyBytes::new(py, &result.encode_to_vec()));
        }
        Ok((found, held, None))
    }

    /// Each of `plans`, each a `ledare.sim.Simulation`'s bytes, that the call
    /// `id` planned, of its fixture and condition in `compile_inputs`, a
    /// `CompileInputs`' bytes, as a file of simulations of it alone, a
    /// `StageSimulations`' bytes (`stages::alone`), in order. Raises
    /// `ValueError` where a message doesn't decode or the compile inputs
    /// don't give the call.
    #[pyfunction]
    fn alone<'py>(
        py: Python<'py>,
        compile_inputs: &[u8],
        id: &str,
        plans: Vec<Vec<u8>>,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let inputs = decode_msg::<protocol::CompileInputs>(compile_inputs, "CompileInputs")?;
        let plans = plans
            .iter()
            .map(|bytes| decode_msg::<compile::Simulation>(bytes, "Simulation"))
            .collect::<PyResult<Vec<_>>>()?;
        Ok(stages::alone(&inputs, id, &plans)
            .map_err(refused)?
            .iter()
            .map(|file| PyBytes::new(py, &file.encode_to_vec()))
            .collect())
    }

    /// `files`, each a `StageSimulations`' bytes, as one file of simulations,
    /// each fixture and choice of an estimate once (`stages::batch`). Raises
    /// `ValueError` where a file doesn't decode or names an entry that it
    /// doesn't hold.
    #[pyfunction]
    fn batch<'py>(py: Python<'py>, files: Vec<Vec<u8>>) -> PyResult<Bound<'py, PyBytes>> {
        let files = files
            .iter()
            .map(|bytes| decode_msg::<StageSimulations>(bytes, "StageSimulations"))
            .collect::<PyResult<Vec<_>>>()?;
        let found = stages::batch(&files).map_err(refused)?;
        Ok(PyBytes::new(py, &found.encode_to_vec()))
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
