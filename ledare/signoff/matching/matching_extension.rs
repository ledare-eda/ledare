//! `ledare.signoff.matching._matching`: the matching check's rules of a
//! group of transistors, resistors or capacitors, of the crate
//! `matching_measures`, which matching_measures.py's and
//! matching_passives.py's `measure` call, an extension of matching's own,
//! so that the check's program links it and no test's judging code does
//! (decisions/verification.md, "No action's program contains a test's
//! judging code"). A cell crosses once (`Measured`), as plain data that
//! matching_measures.py reads of its `Measured`, each element as it is
//! read: each finger's fields, each passive unit's,
//! the metal and the conductors under it by layer, the diffusion and the
//! contacts, a rectangle as (x0, y0, x1, y1) and a name as a str of UTF-8,
//! as the other sign-off crates take them. A rule's result crosses back as
//! `make_rule`'s fields with its crossings and its quantities, and an
//! error as the Python's.
//!
//! What crosses is what the action's messages hold, where the Python took
//! any of Python's values: a name with a lone surrogate, which no UTF-8
//! holds, raises a UnicodeEncodeError where it crosses, as the cells'
//! message holds none; a least size past 64 bits raises an OverflowError,
//! as the descriptor's are int64; and the multiple crosses as a float, as
//! the sign-off file's double is one, so that an int multiple of `Sizes`
//! made by hand past 2^53 is rounded to the nearest (2^53 + 1 to 2^53),
//! which can flip the verdict of a ratio that equals the rounded value,
//! and one past a float's range raises an OverflowError.

#[pyo3::pymodule]
mod _matching {
    use std::collections::{HashMap, HashSet};

    use matching_measures::{Devices, Kind, Member, Outcome, Part, Raised, Sizes};
    use pyo3::exceptions::{
        PyAssertionError, PyIndexError, PyKeyError, PyMemoryError, PyOverflowError, PyRuntimeError,
        PyTypeError, PyValueError, PyZeroDivisionError,
    };
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyDict, PyFloat, PyList, PyString, PyTuple, PyType};

    fn kind(name: &str) -> Option<Kind> {
        match name {
            "resistor" => Some(Kind::Resistor),
            "capacitor" => Some(Kind::Capacitor),
            _ => None,
        }
    }

    /// How Python reads a name's characters past ASCII as digits, which the
    /// natural order of names asks: `unicodedata.decimal`, `str.isdigit`
    /// and `sys.get_int_max_str_digits()`, each asked only where a name
    /// needs it, the first error that one raised held (report_extension.rs's
    /// `PythonDigits`, which this extension doesn't link).
    struct PythonDigits<'py> {
        py: Python<'py>,
        failed: std::cell::RefCell<Option<PyErr>>,
    }

    impl PythonDigits<'_> {
        fn held<T>(&self, result: PyResult<T>, otherwise: T) -> T {
            result.unwrap_or_else(|error| {
                self.failed.borrow_mut().get_or_insert(error);
                otherwise
            })
        }
    }

    impl signoff_items::Digits for PythonDigits<'_> {
        fn decimal(&self, c: char) -> Option<u8> {
            let asked = (|| {
                self.py
                    .import("unicodedata")?
                    .getattr("decimal")?
                    .call1((c.to_string(), self.py.None()))?
                    .extract::<Option<u8>>()
            })();
            self.held(asked, None)
        }

        fn digit(&self, c: char) -> bool {
            let asked = PyString::new(self.py, &c.to_string())
                .call_method0("isdigit")
                .and_then(|d| d.is_truthy());
            self.held(asked, false)
        }

        fn max_digits(&self) -> usize {
            let asked = (|| {
                self.py
                    .import("sys")?
                    .getattr("get_int_max_str_digits")?
                    .call0()?
                    .extract::<usize>()
            })();
            self.held(asked, 0)
        }
    }

    /// The error that the Python raised, `raised`.
    fn error(py: Python<'_>, raised: Raised) -> PyErr {
        match raised {
            Raised::Value(words) => PyValueError::new_err(words),
            Raised::ZeroDivision(words) => PyZeroDivisionError::new_err(words),
            Raised::Overflow(words) => PyOverflowError::new_err(words),
            Raised::Index(words) => PyIndexError::new_err(words),
            Raised::Rule(rule) => PyKeyError::new_err((rule,)),
            Raised::Sizes(class, polarity) => PyKeyError::new_err(((class, polarity),)),
            Raised::PassiveSizes(kind, class) => PyKeyError::new_err(((kind, class),)),
            Raised::Assertion => PyAssertionError::new_err(()),
            Raised::NotAnInt(part) => match py
                .import("builtins")
                .and_then(|b| b.getattr("int")?.call1((part,)))
            {
                Err(error) => error,
                Ok(_) => PyValueError::new_err("a name's part that Python's int reads"),
            },
        }
    }

    /// A rule's result: `make_rule`'s fields, why it doesn't apply ("" where
    /// it does), its crossings, each a drawing and its percentage, and its
    /// own quantities where it has some, by name, an int where the
    /// Python's was one.
    type RuleRead<'py> = (
        &'static str,
        f64,
        f64,
        &'static str,
        bool,
        String,
        &'static str,
        Vec<(String, f64)>,
        Option<Bound<'py, PyDict>>,
    );

    /// The rules that don't apply to a group of resistors or of
    /// capacitors, `kind`, which the crate holds it to as passed, saying
    /// why: what the cell's reading needn't hand across for them.
    #[pyfunction]
    fn inapplicable(kind_of: &str) -> PyResult<Vec<&'static str>> {
        let kind =
            kind(kind_of).ok_or_else(|| PyValueError::new_err(format!("no kind {kind_of:?}")))?;
        Ok(matching_measures::inapplicable_rules(kind))
    }

    /// A cell as the rules see it, read of the cells' message (`read`,
    /// matching_measures.py's `Measured.crossed`).
    #[pyclass(frozen)]
    struct Measured {
        measured: matching_measures::Measured,
    }

    #[pymethods]
    impl Measured {
        /// `rules` of the group `members`, each its name, its terminals'
        /// nets, its device class and polarity, of the cell placed at
        /// `path`; `related` the members of the groups that share one with
        /// it; `sizes` the multiple, a float (as the module's opening says
        /// of an int), and each class's and polarity's least width and
        /// length, where the non-minimum size is asked. Each
        /// rule's result in order, None for the same wiring, up to the one
        /// that raised, with its error, and whether it was raised before
        /// every rule.
        #[allow(clippy::type_complexity, clippy::too_many_arguments)]
        fn measure<'py>(
            &self,
            py: Python<'py>,
            path: &str,
            kind_of: &str,
            members: Vec<(String, Vec<String>, String, i64)>,
            rules: Vec<String>,
            related: HashSet<String>,
            sizes: Option<(
                f64,
                Vec<((String, i64), (i64, i64))>,
                Vec<((String, String), (i64, i64))>,
            )>,
        ) -> PyResult<(Vec<Option<RuleRead<'py>>>, bool, Option<PyErr>)> {
            let devices = match kind_of {
                "mosfet" => Devices::Mosfets,
                other => Devices::Passives(
                    kind(other)
                        .ok_or_else(|| PyValueError::new_err(format!("no kind {other:?}")))?,
                ),
            };
            let members: Vec<Member> = (members.into_iter())
                .map(|(name, own, class, polarity)| Member {
                    name,
                    own: own.into_iter().collect(),
                    class,
                    polarity,
                })
                .collect();
            // A passive class of another kind than a resistor's or a
            // capacitor's is never looked up, as the Python's never was.
            let sizes = sizes.map(|(multiple, least, passive)| Sizes {
                multiple,
                least: least.into_iter().collect::<HashMap<_, _>>(),
                passive: (passive.into_iter())
                    .filter_map(|((named, class), least)| Some(((kind(&named)?, class), least)))
                    .collect(),
            });
            let digits = PythonDigits {
                py,
                failed: std::cell::RefCell::new(None),
            };
            let found = matching_measures::measure(
                &self.measured,
                path,
                devices,
                &members,
                &rules,
                &related,
                sizes.as_ref(),
                &digits,
            );
            if let Some(failed) = digits.failed.into_inner() {
                return Ok((Vec::new(), true, Some(failed)));
            }
            let mut read = Vec::with_capacity(found.outcomes.len());
            for outcome in found.outcomes {
                read.push(match outcome {
                    Outcome::Wiring => None,
                    Outcome::Measured(r, parts) => {
                        let parts = match parts {
                            None => None,
                            Some(parts) => {
                                let dict = PyDict::new(py);
                                for (name, part) in parts {
                                    match part {
                                        Part::Float(f) => dict.set_item(name, f)?,
                                        Part::Int(n) => dict.set_item(name, n)?,
                                    }
                                }
                                Some(dict)
                            }
                        };
                        Some((
                            r.rule,
                            r.value,
                            r.limit,
                            r.unit,
                            r.passed,
                            r.detail,
                            r.inapplicable,
                            r.crossings,
                            parts,
                        ))
                    }
                });
            }
            Ok(match found.failed {
                None => (read, false, None),
                Some(failed) => (read, failed.before, Some(error(py, failed.error))),
            })
        }
    }

    fn type_name(value: &Bound<'_, PyAny>) -> String {
        (value.get_type().name())
            .map(|name| name.to_string())
            .unwrap_or_else(|_| "?".to_string())
    }

    /// A TypeError: `what` must be `kind`, not `value`'s type.
    fn not_a(what: &str, kind: &str, value: &Bound<'_, PyAny>) -> PyErr {
        PyTypeError::new_err(format!("{what} must be {kind}, not {}", type_name(value)))
    }

    /// `value`'s items, exactly a list's, read without its own code.
    fn list_of<'py>(value: &Bound<'py, PyAny>, what: &str) -> PyResult<Vec<Bound<'py, PyAny>>> {
        if !value.is_exact_instance_of::<PyList>() {
            return Err(not_a(what, "a list", value));
        }
        Ok(value.cast::<PyList>()?.iter().collect())
    }

    /// `value`'s `n` items, exactly a tuple's of `n`.
    fn tuple_of<'py>(
        value: &Bound<'py, PyAny>,
        n: usize,
        what: &str,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        if !value.is_exact_instance_of::<PyTuple>() || value.len()? != n {
            return Err(not_a(what, &format!("a tuple of {n}"), value));
        }
        Ok(value.cast::<PyTuple>()?.iter().collect())
    }

    /// `value`, exactly a str, its text.
    fn text_of(value: &Bound<'_, PyAny>, what: &str) -> PyResult<String> {
        if !value.is_exact_instance_of::<PyString>() {
            return Err(not_a(what, "a str", value));
        }
        Ok(value.cast::<PyString>()?.to_str()?.to_string())
    }

    /// `value`'s texts, exactly a list of strs.
    fn texts_of(value: &Bound<'_, PyAny>, what: &str) -> PyResult<Vec<String>> {
        (list_of(value, what)?.iter())
            .map(|item| text_of(item, what))
            .collect()
    }

    /// `value`'s pairs of texts, exactly a list of tuples of two strs.
    fn pairs_of(value: &Bound<'_, PyAny>, what: &str) -> PyResult<Vec<(String, String)>> {
        (list_of(value, what)?.iter())
            .map(|item| {
                let pair = tuple_of(item, 2, what)?;
                Ok((text_of(&pair[0], what)?, text_of(&pair[1], what)?))
            })
            .collect()
    }

    /// Each member and its terminals, exactly a list of tuples of a str and
    /// a list of pairs of strs.
    fn members_of(
        value: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<(String, matching_measures::wiring::Terminals)>> {
        (list_of(value, "the members")?.iter())
            .map(|item| {
                let pair = tuple_of(item, 2, "a member")?;
                Ok((
                    text_of(&pair[0], "a member's name")?,
                    pairs_of(&pair[1], "a member's terminals")?,
                ))
            })
            .collect()
    }

    /// A cell's nets as the same wiring reads them, the cell read flat and
    /// its inlets (`read`), crossed to its crate when a group first asks
    /// (`cross`), with the classes of network.py's ElectromigrationError and
    /// tech.py's TechError, which it raises as the Python raised them.
    #[pyclass(unsendable)]
    struct Wiring {
        pending: matching_cell::Pending,
        electromigration: Py<PyType>,
        tech_error: Py<PyType>,
    }

    #[pymethods]
    impl Wiring {
        /// The cell as network.py's `crossed` gave it and the rules that
        /// its network reads, once (matching_wiring.py's
        /// `Wiring.crossed`): a capacitor's plates refused as network.py's
        /// ElectromigrationError, a rule that the descriptor doesn't have
        /// as tech.py's TechError.
        fn prepare(&mut self, py: Python<'_>) -> PyResult<()> {
            let (electromigration, tech_error) = (
                self.electromigration.clone_ref(py),
                self.tech_error.clone_ref(py),
            );
            self.pending
                .prepare()
                .map_err(|f| cell_error(py, f, electromigration.bind(py), tech_error.bind(py)))
        }

        /// The cell crossed to the wiring's crate, of poly's typical
        /// resistance per square, exactly a float, once.
        fn cross(&mut self, py: Python<'_>, poly: &Bound<'_, PyAny>) -> PyResult<()> {
            if !poly.is_exact_instance_of::<PyFloat>() {
                return Err(not_a("poly's sheet", "a float", poly));
            }
            let poly = poly.cast::<PyFloat>()?.value();
            let (electromigration, tech_error) = (
                self.electromigration.clone_ref(py),
                self.tech_error.clone_ref(py),
            );
            self.pending
                .cross(poly)
                .map_err(|f| cell_error(py, f, electromigration.bind(py), tech_error.bind(py)))
        }
    }

    /// The names of the nets of a cell and of the cells placed in it, as
    /// the cell names them (cell.py's `Nets`).
    #[pyclass(unsendable)]
    struct Nets {
        nets: cell_tree::Nets,
    }

    #[pymethods]
    impl Nets {
        /// Net `net` of the cell placed at `path`, as the cell names it; ""
        /// for no net.
        fn net(&self, path: &str, net: &str) -> String {
            self.nets.net(path, net)
        }
    }

    /// The class that `name` names, a builtin's or `module.Class`.
    fn class_named<'py>(py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyType>> {
        let (module, class) = name.rsplit_once('.').unwrap_or(("builtins", name));
        Ok(py.import(module)?.getattr(class)?.cast_into::<PyType>()?)
    }

    /// An error of `class`, of `words`, made as `BaseException` makes one,
    /// whatever the class's own `__init__` takes, as fingers.py's
    /// FingerError and passive_units.py's UnitError take their cell and
    /// problems: its `str` the words, as the Python's was.
    fn raised_as(py: Python<'_>, class: &Bound<'_, PyType>, words: String) -> PyErr {
        let made = (|| -> PyResult<PyErr> {
            let error = class.call_method1("__new__", (class,))?;
            py.import("builtins")?
                .getattr("BaseException")?
                .getattr("__init__")?
                .call1((&error, words))?;
            Ok(PyErr::from_value(error))
        })();
        made.unwrap_or_else(|error| error)
    }

    /// What reading the cell refused, raised as the Python raised it: the
    /// sign-off cells' failures in their classes and words, fingers.py's
    /// FingerError and passive_units.py's UnitError among them; network.py's
    /// ElectromigrationError; and what reading the cell flat raised.
    fn cell_error(
        py: Python<'_>,
        failure: matching_cell::Failure,
        electromigration: &Bound<'_, PyType>,
        tech_error: &Bound<'_, PyType>,
    ) -> PyErr {
        match failure {
            matching_cell::Failure::Cells(failure) => {
                let made = (|| -> PyResult<Option<PyErr>> {
                    // FingerError and UnitError made of their cell and
                    // problems, as the Python made them, `problems` theirs.
                    let (class, cell, problems): (&str, &str, Vec<Bound<'_, PyAny>>) =
                        match &failure {
                            signoff_cells::Failure::Tech(error) => {
                                return Ok(Some(tech_raised(tech_error, error.clone())));
                            }
                            signoff_cells::Failure::Fingers(found) => (
                                "ledare.layout.fingers.FingerError",
                                &found.cell,
                                (found.problems.iter())
                                    .map(|p| PyString::new(py, p).into_any())
                                    .collect(),
                            ),
                            signoff_cells::Failure::Units(found) => (
                                "ledare.signoff.passive_units.UnitError",
                                &found.cell,
                                (found.problems.iter())
                                    .map(|p| {
                                        PyBytes::new(py, p)
                                            .call_method1("decode", ("utf-8", "surrogatepass"))
                                    })
                                    .collect::<PyResult<_>>()?,
                            ),
                            _ => return Ok(None),
                        };
                    let error =
                        class_named(py, class)?.call1((cell, PyList::new(py, problems)?))?;
                    Ok(Some(PyErr::from_value(error)))
                })();
                match made {
                    Ok(Some(error)) => error,
                    Err(error) => error,
                    Ok(None) => {
                        let (class, words) = failure.python();
                        match class_named(py, class) {
                            Ok(class) => raised_as(py, &class, words),
                            Err(error) => error,
                        }
                    }
                }
            }
            matching_cell::Failure::Electromigration(words) => {
                PyErr::from_type(electromigration.clone(), words)
            }
            // An int key, as the network's build raised it (check.rs's
            // `built`), keeps its type.
            matching_cell::Failure::Raised(raised)
                if raised.class == signoff_readings::Class::KeyError =>
            {
                match raised.words.parse::<i64>() {
                    Ok(key) => PyKeyError::new_err(key),
                    Err(_) => PyKeyError::new_err(raised.words),
                }
            }
            matching_cell::Failure::Raised(raised) => match class_named(py, raised.class.name()) {
                Ok(class) => raised_as(py, &class, raised.words),
                Err(error) => error,
            },
        }
    }

    /// A cell as the rules see it (matching_measures.py's `Measured`), of
    /// `library`, a binary Library whose top it is, and `circuit`, a binary
    /// Package: what crosses to the measures' crate, None for no group; its
    /// nets; and its wiring, None but of `descriptor`, the PDK's, crossed
    /// when a group first asks (`Wiring.prepare`, `Wiring.cross`). `rules`
    /// are the PDK's
    /// layout rules, a binary LayoutRules, by which its passives' units are
    /// found, none without; `contacts` the cut layers whose shapes the same
    /// contact positions reads; `groups` what the cell's groups read, each
    /// (path, kind, members, rules), None for everything. Every argument is
    /// read whole, of exact types; what reading the cell refuses is raised
    /// as the Python raised it, `electromigration` and `tech_error` the
    /// classes of network.py's ElectromigrationError and tech.py's
    /// TechError.
    #[pyfunction]
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn read(
        py: Python<'_>,
        library: &Bound<'_, PyAny>,
        circuit: &Bound<'_, PyAny>,
        rules: &Bound<'_, PyAny>,
        descriptor: &Bound<'_, PyAny>,
        contacts: &Bound<'_, PyAny>,
        groups: &Bound<'_, PyAny>,
        electromigration: Bound<'_, PyType>,
        tech_error: Bound<'_, PyType>,
    ) -> PyResult<(Option<Measured>, Nets, Option<Wiring>)> {
        let bytes_of = |value: &Bound<'_, PyAny>, what: &str| -> PyResult<Vec<u8>> {
            if !value.is_exact_instance_of::<PyBytes>() {
                return Err(not_a(what, "bytes", value));
            }
            Ok(value.cast::<PyBytes>()?.as_bytes().to_vec())
        };
        let library = bytes_of(library, "the library")?;
        let circuit = bytes_of(circuit, "the circuit")?;
        let rules = if rules.is_none() {
            None
        } else {
            Some(bytes_of(rules, "the layout rules")?)
        };
        let descriptor = if descriptor.is_none() {
            None
        } else {
            Some(bytes_of(descriptor, "the descriptor")?)
        };
        let contacts = texts_of(contacts, "the contacts' layers")?;
        let groups = if groups.is_none() {
            None
        } else {
            Some(
                (list_of(groups, "the groups")?.iter())
                    .map(|item| {
                        let each = tuple_of(item, 4, "a group")?;
                        Ok(matching_cell::Asked {
                            path: text_of(&each[0], "a group's path")?,
                            kind: text_of(&each[1], "a group's kind")?,
                            members: texts_of(&each[2], "a group's members")?,
                            rules: texts_of(&each[3], "a group's rules")?,
                        })
                    })
                    .collect::<PyResult<Vec<_>>>()?,
            )
        };
        let decode = buffa::DecodeOptions::new().with_element_memory_limit(usize::MAX);
        let package: circuit_rust_proto::ledare::Package = decode
            .clone()
            .decode_from_slice(&circuit)
            .map_err(|e| PyValueError::new_err(format!("the circuit: {e}")))?;
        let rules: Option<pdk_rust_proto::ledare::LayoutRules> = (rules.as_deref())
            .map(|bytes| {
                decode
                    .clone()
                    .decode_from_slice(bytes)
                    .map_err(|e| PyValueError::new_err(format!("the layout rules: {e}")))
            })
            .transpose()?;
        let pdk: Option<pdk_rust_proto::ledare::Pdk> = (descriptor.as_deref())
            .map(|bytes| {
                decode
                    .clone()
                    .decode_from_slice(bytes)
                    .map_err(|e| PyValueError::new_err(format!("the descriptor: {e}")))
            })
            .transpose()?;
        let tree = cell_tree::Tree::read(library)
            .map_err(|e| PyValueError::new_err(format!("the library: {e}")))?;
        let found = matching_cell::read(
            &tree,
            &package,
            rules.as_ref(),
            pdk.as_ref(),
            &contacts,
            groups.as_deref(),
        )
        .map_err(|failure| cell_error(py, failure, &electromigration, &tech_error))?;
        Ok((
            found.measured.map(|measured| Measured { measured }),
            Nets { nets: found.nets },
            found.wiring.map(|pending| Wiring {
                pending,
                electromigration: electromigration.unbind(),
                tech_error: tech_error.unbind(),
            }),
        ))
    }

    /// The rules' refusal as tech.py's: `error`, its TechError, with the
    /// rules' words, or the Python's arithmetic's.
    fn tech_raised(error: &Bound<'_, PyType>, failure: tech::Error) -> PyErr {
        match failure {
            tech::Error::Rules(message) => PyErr::from_type(error.clone(), message),
            tech::Error::NoGrid => PyZeroDivisionError::new_err(failure.to_string()),
            tech::Error::Overflow => PyOverflowError::new_err(failure.to_string()),
            tech::Error::NoStep => PyIndexError::new_err(failure.to_string()),
        }
    }

    /// What the same wiring refused, raised as the Python raised it:
    /// network.py's ElectromigrationError, tech.py's TechError, SciPy's
    /// RuntimeError of a matrix that won't factor, in its words, of a
    /// conductance of no finite value as of a piece that reaches no node at
    /// 0 V, as SuperLU met them all, NumPy's LinAlgError of a block that
    /// won't invert, the KeyError of a net that the cell draws no network
    /// of, and the Python's arithmetic's.
    fn wiring_error(
        py: Python<'_>,
        failure: matching_measures::wiring::Failure,
        electromigration: &Bound<'_, PyType>,
        tech_error: &Bound<'_, PyType>,
    ) -> PyErr {
        use em_network::measuring::Refused;
        use em_network::solve::Error;
        use matching_measures::wiring::Failure;
        match failure {
            Failure::Refused(Refused::Raised(raised)) => match raised {
                em_network::Raised::Electromigration(words) => {
                    PyErr::from_type(electromigration.clone(), words)
                }
                em_network::Raised::Assertion(words) => PyAssertionError::new_err(words),
                em_network::Raised::Overflow(words) => PyOverflowError::new_err(words),
                em_network::Raised::Value(words) => PyValueError::new_err(words),
                em_network::Raised::Index(words) => PyIndexError::new_err(words),
                em_network::Raised::ZeroDivision(words) => PyZeroDivisionError::new_err(words),
                em_network::Raised::Memory(words) => PyMemoryError::new_err(words),
                em_network::Raised::Key(key) => PyKeyError::new_err(key),
            },
            Failure::Refused(Refused::Tech(failure)) => tech_raised(tech_error, failure),
            Failure::Refused(Refused::Solve(Error::OutOfMemory)) => {
                PyMemoryError::new_err(Error::OutOfMemory.to_string())
            }
            Failure::Refused(Refused::Solve(_)) => {
                PyRuntimeError::new_err("Factor is exactly singular")
            }
            Failure::Singular => match (py.import("numpy.linalg"))
                .and_then(|linalg| linalg.getattr("LinAlgError"))
                .and_then(|class| Ok(class.cast_into::<PyType>()?))
            {
                Ok(class) => PyErr::from_type(class, "Singular matrix"),
                Err(error) => error,
            },
            Failure::NoNetwork(net) => PyKeyError::new_err(net),
        }
    }

    /// The nets that every member is on, with the terminals that the same
    /// wiring compares there (matching_wiring.py's `shared`), of each
    /// member's terminals and their nets, in their order, exactly a list
    /// of tuples of a str and a list of pairs of strs; an IndexError where
    /// there is no member, as the Python indexed the first.
    #[pyfunction]
    fn shared(members: &Bound<'_, PyAny>) -> PyResult<Vec<(String, Vec<String>)>> {
        let members = members_of(members)?;
        matching_measures::wiring::shared(&members)
            .ok_or_else(|| PyIndexError::new_err("list index out of range"))
    }

    /// The same wiring's verdict of a group (matching_wiring.py's
    /// `same_wiring`): its value in percent, None where no net was
    /// compared, whether it passes, and its words; and how far apart the
    /// members' wiring is on each net that they share, by the module's
    /// name for it. `wiring` reads the cell's nets, None where the members
    /// share none; `flat` names each member's device as the measured cell
    /// does, a member of `members` each, which a mapping to another refuses
    /// as a ValueError, as the Python's mapping, made of the members, met
    /// none. Every argument is read whole, of exact types.
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn same_wiring(
        py: Python<'_>,
        mut wiring: Option<PyRefMut<'_, Wiring>>,
        flat: &Bound<'_, PyAny>,
        members: &Bound<'_, PyAny>,
        nets: &Bound<'_, PyAny>,
        named: &Bound<'_, PyAny>,
        unit: &Bound<'_, PyAny>,
    ) -> PyResult<((Option<f64>, bool, String), Vec<(String, f64)>)> {
        let flat = pairs_of(flat, "the flat names")?;
        let members = members_of(members)?;
        let nets = (list_of(nets, "the shared nets")?.iter())
            .map(|item| {
                let pair = tuple_of(item, 2, "a shared net")?;
                Ok((
                    text_of(&pair[0], "a shared net")?,
                    texts_of(&pair[1], "a shared net's terminals")?,
                ))
            })
            .collect::<PyResult<Vec<_>>>()?;
        if !named.is_exact_instance_of::<PyDict>() {
            return Err(not_a("the nets' names", "a dict", named));
        }
        let named = (named.cast::<PyDict>()?.iter())
            .map(|(k, v)| Ok((text_of(&k, "a net")?, text_of(&v, "a net's name")?)))
            .collect::<PyResult<HashMap<String, String>>>()?;
        let unit = text_of(unit, "the unit")?;
        if let Some((device, member)) =
            (flat.iter()).find(|(_, member)| !members.iter().any(|(m, _)| m == member))
        {
            return Err(PyValueError::new_err(format!(
                "the flat names map {device} to {member}, which isn't one of the members"
            )));
        }
        if !nets.is_empty() && wiring.is_none() {
            return Err(PyValueError::new_err(
                "the members share nets, and no wiring reads them",
            ));
        }
        if let Some(missing) = nets.iter().find(|(local, _)| !named.contains_key(local)) {
            return Err(PyKeyError::new_err(missing.0.clone()));
        }
        let classes = (wiring.as_ref())
            .map(|w| (w.electromigration.clone_ref(py), w.tech_error.clone_ref(py)));
        let inner = match wiring.as_deref_mut() {
            None => None,
            Some(w) => Some(w.pending.wiring().ok_or_else(|| {
                PyValueError::new_err("the wiring isn't crossed: cross it first (Wiring.cross)")
            })?),
        };
        let (verdict, spreads) =
            matching_measures::wiring::same_wiring(inner, &flat, &members, &nets, &named, &unit)
                .map_err(|failure| match &classes {
                    Some((electromigration, tech_error)) => {
                        wiring_error(py, failure, electromigration.bind(py), tech_error.bind(py))
                    }
                    None => PyValueError::new_err("no wiring"),
                })?;
        Ok(((verdict.value, verdict.passed, verdict.detail), spreads))
    }
}
