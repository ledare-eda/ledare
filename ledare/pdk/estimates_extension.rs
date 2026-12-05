// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.pdk._estimates`: what a block takes of Ledare's estimates, of the
//! crate `estimates` (estimates.rs), the one implementation of
//! estimates.py's `taken`, `own_figure`, `dealt` and `resting`, which
//! estimates.py wraps, and of stress_estimates.py's `cells`, which it
//! wraps; an extension of its own, private to its package, so that
//! estimates.py's importers, ledare/spec/dut and the sweep among them,
//! load no other's (proposals/measurement_api.md, "Passive units'
//! estimates"). An estimate crosses as its `ledare.EstimatePart`'s bytes, a
//! PDK as its descriptor's, the names that a block declines as strs, and its
//! own figures as a dict of numbers, each as the float it holds, or else as
//! its `__float__` gives it, as the crate reaches it: after the names'
//! checks, in the order of their names. An error is a `ValueError` with the
//! crate's words, as estimates.py raised it, of a quantity the caller's
//! `QuantityError`, and of a figure that no float holds the `OverflowError`
//! of its conversion.

#[pyo3::pymodule]
mod _estimates {
    use std::collections::{BTreeMap, BTreeSet};

    use estimate_part_rust_proto::ledare::{DiffusionStress, EstimatePart};
    use estimates::Error;
    use pdk_rust_proto::ledare::Pdk;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyType};
    use simulation_rust_proto::ledare::Simulation;

    /// An exception of `class`, the caller's, of `words`.
    fn of_class(class: &Bound<'_, PyType>, words: String) -> PyErr {
        match class.call1((words,)) {
            Ok(made) => PyErr::from_value(made),
            Err(failed) => failed,
        }
    }

    /// The Python error of `error`: the caller's `quantity_error` of a
    /// quantity, a `ValueError` of every other.
    fn raised(quantity_error: &Bound<'_, PyType>, error: Error) -> PyErr {
        match error {
            Error::Quantity(words) => of_class(quantity_error, words),
            Error::Estimate(words) | Error::Pdk(words) | Error::Decode(words) => {
                PyValueError::new_err(words)
            }
        }
    }

    fn decoded(estimated: &[Bound<'_, PyBytes>]) -> PyResult<Vec<EstimatePart>> {
        estimated
            .iter()
            .map(|bytes| {
                build_decode::decode::<EstimatePart>(bytes.as_bytes())
                    .map_err(|e| PyValueError::new_err(format!("an estimate doesn't decode: {e}")))
            })
            .collect()
    }

    /// The block's own figures, `overrides`, as floats, once what it takes
    /// of `estimated` passes `taken`: its names' checks first, then each
    /// figure in the order of their names, as the float it holds (a float
    /// subclass's value) or else its `__float__`, when the check reaches it,
    /// so that an int past a float's range raises `OverflowError` there; no
    /// figure is converted before the names are checked.
    fn figures(
        estimated: &[EstimatePart],
        declined: &BTreeSet<String>,
        overrides: BTreeMap<String, Bound<'_, PyAny>>,
        quantity_error: &Bound<'_, PyType>,
    ) -> PyResult<BTreeMap<String, f64>> {
        let names = overrides.keys().cloned().collect();
        estimates::taken_names(estimated, declined, &names)
            .map_err(|error| raised(quantity_error, error))?;
        let mut found = BTreeMap::new();
        for (name, value) in overrides {
            let figure: f64 = value.extract()?;
            estimates::taken_figure(&name, figure)
                .map_err(|error| raised(quantity_error, error))?;
            found.insert(name, figure);
        }
        Ok(found)
    }

    /// Raises `ValueError` unless what a block takes of `estimated`, the
    /// estimates that a run loaded, is of them: each of `declined` and of
    /// `overrides`, its own figures, one of them, none both, and each figure
    /// above 0.
    #[pyfunction]
    fn taken(
        estimated: Vec<Bound<'_, PyBytes>>,
        declined: BTreeSet<String>,
        overrides: BTreeMap<String, Bound<'_, PyAny>>,
        quantity_error: &Bound<'_, PyType>,
    ) -> PyResult<()> {
        figures(&decoded(&estimated)?, &declined, overrides, quantity_error).map(|_| ())
    }

    /// The figure of `estimate` in the unit in which a block or a sweep
    /// gives its own in its place: a mismatch's coefficient in % um, a
    /// stress's scale 1; raises `ValueError` for an estimate of neither, and
    /// `quantity_error` for a coefficient that doesn't convert.
    #[pyfunction]
    fn own_figure(
        estimate: Bound<'_, PyBytes>,
        quantity_error: &Bound<'_, PyType>,
    ) -> PyResult<f64> {
        let estimate = decoded(std::slice::from_ref(&estimate))?;
        estimates::own_figure(&estimate[0]).map_err(|error| raised(quantity_error, error))
    }

    /// `estimated`, estimates of a mismatch, as a Monte Carlo sample's
    /// netlist deals them, in their order: each one's name, cell, varied
    /// parameter, counting parameter and scale in the netlists' unit of
    /// length, `length_unit_m`, None where the block declines it; raises as
    /// `taken` does, then `ValueError` for an estimate of no mismatch or a
    /// unit not above 0, and `quantity_error` for a coefficient that doesn't
    /// convert.
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn dealt(
        length_unit_m: f64,
        estimated: Vec<Bound<'_, PyBytes>>,
        declined: BTreeSet<String>,
        overrides: BTreeMap<String, Bound<'_, PyAny>>,
        quantity_error: &Bound<'_, PyType>,
    ) -> PyResult<Vec<(String, String, String, String, Option<f64>)>> {
        let estimated = decoded(&estimated)?;
        let overrides = figures(&estimated, &declined, overrides, quantity_error)?;
        let found = estimates::dealt(length_unit_m, &estimated, &declined, &overrides)
            .map_err(|error| raised(quantity_error, error))?;
        Ok(found
            .into_iter()
            .map(|dealt| {
                (
                    dealt.name,
                    dealt.cell,
                    dealt.parameter,
                    dealt.parallel,
                    dealt.scale,
                )
            })
            .collect())
    }

    /// The cells of the descriptor `pdk`'s MOSFETs, of its bytes, that
    /// `stresses` shift, each an estimate's name and its `stress`'s bytes,
    /// each cell with its polarity, "nmos" or "pmos", and its coefficients,
    /// KVTH0, KU0, WKVTH0, WKU0 and SAREF, in the order of the estimates'
    /// names and of their classes; raises `pdk_error` of a class that the
    /// descriptor doesn't have, `ValueError` of a polarity of neither MOSFET
    /// and of a cell that two shift, and `quantity_error` of a coefficient
    /// of another dimension.
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn stress_cells(
        pdk: Bound<'_, PyBytes>,
        stresses: Vec<(String, Bound<'_, PyBytes>)>,
        pdk_error: &Bound<'_, PyType>,
        quantity_error: &Bound<'_, PyType>,
    ) -> PyResult<Vec<(String, &'static str, f64, f64, f64, f64, f64)>> {
        let pdk = build_decode::decode::<Pdk>(pdk.as_bytes())
            .map_err(|e| PyValueError::new_err(format!("the descriptor doesn't decode: {e}")))?;
        let mut given = BTreeMap::new();
        for (name, stress) in stresses {
            let stress = build_decode::decode::<DiffusionStress>(stress.as_bytes())
                .map_err(|e| PyValueError::new_err(format!("a stress doesn't decode: {e}")))?;
            given.insert(name, stress);
        }
        let found = estimates::stress_cells(&pdk, &given).map_err(|error| match error {
            Error::Pdk(words) => of_class(pdk_error, words),
            other => raised(quantity_error, other),
        })?;
        Ok(found
            .into_iter()
            .map(|(cell, polarity, c)| {
                (
                    cell,
                    polarity.name(),
                    c.kvth0,
                    c.ku0,
                    c.wkvth0,
                    c.wku0,
                    c.reference,
                )
            })
            .collect())
    }

    /// Where a unit of `cell`'s spread rests on a mismatch of Ledare's
    /// choosing, in the words that the results give it, of the descriptor
    /// `pdk`'s bytes and its simulator's configuration, `simulation`'s, as
    /// the block takes `estimated`: `declined`, and
    /// `overridden`, the names of those that it gives its own figures for;
    /// empty where the PDK's models alone deal it. Raises `ValueError` for
    /// an estimate of the cell that states no firmness.
    #[pyfunction]
    fn resting(
        pdk: Bound<'_, PyBytes>,
        simulation: Bound<'_, PyBytes>,
        cell: &str,
        estimated: Vec<Bound<'_, PyBytes>>,
        declined: BTreeSet<String>,
        overridden: BTreeSet<String>,
    ) -> PyResult<String> {
        let pdk = build_decode::decode::<Pdk>(pdk.as_bytes())
            .map_err(|e| PyValueError::new_err(format!("the descriptor doesn't decode: {e}")))?;
        let simulation =
            build_decode::decode::<Simulation>(simulation.as_bytes()).map_err(|e| {
                PyValueError::new_err(format!("the simulator's configuration doesn't decode: {e}"))
            })?;
        estimates::resting_of_cell(
            &pdk,
            &simulation,
            cell,
            &decoded(&estimated)?,
            &declined,
            &overridden,
        )
        .map_err(|error| PyValueError::new_err(error.to_string()))
    }
}
