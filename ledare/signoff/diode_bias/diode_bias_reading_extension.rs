//! `ledare.signoff.diode_bias._diode_bias_reading`: the crate
//! `diode_bias_reading`'s verdict, what the target takes of Ledare's
//! estimate (`as_taken`) and summary, which diode_bias_reading.py gives
//! until the tests' program is Rust (proposals/layout_in_rust.md, step
//! 16i-15, where this binding goes). A judge's binding, which no action's
//! program loads. The report is given as its bytes; the verdict comes back
//! with its marks, which the Python sets on its own message, as the
//! Python's verdict marked it. What the target takes is given by its
//! names' code points, `encode("utf-8", "surrogatepass")`.

#[pyo3::pymodule]
mod _diode_bias_reading {
    use diode_bias_reading::{Held, Taken};
    use diode_bias_report_rust_proto::ledare::DiodeBiasReport;
    use listing::Dict;
    use pool_reading::Listed;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;

    fn report(bytes: &[u8]) -> PyResult<DiodeBiasReport> {
        buffa::DecodeOptions::new()
            .with_element_memory_limit(usize::MAX)
            .decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("the report doesn't decode: {e}")))
    }

    fn text<'py>(py: Python<'py>, bytes: &[u8]) -> PyResult<Bound<'py, PyAny>> {
        PyBytes::new(py, bytes).call_method1("decode", ("utf-8", "surrogatepass"))
    }

    /// The figures that the target gives, by estimate, then figure.
    type Figures = Vec<(Vec<u8>, Vec<(Vec<u8>, f64)>)>;

    fn taken(declined: Vec<Vec<u8>>, figures: Figures) -> Taken {
        let mut by: Dict<Dict<f64>> = Dict::new();
        for (estimate, given) in figures {
            let mut values = Dict::new();
            for (figure, value) in given {
                values.set(&figure, value);
            }
            by.set(&estimate, values);
        }
        Taken {
            declined: declined.into_iter().collect(),
            figures: by,
        }
    }

    /// Each diode held to the block's figure: its finding's index, limit,
    /// ratio and verdict.
    type Marks = Vec<(usize, f64, f64, bool)>;

    fn marks(held: &[Held]) -> Marks {
        held.iter()
            .map(|h| (h.at, h.limit_v, h.ratio, h.over))
            .collect()
    }

    /// The verdict's problems, why the report is unchecked where the
    /// opt-out marks it, and each diode held to the block's figure.
    type Judged<'py> = (Vec<Bound<'py, PyAny>>, Option<Bound<'py, PyAny>>, Marks);

    /// The target's entries, each `(name, why, at_most)`, its strs' code
    /// points.
    type Entries = Vec<(Vec<u8>, Vec<u8>, Option<f64>)>;

    /// `diode_bias_reading.judge`, of the report's bytes and the code points
    /// of the strs, `encode("utf-8", "surrogatepass")`: the target, the
    /// opt-out's reason, each entry's name and why, and what the target
    /// takes.
    #[pyfunction]
    fn judge<'py>(
        py: Python<'py>,
        bytes: &[u8],
        target: Vec<u8>,
        no_check: Vec<u8>,
        entries: Entries,
        declined: Vec<Vec<u8>>,
        figures: Figures,
    ) -> PyResult<Judged<'py>> {
        let mut found = report(bytes)?;
        let known: Vec<(Vec<u8>, Listed)> = entries
            .into_iter()
            .map(|(name, why, at_most)| (name, Listed { why, at_most }))
            .collect();
        let (verdict, judged) = diode_bias_reading::judge(
            &mut found,
            &target,
            &no_check,
            &known,
            &taken(declined, figures),
        );
        let verdict = verdict
            .iter()
            .map(|w| text(py, w))
            .collect::<PyResult<_>>()?;
        let unchecked = judged.unchecked.map(|w| text(py, &w)).transpose()?;
        Ok((verdict, unchecked, marks(&judged.held)))
    }

    /// `diode_bias_reading.as_taken`, of the report's bytes: its problems,
    /// and each diode held to the block's figure.
    #[pyfunction]
    fn as_taken(
        bytes: &[u8],
        declined: Vec<Vec<u8>>,
        figures: Figures,
    ) -> PyResult<(Vec<String>, Marks)> {
        let mut found = report(bytes)?;
        let (problems, held) = diode_bias_reading::as_taken(&mut found, &taken(declined, figures));
        Ok((problems, marks(&held)))
    }

    /// `diode_bias_reading.summary`, of the report's bytes.
    #[pyfunction]
    fn summary(bytes: &[u8]) -> PyResult<String> {
        Ok(diode_bias_reading::summary(&report(bytes)?))
    }
}
