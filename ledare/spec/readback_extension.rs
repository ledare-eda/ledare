// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.spec._readback`: the check of what ngspice read back of Ledare's
//! estimate of each finger's stress, of the runner's crate's `readback`
//! (ledare/spec/runner/readback.rs), the one implementation, by which a
//! pool's rounds and sign-off's prepared sessions hold a session, and which
//! preparation.py wraps for the sessions simulated in process, the loop of
//! a pool's stages and a sweep's and a test's calls; an extension of its
//! own, private to its package, not the sweep's `_runner`, so that they load
//! none of the runner's other steps. A result's outputs cross as a dict of
//! their bytes by their names, a cell's coefficients as KVTH0, KU0, WKVTH0,
//! WKU0 and SAREF, seeds and counts as a session's uint32 fields, and what
//! the check found as its counts, its scales and its problems. Where the
//! result has no read-back that reads, or another source wrote it, the
//! error is a `ValueError` with the crate's words; a seed or a count that
//! no uint32 holds raises PyO3's `OverflowError` as it crosses, before the
//! check, which preparation.py, which takes a `ValueError` for the
//! read-back's error, passes on as the caller's.

#[pyo3::pymodule]
mod _readback {
    use std::collections::BTreeMap;

    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use spec_runner::readback::{self, Checked, Coefficients};

    /// A cell's coefficients as they cross: KVTH0, KU0, WKVTH0, WKU0 and
    /// SAREF.
    type Crossed = (f64, f64, f64, f64, f64);

    /// What the check found as it crosses back: how many BSIM4 instances
    /// the read-backs read, how many of them took a stress, the scales that
    /// their delvto shows, each once, and each problem.
    type Found = (usize, usize, Vec<f64>, Vec<String>);

    /// The crate's `checked` of a session's result, its `outputs` by their
    /// names, which the source called `read_back` wrote, of each of `seeds`,
    /// with `negated` of a Monte Carlo sample's circuit with every dealt
    /// value negated too, at the scales that its netlist carries, by the
    /// coefficients of `cells`, by cell, and where given, ngspice's counts
    /// held to `mosfets` and `fingers` (`Found`).
    #[pyfunction]
    #[pyo3(signature = (outputs, read_back, seeds, negated, scales, cells, mosfets, fingers))]
    #[allow(clippy::too_many_arguments)]
    fn checked(
        outputs: BTreeMap<String, Bound<'_, PyBytes>>,
        read_back: &str,
        seeds: Vec<u32>,
        negated: bool,
        scales: Vec<f64>,
        cells: BTreeMap<String, Crossed>,
        mosfets: Option<u32>,
        fingers: Option<u32>,
    ) -> PyResult<Found> {
        let outputs: BTreeMap<String, Vec<u8>> = outputs
            .into_iter()
            .map(|(name, raw)| (name, raw.as_bytes().to_vec()))
            .collect();
        let cells: BTreeMap<String, Coefficients> = cells
            .into_iter()
            .map(|(cell, (kvth0, ku0, wkvth0, wku0, reference))| {
                let found = Coefficients {
                    kvth0,
                    ku0,
                    wkvth0,
                    wku0,
                    reference,
                };
                (cell, found)
            })
            .collect();
        let found = readback::checked(
            &outputs, read_back, &seeds, negated, &scales, &cells, mosfets, fingers,
        )
        .map_err(PyValueError::new_err)?;
        Ok((found.instances, found.fingers, found.scales, found.problems))
    }

    /// The crate's error of `problems`, of `session`, where there are any.
    #[pyfunction]
    fn problems(problems: Vec<String>, session: &str) -> Option<String> {
        let found = Checked {
            problems,
            ..Checked::default()
        };
        readback::problems(&found, session)
    }

    /// The seeds whose analyses a result's outputs, by their `names`, hold,
    /// each once, in increasing order.
    #[pyfunction]
    fn seeds(names: Vec<String>) -> Vec<u32> {
        readback::seeds(&names)
    }
}
