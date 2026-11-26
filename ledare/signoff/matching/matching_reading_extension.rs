//! `ledare.signoff.matching._matching_reading`: the crate
//! `matching_reading`'s verdict, the rules that a target lists and their
//! marks, the report as the target takes Ledare's estimates, and its
//! summary, which matching_reading.py gives until the tests' program is
//! Rust (proposals/layout_in_rust.md, step 16i-15, where this binding goes).
//! A judge's binding, which no action's program loads. A report is given as
//! its bytes, and what marks it comes back as marks, which the Python sets
//! on its own message, as the Python marked it. Every str is given as its
//! code points, `encode("utf-8", "surrogatepass")`, so that none raises in
//! crossing, and each str comes back decoded so.

#[pyo3::pymodule]
mod _matching_reading {
    use listing::{Dict, Taken};
    use matching_reading::Mark;
    use matching_report_rust_proto::ledare::{MatchingGroup, MatchingReport};
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;

    fn decoded<M: buffa::Message + Default>(bytes: &[u8], what: &str) -> PyResult<M> {
        buffa::DecodeOptions::new()
            .with_element_memory_limit(usize::MAX)
            .decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("the {what} doesn't decode: {e}")))
    }

    fn report(bytes: &[u8]) -> PyResult<MatchingReport> {
        decoded(bytes, "report")
    }

    /// The str of `bytes`, decoded as they were encoded.
    fn text<'py>(py: Python<'py>, bytes: &[u8]) -> PyResult<Bound<'py, PyAny>> {
        PyBytes::new(py, bytes).call_method1("decode", ("utf-8", "surrogatepass"))
    }

    fn texts<'py>(py: Python<'py>, all: &[Vec<u8>]) -> PyResult<Vec<Bound<'py, PyAny>>> {
        all.iter().map(|b| text(py, b)).collect()
    }

    /// The check's rules, each with its lowest level's name, in their
    /// order, which matching_reading_test.py holds to matching_rules.py's.
    #[pyfunction]
    fn rules() -> Vec<(&'static str, &'static str)> {
        matching_rules::RULES
            .iter()
            .map(|&(rule, level)| (rule, matching_rules::LEVELS[level]))
            .collect()
    }

    /// matching_rules.py's `three_digits`, for matching_reading_test.py,
    /// which holds the copy to it.
    #[pyfunction]
    fn three_digits(value: f64) -> String {
        matching_rules::three_digits(value)
    }

    /// matching_rules.py's `meets`, for matching_reading_test.py, which
    /// holds the copy to it.
    #[pyfunction]
    fn meets(passed: Vec<(String, bool)>, level: &str, unmeasured: Vec<String>) -> String {
        let passed: Vec<(&str, bool)> = passed.iter().map(|(r, p)| (r.as_str(), *p)).collect();
        let unmeasured: Vec<&str> = unmeasured.iter().map(String::as_str).collect();
        matching_rules::meets(&passed, level, &unmeasured)
    }

    /// A value, or a ValueError's words.
    type Outcome<'py> = (Option<Bound<'py, PyAny>>, Option<Bound<'py, PyAny>>);

    /// The most digits that Python's `int` reads of a str, as it is set
    /// now (`sys.get_int_max_str_digits()`), 0 for no limit: a group's
    /// name's numbers are read by it.
    fn max_digits(py: Python<'_>) -> PyResult<usize> {
        py.import("sys")?
            .getattr("get_int_max_str_digits")?
            .call0()?
            .extract()
    }

    /// Rules listed, each `(group, [(rule, why)])`, their strs' code points.
    type Listed = Vec<(Vec<u8>, Vec<(Vec<u8>, Vec<u8>)>)>;

    /// matching_rules.py's `normal_name`, of a name's code points, for
    /// matching_reading_test.py: the name, or a ValueError's words.
    #[pyfunction]
    fn normal_name<'py>(py: Python<'py>, name: Vec<u8>) -> PyResult<Outcome<'py>> {
        Ok(match matching_rules::normal_name(&name, max_digits(py)?) {
            Ok(normal) => (Some(text(py, &normal)?), None),
            Err(words) => (None, Some(text(py, &words)?)),
        })
    }

    /// Rules listed, each `(rule, why)`, by group.
    type Rules<'py> = Vec<(
        Bound<'py, PyAny>,
        Vec<(Bound<'py, PyAny>, Bound<'py, PyAny>)>,
    )>;

    /// `matching_reading.rules_of`, of the entries, each `(item, why)`: the
    /// rules by group, or the ValueError's words, which the Python raises.
    #[pyfunction]
    fn rules_of<'py>(
        py: Python<'py>,
        entries: Vec<(Vec<u8>, Vec<u8>)>,
    ) -> PyResult<(Rules<'py>, Option<Bound<'py, PyAny>>)> {
        match matching_reading::rules_of(&entries, max_digits(py)?) {
            Err(words) => Ok((Vec::new(), Some(text(py, &words)?))),
            Ok(known) => {
                let rules = known
                    .iter()
                    .map(|(group, rules)| {
                        let rules = rules
                            .iter()
                            .map(|(rule, why)| Ok((text(py, rule)?, text(py, why)?)))
                            .collect::<PyResult<_>>()?;
                        Ok((text(py, group)?, rules))
                    })
                    .collect::<PyResult<_>>()?;
                Ok((rules, None))
            }
        }
    }

    /// The marks, in order, each `(None, None, words)` of an entry that
    /// names nothing measured or `(group, rule, why)` of a listed rule, and
    /// a ValueError's words.
    type Marked<'py> = (
        Vec<(Option<usize>, Option<usize>, Bound<'py, PyAny>)>,
        Option<Bound<'py, PyAny>>,
    );

    /// `matching_reading.mark_known`, of the report's bytes and the rules
    /// listed, each `(group, [(rule, why)])`.
    #[pyfunction]
    fn mark_known<'py>(py: Python<'py>, bytes: &[u8], known: Listed) -> PyResult<Marked<'py>> {
        let marked = matching_reading::mark_known(&report(bytes)?, &known, max_digits(py)?);
        let marks = marked
            .marks
            .iter()
            .map(|mark| match mark {
                Mark::Unknown(words) => Ok((None, None, text(py, words)?)),
                Mark::Known(g, r, why) => Ok((Some(*g), Some(*r), text(py, why)?)),
            })
            .collect::<PyResult<_>>()?;
        let error = marked.error.map(|w| text(py, &w)).transpose()?;
        Ok((marks, error))
    }

    /// The figures that the target gives, by estimate, then figure.
    type Figures = Vec<(Vec<u8>, Vec<(Vec<u8>, f64)>)>;

    /// Each group as the target takes the estimates: the indices of the
    /// rules kept, each rule held to the block's figure, `(index, detail,
    /// limit, passed)`, and the level met where it is recomputed.
    type Taking = (Vec<usize>, Vec<(usize, String, f64, bool)>, Option<String>);

    /// `matching_reading.as_taken`, of the report's bytes and what the
    /// target takes: its declines and overrides, by name, and its figures.
    #[pyfunction]
    fn as_taken<'py>(
        py: Python<'py>,
        bytes: &[u8],
        declined: Vec<Vec<u8>>,
        overridden: Vec<Vec<u8>>,
        figures: Figures,
    ) -> PyResult<(Vec<Bound<'py, PyAny>>, Vec<Taking>)> {
        let mut taken = Taken::default();
        for name in declined {
            taken.declined.set(&name, Vec::new());
        }
        for name in overridden {
            taken.overridden.set(&name, Vec::new());
        }
        for (estimate, given) in figures {
            let mut values = Dict::new();
            for (figure, value) in given {
                values.set(&figure, value);
            }
            taken.figures.set(&estimate, values);
        }
        let (problems, groups) = matching_reading::as_taken(&report(bytes)?, &taken);
        let groups = groups
            .into_iter()
            .map(|g| {
                let changes = g
                    .changes
                    .into_iter()
                    .map(|c| (c.at, c.detail, c.limit, c.passed))
                    .collect();
                (g.kept, changes, g.meets)
            })
            .collect();
        Ok((texts(py, &problems)?, groups))
    }

    /// `matching_reading.shortfalls`, of the group's bytes: its rules'
    /// indices.
    #[pyfunction]
    fn shortfalls(bytes: &[u8]) -> PyResult<Vec<usize>> {
        let group: MatchingGroup = decoded(bytes, "group")?;
        Ok(matching_reading::shortfalls(&group))
    }

    /// `matching_reading.summary`, of the report's bytes.
    #[pyfunction]
    fn summary(bytes: &[u8]) -> PyResult<String> {
        Ok(matching_reading::summary(&report(bytes)?))
    }

    /// `matching_reading.problems`, of the report's bytes.
    #[pyfunction]
    fn problems(bytes: &[u8]) -> PyResult<Vec<String>> {
        Ok(matching_reading::problems(&report(bytes)?))
    }
}
