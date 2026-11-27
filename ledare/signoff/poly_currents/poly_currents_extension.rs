//! `ledare.signoff.poly_currents._poly_currents`: the poly checks' holding
//! of runs of poly to a hazard's figure, of the crate
//! `signoff_poly_currents` (poly_currents.rs's `held`), which
//! poly_currents.py's `held` calls for the conformance test, which measures
//! a fixture of its own (poly.py's `measure_poly_entering`) rather than a
//! block's readings. Each run crosses as poly.py's `_poly` gives it, and
//! each net crosses back as a `PolyNet`'s bytes.

#[pyo3::pymodule]
mod _poly_currents {
    use buffa::Message;
    use em_poly::Run;
    use pyo3::exceptions::{PyValueError, PyZeroDivisionError};
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;

    /// A run, as poly.py's extension gives it: its net; its current per
    /// um, its width, its narrowest and its middle; its state's place among
    /// the states named; its set of resistances and its exit; its shapes;
    /// its holder and the holder's net; its drop, the drop's state's place
    /// (None of none), set and exit; and the judged figures.
    type RunRead = (
        String,
        (f64, f64, f64, f64, f64),
        usize,
        (String, String),
        Vec<String>,
        (String, String),
        (f64, Option<usize>, String, String),
        (Option<f64>, Option<f64>),
    );

    /// A set of resistances' name, as the crate holds it; "" for none, of a
    /// drop that nothing gave.
    fn named(resistances: &str) -> PyResult<&'static str> {
        match resistances {
            "typical" => Ok("typical"),
            "high" => Ok("high"),
            "low" => Ok("low"),
            "" => Ok(""),
            other => Err(PyValueError::new_err(format!(
                "no set of resistances {other:?}"
            ))),
        }
    }

    /// `at`, a state's place, where `ats` names one.
    fn place(at: usize, ats: &[(String, String)]) -> PyResult<usize> {
        if at < ats.len() {
            Ok(at)
        } else {
            Err(PyValueError::new_err(format!(
                "no state {at} of {}",
                ats.len()
            )))
        }
    }

    /// poly_currents.py's `held` (poly_currents.rs): `runs`, by net, their
    /// states named of `ats`, each its state and condition, each net held to
    /// `figure`, `hazard`'s, `least_um` and `drop_mv` of `narrow_poly`'s,
    /// each a `PolyNet`'s bytes. Raises the ZeroDivisionError of a run of no
    /// width, as Python's division did, and a ValueError of a state that
    /// `ats` doesn't name.
    #[pyfunction]
    fn held<'py>(
        py: Python<'py>,
        runs: Vec<RunRead>,
        ats: Vec<(String, String)>,
        hazard: &str,
        figure: f64,
        least_um: f64,
        drop_mv: f64,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let runs = (runs.into_iter())
            .map(|read| {
                let (net, figures, at, by, shapes, holder, drop, judged) = read;
                let (ma_per_um, width_um, narrowest_um, x_um, y_um) = figures;
                let (drop_mv, drop_at, drop_resistances, drop_exit) = drop;
                Ok(Run {
                    net,
                    ma_per_um,
                    width_um,
                    narrowest_um,
                    x_um,
                    y_um,
                    at: place(at, &ats)?,
                    resistances: named(&by.0)?,
                    exit: by.1,
                    shapes,
                    instance: holder.0,
                    instance_net: holder.1,
                    drop_mv,
                    drop_at: drop_at.map(|j| place(j, &ats)).transpose()?,
                    drop_resistances: named(&drop_resistances)?,
                    drop_exit,
                    judged_ma_per_um: judged.0,
                    judged_drop_mv: judged.1,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let nets = signoff_poly_currents::held(&runs, &ats, hazard, figure, least_um, drop_mv)
            .map_err(|raised| PyZeroDivisionError::new_err(raised.words))?;
        Ok((nets.iter())
            .map(|net| PyBytes::new(py, &net.encode_to_vec()))
            .collect())
    }
}
