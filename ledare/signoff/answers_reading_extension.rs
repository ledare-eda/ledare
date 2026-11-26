//! `ledare.signoff._answers_reading`: the crate `answers_reading`, the
//! verdicts and words of the tests whose verdicts read the PDK's sign-off
//! answers, which answers_reading.py gives until the tests' program is Rust
//! (proposals/layout_in_rust.md, step 16i-15, where this binding goes). A
//! judge's binding, which no action's program loads. A message is given as
//! the bytes of its known fields, every str as its code points,
//! `encode("utf-8", "surrogatepass")`, so that none raises in crossing.
//! Each argument is read as an exact list, tuple, bytes, int, float, bool
//! or None, which runs none of Python's hooks, before anything is computed:
//! a TypeError of any other, a subclass among them. What the Python raised
//! comes back as its class's name and its words.

#[pyo3::pymodule]
mod _answers_reading {
    use answers_reading::{Items, Known, Raised};
    use buffa::Message;
    use buffa_descriptor::reflect::DynamicMessage;
    use drc_report_rust_proto::ledare::{AntennaViolation, DrcReport, DrcRule};
    use estimated_figure_rust_proto::ledare::EstimatedFigure;
    use listing::{Dict, Taken};
    use pyo3::exceptions::{PyTypeError, PyValueError};
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyFloat, PyInt, PyList, PyTuple};
    use report_rust_proto::ledare::{SignoffFinding, SignoffReport};

    fn decoded<M: Message + Default>(bytes: &[u8], what: &str) -> PyResult<M> {
        buffa::DecodeOptions::new()
            .with_element_memory_limit(usize::MAX)
            .decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("the {what} doesn't decode: {e}")))
    }

    /// The str of `bytes`, decoded as they were encoded.
    fn text<'py>(py: Python<'py>, bytes: &[u8]) -> PyResult<Bound<'py, PyAny>> {
        PyBytes::new(py, bytes).call_method1("decode", ("utf-8", "surrogatepass"))
    }

    fn texts<'py>(py: Python<'py>, all: &[Vec<u8>]) -> PyResult<Vec<Bound<'py, PyAny>>> {
        all.iter().map(|w| text(py, w)).collect()
    }

    /// `value`'s bytes, of exact bytes.
    fn exact_bytes(value: &Bound<'_, PyAny>, what: &str) -> PyResult<Vec<u8>> {
        value
            .cast_exact::<PyBytes>()
            .map(|b| b.as_bytes().to_vec())
            .map_err(|_| PyTypeError::new_err(format!("{what} is bytes")))
    }

    /// `value`'s items, of an exact list.
    fn exact_list<'py>(value: &Bound<'py, PyAny>, what: &str) -> PyResult<Vec<Bound<'py, PyAny>>> {
        Ok(value
            .cast_exact::<PyList>()
            .map_err(|_| PyTypeError::new_err(format!("{what} are a list")))?
            .iter()
            .collect())
    }

    /// `value`'s items, of an exact tuple of `n`.
    fn exact_tuple<'py>(
        value: &Bound<'py, PyAny>,
        n: usize,
        what: &str,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let tuple = value
            .cast_exact::<PyTuple>()
            .map_err(|_| PyTypeError::new_err(format!("{what} is a tuple")))?;
        if tuple.len() != n {
            return Err(PyTypeError::new_err(format!("{what} is a tuple of {n}")));
        }
        Ok(tuple.iter().collect())
    }

    /// `value`, of an exact float.
    fn exact_float(value: &Bound<'_, PyAny>, what: &str) -> PyResult<f64> {
        Ok(value
            .cast_exact::<PyFloat>()
            .map_err(|_| PyTypeError::new_err(format!("{what} is a float")))?
            .value())
    }

    /// `value`, of None or an exact float.
    fn optional_float(value: &Bound<'_, PyAny>, what: &str) -> PyResult<Option<f64>> {
        if value.is_none() {
            Ok(None)
        } else {
            exact_float(value, what).map(Some)
        }
    }

    /// `value`, of an exact int within 32 bits, as a deck's kind, an enum
    /// field's, is: an OverflowError of one past them.
    fn exact_kind(value: &Bound<'_, PyAny>) -> PyResult<i32> {
        value
            .cast_exact::<PyInt>()
            .map_err(|_| PyTypeError::new_err("a deck's kind is an int"))?
            .extract::<i32>()
    }

    /// The code points of strs, of an exact list of exact bytes.
    fn names(value: &Bound<'_, PyAny>, what: &str) -> PyResult<Vec<Vec<u8>>> {
        exact_list(value, what)?
            .iter()
            .map(|name| exact_bytes(name, "a name"))
            .collect()
    }

    /// What a target lists, an exact list of exact tuples `(key, [(item,
    /// why, at_most)])`.
    fn known_of(value: &Bound<'_, PyAny>) -> PyResult<Known> {
        let mut known = Known::new();
        for entry in exact_list(value, "the listed keys")? {
            let pair = exact_tuple(&entry, 2, "a key's entries")?;
            let mut items = Items::new();
            for item in exact_list(&pair[1], "a key's items")? {
                let fields = exact_tuple(&item, 3, "an item's entry")?;
                items.set(
                    &exact_bytes(&fields[0], "an item")?,
                    (
                        exact_bytes(&fields[1], "a why")?,
                        optional_float(&fields[2], "an at_most")?,
                    ),
                );
            }
            known.set(&exact_bytes(&pair[0], "a key")?, items);
        }
        Ok(known)
    }

    /// What a target takes of Ledare's estimates: its declines and
    /// overrides, each `(name, why)`, and its figures, each `(estimate,
    /// [(figure, value)])`.
    fn taken_of(
        declined: &Bound<'_, PyAny>,
        overridden: &Bound<'_, PyAny>,
        figures: &Bound<'_, PyAny>,
    ) -> PyResult<Taken> {
        let mut taken = Taken::default();
        for (all, into) in [
            (declined, &mut taken.declined),
            (overridden, &mut taken.overridden),
        ] {
            for entry in exact_list(all, "the estimates")? {
                let pair = exact_tuple(&entry, 2, "an estimate's entry")?;
                into.set(
                    &exact_bytes(&pair[0], "an estimate")?,
                    exact_bytes(&pair[1], "a why")?,
                );
            }
        }
        for entry in exact_list(figures, "the figures")? {
            let pair = exact_tuple(&entry, 2, "an estimate's figures")?;
            let mut values = Dict::new();
            for figure in exact_list(&pair[1], "an estimate's figures")? {
                let fields = exact_tuple(&figure, 2, "a figure")?;
                values.set(
                    &exact_bytes(&fields[0], "a figure's name")?,
                    exact_float(&fields[1], "a figure")?,
                );
            }
            taken
                .figures
                .set(&exact_bytes(&pair[0], "an estimate")?, values);
        }
        Ok(taken)
    }

    fn read_catalogue(bytes: &[u8]) -> PyResult<DynamicMessage> {
        catalogue::read(bytes).ok_or_else(|| PyValueError::new_err("the catalogue doesn't decode"))
    }

    fn message<M: Message + Default>(value: &Bound<'_, PyAny>, what: &str) -> PyResult<M> {
        decoded(&exact_bytes(value, what)?, what)
    }

    /// What the Python raised, its class's name and words.
    type Thrown<'py> = (&'static str, Bound<'py, PyAny>);

    fn thrown<'py>(py: Python<'py>, raised: &Raised) -> PyResult<Thrown<'py>> {
        Ok((raised.class, text(py, &raised.words)?))
    }

    /// A value, or what the Python raised.
    type Outcome<'py, T> = (Option<T>, Option<Thrown<'py>>);

    /// answers_reading.py's `describe_antenna`, of the violation's bytes.
    #[pyfunction]
    fn describe_antenna(violation: &Bound<'_, PyAny>) -> PyResult<String> {
        let violation: AntennaViolation = message(violation, "violation")?;
        Ok(answers_reading::describe_antenna(&violation))
    }

    /// A finding of DRC's: its key, its item and its deck's words.
    type Drc<'py> = (Bound<'py, PyAny>, Bound<'py, PyAny>, Bound<'py, PyAny>);

    /// answers_reading.py's `drc_finding`, of the catalogue's bytes, the
    /// deck's kind and file and the rule's bytes: its key, item and deck's
    /// words, or what the Python raised.
    #[pyfunction]
    fn drc_finding<'py>(
        py: Python<'py>,
        answers: &Bound<'py, PyAny>,
        kind: &Bound<'py, PyAny>,
        deck: &Bound<'py, PyAny>,
        rule: &Bound<'py, PyAny>,
    ) -> PyResult<Outcome<'py, Drc<'py>>> {
        let answers = exact_bytes(answers, "a catalogue")?;
        let kind = exact_kind(kind)?;
        let deck = exact_bytes(deck, "a deck")?;
        let rule = exact_bytes(rule, "a rule")?;
        let answers = read_catalogue(&answers)?;
        let rule: DrcRule = decoded(&rule, "rule")?;
        let decked = catalogue::decked(&answers);
        // The deck's file or style as its code points, a lone surrogate's
        // among them, as the Python wrote them.
        let item = answers_reading::drc_item(&rule);
        let found = answers_reading::key_of(&decked, kind, &rule.name, item)
            .and_then(|key| Ok((key, answers_reading::deck_words_of(kind, &deck)?)));
        Ok(match found {
            Ok((key, words)) => (
                Some((
                    text(py, key.as_bytes())?,
                    text(py, item.as_bytes())?,
                    text(py, &words)?,
                )),
                None,
            ),
            Err(raised) => (None, Some(thrown(py, &raised)?)),
        })
    }

    /// Where a finding of DRC's is, its deck's index and its rule's, with
    /// its key, item and deck's words.
    type Placed<'py> = (
        usize,
        usize,
        Bound<'py, PyAny>,
        Bound<'py, PyAny>,
        Bound<'py, PyAny>,
    );

    /// answers_reading.py's `drc_findings`, of the report's and the
    /// catalogue's bytes.
    #[pyfunction]
    fn drc_findings<'py>(
        py: Python<'py>,
        report: &Bound<'py, PyAny>,
        answers: &Bound<'py, PyAny>,
    ) -> PyResult<Outcome<'py, Vec<Placed<'py>>>> {
        let report = exact_bytes(report, "a report")?;
        let answers = exact_bytes(answers, "a catalogue")?;
        let report: DrcReport = decoded(&report, "report")?;
        let answers = read_catalogue(&answers)?;
        let decked = catalogue::decked(&answers);
        Ok(match answers_reading::drc_findings(&report, &decked) {
            Ok(found) => (
                Some(
                    found
                        .iter()
                        .map(|(d, r, f)| {
                            Ok((
                                *d,
                                *r,
                                text(py, f.key.as_bytes())?,
                                text(py, f.item.as_bytes())?,
                                text(py, f.deck.as_bytes())?,
                            ))
                        })
                        .collect::<PyResult<_>>()?,
                ),
                None,
            ),
            Err(raised) => (None, Some(thrown(py, &raised)?)),
        })
    }

    /// The problems of each key.
    type ByKey<'py> = Vec<(Bound<'py, PyAny>, Vec<Bound<'py, PyAny>>)>;

    /// answers_reading.py's `drc_problems`, of the report's and the
    /// catalogue's bytes, what the target lists, and the rules checked.
    #[pyfunction]
    fn drc_problems<'py>(
        py: Python<'py>,
        report: &Bound<'py, PyAny>,
        answers: &Bound<'py, PyAny>,
        listed: &Bound<'py, PyAny>,
        checked: &Bound<'py, PyAny>,
    ) -> PyResult<Outcome<'py, ByKey<'py>>> {
        let report = exact_bytes(report, "a report")?;
        let answers = exact_bytes(answers, "a catalogue")?;
        let listed = known_of(listed)?;
        let checked = names(checked, "the rules checked")?;
        let report: DrcReport = decoded(&report, "report")?;
        let answers = read_catalogue(&answers)?;
        let checked: Vec<&[u8]> = checked.iter().map(Vec::as_slice).collect();
        let decked = catalogue::decked(&answers);
        Ok(
            match answers_reading::drc_problems(&report, &decked, &listed, &checked) {
                Ok(found) => (
                    Some(
                        found
                            .iter()
                            .map(|(key, problems)| Ok((text(py, key)?, texts(py, problems)?)))
                            .collect::<PyResult<_>>()?,
                    ),
                    None,
                ),
                Err(raised) => (None, Some(thrown(py, &raised)?)),
            },
        )
    }

    /// answers_reading.py's `describe_drc_rule`, of a finding's key, item
    /// and rule's bytes, and what the target lists.
    #[pyfunction]
    fn describe_drc_rule<'py>(
        py: Python<'py>,
        key: &Bound<'py, PyAny>,
        item: &Bound<'py, PyAny>,
        rule: &Bound<'py, PyAny>,
        known: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let key = exact_bytes(key, "a key")?;
        let item = exact_bytes(item, "an item")?;
        let rule = exact_bytes(rule, "a rule")?;
        let known = known_of(known)?;
        let rule: DrcRule = decoded(&rule, "rule")?;
        text(
            py,
            &answers_reading::describe_drc_rule(&key, &item, &rule, &known),
        )
    }

    /// answers_reading.py's `describe_finding`, of the finding's bytes.
    #[pyfunction]
    fn describe_finding(finding: &Bound<'_, PyAny>) -> PyResult<String> {
        let finding: SignoffFinding = message(finding, "finding")?;
        Ok(answers_reading::describe_finding(&finding))
    }

    /// answers_reading.py's `falls_short`, of the finding's bytes.
    #[pyfunction]
    fn falls_short(finding: &Bound<'_, PyAny>) -> PyResult<bool> {
        let finding: SignoffFinding = message(finding, "finding")?;
        Ok(answers_reading::falls_short(&finding))
    }

    /// answers_reading.py's `signoff_problems`, of the report's bytes and
    /// what the target lists: the problems, or what the Python raised.
    #[pyfunction]
    fn signoff_problems<'py>(
        py: Python<'py>,
        report: &Bound<'py, PyAny>,
        known: &Bound<'py, PyAny>,
    ) -> PyResult<Outcome<'py, Vec<Bound<'py, PyAny>>>> {
        let report = exact_bytes(report, "a report")?;
        let known = known_of(known)?;
        let report: SignoffReport = decoded(&report, "report")?;
        Ok(match answers_reading::signoff_problems(&report, &known) {
            Ok(found) => (Some(texts(py, &found)?), None),
            Err(raised) => (None, Some(thrown(py, &raised)?)),
        })
    }

    /// What `as_taken` does: the problems, each finding's new limit and
    /// ratio, the findings kept, and what raised.
    type AsTaken<'py> = (
        Vec<Bound<'py, PyAny>>,
        Vec<(usize, f64, Option<f64>)>,
        Option<Vec<usize>>,
        Option<Thrown<'py>>,
    );

    /// answers_reading.py's `as_taken`, of the report's bytes and what the
    /// target takes.
    #[pyfunction]
    fn as_taken<'py>(
        py: Python<'py>,
        report: &Bound<'py, PyAny>,
        declined: &Bound<'py, PyAny>,
        overridden: &Bound<'py, PyAny>,
        figures: &Bound<'py, PyAny>,
    ) -> PyResult<AsTaken<'py>> {
        let report = exact_bytes(report, "a report")?;
        let taken = taken_of(declined, overridden, figures)?;
        let report: SignoffReport = decoded(&report, "report")?;
        let found = answers_reading::as_taken(&report, &taken);
        let raised = found.raised.as_ref().map(|r| thrown(py, r)).transpose()?;
        Ok((
            texts(py, &found.problems)?,
            found.changes,
            found.kept,
            raised,
        ))
    }

    /// answers_reading.py's `_estimated`, of the figure's bytes, what the
    /// target takes, and the unit's code points.
    #[pyfunction]
    fn estimated<'py>(
        py: Python<'py>,
        found: &Bound<'py, PyAny>,
        declined: &Bound<'py, PyAny>,
        overridden: &Bound<'py, PyAny>,
        figures: &Bound<'py, PyAny>,
        unit: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let found = exact_bytes(found, "a figure")?;
        let taken = taken_of(declined, overridden, figures)?;
        let unit = exact_bytes(unit, "a unit")?;
        let found: EstimatedFigure = decoded(&found, "figure")?;
        text(py, &answers_reading::estimated(&found, &taken, &unit))
    }

    /// answers_reading.py's `signoff_summary`, of the report's bytes, what
    /// the target lists, the catalogue's bytes and the hazards declined.
    #[pyfunction]
    fn signoff_summary<'py>(
        py: Python<'py>,
        report: &Bound<'py, PyAny>,
        known: &Bound<'py, PyAny>,
        answers: &Bound<'py, PyAny>,
        declined: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let report = exact_bytes(report, "a report")?;
        let known = known_of(known)?;
        let answers = exact_bytes(answers, "a catalogue")?;
        let declined = names(declined, "the hazards declined")?;
        let report: SignoffReport = decoded(&report, "report")?;
        let answers = read_catalogue(&answers)?;
        let declined: Vec<&[u8]> = declined.iter().map(Vec::as_slice).collect();
        text(
            py,
            &answers_reading::signoff_summary(&report, &known, &answers, &declined),
        )
    }

    /// The crate's constants: DRC's key, and the counted hazards with what
    /// each counts.
    #[pyfunction]
    fn constants() -> (&'static str, Vec<(&'static str, &'static str)>) {
        (answers_reading::DRC, answers_reading::COUNTED.to_vec())
    }
}
