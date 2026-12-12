// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.sim.waveforms._writer`: test-only Python binding to
//! `waveforms_write::write_columns`, so test helpers can write an Arrow IPC
//! plot file directly without starting a subprocess per plot, and to
//! `sim_label::label`, Ledare's label of a vector, which a plot's vectors are
//! named by.

#[pyo3::pymodule]
mod _writer {
    use std::fs::File;
    use std::path::PathBuf;

    use pyo3::exceptions::{PyOSError, PyValueError};
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use sim_label::Kind;
    use waveforms_write::{Plot, Vector, write_columns};

    /// Ledare's label of the vector of `quantity` of `path`, as a solve
    /// program names a plot's vectors (`sim_label::label`): `v(<path>)` of a
    /// voltage, `i(<path>)` of a current, the components joined by `/`, each
    /// escaped. Raises
    /// `ValueError` where the quantity or the path isn't one.
    #[pyfunction]
    fn label(quantity: &str, path: Vec<String>) -> PyResult<String> {
        sim_label::label(quantity, &path).map_err(|error| PyValueError::new_err(error.to_string()))
    }

    /// Writes `plot`'s Arrow IPC file to `path`, its vectors each a name and
    /// a kind of Ledare's, its unit the kind's (`sim_label::Kind::unit`),
    /// from its columns' native-endian
    /// float64 bytes, in the order of `Plot::columns`: one buffer per vector
    /// for a real plot, or two (real then imaginary) for a complex plot.
    /// Validates the plot and every column before creating `path`, refuses an
    /// existing destination (`File::create_new`) so it cannot truncate a file
    /// that something has mapped, and removes `path` if writing fails after
    /// creation.
    #[pyfunction]
    fn write_plot(
        path: PathBuf,
        name: String,
        complex: bool,
        vectors: Vec<(String, String)>,
        columns: Vec<Bound<'_, PyBytes>>,
    ) -> PyResult<()> {
        if vectors.is_empty() {
            return Err(PyValueError::new_err(format!(
                "the plot {name:?} has no vectors"
            )));
        }
        let vectors = vectors
            .into_iter()
            .map(|(name, kind)| match Kind::parse(&kind) {
                Some(known) => Ok(Vector {
                    name,
                    unit: known.unit().to_string(),
                    kind,
                }),
                None => Err(PyValueError::new_err(format!(
                    "the vector {name:?} is of no kind of Ledare's: {kind:?}"
                ))),
            })
            .collect::<PyResult<Vec<_>>>()?;
        let plot = Plot {
            name,
            complex,
            vectors,
        };
        let width = plot.width();
        if columns.len() != width {
            return Err(PyValueError::new_err(format!(
                "the plot {:?} has {width} columns, and {} were given",
                plot.name,
                columns.len()
            )));
        }
        let mut decoded: Vec<Vec<f64>> = Vec::with_capacity(width);
        let mut expected_points: Option<usize> = None;
        for (index, column) in columns.iter().enumerate() {
            let raw = column.as_bytes();
            if !raw.len().is_multiple_of(8) {
                return Err(PyValueError::new_err(format!(
                    "column {index} has {} bytes, not a multiple of 8",
                    raw.len()
                )));
            }
            let points = raw.len() / 8;
            if let Some(first) = expected_points {
                if points != first {
                    return Err(PyValueError::new_err(format!(
                        "column {index} holds {points} points, where column 0 holds {first}"
                    )));
                }
            } else {
                expected_points = Some(points);
            }
            let mut values = Vec::with_capacity(points);
            for chunk in raw.chunks_exact(8) {
                let mut word = [0u8; 8];
                word.copy_from_slice(chunk);
                values.push(f64::from_ne_bytes(word));
            }
            decoded.push(values);
        }
        let slices: Vec<&[f64]> = decoded.iter().map(Vec::as_slice).collect();
        let file = File::create_new(&path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                pyo3::exceptions::PyFileExistsError::new_err(format!(
                    "creating {}: {error}",
                    path.display()
                ))
            } else {
                PyOSError::new_err(format!("creating {}: {error}", path.display()))
            }
        })?;
        if let Err(error) = write_columns(&plot, &slices, file) {
            let _ = std::fs::remove_file(&path);
            return Err(PyOSError::new_err(error.0));
        }
        Ok(())
    }
}
