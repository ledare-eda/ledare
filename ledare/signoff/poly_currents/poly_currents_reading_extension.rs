//! `ledare.signoff.poly_currents._poly_currents_reading`: the crate
//! `poly_currents_reading`'s verdict (`judge`), what the target takes of
//! Ledare's estimates (`as_taken`), the shortfalls against what it lists
//! (`known_problems`), and the words of a run, a net and the report
//! (`describe_run`, `describe`, `summary`), which poly_currents_reading.py
//! gives until the tests' program is Rust (proposals/layout_in_rust.md, step
//! 16i-15, where this binding goes). A judge's binding, which no action's
//! program loads. A message is given as its bytes, and every str as its
//! code points, `encode("utf-8", "surrogatepass")`, so that none raises in
//! crossing; the verdict's marks come back in the Python's order, each a
//! tuple that its kind names first, which the Python makes on its own
//! message; and what the Python raised comes back as its class and words,
//! a KeyError's key as the str of its code points.

#[pyo3::pymodule]
mod _poly_currents_reading {
    use std::collections::HashSet;

    use listing::{Bytes, Dict, Taken};
    use poly_currents_reading::{Event, Raised};
    use poly_currents_report_rust_proto::ledare::{PolyCurrentsReport, PolyNet, PolyRun};
    use pool_reading::Listed;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;

    /// tolerances.py's `STATIC_RELTOL`, as the crate holds it, which a test
    /// holds to it.
    #[pymodule_init]
    fn init(module: &Bound<'_, PyModule>) -> PyResult<()> {
        module.add("STATIC_RELTOL", poly_currents_reading::STATIC_RELTOL)
    }

    fn decoded<M: buffa::Message + Default>(bytes: &[u8], what: &str) -> PyResult<M> {
        buffa::DecodeOptions::new()
            .with_element_memory_limit(usize::MAX)
            .decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("the {what} doesn't decode: {e}")))
    }

    fn report(bytes: &[u8]) -> PyResult<PolyCurrentsReport> {
        decoded(bytes, "report")
    }

    /// The str of `bytes`, decoded as they were encoded.
    fn text<'py>(py: Python<'py>, bytes: &[u8]) -> PyResult<Bound<'py, PyAny>> {
        PyBytes::new(py, bytes).call_method1("decode", ("utf-8", "surrogatepass"))
    }

    fn texts<'py>(py: Python<'py>, words: &[Bytes]) -> PyResult<Vec<Bound<'py, PyAny>>> {
        words.iter().map(|w| text(py, w)).collect()
    }

    /// The target's entries, each `(name, why, at_most, typed)`, `typed`
    /// whether its pin is None or a float.
    type Entries = Vec<(Bytes, Bytes, Option<f64>, bool)>;

    /// The entries, and the items of those whose pins aren't floats.
    fn known(entries: Entries) -> (Vec<(Bytes, Listed)>, HashSet<Bytes>) {
        let untyped = entries
            .iter()
            .filter(|(_, _, _, typed)| !typed)
            .map(|(name, ..)| name.clone())
            .collect();
        let known = entries
            .into_iter()
            .map(|(name, why, at_most, _)| (name, Listed { why, at_most }))
            .collect();
        (known, untyped)
    }

    /// The figures that the target gives, by estimate, then figure.
    type Figures = Vec<(Bytes, Vec<(Bytes, f64)>)>;

    /// The names and whys of what the target takes, and its figures.
    type Taking = (Vec<(Bytes, Bytes)>, Vec<(Bytes, Bytes)>, Figures);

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

    /// An event as the Python makes it: a tuple whose first item names its
    /// kind.
    fn event<'py>(py: Python<'py>, event: &Event) -> PyResult<Bound<'py, PyAny>> {
        Ok(match event {
            Event::Unchecked(why) => ("unchecked", text(py, why)?).into_pyobject(py)?.into_any(),
            Event::Dropped => ("dropped",).into_pyobject(py)?.into_any(),
            Event::DropLimit(drop_mv) => ("drop_limit", *drop_mv).into_pyobject(py)?.into_any(),
            Event::Limit { net, limit } => ("limit", *net, *limit).into_pyobject(py)?.into_any(),
            Event::Run {
                net,
                run,
                ratio,
                critical,
                over,
            } => ("run", *net, *run, *ratio, *critical, *over)
                .into_pyobject(py)?
                .into_any(),
            Event::Ordered {
                net,
                order,
                ratio,
                over,
            } => ("ordered", *net, order.clone(), *ratio, *over)
                .into_pyobject(py)?
                .into_any(),
            Event::Known { net, why, at_most } => ("known", *net, text(py, why)?, *at_most)
                .into_pyobject(py)?
                .into_any(),
        })
    }

    /// What the Python raised, its class, its words, and a KeyError's key.
    type Refused<'py> = (&'static str, &'static str, Option<Bound<'py, PyAny>>);

    fn refused<'py>(py: Python<'py>, raised: &Raised) -> PyResult<Refused<'py>> {
        let (class, words) = raised.python();
        let key = match raised {
            Raised::Key(key) | Raised::Pin(key) => Some(text(py, key)?),
            _ => None,
        };
        Ok((class, words, key))
    }

    /// The problems, or none where the Python raised; the marks; and what
    /// it raised, where it did.
    type Judged<'py> = (
        Vec<Bound<'py, PyAny>>,
        Vec<Bound<'py, PyAny>>,
        Option<Refused<'py>>,
    );

    fn judged<'py>(
        py: Python<'py>,
        found: Result<Vec<Bytes>, Raised>,
        events: &[Event],
    ) -> PyResult<Judged<'py>> {
        let marks = events
            .iter()
            .map(|e| event(py, e))
            .collect::<PyResult<_>>()?;
        Ok(match found {
            Ok(problems) => (texts(py, &problems)?, marks, None),
            Err(raised) => (Vec::new(), marks, Some(refused(py, &raised)?)),
        })
    }

    /// `poly_currents_reading.as_taken`, of the report's bytes, what the
    /// target takes and the check's key.
    #[pyfunction]
    fn as_taken<'py>(
        py: Python<'py>,
        bytes: &[u8],
        taking: Taking,
        check: Bytes,
    ) -> PyResult<Judged<'py>> {
        let mut found = report(bytes)?;
        let mut marks = Vec::new();
        let problems =
            poly_currents_reading::as_taken(&mut found, &taken(taking), &check, &mut marks);
        judged(py, problems, &marks)
    }

    /// `poly_currents_reading.known_problems`, of the report's bytes, the
    /// entries and the check's key.
    #[pyfunction]
    fn known_problems<'py>(
        py: Python<'py>,
        bytes: &[u8],
        entries: Entries,
        check: Bytes,
    ) -> PyResult<Judged<'py>> {
        let mut found = report(bytes)?;
        let mut marks = Vec::new();
        let (known, untyped) = known(entries);
        let problems = poly_currents_reading::known_problems_given(
            &mut found, &known, &untyped, &check, &mut marks,
        );
        judged(py, problems, &marks)
    }

    /// `poly_currents_reading.judge`, of the report's bytes, the target's,
    /// the opt-out's reason, the entries, the check's key and what the
    /// target takes.
    #[pyfunction]
    #[allow(clippy::too_many_arguments)]
    fn judge<'py>(
        py: Python<'py>,
        bytes: &[u8],
        target: Bytes,
        no_check: Bytes,
        entries: Entries,
        check: Bytes,
        taking: Taking,
    ) -> PyResult<Judged<'py>> {
        let mut found = report(bytes)?;
        let mut marks = Vec::new();
        let (known, untyped) = known(entries);
        let problems = poly_currents_reading::judge_given(
            &mut found,
            &target,
            &no_check,
            &known,
            &untyped,
            &check,
            &taken(taking),
            &mut marks,
        );
        judged(py, problems, &marks)
    }

    /// `poly_currents_reading.rated`, of the report's bytes, whether it is
    /// `narrow_poly`'s, and the figures that hold its nets: its marks, and
    /// what the Python raised, where it did.
    #[pyfunction]
    fn rated<'py>(
        py: Python<'py>,
        bytes: &[u8],
        narrow: bool,
        limit: f64,
        drop_mv: f64,
    ) -> PyResult<(Vec<Bound<'py, PyAny>>, Option<Refused<'py>>)> {
        let mut found = report(bytes)?;
        let mut marks = Vec::new();
        let held = poly_currents_reading::rated(&mut found, narrow, limit, drop_mv, &mut marks);
        let marks = marks
            .iter()
            .map(|e| event(py, e))
            .collect::<PyResult<_>>()?;
        Ok((
            marks,
            match held {
                Ok(()) => None,
                Err(raised) => Some(refused(py, &raised)?),
            },
        ))
    }

    /// The words, or what the Python raised.
    type Said<'py> = (Option<String>, Option<Refused<'py>>);

    fn said<'py>(py: Python<'py>, found: Result<String, Raised>) -> PyResult<Said<'py>> {
        Ok(match found {
            Ok(words) => (Some(words), None),
            Err(raised) => (None, Some(refused(py, &raised)?)),
        })
    }

    /// `poly_currents_reading.summary`, of the report's bytes and the
    /// check's key.
    #[pyfunction]
    fn summary<'py>(py: Python<'py>, bytes: &[u8], check: Bytes) -> PyResult<Said<'py>> {
        said(py, poly_currents_reading::summary(&report(bytes)?, &check))
    }

    /// `poly_currents_reading.describe`, of a net's bytes and the check's
    /// key.
    #[pyfunction]
    fn describe<'py>(py: Python<'py>, bytes: &[u8], check: Bytes) -> PyResult<Said<'py>> {
        let net: PolyNet = decoded(bytes, "net")?;
        said(py, poly_currents_reading::describe(&net, &check))
    }

    /// `poly_currents_reading.describe_run`, of a run's bytes.
    #[pyfunction]
    fn describe_run(bytes: &[u8]) -> PyResult<String> {
        let run: PolyRun = decoded(bytes, "run")?;
        Ok(poly_currents_reading::describe_run(&run))
    }
}
