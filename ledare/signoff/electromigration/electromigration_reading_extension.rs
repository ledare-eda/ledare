//! `ledare.signoff.electromigration._electromigration_reading`: the crate
//! `electromigration_reading`'s verdict (`judge`), what the target takes of
//! Ledare's estimates (`as_taken`), the shortfalls against what it lists
//! (`known_problems`), its entries by net and layer (`wires_of`), a child's
//! wires that its own target lists (`mark_inner`), and the words of a wire
//! and of the report (`describe`, `summary`), which report.py gives until
//! the tests' program is Rust (proposals/layout_in_rust.md, step 16i-15,
//! where this binding goes). A judge's binding, which no action's program
//! loads. A message is given as its bytes, and every str as its code
//! points, `encode("utf-8", "surrogatepass")`, so that none raises in
//! crossing; the verdict's marks come back in the Python's order, each a
//! tuple that its kind names first, which the Python makes on its own
//! message.

#[pyo3::pymodule]
mod _electromigration_reading {
    use electromigration_reading::{DIVISION_BY_ZERO, Event, Held, Known, Refusal};
    use electromigration_report_rust_proto::ledare::{ElectromigrationReport, WireCurrent};
    use listing::{Bytes, Dict, Taken};
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;

    fn decoded<M: buffa::Message + Default>(bytes: &[u8], what: &str) -> PyResult<M> {
        buffa::DecodeOptions::new()
            .with_element_memory_limit(usize::MAX)
            .decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("the {what} doesn't decode: {e}")))
    }

    fn report(bytes: &[u8]) -> PyResult<ElectromigrationReport> {
        decoded(bytes, "report")
    }

    /// The str of `bytes`, decoded as they were encoded.
    fn text<'py>(py: Python<'py>, bytes: &[u8]) -> PyResult<Bound<'py, PyAny>> {
        PyBytes::new(py, bytes).call_method1("decode", ("utf-8", "surrogatepass"))
    }

    fn texts<'py>(py: Python<'py>, words: &[Bytes]) -> PyResult<Vec<Bound<'py, PyAny>>> {
        words.iter().map(|w| text(py, w)).collect()
    }

    /// The target's entries by net and layer, each `((net, layer), at_most,
    /// why)`.
    type Wires = Vec<((Bytes, Bytes), f64, Bytes)>;

    fn wires(given: Wires) -> Vec<((Bytes, Bytes), Known)> {
        given
            .into_iter()
            .map(|(key, at_most, why)| (key, Known { at_most, why }))
            .collect()
    }

    /// What each child's own target lists, `(target, [(net, layer)])`.
    type Children = Vec<(Bytes, Vec<(Bytes, Bytes)>)>;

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

    /// A held wire as the Python makes it: `(source, ratio, judged_ratio)`,
    /// its source None for the layer's worst.
    type HeldTuple = (Option<usize>, f64, Option<f64>);

    fn held(held: &Held) -> HeldTuple {
        (held.source, held.ratio, held.judged_ratio)
    }

    /// An event as the Python makes it: a tuple whose first item names its
    /// kind.
    fn event<'py>(py: Python<'py>, event: &Event) -> PyResult<Bound<'py, PyAny>> {
        Ok(match event {
            Event::Unchecked(why) => ("unchecked", text(py, why)?).into_pyobject(py)?.into_any(),
            Event::Declined { net, layer, words } => ("declined", *net, *layer, text(py, words)?)
                .into_pyobject(py)?
                .into_any(),
            Event::Held {
                net,
                layer,
                figure,
                wires,
                worst,
            } => (
                "held",
                *net,
                *layer,
                *figure,
                wires.iter().map(held).collect::<Vec<_>>(),
                held(worst),
            )
                .into_pyobject(py)?
                .into_any(),
            Event::Limited { net, layer, figure } => ("limited", *net, *layer, *figure)
                .into_pyobject(py)?
                .into_any(),
            Event::Known {
                net,
                layer,
                why,
                at_most,
            } => ("known", *net, *layer, text(py, why)?, *at_most)
                .into_pyobject(py)?
                .into_any(),
            Event::Inner { net, layer, wire } => {
                ("inner", *net, *layer, *wire).into_pyobject(py)?.into_any()
            }
        })
    }

    fn events<'py>(py: Python<'py>, found: &[Event]) -> PyResult<Vec<Bound<'py, PyAny>>> {
        found.iter().map(|e| event(py, e)).collect()
    }

    /// The problems, or none where the verdict stopped; the marks; and why
    /// it stopped, where it did: "ZeroDivisionError", of a division, which
    /// report.py raises after the marks, or "unencodable", of a mark of a
    /// lone surrogate, the last, whose replay the message refuses.
    type Judged<'py> = (
        Vec<Bound<'py, PyAny>>,
        Vec<Bound<'py, PyAny>>,
        Option<&'static str>,
    );

    fn judged<'py>(
        py: Python<'py>,
        found: Result<Vec<Bytes>, Refusal>,
        marks: &[Event],
    ) -> PyResult<Judged<'py>> {
        let marks = events(py, marks)?;
        Ok(match found {
            Ok(problems) => (texts(py, &problems)?, marks, None),
            Err(Refusal::DivisionByZero) => (Vec::new(), marks, Some("ZeroDivisionError")),
            Err(Refusal::Unencodable) => (Vec::new(), marks, Some("unencodable")),
        })
    }

    /// `electromigration_reading.as_taken`, of the report's bytes and what
    /// the target takes.
    #[pyfunction]
    fn as_taken<'py>(py: Python<'py>, bytes: &[u8], taking: Taking) -> PyResult<Judged<'py>> {
        let mut found = report(bytes)?;
        let mut marks = Vec::new();
        let problems = electromigration_reading::as_taken(&mut found, &taken(taking), &mut marks);
        judged(py, problems, &marks)
    }

    /// The words of a ZeroDivisionError, which report.py raises.
    #[pymodule_init]
    fn init(module: &Bound<'_, PyModule>) -> PyResult<()> {
        module.add("DIVISION_BY_ZERO", DIVISION_BY_ZERO)
    }

    /// `electromigration_reading.judge`, of the report's bytes, the
    /// target's, the opt-out's reason, the entries' and the children's
    /// code points.
    #[pyfunction]
    fn judge<'py>(
        py: Python<'py>,
        bytes: &[u8],
        target: Bytes,
        no_check: Bytes,
        known: Wires,
        children: Children,
    ) -> PyResult<Judged<'py>> {
        let mut found = report(bytes)?;
        let mut marks = Vec::new();
        let problems = electromigration_reading::judge(
            &mut found,
            &target,
            &no_check,
            &wires(known),
            &children,
            &mut marks,
        );
        judged(py, problems, &marks)
    }

    /// `electromigration_reading.known_problems`, of the report's bytes and
    /// the entries' code points.
    #[pyfunction]
    fn known_problems<'py>(py: Python<'py>, bytes: &[u8], known: Wires) -> PyResult<Judged<'py>> {
        let mut found = report(bytes)?;
        let mut marks = Vec::new();
        let problems =
            electromigration_reading::known_problems(&mut found, &wires(known), &mut marks);
        judged(py, problems, &marks)
    }

    /// `electromigration_reading.mark_inner`, of the report's bytes and the
    /// children's code points: its marks.
    #[pyfunction]
    fn mark_inner<'py>(
        py: Python<'py>,
        bytes: &[u8],
        children: Children,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let mut found = report(bytes)?;
        let mut marks = Vec::new();
        electromigration_reading::mark_inner(&mut found, &children, &mut marks);
        events(py, &marks)
    }

    /// The entries by net and layer; or the words of the ValueError that
    /// refuses the first that isn't a net and a layer with a pin; or, where
    /// none is refused so, the place of the first whose pin isn't a float.
    type ByWire<'py> = (
        Option<
            Vec<(
                (Bound<'py, PyAny>, Bound<'py, PyAny>),
                f64,
                Bound<'py, PyAny>,
            )>,
        >,
        Option<Bound<'py, PyAny>>,
        Option<usize>,
    );

    /// `electromigration_reading.wires_of`, of the entries, each `(name,
    /// why, at_most, typed)` in code points, `typed` whether its pin is
    /// None or a float: every entry's form read first, in turn, a pin of
    /// another type's as any pin's, as base read each form and no pin's
    /// type, so that a form that base refused is refused, wherever an
    /// entry's pin of another type stands; then the first such pin.
    #[pyfunction]
    fn wires_of<'py>(
        py: Python<'py>,
        given: Vec<(Bytes, Bytes, Option<f64>, bool)>,
    ) -> PyResult<ByWire<'py>> {
        for (name, why, at_most, typed) in &given {
            let pin = if *typed { *at_most } else { Some(0.0) };
            if let Err(words) = electromigration_reading::wire_of(name, why, pin) {
                return Ok((None, Some(text(py, &words)?), None));
            }
        }
        if let Some(k) = given.iter().position(|(_, _, _, typed)| !typed) {
            return Ok((None, None, Some(k)));
        }
        let entries: Vec<(Bytes, Bytes, Option<f64>)> = given
            .into_iter()
            .map(|(name, why, at_most, _)| (name, why, at_most))
            .collect();
        Ok(match electromigration_reading::wires_of(&entries) {
            Ok(found) => (
                Some(
                    found
                        .iter()
                        .map(|((net, layer), known)| {
                            Ok((
                                (text(py, net)?, text(py, layer)?),
                                known.at_most,
                                text(py, &known.why)?,
                            ))
                        })
                        .collect::<PyResult<_>>()?,
                ),
                None,
                None,
            ),
            Err(words) => (None, Some(text(py, &words)?), None),
        })
    }

    /// `electromigration_reading.describe`, of a wire's bytes and its
    /// layer's code points.
    #[pyfunction]
    fn describe<'py>(py: Python<'py>, wire: &[u8], layer: Bytes) -> PyResult<Bound<'py, PyAny>> {
        let wire: WireCurrent = decoded(wire, "wire")?;
        text(
            py,
            &electromigration_reading::describe_code_points(&wire, &layer),
        )
    }

    /// `electromigration_reading.summary`, of the report's bytes.
    #[pyfunction]
    fn summary(bytes: &[u8]) -> PyResult<String> {
        Ok(electromigration_reading::summary(&report(bytes)?))
    }
}
