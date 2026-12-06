// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.spec.measurements._plots`: the plots that a measurement type's
//! program reads where an analysis's result names its plot, of the crate
//! `measurement_plots` (plots.rs), for `Result` (measurement_type.py), which
//! gives a vector's values to the type as NumPy arrays of the bytes that
//! this gives. It links `waveforms_read` and names no Arrow type.
//!
//! It is private to the measurement API, which a type's code may not name
//! (its purity test refuses `_plots` imported or as an attribute, which
//! detects mistakes and is no boundary: reflection gets past it). A plot is read through a
//! map of its file, which is sound only while nothing modifies the files
//! reached through its directories, a promise that Python can't make as
//! Rust's `unsafe` does: so `Plots` reads each plot of a private copy of its
//! file but where its caller says, by `in_place`, that it keeps every file
//! reached through the directories as it is, which program.py's `serve`
//! alone says, of the directories of the program's command line (and the
//! tests of their own). A data's error is a `ValueError`, which is the
//! call's; a machine's an `OSError`, which `Plots` keeps (`failure`), so
//! that the program fails of it whatever the type did with it.
//!
//! `MemoryPlots` is the other reader behind the same interface
//! (measurement_type.py's `PlotReader`), for a caller in the type's own
//! process (the framework's in-process callers, which read a session's
//! files before they remove them): it holds the vectors that their results
//! name, as bytes that `Plot.vector` would give, reads no file, and refuses
//! what it doesn't hold in `Plots`' words (`measurement_plots::Memory`).

#[pyo3::pymodule]
mod _plots {
    use std::path::PathBuf;
    use std::sync::Arc;

    use measurement_plots::{Directories, Memory, Reference, Unread, copy_values};
    use pyo3::exceptions::{PyOSError, PyValueError};
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use waveforms_read::{Series, Values};

    /// A vector's real and imaginary parts' bytes, as `Plot.vector` gives
    /// them, which `MemoryPlots` holds.
    type Parts = (Py<PyBytes>, Py<PyBytes>);

    /// A plot that `MemoryPlots` is made of: whether its session simulated
    /// with the models that deal mismatch, its session's and its file's
    /// names, its points, and its vectors that results name, each its
    /// position and its parts' bytes.
    type HeldPlot = (
        bool,
        String,
        String,
        u64,
        Vec<(usize, Py<PyBytes>, Py<PyBytes>)>,
    );

    fn raised(why: Unread) -> PyErr {
        match why {
            Unread::Data(why) => PyValueError::new_err(why),
            Unread::Io(why) => PyOSError::new_err(why),
        }
    }

    /// The bytes of `series`' values, each its native-endian float64.
    fn bytes<'py>(py: Python<'py>, series: &Series) -> PyResult<Bound<'py, PyBytes>> {
        PyBytes::new_with(py, series.len() * 8, |into| {
            copy_values(series, into).map_err(PyValueError::new_err)
        })
    }

    /// The results' directories of a program, in which it finds the plots
    /// that its requests name: `results`, of the sessions with the PDK's
    /// models, and `mismatch`, of those with the models that deal mismatch,
    /// each in its order, in the first that holds a plot's session. Each
    /// plot is read of a private copy of its file, but where `in_place`
    /// says that its caller keeps every file reached through them, whatever
    /// links lead to it, unmodified and untruncated while anything read of
    /// them lives. Two are equal where their directories are.
    #[pyclass(frozen, eq)]
    #[derive(PartialEq)]
    struct Plots {
        directories: Arc<Directories>,
    }

    #[pymethods]
    impl Plots {
        #[new]
        #[pyo3(signature = (results, mismatch, *, in_place = false))]
        fn new(results: Vec<PathBuf>, mismatch: Vec<PathBuf>, in_place: bool) -> Plots {
            let directories = if in_place {
                // SAFETY: `in_place` is its caller's word that no file
                // reached through `results` or `mismatch` is modified or
                // truncated while what this returns, or anything read of it,
                // lives. Of this module, private to the measurement API, the
                // one caller that says it is program.py's `serve`, of the
                // directories of the program's command line, of which the
                // program's contract makes that its caller's promise: a Bazel
                // action's inputs, which no build changes while the action
                // runs, links and all, meet it, and a caller that isn't an
                // action meets it with directories that it made and keeps, or
                // copies; the tests say it of their own. What this returns
                // lives in the program alone, which reads every plot of it
                // before it exits.
                unsafe { Directories::new(results, mismatch) }
            } else {
                Directories::copying(results, mismatch)
            };
            Plots {
                directories: Arc::new(directories),
            }
        }

        /// Whether its caller said that the files are kept as they are, so
        /// that its plots are mapped in place and two plots of one reference
        /// hold the same values; a copy of each is made as it is opened
        /// otherwise, and two copies of a file that changed between them
        /// differ.
        #[getter]
        fn in_place(&self) -> bool {
            self.directories.in_place()
        }

        /// The plot that an analysis's result names, unopened: its file
        /// `file` of the session `session`'s directory, of `points` points,
        /// among the directories of the session's models. Raises a
        /// `ValueError` where a name isn't one entry's.
        fn plot(
            &self,
            mismatch_models: bool,
            session: String,
            file: String,
            points: u64,
        ) -> PyResult<Plot> {
            let found = self
                .directories
                .plot(Reference {
                    mismatch_models,
                    session,
                    file,
                    points,
                })
                .map_err(raised)?;
            Ok(Plot { found })
        }

        /// The first failure of the machine's, an `OSError`'s words, that a
        /// read of a plot of these directories met, however the type that
        /// was given it went on; none where none did.
        fn failure(&self) -> Option<String> {
            self.directories.failure().map(str::to_string)
        }
    }

    /// An analysis's plot, opened when a vector of it is first read, once
    /// for the analysis's result that holds it.
    #[pyclass(frozen)]
    struct Plot {
        found: measurement_plots::Plot,
    }

    #[pymethods]
    impl Plot {
        /// The points that its result states, each vector's length.
        #[getter]
        fn points(&self) -> u64 {
            self.found.points()
        }

        /// The values of its vector at `index`: its real part's bytes, and
        /// its imaginary part's of a complex plot, or no bytes of a real
        /// one, each value a native-endian float64; its file opened where
        /// this is its first read. Raises a `ValueError` for what the data
        /// holds wrongly and an `OSError` for what the filesystem fails to
        /// give.
        fn vector<'py>(
            &self,
            py: Python<'py>,
            index: usize,
        ) -> PyResult<(Bound<'py, PyBytes>, Bound<'py, PyBytes>)> {
            Ok(match self.found.vector(index).map_err(raised)? {
                Values::Real(real) => (bytes(py, &real)?, PyBytes::new(py, b"")),
                Values::Complex { real, imaginary } => (bytes(py, &real)?, bytes(py, &imaginary)?),
            })
        }
    }

    /// Refused where `parts`, the vector at `index` of the plot that
    /// `reference` names, aren't the bytes of its points: its real part's a
    /// float64 of each point, and its imaginary part's the same, or none of
    /// a real plot.
    fn sized(py: Python<'_>, reference: &Reference, index: usize, parts: &Parts) -> PyResult<()> {
        let wanted = reference.points.checked_mul(8).ok_or_else(|| {
            PyValueError::new_err(format!(
                "{} of {} has {} points, past what memory holds",
                ledare_literals::quoted(&reference.file),
                ledare_literals::quoted(&reference.session),
                reference.points
            ))
        })?;
        let (real, imaginary) = (
            parts.0.bind(py).as_bytes().len() as u64,
            parts.1.bind(py).as_bytes().len() as u64,
        );
        if real != wanted || (imaginary != 0 && imaginary != wanted) {
            return Err(PyValueError::new_err(format!(
                "vector {index} of {} of {} holds {real} bytes of real parts and {imaginary} \
                 of imaginary ones, where its {} points take {wanted} of each, or none of \
                 imaginary ones of a real plot",
                ledare_literals::quoted(&reference.file),
                ledare_literals::quoted(&reference.session),
                reference.points
            )));
        }
        Ok(())
    }

    /// Whether `one` and `other` are a vector's parts of the same bytes.
    fn same(py: Python<'_>, one: &Parts, other: &Parts) -> bool {
        one.0.bind(py).as_bytes() == other.0.bind(py).as_bytes()
            && one.1.bind(py).as_bytes() == other.1.bind(py).as_bytes()
    }

    /// Plots held in memory, for a caller in the type's own process, which
    /// reads a session's files before it removes them: of each plot that its
    /// results name, by the names that they give it, its points and the
    /// vectors that they name, each its real and imaginary parts' bytes, as
    /// `Plot.vector` gives them, which it gives as they are, copying none.
    /// Made of `held`, each such plot, each vector's parts refused where
    /// they aren't the bytes of its points, or of readers `joined`; what it
    /// holds is never replaced, so that `in_place` says, as of directories
    /// read in place, that two results that name one plot of it hold the
    /// same values, and no read of it fails of the machine (`failure`). It
    /// refuses what it doesn't hold in `Plots`' words, a session, a plot, a
    /// plot of other points, and a vector that its results didn't name as
    /// one that the plot doesn't read. Equal to itself alone.
    #[pyclass(frozen)]
    struct MemoryPlots {
        held: Arc<Memory<Parts>>,
    }

    #[pymethods]
    impl MemoryPlots {
        #[new]
        #[pyo3(signature = (held = Vec::new()))]
        fn new(py: Python<'_>, held: Vec<HeldPlot>) -> PyResult<MemoryPlots> {
            let mut memory = Memory::default();
            for (mismatch_models, session, file, points, vectors) in held {
                let reference = Reference {
                    mismatch_models,
                    session,
                    file,
                    points,
                };
                for (index, real, imaginary) in vectors {
                    let parts = (real, imaginary);
                    sized(py, &reference, index, &parts)?;
                    memory
                        .hold(&reference, index, parts, |one, other| same(py, one, other))
                        .map_err(PyValueError::new_err)?;
                }
            }
            Ok(MemoryPlots {
                held: Arc::new(memory),
            })
        }

        /// What every one of `readers` holds, held by one, sharing their
        /// values' bytes; refused where two hold a vector of one plot of
        /// other values, or a plot of other points.
        #[staticmethod]
        fn joined(py: Python<'_>, readers: Vec<Bound<'_, MemoryPlots>>) -> PyResult<MemoryPlots> {
            let mut memory = Memory::default();
            for reader in &readers {
                for (reference, index, parts) in reader.get().held.vectors() {
                    let shared = (parts.0.clone_ref(py), parts.1.clone_ref(py));
                    memory
                        .hold(&reference, index, shared, |one, other| same(py, one, other))
                        .map_err(PyValueError::new_err)?;
                }
            }
            Ok(MemoryPlots {
                held: Arc::new(memory),
            })
        }

        /// Always: what it holds never changes, so that two plots of one
        /// reference hold the same values.
        #[getter]
        fn in_place(&self) -> bool {
            true
        }

        /// The plot that an analysis's result names, which a read looks up:
        /// its file `file` of the session `session`, of `points` points, of
        /// the session's models. Raises a `ValueError` where a name isn't
        /// one entry's, as `Plots.plot` does.
        fn plot(
            &self,
            mismatch_models: bool,
            session: String,
            file: String,
            points: u64,
        ) -> PyResult<MemoryPlot> {
            let reference = Reference {
                mismatch_models,
                session,
                file,
                points,
            };
            reference.checked().map_err(raised)?;
            Ok(MemoryPlot {
                held: Arc::clone(&self.held),
                reference,
            })
        }

        /// None: nothing of the machine's fails a read of memory.
        fn failure(&self) -> Option<String> {
            None
        }
    }

    /// An analysis's plot of `MemoryPlots`.
    #[pyclass(frozen)]
    struct MemoryPlot {
        held: Arc<Memory<Parts>>,
        reference: Reference,
    }

    #[pymethods]
    impl MemoryPlot {
        /// The points that its result states, each vector's length.
        #[getter]
        fn points(&self) -> u64 {
            self.reference.points
        }

        /// The values of its vector at `index`, as `Plot.vector` gives them,
        /// the bytes that its reader holds. Raises a `ValueError` where its
        /// reader doesn't hold them.
        fn vector<'py>(
            &self,
            py: Python<'py>,
            index: usize,
        ) -> PyResult<(Bound<'py, PyBytes>, Bound<'py, PyBytes>)> {
            let (real, imaginary) = self.held.vector(&self.reference, index).map_err(raised)?;
            Ok((real.bind(py).clone(), imaginary.bind(py).clone()))
        }
    }
}
