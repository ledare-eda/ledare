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
//!
//! And it binds the driver of a PDK's two programs (ledare/sim/driver.rs,
//! `sim_driver`) for kernel.py, the in-process callers' adapter, which
//! sessions.py's batch and compile_rust.py's calls run: `compile_batch`, `solve`
//! and `execute`, each the driver's, with kernel.py's classes of a failed
//! simulation and a deadline passed (`Classes`), which it raises of the
//! programs' exits, as the adapter in Python raised them. It waits on the
//! programs without the GIL, running Python's signal handlers as it waits
//! (`Signals`): the exception that one raises, as `KeyboardInterrupt`, stops
//! the program, killed and reaped, and is raised, as Python's
//! `subprocess.run` raised it in the adapter's place
//! (decisions/netlists_and_simulation.md, "In-process callers drive a PDK's
//! two programs through a driver in Rust, ...").

#[pyo3::pymodule]
mod _decode {
    use std::collections::BTreeSet;
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    use buffa::Message;
    use circuit_rust_proto::ledare::Package;
    use measurement_plots::copy_values;
    use pyo3::exceptions::{PyKeyboardInterrupt, PyOSError, PyValueError};
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyDict, PyType};
    use sim_driver::{self as driver, Batch, Batched, Simulator, Solving};
    use simulations_rust_proto::ledare::sim::StageSimulations;
    use spec_decode::lookup::{
        Lookup, fixture_view_of as rust_fixture_view_of, probed as rust_probed,
    };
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
    /// which says nothing of the session; of a simulation that its session
    /// records as failed, which `simulation_results` raises as
    /// kernel.py's `SimulationError` (`failed`), a `ValueError` where any
    /// other reader reaches it.
    fn unread(why: Unread) -> PyErr {
        match why {
            Unread::Data(why) | Unread::Failed(why) => PyValueError::new_err(why),
            Unread::Io(why) => PyOSError::new_err(why),
        }
    }

    /// kernel.py's `SimulationError` of `why`, of a simulation that its
    /// session records as failed, as a session that failed raised it before
    /// a session recorded its failure (proposals/done/looks.md, "What reads it").
    fn failed(py: Python<'_>, why: String) -> PyErr {
        match py
            .import("ledare.sim.kernel")
            .and_then(|kernel| kernel.getattr("SimulationError"))
        {
            Ok(class) => match class.call1((why,)) {
                Ok(error) => PyErr::from_value(error),
                Err(error) => error,
            },
            Err(error) => error,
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

    /// Every vector that `analysis`' series name, each once, in order: a
    /// probe's, and each node's of a reading's (`ProbedResult.terms`).
    fn named_vectors(analysis: &protocol::AnalysisResult) -> PyResult<BTreeSet<usize>> {
        let mut series: Vec<&protocol::Series> = Vec::new();
        series.extend(analysis.sweep.as_option());
        for named in analysis.voltages.iter().chain(&analysis.currents) {
            series.extend(named.values.as_option());
        }
        for probed in &analysis.probes {
            series.extend(probed.values.as_option());
            series.extend(
                probed
                    .terms
                    .iter()
                    .filter_map(|term| term.values.as_option()),
            );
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
    /// and keeps as they are until this returns. Of a pool's later stage,
    /// `earlier` gives each stage before it, its index and its file of
    /// simulations, in order, whose sessions its members may name, and
    /// `results` each set's directories of every stage, together, in the
    /// stages' order (`result_directories` in ledare/spec/simulation.bzl).
    /// Raises `ValueError` where a result doesn't decode or isn't its
    /// simulation's, kernel.py's `SimulationError` where its session records
    /// an analysis of a simulation as failed, in ngspice's words
    /// (`stages::failure`), and `OSError` where a file can't be read.
    #[pyfunction]
    #[pyo3(signature = (compiled, simulations, results, invocation, in_place=false, hold=false, earlier=vec![]))]
    #[allow(clippy::too_many_arguments)]
    fn simulation_results<'py>(
        py: Python<'py>,
        compiled: PathBuf,
        simulations: PathBuf,
        results: Vec<(String, PathBuf)>,
        invocation: &str,
        in_place: bool,
        hold: bool,
        earlier: Vec<(PathBuf, PathBuf)>,
    ) -> PyResult<Decoded<'py>> {
        let stage = earlier.len();
        let (mut indexes, mut files): (Vec<PathBuf>, Vec<PathBuf>) = earlier.into_iter().unzip();
        indexes.push(compiled);
        files.push(simulations);
        // SAFETY: sessions.py, this private module's only caller, says
        // `in_place` of directories that the framework itself made and keeps
        // as they are until this returns; otherwise each plot is read of a
        // private copy (`copying`). The stages, their sessions and all that
        // is read of them are gone before this returns, but the vectors held,
        // which are copies.
        let stages = unsafe { Stages::read(&indexes, &files, results) }.map_err(unread)?;
        let count = stages
            .simulations()
            .get(stage)
            .map_or(0, |file| file.simulations.len());
        let stage = u32::try_from(stage).expect("a pool's stages fit in u32");
        let mut found = Vec::with_capacity(count);
        let mut held = Vec::new();
        for position in 0..count {
            let position = u32::try_from(position).expect("a stage's simulations fit in u32");
            let simulated = stages.simulated(stage, position).map_err(unread)?;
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
            let result = match result {
                Err(Unread::Failed(why)) => return Err(self::failed(py, why)),
                found => found.map_err(unread)?,
            };
            found.push(PyBytes::new(py, &result.encode_to_vec()));
        }
        Ok((found, held, None))
    }

    /// Each of `plans`, each a `ledare.sim.Simulation`'s bytes, that the call
    /// `id` planned, with its name of `names` (`Planned.names`), of its
    /// fixture and condition in `compile_inputs`, a `CompileInputs`' bytes,
    /// as a file of simulations of it alone, a `StageSimulations`' bytes
    /// (`stages::alone`), in order. Raises `ValueError` where a message
    /// doesn't decode, the compile inputs don't give the call, or the names
    /// aren't the plans' (`stages::names`).
    #[pyfunction]
    fn alone<'py>(
        py: Python<'py>,
        compile_inputs: &[u8],
        id: &str,
        plans: Vec<Vec<u8>>,
        names: Vec<String>,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let inputs = decode_msg::<protocol::CompileInputs>(compile_inputs, "CompileInputs")?;
        let plans = plans
            .iter()
            .map(|bytes| decode_msg::<compile::Simulation>(bytes, "Simulation"))
            .collect::<PyResult<Vec<_>>>()?;
        Ok(stages::alone(&inputs, id, &plans, &names)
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

    /// The classes that kernel.py raises of a simulation that doesn't
    /// compile or a session that fails, `SimulationError`, and of a deadline
    /// passed, `SimulationTimeout`, which each call of the driver is given,
    /// so that the classes stay kernel.py's own and the driver holds none.
    type Classes<'py> = (Bound<'py, PyType>, Bound<'py, PyType>);

    /// `error`, the driver's, raised as the adapter in Python raised it: a
    /// failed simulation or session and a deadline passed of `classes`, in
    /// the program's words; a refusal `ValueError`; the machine's `OSError`;
    /// and the driver's own I/O, of a file or of a program that doesn't
    /// start, `OSError` of its errno, its words and its file, which Python
    /// makes the errno's own class, as `FileNotFoundError`, as Python's own
    /// I/O raised it.
    fn driven(error: driver::Error, classes: &Classes<'_>) -> PyErr {
        match error {
            // The driver stops only where `Signals` says so, which raises
            // its handler's exception in this one's place.
            driver::Error::Interrupted => PyKeyboardInterrupt::new_err(()),
            driver::Error::Failed(why) => PyErr::from_type(classes.0.clone(), why),
            driver::Error::TimedOut(why) => PyErr::from_type(classes.1.clone(), why),
            driver::Error::Refused(why) => PyValueError::new_err(why),
            driver::Error::Machine(why) => PyOSError::new_err(why),
            driver::Error::Io { error, path } => match error.raw_os_error() {
                Some(code) => {
                    // Rust's words of an errno are the C library's, as
                    // Python's are, but for the code that they end with.
                    let text = error.to_string();
                    let words = text
                        .strip_suffix(&format!(" (os error {code})"))
                        .unwrap_or(&text)
                        .to_owned();
                    PyOSError::new_err((code, words, path.into_os_string()))
                }
                None => PyOSError::new_err(format!("{}: {error}", path.display())),
            },
        }
    }

    /// A failure of a batch's session: the driver's, or what the caller's
    /// `solve` raised, which is raised as it is.
    enum Failure {
        Driver(driver::Error),
        Python(PyErr),
    }

    impl From<driver::Error> for Failure {
        fn from(error: driver::Error) -> Failure {
            Failure::Driver(error)
        }
    }

    impl From<PyErr> for Failure {
        fn from(error: PyErr) -> Failure {
            Failure::Python(error)
        }
    }

    impl Failure {
        fn raised(self, signals: &mut Signals, classes: &Classes<'_>) -> PyErr {
            match self {
                Failure::Driver(error) => signals.raised(error, classes),
                Failure::Python(error) => error,
            }
        }
    }

    /// The caller's signals, which the driver asks after as a program runs
    /// (`sim_driver::ASK_EVERY`): Python's handlers run, in its main thread,
    /// and the exception that the first to raise raises stops the driver,
    /// which kills and reaps the program, and is raised in its place, as
    /// `subprocess.run` raised it.
    #[derive(Default)]
    struct Signals {
        raised: Option<PyErr>,
    }

    impl Signals {
        /// Whether a handler raised, which runs each handler due.
        fn stop(&mut self) -> bool {
            Python::attach(|py| match py.check_signals() {
                Ok(()) => false,
                Err(error) => {
                    self.raised = Some(error);
                    true
                }
            })
        }

        /// `error`, the driver's, raised: the handler's exception where it
        /// stopped the driver, and as `driven` says otherwise.
        fn raised(&mut self, error: driver::Error, classes: &Classes<'_>) -> PyErr {
            match (error, self.raised.take()) {
                (driver::Error::Interrupted, Some(raised)) => raised,
                (error, _) => driven(error, classes),
            }
        }
    }

    /// `value` as an f-string spells it in a command line, `str` of it, as
    /// the adapter in Python spelled each argument.
    fn spelled(value: &Bound<'_, PyAny>) -> PyResult<OsString> {
        value.str()?.extract()
    }

    /// The pairs of `environment`, a mapping, each spelled, in its order.
    fn pairs(environment: &Bound<'_, PyAny>) -> PyResult<Vec<(OsString, OsString)>> {
        environment
            .call_method0("items")?
            .try_iter()?
            .map(|item| {
                let (name, value): (Bound<'_, PyAny>, Bound<'_, PyAny>) = item?.extract()?;
                Ok((spelled(&name)?, spelled(&value)?))
            })
            .collect()
    }

    /// A PDK's simulator, as kernel.py's `Simulator` gives it.
    fn simulator(
        compile: OsString,
        arguments: Vec<OsString>,
        solve: OsString,
        sets: Vec<(String, PathBuf)>,
    ) -> Simulator {
        Simulator {
            compile,
            arguments,
            solve,
            sets,
        }
    }

    /// What `compile_batch` and `execute` give of a batch: its file of
    /// simulations, its index, each set's directory of sessions and of their
    /// requests, by the set's name, in the simulator's order, and each set's
    /// sessions, each its name and its plots' files, by the set's name.
    type Listed<'py> = (
        PathBuf,
        PathBuf,
        Vec<(String, PathBuf)>,
        Vec<(String, PathBuf)>,
        Bound<'py, PyDict>,
    );

    fn listed(py: Python<'_>, batch: Batch) -> PyResult<Listed<'_>> {
        let sessions = PyDict::new(py);
        for (name, found) in &batch.sessions {
            let found: Vec<(OsString, Vec<OsString>)> = found
                .iter()
                .map(|session| (session.name.clone(), session.plots.clone()))
                .collect();
            sessions.set_item(name, found)?;
        }
        Ok((
            batch.simulations,
            batch.index,
            batch.results,
            batch.requests,
            sessions,
        ))
    }

    /// Compiles `simulations`, a `StageSimulations`' bytes, as a pool's first
    /// stage, with the simulator's compile program, `compile`, given
    /// `arguments` and each set of `sets`, into `directory`, an empty
    /// directory of the caller's (`sim_driver::compile`): the batch, each
    /// set's directory of sessions not yet made, and each set's sessions
    /// (`Listed`). Raises the first of `classes` where a simulation doesn't
    /// compile, in the compile program's words, and as `driven` says
    /// otherwise.
    #[pyfunction]
    #[pyo3(signature = (simulations, compile, arguments, solve, sets, directory, classes))]
    #[allow(clippy::too_many_arguments)]
    fn compile_batch<'py>(
        py: Python<'py>,
        simulations: &[u8],
        compile: OsString,
        arguments: Vec<OsString>,
        solve: OsString,
        sets: Vec<(String, PathBuf)>,
        directory: PathBuf,
        classes: Classes<'py>,
    ) -> PyResult<Listed<'py>> {
        let given = simulator(compile, arguments, solve, sets);
        let mut signals = Signals::default();
        let outcome =
            py.detach(|| driver::compile(simulations, &given, &directory, &mut || signals.stop()));
        listed(
            py,
            outcome.map_err(|error| signals.raised(error, &classes))?,
        )
    }

    /// Solves `request`, a session's request's bytes in the simulator's
    /// format, with the solve program `program` on the models in
    /// `model_root`, with `ngspice` in `environment` and, given one, within
    /// `timeout` seconds, into `directory`, writing its protobuf and each of
    /// `plots`, its plots' files (`sim_driver::solve_request`), the request
    /// written in a directory of its own in `temporary`, the caller's
    /// temporary directory, Python's `tempfile.gettempdir()`; gives the
    /// protobuf's bytes. Raises the second of `classes` past the deadline,
    /// the first where the session fails, and as `driven` says otherwise.
    #[pyfunction]
    #[pyo3(signature = (request, plots, model_root, ngspice, environment, timeout, directory, program, temporary, classes))]
    #[allow(clippy::too_many_arguments)]
    fn solve<'py>(
        py: Python<'py>,
        request: &[u8],
        plots: Vec<OsString>,
        model_root: PathBuf,
        ngspice: Bound<'py, PyAny>,
        environment: Bound<'py, PyAny>,
        timeout: Option<Bound<'py, PyAny>>,
        directory: PathBuf,
        program: OsString,
        temporary: PathBuf,
        classes: Classes<'py>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let ngspice = spelled(&ngspice)?;
        let environment = pairs(&environment)?;
        let timeout = timeout.as_ref().map(spelled).transpose()?;
        let solving = Solving {
            request: Path::new(""),
            plots: &plots,
            model_root: &model_root,
            ngspice: &ngspice,
            environment: &environment,
            timeout: timeout.as_deref(),
            directory: &directory,
            program: &program,
        };
        let mut signals = Signals::default();
        let outcome = py.detach(|| {
            driver::solve_request(request, &solving, &temporary, &mut || signals.stop())
        });
        let written = outcome.map_err(|error| signals.raised(error, &classes))?;
        Ok(PyBytes::new(py, &written))
    }

    /// Compiles `simulations` with the simulator's compile program once, as
    /// `compile_batch` does, and solves each of its sessions' requests with its
    /// solve program, `program`, on its set's models, of `sets`, each with
    /// `ngspice` in `environment` within `timeout` seconds, into
    /// `directory`, its caller's, an empty directory
    /// (`sim_driver::execute`). Where `solve` is given, the caller's own, it
    /// solves each session in the driver's place, called as the adapter in
    /// Python called it: `solve(request, plots, model_root, ngspice,
    /// environment, timeout=timeout, directory=<directory>/<set>/<session>,
    /// program=program)`, each object the very one that this was given,
    /// holding the GIL, and what it raises is raised; where it isn't, the
    /// driver solves each, and gives each session's protobuf's bytes to
    /// `decoded`, which decodes them as `kernel.solve` does, before the next
    /// session, so that a session missing its protobuf, or whose protobuf
    /// doesn't decode, raises as `kernel.solve` raises. Gives the batch
    /// (`Listed`); raises as `compile_batch` and `solve` do, and a failure
    /// leaves the sessions solved before it.
    #[pyfunction]
    #[pyo3(signature = (simulations, compile, arguments, program, sets, ngspice, environment, timeout, directory, solve, decoded, classes))]
    #[allow(clippy::too_many_arguments)]
    fn execute<'py>(
        py: Python<'py>,
        simulations: &[u8],
        compile: OsString,
        arguments: Vec<OsString>,
        program: Bound<'py, PyAny>,
        sets: Vec<(String, Bound<'py, PyAny>)>,
        ngspice: Bound<'py, PyAny>,
        environment: Bound<'py, PyAny>,
        timeout: Option<Bound<'py, PyAny>>,
        directory: Bound<'py, PyAny>,
        solve: Option<Bound<'py, PyAny>>,
        decoded: Bound<'py, PyAny>,
        classes: Classes<'py>,
    ) -> PyResult<Listed<'py>> {
        let given = simulator(
            compile,
            arguments,
            program.extract()?,
            sets.iter()
                .map(|(name, model_root)| Ok((name.clone(), model_root.extract()?)))
                .collect::<PyResult<_>>()?,
        );
        let path: PathBuf = directory.extract()?;
        let mut signals = Signals::default();
        let batch =
            py.detach(|| driver::compile(simulations, &given, &path, &mut || signals.stop()));
        let batch = batch.map_err(|error| signals.raised(error, &classes))?;
        let solved = match solve {
            None => {
                let ngspice = spelled(&ngspice)?;
                let environment = pairs(&environment)?;
                let timeout = timeout.as_ref().map(spelled).transpose()?;
                let decoded = decoded.unbind();
                py.detach(|| {
                    driver::solved(&batch, &given, |session: Batched<'_>| {
                        driver::solve(
                            &Solving {
                                request: session.request,
                                plots: &session.session.plots,
                                model_root: session.model_root,
                                ngspice: &ngspice,
                                environment: &environment,
                                timeout: timeout.as_deref(),
                                directory: session.directory,
                                program: &given.solve,
                            },
                            &mut || signals.stop(),
                        )?;
                        // The session's protobuf, read and decoded as
                        // `kernel.solve` reads and decodes it.
                        let path = session.directory.join(driver::SESSION);
                        let written = std::fs::read(&path)
                            .map_err(|error| driver::Error::Io { error, path })?;
                        Python::attach(|py| {
                            decoded
                                .bind(py)
                                .call1((PyBytes::new(py, &written),))
                                .map(drop)
                        })
                        .map_err(Failure::Python)
                    })
                })
            }
            Some(solve) => driver::solved(&batch, &given, |session: Batched<'_>| {
                let request =
                    std::fs::read(session.request).map_err(|error| driver::Error::Io {
                        error,
                        path: session.request.to_owned(),
                    })?;
                let keywords = PyDict::new(py);
                keywords.set_item("timeout", timeout.as_ref())?;
                keywords.set_item(
                    "directory",
                    directory.call_method1(
                        "joinpath",
                        (session.name, session.session.name.as_os_str()),
                    )?,
                )?;
                keywords.set_item("program", &program)?;
                solve.call(
                    (
                        PyBytes::new(py, &request),
                        session.session.plots.clone(),
                        &sets[session.set].1,
                        &ngspice,
                        &environment,
                    ),
                    Some(&keywords),
                )?;
                Ok(())
            }),
        };
        solved.map_err(|failure: Failure| failure.raised(&mut signals, &classes))?;
        listed(py, batch)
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
    /// `probes`, a reading of a diode's terminal of its diffusion's side
    /// alone, by `pdk`'s diode classes, a serialized PDK descriptor, where
    /// it is given, as the runner's planning reads it
    /// (`spec_decode::lookup::fixture_view_of`).
    #[pyfunction]
    #[pyo3(signature = (fixture, probes=vec![], pdk=None))]
    fn fixture_view<'py>(
        py: Python<'py>,
        fixture: &[u8],
        probes: Vec<String>,
        pdk: Option<&[u8]>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let fixture = decode_msg::<compile::Fixture>(fixture, "Fixture")?;
        let pdk = pdk
            .map(|bytes| decode_msg::<pdk_rust_proto::ledare::Pdk>(bytes, "Pdk"))
            .transpose()?;
        let view = rust_fixture_view_of(&fixture, &probes, pdk.as_ref()).map_err(refused)?;
        Ok(PyBytes::new(py, &view.encode_to_vec()))
    }
}
