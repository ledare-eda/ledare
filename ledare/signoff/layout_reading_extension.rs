//! `ledare.signoff._layout_reading`: the crate `layout_reading`'s symmetry
//! verdict and summary and LVS's words, which reading.py gives until the
//! tests' program is Rust (proposals/layout_in_rust.md, step 16i-15, where
//! this binding goes). A judge's binding, which no action's program loads.
//! A report is given as the bytes of its known fields, and every str as its
//! code points, `encode("utf-8", "surrogatepass")`, so that none raises in
//! crossing; what marks the report comes back as marks in the Python's
//! order, each a tuple that its kind names first, and a ValueError's words.
//! Each argument is read as an exact list, tuple, bytes or bool, which runs
//! none of Python's hooks, before anything is computed: a TypeError of any
//! other, a subclass among them. A group's name is read within Python's
//! limit of an int's digits as it is set at the call.

#[pyo3::pymodule]
mod _layout_reading {
    use layout_reading::Mark;
    use lvs_report_rust_proto::ledare::LvsReport;
    use pyo3::exceptions::{PyTypeError, PyValueError};
    use pyo3::prelude::*;
    use pyo3::types::{PyBool, PyBytes, PyList, PyTuple};
    use symmetry_report_rust_proto::ledare::{GroupParasitics, MemberComparison, SymmetryReport};

    fn decoded<M: buffa::Message + Default>(bytes: &[u8], what: &str) -> PyResult<M> {
        buffa::DecodeOptions::new()
            .with_element_memory_limit(usize::MAX)
            .decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("the {what} doesn't decode: {e}")))
    }

    fn report(bytes: &[u8]) -> PyResult<SymmetryReport> {
        decoded(bytes, "report")
    }

    /// `value`'s bytes, of exact bytes: a TypeError of anything else.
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

    /// `value`'s two items, of an exact tuple of two.
    fn exact_pair<'py>(
        value: &Bound<'py, PyAny>,
        what: &str,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
        let tuple = value
            .cast_exact::<PyTuple>()
            .map_err(|_| PyTypeError::new_err(format!("{what} is a tuple")))?;
        if tuple.len() != 2 {
            return Err(PyTypeError::new_err(format!("{what} is a tuple of two")));
        }
        Ok((tuple.get_item(0)?, tuple.get_item(1)?))
    }

    /// Entries, each an exact tuple `(item, why)` of exact bytes, of an
    /// exact list.
    fn entries(value: &Bound<'_, PyAny>) -> PyResult<Entries> {
        exact_list(value, "the entries")?
            .iter()
            .map(|entry| {
                let (item, why) = exact_pair(entry, "an entry")?;
                Ok((exact_bytes(&item, "an item")?, exact_bytes(&why, "a why")?))
            })
            .collect()
    }

    /// Rules listed, each an exact tuple `((group, rule), why)`.
    fn rules(value: &Bound<'_, PyAny>) -> PyResult<Rules> {
        exact_list(value, "the rules")?
            .iter()
            .map(|entry| {
                let (named, why) = exact_pair(entry, "a rule's entry")?;
                let (group, rule) = exact_pair(&named, "a group and rule")?;
                Ok((
                    (
                        exact_bytes(&group, "a group")?,
                        exact_bytes(&rule, "a rule")?,
                    ),
                    exact_bytes(&why, "a why")?,
                ))
            })
            .collect()
    }

    /// The most digits that Python's `int` reads of a str, as it is set
    /// now (`sys.get_int_max_str_digits()`), 0 for no limit: a group's
    /// name's numbers are read by it.
    fn max_digits(py: Python<'_>) -> PyResult<usize> {
        py.import("sys")?
            .getattr("get_int_max_str_digits")?
            .call0()?
            .extract()
    }

    /// The str of `bytes`, decoded as they were encoded.
    fn text<'py>(py: Python<'py>, bytes: &[u8]) -> PyResult<Bound<'py, PyAny>> {
        PyBytes::new(py, bytes).call_method1("decode", ("utf-8", "surrogatepass"))
    }

    fn texts<'py>(py: Python<'py>, all: &[Vec<u8>]) -> PyResult<Vec<Bound<'py, PyAny>>> {
        all.iter().map(|w| text(py, w)).collect()
    }

    /// A mark as the Python makes it: a tuple whose first item names its
    /// kind.
    fn mark<'py>(py: Python<'py>, mark: &Mark) -> PyResult<Bound<'py, PyAny>> {
        Ok(match mark {
            Mark::Mismatch { at, why } => ("mismatch", *at, text(py, why)?)
                .into_pyobject(py)?
                .into_any(),
            Mark::Rule { group, rule, why } => ("rule", *group, *rule, text(py, why)?)
                .into_pyobject(py)?
                .into_any(),
            Mark::DropsUnchecked(why) => ("drops_unchecked", text(py, why)?)
                .into_pyobject(py)?
                .into_any(),
        })
    }

    /// Words, the marks in order, and a ValueError's words.
    type Judged<'py> = (
        Vec<Bound<'py, PyAny>>,
        Vec<Bound<'py, PyAny>>,
        Option<Bound<'py, PyAny>>,
    );

    fn judged<'py>(
        py: Python<'py>,
        found: Result<Vec<Vec<u8>>, Vec<u8>>,
        marks: &[Mark],
    ) -> PyResult<Judged<'py>> {
        let marks = marks.iter().map(|m| mark(py, m)).collect::<PyResult<_>>()?;
        Ok(match found {
            Ok(words) => (texts(py, &words)?, marks, None),
            Err(words) => (Vec::new(), marks, Some(text(py, &words)?)),
        })
    }

    /// A value, or a ValueError's words.
    type Outcome<'py> = (Option<Bound<'py, PyAny>>, Option<Bound<'py, PyAny>>);

    /// `reading.group_name`, of a name's code points.
    #[pyfunction]
    fn group_name<'py>(py: Python<'py>, name: &Bound<'py, PyAny>) -> PyResult<Outcome<'py>> {
        let name = exact_bytes(name, "a name")?;
        Ok(match layout_reading::group_name(&name, max_digits(py)?) {
            Ok(named) => (Some(text(py, &named)?), None),
            Err(words) => (None, Some(text(py, &words)?)),
        })
    }

    /// Entries, each `(item, why)`, their code points.
    type Entries = Vec<(Vec<u8>, Vec<u8>)>;

    /// What a target lists: its parasitics, rules and drops, each `(..,
    /// why)`.
    type Listing<'py> = (
        Vec<(Bound<'py, PyAny>, Bound<'py, PyAny>)>,
        Vec<((Bound<'py, PyAny>, Bound<'py, PyAny>), Bound<'py, PyAny>)>,
        Vec<(Bound<'py, PyAny>, Bound<'py, PyAny>)>,
    );

    /// `reading.symmetry_listing_of`, of the entries of `symmetry` and of
    /// `drops`: what is listed, or a ValueError's words.
    #[pyfunction]
    fn listing_of<'py>(
        py: Python<'py>,
        symmetry: &Bound<'py, PyAny>,
        drops: &Bound<'py, PyAny>,
    ) -> PyResult<(Option<Listing<'py>>, Option<Bound<'py, PyAny>>)> {
        let (symmetry, drops) = (entries(symmetry)?, entries(drops)?);
        let pairs = |all: &[(Vec<u8>, Vec<u8>)]| -> PyResult<Vec<_>> {
            all.iter()
                .map(|(a, b)| Ok((text(py, a)?, text(py, b)?)))
                .collect()
        };
        Ok(
            match layout_reading::listing_of(&symmetry, &drops, max_digits(py)?) {
                Ok(found) => {
                    let rules = found
                        .rules
                        .iter()
                        .map(|((g, r), why)| Ok(((text(py, g)?, text(py, r)?), text(py, why)?)))
                        .collect::<PyResult<_>>()?;
                    (
                        Some((pairs(&found.parasitics)?, rules, pairs(&found.drops)?)),
                        None,
                    )
                }
                Err(words) => (None, Some(text(py, &words)?)),
            },
        )
    }

    /// `reading.parasitic_problems`, of the report's bytes and the listed
    /// parasitics.
    #[pyfunction]
    fn parasitic_problems<'py>(
        py: Python<'py>,
        bytes: &Bound<'py, PyAny>,
        listed: &Bound<'py, PyAny>,
    ) -> PyResult<Judged<'py>> {
        let (bytes, listed) = (exact_bytes(bytes, "a report")?, entries(listed)?);
        let mut marks = Vec::new();
        let words = layout_reading::parasitic_problems(&report(&bytes)?, &listed, &mut marks);
        judged(py, Ok(words), &marks)
    }

    /// Rules listed, each `((group, rule), why)`.
    type Rules = Vec<((Vec<u8>, Vec<u8>), Vec<u8>)>;

    /// `reading.rule_problems`, of the report's bytes and the listed rules.
    #[pyfunction]
    fn rule_problems<'py>(
        py: Python<'py>,
        bytes: &Bound<'py, PyAny>,
        listed: &Bound<'py, PyAny>,
    ) -> PyResult<Judged<'py>> {
        let (bytes, listed) = (exact_bytes(bytes, "a report")?, rules(listed)?);
        let mut marks = Vec::new();
        let words =
            layout_reading::rule_problems(&report(&bytes)?, &listed, max_digits(py)?, &mut marks);
        judged(py, words, &marks)
    }

    /// `reading.drops_opt_out_problem`, of the report's bytes and the
    /// opt-out's code points.
    #[pyfunction]
    fn drops_opt_out_problem<'py>(
        py: Python<'py>,
        bytes: &Bound<'py, PyAny>,
        no_drops: &Bound<'py, PyAny>,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        let bytes = exact_bytes(bytes, "a report")?;
        let no_drops = exact_bytes(no_drops, "an opt-out")?;
        layout_reading::drops_opt_out_problem(&report(&bytes)?, &no_drops)
            .map(|w| text(py, &w))
            .transpose()
    }

    /// `reading.drops_problems`, of the report's bytes, the listed groups
    /// and the opt-out's code points.
    #[pyfunction]
    fn drops_problems<'py>(
        py: Python<'py>,
        bytes: &Bound<'py, PyAny>,
        listed: &Bound<'py, PyAny>,
        no_drops: &Bound<'py, PyAny>,
    ) -> PyResult<Judged<'py>> {
        let bytes = exact_bytes(bytes, "a report")?;
        let listed = entries(listed)?;
        let no_drops = exact_bytes(no_drops, "an opt-out")?;
        let mut marks = Vec::new();
        let words = layout_reading::drops_problems(
            &report(&bytes)?,
            &listed,
            &no_drops,
            max_digits(py)?,
            &mut marks,
        );
        judged(py, words, &marks)
    }

    /// `reading.measured_rules`, of the group's bytes: its rules' indices.
    #[pyfunction]
    fn measured_rules(bytes: &Bound<'_, PyAny>) -> PyResult<Vec<usize>> {
        let group: GroupParasitics = decoded(&exact_bytes(bytes, "a group")?, "group")?;
        Ok(layout_reading::measured_rules(&group))
    }

    /// `reading._describe`, of the comparison's bytes.
    #[pyfunction]
    fn describe(bytes: &Bound<'_, PyAny>, passive: &Bound<'_, PyAny>) -> PyResult<String> {
        let bytes = exact_bytes(bytes, "a comparison")?;
        let passive = passive
            .cast_exact::<PyBool>()
            .map_err(|_| PyTypeError::new_err("passive is a bool"))?
            .is_true();
        let comparison: MemberComparison = decoded(&bytes, "comparison")?;
        Ok(layout_reading::describe(&comparison, passive))
    }

    /// `reading.symmetry_summary`, of the report's bytes: the words, or
    /// None where a division by zero raised.
    #[pyfunction]
    fn summary(bytes: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
        let bytes = exact_bytes(bytes, "a report")?;
        Ok(layout_reading::summary(&report(&bytes)?).ok())
    }

    /// `reading.check_lvs`'s words of the report's bytes, a line each, and
    /// whether the layout passes.
    #[pyfunction]
    fn lvs_lines(bytes: &Bound<'_, PyAny>) -> PyResult<(Vec<String>, bool)> {
        let lvs: LvsReport = decoded(&exact_bytes(bytes, "a report")?, "report")?;
        Ok(layout_reading::lvs_lines(&lvs))
    }
}
