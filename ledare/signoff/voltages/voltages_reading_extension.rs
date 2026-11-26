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
    use pool_reading::Listed;
    use pyo3::exceptions::{PyTypeError, PyValueError};
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyFloat, PyList, PyString, PyTuple};
    use voltages_reading::{At, Event, Mark, Raised, TransientFigure};
    use voltages_report_rust_proto::ledare::{VoltageFinding, VoltagesReport};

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

    fn finding(bytes: &[u8]) -> PyResult<VoltageFinding> {
        buffa::DecodeOptions::new()
            .with_element_memory_limit(usize::MAX)
            .decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("the finding doesn't decode: {e}")))
    }

    /// What the Python raised, its class's name and its words or key, which
    /// voltages_reading.py raises.
    type Refused = Option<(&'static str, String)>;

    fn refused(raised: Raised) -> Refused {
        Some(match raised {
            Raised::Key(key) => ("KeyError", key),
            Raised::Value(words) => ("ValueError", words.to_string()),
            Raised::Overflow(words) => ("OverflowError", words.to_string()),
            Raised::ZeroDivision => ("ZeroDivisionError", "float division by zero".to_string()),
        })
    }

    /// A finding by its list's field and its index.
    fn place(at: At) -> (&'static str, usize) {
        (at.0.field(), at.1)
    }

    /// The target's entries, each `(name, why, at_most)`, its strs' code
    /// points.
    type Entries = Vec<(Vec<u8>, Vec<u8>, Option<f64>)>;

    fn known(entries: Entries) -> Vec<(Vec<u8>, Listed)> {
        entries
            .into_iter()
            .map(|(name, why, at_most)| (name, Listed { why, at_most }))
            .collect()
    }

    /// A mark as the Python makes it: a tuple whose first item names its
    /// kind.
    fn mark<'py>(py: Python<'py>, mark: &Mark) -> PyResult<Bound<'py, PyAny>> {
        Ok(match mark {
            Mark::Unchecked(why) => ("unchecked", text(py, why)?).into_pyobject(py)?.into_any(),
            Mark::Cleared => ("cleared",).into_pyobject(py)?.into_any(),
            Mark::StaleKnown { at, why } => ("stale_known", *at, text(py, why)?)
                .into_pyobject(py)?
                .into_any(),
            Mark::Known {
                at,
                why,
                at_most,
                by,
            } => (
                "known",
                at.0.field(),
                at.1,
                text(py, why)?,
                *at_most,
                text(py, by)?,
            )
                .into_pyobject(py)?
                .into_any(),
        })
    }

    /// Words, the marks in order, and what raised after them.
    type Judged<'py> = (Vec<Bound<'py, PyAny>>, Vec<Bound<'py, PyAny>>, Refused);

    /// `voltages_reading.judge`, of the report's bytes and the code points
    /// of the target, the opt-out's reason and the entries.
    #[pyfunction]
    fn judge<'py>(
        py: Python<'py>,
        bytes: &[u8],
        target: Vec<u8>,
        no_check: Vec<u8>,
        entries: Entries,
    ) -> PyResult<Judged<'py>> {
        let mut found = report(bytes)?;
        let mut marks = Vec::new();
        let verdict =
            voltages_reading::judge(&mut found, &target, &no_check, &known(entries), &mut marks);
        let marks = marks.iter().map(|m| mark(py, m)).collect::<PyResult<_>>()?;
        Ok(match verdict {
            Ok(words) => (
                words.iter().map(|w| text(py, w)).collect::<PyResult<_>>()?,
                marks,
                None,
            ),
            Err(raised) => (Vec::new(), marks, refused(raised)),
        })
    }

    /// Issues, each `(item, words)`, the marks in order, and what raised.
    type Issues<'py> = (
        Vec<(Bound<'py, PyAny>, Bound<'py, PyAny>)>,
        Vec<Bound<'py, PyAny>>,
        Refused,
    );

    /// `voltages_reading.known_issues`, of the report's bytes and the
    /// entries.
    #[pyfunction]
    fn known_issues<'py>(py: Python<'py>, bytes: &[u8], entries: Entries) -> PyResult<Issues<'py>> {
        let mut found = report(bytes)?;
        let mut marks = Vec::new();
        let issues = voltages_reading::known_issues(&mut found, &known(entries), &mut marks);
        let marks = marks.iter().map(|m| mark(py, m)).collect::<PyResult<_>>()?;
        Ok(match issues {
            Ok(issues) => (
                issues
                    .iter()
                    .map(|(item, words)| Ok((text(py, item)?, text(py, words)?)))
                    .collect::<PyResult<_>>()?,
                marks,
                None,
            ),
            Err(raised) => (Vec::new(), marks, refused(raised)),
        })
    }

    /// `voltages_reading.judged`: each finding by its list and index.
    #[pyfunction]
    fn judged(bytes: &[u8]) -> PyResult<Vec<(&'static str, usize)>> {
        Ok(voltages_reading::judged(&report(bytes)?)
            .into_iter()
            .map(place)
            .collect())
    }

    /// By item, each cause by its finding's list and index and its own.
    type Covers = Vec<(String, Vec<(&'static str, usize, usize)>)>;

    /// `voltages_reading.coverage`: by item, each cause by its finding's
    /// list and index and its own.
    #[pyfunction]
    fn coverage(bytes: &[u8]) -> PyResult<Covers> {
        Ok(voltages_reading::coverage(&report(bytes)?)
            .into_iter()
            .map(|(item, causes)| {
                (
                    item,
                    causes
                        .into_iter()
                        .map(|(of, k, c)| (of.field(), k, c))
                        .collect(),
                )
            })
            .collect())
    }

    /// `voltages_reading.summary`, of the report's bytes.
    #[pyfunction]
    fn summary(bytes: &[u8]) -> PyResult<String> {
        Ok(voltages_reading::summary(&report(bytes)?))
    }

    /// `voltages_reading.describe`, of the finding's bytes.
    #[pyfunction]
    fn describe(bytes: &[u8]) -> PyResult<String> {
        Ok(voltages_reading::describe(&finding(bytes)?))
    }

    #[pyfunction]
    fn percent(fraction: f64) -> String {
        voltages_reading::percent(fraction)
    }

    #[pyfunction]
    fn duration(seconds: f64) -> String {
        voltages_reading::duration(seconds)
    }

    /// `voltages_reading.figure_of`, of the finding's bytes.
    #[pyfunction]
    fn figure_of(bytes: &[u8]) -> PyResult<String> {
        Ok(voltages_reading::figure_of(&finding(bytes)?))
    }

    /// `voltages_reading.cause`, of the finding's bytes, or the KeyError's
    /// key.
    #[pyfunction]
    fn cause(bytes: &[u8]) -> PyResult<(Option<&'static str>, Refused)> {
        Ok(match voltages_reading::cause(&finding(bytes)?) {
            Ok(what) => (Some(what), None),
            Err(raised) => (None, refused(raised.into())),
        })
    }

    /// `voltages_reading.holds_transients`, of the finding's bytes, or the
    /// KeyError's key.
    #[pyfunction]
    fn holds_transients(bytes: &[u8]) -> PyResult<(bool, Refused)> {
        Ok(match voltages_reading::holds_transients(&finding(bytes)?) {
            Ok(holds) => (holds, None),
            Err(raised) => (false, refused(raised.into())),
        })
    }

    /// `voltages_reading.given_figure`, of the finding's bytes and what the
    /// target takes.
    #[pyfunction]
    fn given_figure(bytes: &[u8], taking: Taking) -> PyResult<Option<f64>> {
        Ok(voltages_reading::given_figure(
            &finding(bytes)?,
            &taken(taking),
        ))
    }

    /// `voltages_reading.declined`, of the code points of the firmness and
    /// the why.
    #[pyfunction]
    fn declined<'py>(
        py: Python<'py>,
        firmness: Vec<u8>,
        why: Vec<u8>,
    ) -> PyResult<Bound<'py, PyAny>> {
        text(py, &voltages_reading::declined_points(&firmness, &why))
    }

    /// `voltages_reading.node_entry`, of the entry's code points.
    #[pyfunction]
    fn node_entry<'py>(
        py: Python<'py>,
        listed: Vec<u8>,
    ) -> PyResult<Option<(Bound<'py, PyAny>, Bound<'py, PyAny>)>> {
        voltages_reading::node_entry(&listed)
            .map(|(node, what)| Ok((text(py, node)?, text(py, what)?)))
            .transpose()
    }

    /// A float, or what raised.
    type Figure = (Option<f64>, Refused);

    fn figure(found: Result<f64, Raised>) -> Figure {
        match found {
            Ok(value) => (Some(value), None),
            Err(raised) => (None, refused(raised)),
        }
    }

    /// `voltages_reading.margin`, of the finding's bytes.
    #[pyfunction]
    fn margin(bytes: &[u8], supply_v: f64, reltol: f64) -> PyResult<Figure> {
        Ok(figure(voltages_reading::margin(
            &finding(bytes)?,
            supply_v,
            reltol,
        )))
    }

    #[pyfunction]
    fn at_most(ratio: f64, margin_of: f64) -> Figure {
        figure(voltages_reading::at_most(ratio, margin_of))
    }

    /// `voltages_reading.entry_at_most`, of the report's bytes and the
    /// item's code points.
    #[pyfunction]
    fn entry_at_most(bytes: &[u8], item: Vec<u8>) -> PyResult<Figure> {
        Ok(figure(voltages_reading::entry_at_most(
            &report(bytes)?,
            &item,
        )))
    }

    /// By node, its causes.
    type Cover = Vec<(String, Vec<&'static str>)>;

    /// `voltages_reading.cover`: by node, its causes.
    #[pyfunction]
    fn cover(bytes: &[u8]) -> PyResult<(Cover, Refused)> {
        Ok(match voltages_reading::cover(&report(bytes)?) {
            Ok(found) => (found, None),
            Err(raised) => (Vec::new(), refused(raised)),
        })
    }

    /// The least figures by class, each `(peak, duty, count)`.
    type Least = Vec<(String, (f64, f64, usize))>;

    /// `voltages_reading.least_figures`, of the report's bytes and what the
    /// target takes.
    #[pyfunction]
    fn least_figures(bytes: &[u8], taking: Taking) -> PyResult<(Least, Refused)> {
        Ok(
            match voltages_reading::least_figures(&report(bytes)?, &taken(taking)) {
                Ok(found) => (found, None),
                Err(raised) => (Vec::new(), refused(raised)),
            },
        )
    }

    /// An entry: its key, its findings by list and index, its node and its
    /// cause.
    type Entry = (String, Vec<(&'static str, usize)>, String, String);

    /// `voltages_reading.entries`, of the report's bytes.
    #[pyfunction]
    fn entries(bytes: &[u8]) -> PyResult<(Vec<Entry>, Refused)> {
        Ok(match voltages_reading::entries(&report(bytes)?) {
            Ok(found) => (
                found
                    .into_iter()
                    .map(|e| {
                        (
                            e.key,
                            e.findings.into_iter().map(place).collect(),
                            e.node,
                            e.cause,
                        )
                    })
                    .collect(),
                None,
            ),
            Err(raised) => (Vec::new(), refused(raised)),
        })
    }

    /// `voltages_reading.to_list`, of the report's bytes, the entries, what
    /// the target takes and the target's code points.
    #[pyfunction]
    fn to_list<'py>(
        py: Python<'py>,
        bytes: &[u8],
        entries: Entries,
        taking: Taking,
        target: Vec<u8>,
    ) -> PyResult<(Option<Bound<'py, PyAny>>, Refused)> {
        Ok(
            match voltages_reading::to_list(
                &report(bytes)?,
                &known(entries),
                &taken(taking),
                &target,
            ) {
                Ok(words) => (Some(text(py, &words)?), None),
                Err(raised) => (None, refused(raised)),
            },
        )
    }

    /// The crate's constants, for voltages_reading_test.py, which holds them
    /// to the Python's and to ledare/sim/tolerances.py's.
    #[pyfunction]
    fn constants() -> (
        Vec<&'static str>,
        f64,
        f64,
        f64,
        f64,
        f64,
        &'static str,
        &'static str,
    ) {
        (
            voltages_reading::CAUSES.to_vec(),
            voltages_reading::TOLERANCES,
            voltages_reading::DUTY_MARGIN,
            voltages_reading::STATIC_RELTOL,
            voltages_reading::TRANSIENT_RELTOL,
            voltages_reading::VNTOL,
            voltages_reading::READS,
            voltages_reading::SUBJECT,
        )
    }

    /// A field of a key: its value, and the identity of its object, by
    /// which a tuple's comparison ties two fields that are the same object
    /// before it compares them.
    struct Field<T> {
        value: T,
        id: usize,
    }

    impl<T: PartialEq> Field<T> {
        /// Whether a tuple's comparison ties the two: the same object, or
        /// `==`.
        fn ties(&self, other: &Field<T>) -> bool {
            self.id == other.id || self.value == other.value
        }
    }

    /// A key `(float, float, str)`, its str as its code points.
    type Key = (Field<f64>, Field<f64>, Field<Vec<u32>>);

    fn key(item: &Bound<'_, PyAny>) -> PyResult<Key> {
        let tuple = item
            .cast_exact::<PyTuple>()
            .map_err(|_| PyTypeError::new_err("a key is a tuple"))?;
        if tuple.len() != 3 {
            return Err(PyTypeError::new_err("a key is a tuple of three"));
        }
        let float = |at: usize| -> PyResult<Field<f64>> {
            let field = tuple.get_item(at)?;
            let value = field
                .cast_exact::<PyFloat>()
                .map_err(|_| PyTypeError::new_err("a key's figure is a float"))?
                .value();
            Ok(Field {
                value,
                id: field.as_ptr() as usize,
            })
        };
        let item = tuple.get_item(2)?;
        let text = item
            .cast_exact::<PyString>()
            .map_err(|_| PyTypeError::new_err("a key's item is a str"))?;
        let bytes = text.call_method1("encode", ("utf-8", "surrogatepass"))?;
        let points = listing::code_points(bytes.cast::<PyBytes>()?.as_bytes());
        Ok((
            float(0)?,
            float(1)?,
            Field {
                value: points,
                id: item.as_ptr() as usize,
            },
        ))
    }

    /// Python's `<` of two keys: the first fields that the comparison
    /// doesn't tie, by `<`.
    fn lt(a: &Key, b: &Key) -> bool {
        if !a.0.ties(&b.0) {
            return a.0.value < b.0.value;
        }
        if !a.1.ties(&b.1) {
            return a.1.value < b.1.value;
        }
        !a.2.ties(&b.2) && a.2.value < b.2.value
    }

    /// The crate's port of Python's sort, by keys `(-ratio, -volts, item)`,
    /// for voltages_reading_test.py, which holds it to `sorted`: the
    /// indices of `keys`, sorted. It reads an exact list of exact tuples of
    /// two floats and a str, which calls none of Python's hooks, each key
    /// once, and compares their fields as a tuple's comparison does.
    #[pyfunction]
    fn sort_order(keys: &Bound<'_, PyAny>) -> PyResult<Vec<usize>> {
        let list = keys
            .cast_exact::<PyList>()
            .map_err(|_| PyTypeError::new_err("the keys are a list"))?;
        let mut read: Vec<Key> = Vec::with_capacity(list.len());
        for item in list.iter() {
            read.push(key(&item)?);
        }
        let mut order: Vec<usize> = (0..read.len()).collect();
        voltages_reading::python_sort::sort(&mut order, |&a, &b| lt(&read[a], &read[b]));
        Ok(order)
    }
}
