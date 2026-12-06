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

#[pyo3::pymodule]
mod _plots {
    use std::path::PathBuf;
    use std::sync::Arc;

    use measurement_plots::{Directories, Reference, Unread, copy_values};
    use pyo3::exceptions::{PyOSError, PyValueError};
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use waveforms_read::{Series, Values};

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
}
