// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.spec.measurements._plots`: the plots that a measurement type's
//! program reads where an analysis's result names its plot, of the crate
//! `measurement_plots` (plots.rs), for `Result` (measurement_type.py), which
//! gives a vector's values to the type as NumPy arrays of the bytes that
//! this gives. It links `waveforms_read` and names no Arrow type.
//!
//! It is private to the measurement API, which a type's code may not import
//! (its purity test): `Plots` maps the plots' files of the directories that
//! it is given, which is sound only while nothing modifies them, a promise
//! that Python can't make as Rust's `unsafe` does. Its one caller,
//! program.py's `serve`, gives it the results' directories of the program's
//! command line, which the program's contract holds unchanged while it
//! runs (`serve`); and the tests their own directories. A data's error is a
//! `ValueError`, which is the call's; a machine's an `OSError`, which fails
//! the program (protocol.py, `is_transient`).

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
    /// each in its order. Two are equal where their directories are.
    #[pyclass(frozen, eq)]
    #[derive(PartialEq)]
    struct Plots {
        directories: Arc<Directories>,
    }

    #[pymethods]
    impl Plots {
        #[new]
        fn new(results: Vec<PathBuf>, mismatch: Vec<PathBuf>) -> Plots {
            // SAFETY: this module is private to the measurement API, and its
            // one caller, program.py's `serve`, gives it the directories of
            // the program's command line, which the program's contract holds
            // unchanged while it runs: a Bazel action's inputs, which no
            // build changes while the action runs, or directories that a
            // caller that isn't an action keeps as they are until the program
            // has exited (`serve`); the tests give it their own. What this
            // returns lives in the program alone, which reads every plot of it
            // before it exits.
            let directories = unsafe { Directories::new(results, mismatch) };
            Plots {
                directories: Arc::new(directories),
            }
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
    }

    /// An analysis's plot, opened when a vector of it is first read, once.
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
