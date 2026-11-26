//! `ledare.signoff.voltages._voltages_reading`: the crate
//! `voltages_reading`'s holding of a report before the voltage test judges
//! it (`hold`), which voltages_reading.py gives until the tests' program is
//! Rust (proposals/layout_in_rust.md, step 16i-15, where this binding
//! goes). A judge's binding, which no action's program loads. A report is
//! given as its bytes, and every str as its code points, `encode("utf-8",
//! "surrogatepass")`, so that none raises in crossing; the marks of the
//! copy come back in the Python's order, each a tuple that its kind names
//! first, which the Python makes on its own copy.

#[pyo3::pymodule]
mod _voltages_reading {
    use listing::{Dict, Taken};
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;
    use voltages_reading::{Event, TransientFigure};
    use voltages_report_rust_proto::ledare::VoltagesReport;

    fn report(bytes: &[u8]) -> PyResult<VoltagesReport> {
        buffa::DecodeOptions::new()
            .with_element_memory_limit(usize::MAX)
            .decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("the report doesn't decode: {e}")))
    }

    /// The str of `bytes`, decoded as they were encoded.
    fn text<'py>(py: Python<'py>, bytes: &[u8]) -> PyResult<Bound<'py, PyAny>> {
        PyBytes::new(py, bytes).call_method1("decode", ("utf-8", "surrogatepass"))
    }

    /// The figures that the target gives, by estimate, then figure.
    type Figures = Vec<(Vec<u8>, Vec<(Vec<u8>, f64)>)>;

    /// What the target takes: its declines and its overrides, each `(name,
    /// why)`, and its figures.
    type Taking = (Vec<(Vec<u8>, Vec<u8>)>, Vec<(Vec<u8>, Vec<u8>)>, Figures);

    fn taken((declined, overridden, figures): Taking) -> Taken {
        let mut taken = Taken::default();
        for (name, why) in declined {
            taken.declined.set(&name, why);
        }
        for (name, why) in overridden {
            taken.overridden.set(&name, why);
        }
        for (estimate, given) in figures {
            let mut values = Dict::new();
            for (figure, value) in given {
                values.set(&figure, value);
            }
            taken.figures.set(&estimate, values);
        }
        taken
    }

    /// The target's own figures for its devices' transients, each `(class,
    /// peak, duty, why)`.
    type Transients = Vec<(Vec<u8>, f64, f64, Vec<u8>)>;

    fn transients(given: Transients) -> Dict<TransientFigure> {
        let mut figures = Dict::new();
        for (class, peak, duty, why) in given {
            figures.set(&class, TransientFigure { peak, duty, why });
        }
        figures
    }

    /// An event as the Python makes it: a tuple whose first item names its
    /// kind.
    fn event<'py>(py: Python<'py>, event: &Event) -> PyResult<Bound<'py, PyAny>> {
        Ok(match event {
            Event::Declined { list, at, why } => ("declined", list.field(), *at, text(py, why)?)
                .into_pyobject(py)?
                .into_any(),
            Event::Held {
                list,
                at,
                limit,
                ratio,
                over,
            } => ("held", list.field(), *at, *limit, *ratio, *over)
                .into_pyobject(py)?
                .into_any(),
            Event::Transient {
                at,
                peak,
                duty,
                why,
                met,
            } => ("transient", *at, *peak, *duty, text(py, why)?, *met)
                .into_pyobject(py)?
                .into_any(),
            Event::StaleCleared => ("stale_cleared",).into_pyobject(py)?.into_any(),
            Event::Stated { list, at, why } => ("stated", list.field(), *at, why.as_str())
                .into_pyobject(py)?
                .into_any(),
            Event::Stale { item, why } => ("stale", item.as_str(), why.as_str())
                .into_pyobject(py)?
                .into_any(),
        })
    }

    /// An estimate's issue: its estimate, words, figure and quantity.
    type Issue<'py> = (
        Bound<'py, PyAny>,
        Bound<'py, PyAny>,
        Bound<'py, PyAny>,
        String,
    );

    /// The issues, the problems of the target's own figures, the marks of
    /// the copy, and the key of the KeyError that `cause` raised.
    type Held<'py> = (
        Vec<Issue<'py>>,
        Vec<Bound<'py, PyAny>>,
        Vec<Bound<'py, PyAny>>,
        Option<String>,
    );

    /// `voltages_reading.hold`, of the report's bytes, what the target
    /// takes, and its own figures for its devices' transients.
    #[pyfunction]
    fn hold<'py>(
        py: Python<'py>,
        bytes: &[u8],
        taking: Taking,
        figures: Transients,
    ) -> PyResult<Held<'py>> {
        let held = voltages_reading::hold(&report(bytes)?, &taken(taking), &transients(figures));
        let issues = held
            .issues
            .iter()
            .map(|i| {
                Ok((
                    text(py, &i.estimate)?,
                    text(py, &i.message)?,
                    text(py, &i.figure)?,
                    i.quantity.clone(),
                ))
            })
            .collect::<PyResult<_>>()?;
        let problems = held
            .figure_problems
            .iter()
            .map(|w| text(py, w))
            .collect::<PyResult<_>>()?;
        let events = held
            .events
            .iter()
            .map(|e| event(py, e))
            .collect::<PyResult<_>>()?;
        Ok((issues, problems, events, held.refused))
    }
}
