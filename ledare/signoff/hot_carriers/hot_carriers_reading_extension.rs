//! `ledare.signoff.hot_carriers._hot_carriers_reading`: the crate
//! `hot_carriers_reading`'s verdict, what the target takes of Ledare's
//! estimates (`as_taken`), what it would list (`to_list`), the figures that
//! hold the findings (`applied`) and the summary, which
//! hot_carriers_reading.py gives until the tests' program is Rust
//! (proposals/layout_in_rust.md, step 16i-15, where this binding goes). A
//! judge's binding, which no action's program loads. A report is given as
//! its bytes, and every str as its code points, `encode("utf-8",
//! "surrogatepass")`, so that none raises in crossing; the verdict's marks
//! come back in the Python's order, each a tuple that its kind names
//! first, which the Python makes on its own message.

#[pyo3::pymodule]
mod _hot_carriers_reading {
    use hot_carriers_reading::{DIVISION_BY_ZERO, DivisionByZero, Event};
    use hot_carriers_report_rust_proto::ledare::HotCarriersReport;
    use listing::{Dict, Taken};
    use pool_reading::Listed;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;

    fn report(bytes: &[u8]) -> PyResult<HotCarriersReport> {
        buffa::DecodeOptions::new()
            .with_element_memory_limit(usize::MAX)
            .decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("the report doesn't decode: {e}")))
    }

    /// The str of `bytes`, decoded as they were encoded.
    fn text<'py>(py: Python<'py>, bytes: &[u8]) -> PyResult<Bound<'py, PyAny>> {
        PyBytes::new(py, bytes).call_method1("decode", ("utf-8", "surrogatepass"))
    }

    /// The target's entries, each `(name, why, at_most)`.
    type Entries = Vec<(Vec<u8>, Vec<u8>, Option<f64>)>;

    fn known(entries: Entries) -> Vec<(Vec<u8>, Listed)> {
        entries
            .into_iter()
            .map(|(name, why, at_most)| (name, Listed { why, at_most }))
            .collect()
    }

    /// The figures that the target gives, by estimate, then figure.
    type Figures = Vec<(Vec<u8>, Vec<(Vec<u8>, f64)>)>;

    /// What the target takes: its declines and its overrides, each `(name,
    /// why)`, and its figures.
    fn taken(
        declined: Vec<(Vec<u8>, Vec<u8>)>,
        overridden: Vec<(Vec<u8>, Vec<u8>)>,
        figures: Figures,
    ) -> Taken {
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

    /// An event as the Python makes it: a tuple whose first item names its
    /// kind.
    fn event<'py>(py: Python<'py>, event: &Event) -> PyResult<Bound<'py, PyAny>> {
        Ok(match event {
            Event::Unchecked(why) => ("unchecked", text(py, why)?).into_pyobject(py)?.into_any(),
            Event::Declined { device, which, why } => {
                ("declined", *device, which.field(), text(py, why)?)
                    .into_pyobject(py)?
                    .into_any()
            }
            Event::Own {
                estimate,
                estimated,
                figure,
                unit,
                why,
            } => (
                "own",
                estimate.as_str(),
                *estimated,
                *figure,
                *unit,
                text(py, why)?,
            )
                .into_pyobject(py)?
                .into_any(),
            Event::Floor { device, floor_ua } => {
                ("floor", *device, *floor_ua).into_pyobject(py)?.into_any()
            }
            Event::Hold {
                device,
                which,
                limit,
                point,
            } => {
                let (way, at, ratio, over) = match point {
                    Some((way, at, ratio, over)) => (Some(way.field()), *at, *ratio, *over),
                    None => (None, 0, 0.0, false),
                };
                ("hold", *device, which.field(), *limit, way, at, ratio, over)
                    .into_pyobject(py)?
                    .into_any()
            }
            Event::Known {
                device,
                which,
                why,
                at_most,
            } => ("known", *device, which.field(), text(py, why)?, *at_most)
                .into_pyobject(py)?
                .into_any(),
        })
    }

    /// The verdict's problems, or none where a division raised; its marks;
    /// and the ZeroDivisionError's words, where one raised.
    type Judged<'py> = (
        Vec<Bound<'py, PyAny>>,
        Vec<Bound<'py, PyAny>>,
        Option<&'static str>,
    );

    fn judged<'py>(
        py: Python<'py>,
        found: Result<Vec<Vec<u8>>, DivisionByZero>,
        events: &[Event],
    ) -> PyResult<Judged<'py>> {
        let events = events
            .iter()
            .map(|e| event(py, e))
            .collect::<PyResult<_>>()?;
        Ok(match found {
            Ok(problems) => (
                problems
                    .iter()
                    .map(|w| text(py, w))
                    .collect::<PyResult<_>>()?,
                events,
                None,
            ),
            Err(DivisionByZero) => (Vec::new(), events, Some(DIVISION_BY_ZERO)),
        })
    }

    /// The names and whys of what the target takes, and its figures.
    type Taking = (Vec<(Vec<u8>, Vec<u8>)>, Vec<(Vec<u8>, Vec<u8>)>, Figures);

    /// `hot_carriers_reading.judge`, of the report's bytes, the target's,
    /// the opt-out's reason and the entries' code points, and what the
    /// target takes.
    #[pyfunction]
    fn judge<'py>(
        py: Python<'py>,
        bytes: &[u8],
        target: Vec<u8>,
        no_check: Vec<u8>,
        entries: Entries,
        taking: Taking,
    ) -> PyResult<Judged<'py>> {
        let mut found = report(bytes)?;
        let mut events = Vec::new();
        let (declined, overridden, figures) = taking;
        let verdict = hot_carriers_reading::judge(
            &mut found,
            &target,
            &no_check,
            &known(entries),
            &taken(declined, overridden, figures),
            &mut events,
        );
        judged(py, verdict, &events)
    }

    /// `hot_carriers_reading.as_taken`, of the report's bytes and what the
    /// target takes.
    #[pyfunction]
    fn as_taken<'py>(py: Python<'py>, bytes: &[u8], taking: Taking) -> PyResult<Judged<'py>> {
        let mut found = report(bytes)?;
        let mut events = Vec::new();
        let (declined, overridden, figures) = taking;
        let problems = hot_carriers_reading::as_taken(
            &mut found,
            &taken(declined, overridden, figures),
            &mut events,
        );
        judged(py, problems, &events)
    }

    /// The words to list, or the class and words of what `at_most` raised.
    type Listing<'py> = (
        Option<Bound<'py, PyAny>>,
        Option<(&'static str, &'static str)>,
    );

    /// `hot_carriers_reading.to_list`, of the report's bytes, the entries
    /// and the target's code points: the words, or the class and words of
    /// what `at_most` raised.
    #[pyfunction]
    fn to_list<'py>(
        py: Python<'py>,
        bytes: &[u8],
        entries: Entries,
        target: Vec<u8>,
    ) -> PyResult<Listing<'py>> {
        Ok(
            match hot_carriers_reading::to_list(&report(bytes)?, &known(entries), &target) {
                Ok(words) => (Some(text(py, &words)?), None),
                Err(raised) => (None, Some(raised.python())),
            },
        )
    }

    /// `hot_carriers_reading.applied`, of the report's bytes.
    #[pyfunction]
    fn applied(bytes: &[u8]) -> PyResult<(f64, f64)> {
        Ok(hot_carriers_reading::applied(&report(bytes)?))
    }

    /// `hot_carriers_reading.summary`, of the report's bytes.
    #[pyfunction]
    fn summary(bytes: &[u8]) -> PyResult<String> {
        Ok(hot_carriers_reading::summary(&report(bytes)?))
    }
}
