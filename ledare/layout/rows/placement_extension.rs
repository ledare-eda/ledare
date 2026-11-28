//! `ledare.layout.rows._placement`: the rows' placement, of the crate
//! `rows` (proposals/done/rows_in_rust.md, "The extension"), which the
//! routing lowering may not import. Where the crate reads the crates of the
//! layout's core (`_core`), it links its own copy of them: no Rust value
//! crosses between the two extensions. Each function converts Python's
//! values and calls the crate that holds the logic, where a caller outside
//! the crate needs it: the declarations' checks and patterns, the mirroring's
//! images, the placement, and what sign-off draws again of the rows
//! (rows/redrawing.py).
//!
//! A declaration crosses as Python's `Taps` or `Transistors`, or native.py's
//! `Resistors`, `Capacitors`, `CapacitorUnits`, `Diodes` or `Instances`, whose fields
//! this reads by
//! their attributes; an argument that a check may find of the
//! wrong type as a `rows::text::Value`, with its repr where it is none of
//! Python's plain values. The circuit's MOSFETs cross as their messages'
//! bytes, which the crate reads as the circuit's buffa messages. A problem
//! comes back as its path, what is wrong and what would be valid, of which
//! the wrapper makes its `Problem`; an error is the caller's Python class,
//! which `Declarations` was made with. A planned row's group crosses as
//! mos.py's `Group`, read by its attributes. The assembly crosses
//! once, on messages: `Requests` writes Python's declarations, as given,
//! into a `PlaceRequest`'s bytes, `request` derives the rest from a
//! layout's module and statements (the crate `rows_inputs`), `place`
//! takes a request's bytes and returns its `PlaceResult`'s, and `rendered`
//! says the rows' problems that a result names. The rows' pairs' check,
//! `Pairs`, reads the circuit's package and module and the declarations as
//! their messages' bytes. A drawer's rows step, `placed_rows`, places the
//! rows of place_rows' inputs as their bytes, by the build's rows step
//! (the crate `rows_step`).

#[pyo3::pymodule]
mod _placement {
    use std::collections::HashSet;

    use buffa::Message;
    use circuit_rust_proto::ledare::{Module, Mosfet, Package};
    use devices::Rect;
    use devices::mos::{self, Group};
    use pdk_rust_proto::ledare::Pdk;
    use placement_rust_proto::ledare::rows::{self as placement, PlaceRequest};
    use pyo3::exceptions::{
        PyAssertionError, PyIndexError, PyKeyError, PyOverflowError, PyRuntimeError, PyTypeError,
        PyValueError, PyZeroDivisionError,
    };
    use pyo3::intern;
    use pyo3::prelude::*;
    use pyo3::types::{PyBool, PyBytes, PyInt, PyList, PyString, PyTuple, PyType};
    use rows::building;
    use rows::checking::Devices;
    use rows::declarations::{
        self as declared, CapacitorUnits, Capacitors, CellRow, Diodes, Instances, Item, Resistors,
        Taps, Transistors,
    };
    use rows::mirroring;
    use rows::native::{Native, StatedGap};
    use rows::planning;
    use rows::rings;
    use rows::stacking;
    use rows::text::{Value, quote};
    use tech::LeastRows;

    /// `text` after where its declaration was written, "ota_layout.py:31:
    /// ..."; `text` alone without a source.
    #[pyfunction]
    #[pyo3(signature = (source, text))]
    fn located(source: Option<String>, text: &str) -> String {
        declared::located(&source, text)
    }

    /// Python's repr of `text`, as the crate writes it in its messages.
    #[pyfunction]
    fn repr(text: &str) -> String {
        python_format::repr(text)
    }

    /// Whether `text` is a word of letters, digits or `_`, as Python's
    /// regular expressions read `\w`, one character at least.
    #[pyfunction]
    fn words(text: &str) -> bool {
        !text.is_empty() && text.chars().all(rows::text::is_word)
    }

    /// `text`'s words, as Python's `text.split()` gives them.
    #[pyfunction]
    fn split(text: &str) -> Vec<&str> {
        rows::text::split(text)
    }

    /// The order in which Python's set of the ints `values` iterates, as
    /// the rows' crate computes it (`rows::text::set_order`).
    #[pyfunction]
    fn set_order(values: Vec<i64>) -> Vec<i64> {
        rows::text::set_order(values)
    }

    /// A value that a check may find of the wrong type, read by a stack of
    /// its own, not by recursion, so that reading a value of any depth costs
    /// the heap alone: one that holds itself, at any depth, or that is
    /// nested more than 1,000 levels deep, is a RecursionError, the refusal
    /// that !1202's review chose, so that no other reading of a value past
    /// it need meet it. The stack is this reading's and the writer's
    /// (`Value::written`) alone: `Value`'s derived clone, drop, comparison
    /// and debug, and the messages' and the declarations' walks of a value,
    /// recurse, which the 1,000 levels keep within a thread's default
    /// stack.
    fn value(obj: &Bound<'_, PyAny>) -> PyResult<Value> {
        /// A tuple or a list being read: its items, the next to read, those
        /// read, whether it is a tuple, and its address.
        struct Open<'py> {
            items: Vec<Bound<'py, PyAny>>,
            next: usize,
            read: Vec<Value>,
            tuple: bool,
            address: usize,
        }
        let mut open: Vec<Open<'_>> = Vec::new();
        let mut on_path: HashSet<usize> = HashSet::new();
        let mut next = obj.clone();
        loop {
            let tuple = next.cast::<PyTuple>().ok();
            let list = next.cast::<PyList>().ok();
            let mut done = if tuple.is_some() || list.is_some() {
                let address = next.as_ptr() as usize;
                if on_path.contains(&address) {
                    return Err(pyo3::exceptions::PyRecursionError::new_err(
                        "a declaration's value holds itself",
                    ));
                }
                if open.len() >= 1000 {
                    return Err(pyo3::exceptions::PyRecursionError::new_err(
                        "a declaration's value is nested deeper than 1000 levels",
                    ));
                }
                on_path.insert(address);
                let items: Vec<Bound<'_, PyAny>> = match (&tuple, &list) {
                    (Some(items), _) => items.iter().collect(),
                    (_, Some(items)) => items.iter().collect(),
                    _ => unreachable!("a tuple or a list"),
                };
                open.push(Open {
                    items,
                    next: 0,
                    read: Vec::new(),
                    tuple: tuple.is_some(),
                    address,
                });
                None
            } else {
                Some(leaf(&next)?)
            };
            // The value read to the innermost open, and the next item, or,
            // of an open read whole, its value to the one around it.
            loop {
                let Some(top) = open.last_mut() else {
                    return Ok(done.expect("a value read"));
                };
                if let Some(value) = done.take() {
                    top.read.push(value);
                }
                if top.next < top.items.len() {
                    next = top.items[top.next].clone();
                    top.next += 1;
                    break;
                }
                let closed = open.pop().expect("an open tuple or list");
                on_path.remove(&closed.address);
                done = Some(if closed.tuple {
                    Value::Tuple(closed.read)
                } else {
                    Value::List(closed.read)
                });
            }
        }
    }

    /// A value that holds no other: None, a bool, an int of 64 bits, a str,
    /// or any other by its repr and what the checks ask of it.
    fn leaf(obj: &Bound<'_, PyAny>) -> PyResult<Value> {
        if obj.is_none() {
            return Ok(Value::None);
        }
        if let Ok(b) = obj.cast::<PyBool>() {
            return Ok(Value::Bool(b.is_true()));
        }
        if obj.is_exact_instance_of::<PyInt>()
            && let Ok(n) = obj.extract::<i64>()
        {
            return Ok(Value::Int(n));
        }
        if let Ok(text) = obj.cast::<PyString>() {
            return Ok(Value::Str(text.to_str()?.to_string()));
        }
        // An int of a subclass of int's, as `isinstance(value, int)` takes
        // it, by its value where it holds in 64 bits; an int past them, of
        // none, as no check takes it.
        let int = if obj.is_instance_of::<PyInt>() {
            obj.extract::<i64>().ok()
        } else {
            None
        };
        Ok(Value::Other {
            repr: obj.repr()?.to_str()?.to_string(),
            truthy: obj.is_truthy()?,
            zero: obj.eq(0)?,
            one: obj.eq(1)?,
            int,
        })
    }

    /// An attribute of `obj`, as a value.
    fn attribute(obj: &Bound<'_, PyAny>, name: &str) -> PyResult<Value> {
        value(&obj.getattr(name)?)
    }

    /// A declaration's source: a str, or None for nowhere.
    fn source(obj: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
        obj.getattr("source")?.extract()
    }

    fn strs(obj: &Bound<'_, PyAny>, name: &str) -> PyResult<Vec<String>> {
        obj.getattr(name)?.extract()
    }

    /// The circuit's MOSFETs, a mapping of their messages by name.
    fn devices(mapping: &Bound<'_, PyAny>) -> PyResult<Devices> {
        let mut found = Devices::new();
        for item in mapping.call_method0("items")?.try_iter()? {
            let (name, mosfet): (String, Bound<'_, PyAny>) = item?.extract()?;
            let bytes: Vec<u8> = mosfet.call_method0("SerializeToString")?.extract()?;
            let mosfet = Mosfet::decode_from_slice(&bytes).map_err(|e| {
                PyValueError::new_err(format!("{name}'s message doesn't decode: {e}"))
            })?;
            found.insert(name, mosfet);
        }
        Ok(found)
    }

    /// mos.py's `Group`, by its attributes and its MOSFET's, as `_core`
    /// reads one.
    fn group_of(group: &Bound<'_, PyAny>) -> PyResult<Group> {
        let py = group.py();
        let mosfet = group.getattr(intern!(py, "mosfet"))?;
        let field =
            |name: &Bound<'_, PyString>| -> PyResult<String> { mosfet.getattr(name)?.extract() };
        Ok(Group {
            device: group.getattr(intern!(py, "device"))?.extract()?,
            d: field(intern!(py, "d"))?,
            g: field(intern!(py, "g"))?,
            s: field(intern!(py, "s"))?,
            b: field(intern!(py, "b"))?,
            cell: field(intern!(py, "cell"))?,
            device_class: field(intern!(py, "device_class"))?,
            polarity: mosfet.getattr(intern!(py, "polarity"))?.extract()?,
            width: mosfet.getattr(intern!(py, "finger_width_nm"))?.extract()?,
            length: mosfet.getattr(intern!(py, "length_nm"))?.extract()?,
            fingers: group.getattr(intern!(py, "fingers"))?.extract()?,
            flipped: group.getattr(intern!(py, "flipped"))?.is_truthy()?,
            dummy: group.getattr(intern!(py, "dummy"))?.is_truthy()?,
            matched: group.getattr(intern!(py, "matched"))?.is_truthy()?,
        })
    }

    /// Groups, by their attributes.
    fn groups(groups: &Bound<'_, PyAny>) -> PyResult<Vec<Group>> {
        groups.try_iter()?.map(|g| group_of(&g?)).collect()
    }

    /// A row of taps, `Taps`, by its attributes.
    fn read_taps(obj: &Bound<'_, PyAny>) -> PyResult<Taps> {
        Ok(Taps {
            name: obj.getattr("name")?.extract()?,
            net: obj.getattr("net")?.extract()?,
            rail_width: attribute(obj, "rail_width")?,
            contact_rows: attribute(obj, "contact_rows")?,
            width: attribute(obj, "width")?,
            ring: obj.getattr("ring")?.extract()?,
            around: obj.getattr("around")?.extract()?,
            source: source(obj)?,
        })
    }

    /// A row of transistors, `Transistors`, by its attributes.
    fn read_transistors(obj: &Bound<'_, PyAny>) -> PyResult<Transistors> {
        Ok(Transistors {
            name: obj.getattr("name")?.extract()?,
            left: strs(obj, "left")?,
            right: obj.getattr("right")?.extract()?,
            marks: strs(obj, "marks")?,
            sd: attribute(obj, "sd")?,
            dummies: attribute(obj, "dummies")?,
            butted: attribute(obj, "butted")?,
            source: source(obj)?,
        })
    }

    /// A row of resistors, native.py's `Resistors`, by its attributes.
    fn read_resistors(obj: &Bound<'_, PyAny>) -> PyResult<Resistors> {
        let flipped = obj.getattr("flipped")?;
        let flipped_names = if flipped.is_instance_of::<PyString>() {
            Vec::new()
        } else {
            flipped
                .try_iter()?
                .map(|name| name?.extract())
                .collect::<PyResult<_>>()?
        };
        Ok(Resistors {
            left: strs(obj, "left")?,
            right: obj.getattr("right")?.extract()?,
            name: attribute(obj, "name")?,
            flipped: value(&flipped)?,
            flipped_names,
            turned: obj.getattr("turned")?.extract()?,
            source: source(obj)?,
        })
    }

    /// A row of a capacitor, native.py's `Capacitors`, by its attributes.
    fn read_capacitors(obj: &Bound<'_, PyAny>) -> PyResult<Capacitors> {
        Ok(Capacitors {
            names: strs(obj, "names")?,
            name: attribute(obj, "name")?,
            contacts: attribute(obj, "contacts")?,
            turned: obj.getattr("turned")?.extract()?,
            source: source(obj)?,
        })
    }

    /// A row of a diode, native.py's `Diodes`, by its attributes.
    fn read_diodes(obj: &Bound<'_, PyAny>) -> PyResult<Diodes> {
        Ok(Diodes {
            names: strs(obj, "names")?,
            name: attribute(obj, "name")?,
            source: source(obj)?,
        })
    }

    /// A row of capacitor units, native.py's `CapacitorUnits`, by its
    /// attributes.
    fn read_capacitor_units(obj: &Bound<'_, PyAny>) -> PyResult<CapacitorUnits> {
        Ok(CapacitorUnits {
            places: strs(obj, "places")?,
            name: attribute(obj, "name")?,
            legs: attribute(obj, "legs")?,
            turned: obj.getattr("turned")?.extract()?,
            source: source(obj)?,
        })
    }

    /// A row of cells, native.py's `Instances`, by its attributes: its
    /// turns as pairs of a name and an int, which its constructor checks.
    fn read_instances(obj: &Bound<'_, PyAny>) -> PyResult<Instances> {
        Ok(Instances {
            left: strs(obj, "left")?,
            right: obj.getattr("right")?.extract()?,
            name: attribute(obj, "name")?,
            mirrored: strs(obj, "mirrored")?,
            turned: obj.getattr("turned")?.extract()?,
            source: source(obj)?,
        })
    }

    /// The rows' declarations, which know Python's classes of them: `Taps`
    /// and `Transistors`, which they read, and the errors that they raise,
    /// `DeclarationError` for a declaration's and `RowsError` for the rest.
    #[pyclass(frozen)]
    struct Declarations {
        taps: Py<PyType>,
        transistors: Py<PyType>,
        declaration_error: Py<PyType>,
        rows_error: Py<PyType>,
    }

    impl Declarations {
        fn declaration_error(&self, py: Python<'_>, message: String) -> PyErr {
            PyErr::from_type(self.declaration_error.bind(py).clone(), message)
        }

        fn rows_error(&self, py: Python<'_>, message: String) -> PyErr {
            PyErr::from_type(self.rows_error.bind(py).clone(), message)
        }

        /// A row of transistors or of taps, or None for anything else.
        fn read_row(&self, obj: &Bound<'_, PyAny>) -> PyResult<Option<CellRow>> {
            let py = obj.py();
            if obj.is_instance(self.taps.bind(py))? {
                return Ok(Some(CellRow::Taps(read_taps(obj)?)));
            }
            if obj.is_instance(self.transistors.bind(py))? {
                return Ok(Some(CellRow::Transistors(read_transistors(obj)?)));
            }
            Ok(None)
        }

        /// Rows of transistors and of taps, refusing anything else.
        fn read_rows(&self, rows: &Bound<'_, PyAny>) -> PyResult<Vec<CellRow>> {
            rows.try_iter()?
                .map(|row| {
                    let row = row?;
                    self.read_row(&row)?.ok_or_else(|| {
                        PyTypeError::new_err(format!(
                            "{} is no row of transistors or of taps",
                            row.repr()
                                .map_or_else(|_| "?".to_string(), |r| r.to_string())
                        ))
                    })
                })
                .collect()
        }
    }

    /// A pattern's sides and marks, as Python's tuples take them.
    type Sides = (Vec<String>, Option<Vec<String>>, Vec<String>);

    #[pymethods]
    impl Declarations {
        #[new]
        fn new(
            taps: Bound<'_, PyType>,
            transistors: Bound<'_, PyType>,
            declaration_error: Bound<'_, PyType>,
            rows_error: Bound<'_, PyType>,
        ) -> Self {
            Declarations {
                taps: taps.unbind(),
                transistors: transistors.unbind(),
                declaration_error: declaration_error.unbind(),
                rows_error: rows_error.unbind(),
            }
        }

        /// The left and the right side of row string `text`, and the marks
        /// between the left side's neighbours; a `RowsError` if it isn't a
        /// row.
        fn parse_row(&self, py: Python<'_>, text: &str) -> PyResult<Sides> {
            let pattern = declared::parse_row(text)
                .map_err(|wrong| self.rows_error(py, format!("{}: {wrong}", quote(text))))?;
            Ok((pattern.left, pattern.right, pattern.marks))
        }

        /// The pattern of `row(names, sd=..., dummies=..., butted=...)`,
        /// written at `source`, or its `DeclarationError`.
        fn row(
            &self,
            py: Python<'_>,
            names: &str,
            sd: &Bound<'_, PyAny>,
            dummies: &Bound<'_, PyAny>,
            butted: &Bound<'_, PyAny>,
            source: Option<String>,
        ) -> PyResult<Sides> {
            let (sd, dummies, butted) = (value(sd)?, value(dummies)?, value(butted)?);
            let pattern = declared::row(names, &sd, &dummies, &butted).map_err(|wrong| {
                let call = declared::row_call(names, &sd, &dummies, &butted);
                self.declaration_error(py, declared::located(&source, &format!("{call}: {wrong}")))
            })?;
            Ok((pattern.left, pattern.right, pattern.marks))
        }

        /// Refuse a row of taps, `taps`, that `Taps` refuses, after its
        /// source and its code.
        fn check_taps(&self, py: Python<'_>, taps: &Bound<'_, PyAny>) -> PyResult<()> {
            let taps = read_taps(taps)?;
            declared::check_taps(&taps).map_err(|wrong| {
                let code = declared::taps_repr(&taps);
                self.declaration_error(
                    py,
                    declared::located(&taps.source, &format!("{code}: {wrong}")),
                )
            })
        }

        /// A row of transistors or of taps as the code that makes it.
        fn code(&self, row: &Bound<'_, PyAny>) -> PyResult<String> {
            let row = self.read_row(row)?.ok_or_else(|| {
                PyTypeError::new_err("the code of a row of transistors or of taps")
            })?;
            Ok(row.code())
        }

        /// The ring that a ring of `rows` named `name`, written at
        /// `source`, surrounds, "" for none; or its `DeclarationError`.
        fn ring(
            &self,
            py: Python<'_>,
            rows: Vec<Bound<'_, PyAny>>,
            name: &Bound<'_, PyAny>,
            source: Option<String>,
        ) -> PyResult<String> {
            let items = rows
                .iter()
                .map(|row| {
                    Ok(match self.read_row(row)? {
                        Some(row) => Item::Row(row),
                        None => Item::Other(value(row)?),
                    })
                })
                .collect::<PyResult<Vec<_>>>()?;
            let name = value(name)?;
            declared::ring(&items, &name).map_err(|wrong| {
                let call = declared::ring_call(&items, &name);
                self.declaration_error(py, declared::located(&source, &format!("{call}: {wrong}")))
            })
        }

        /// The sides of `resistors(names, name=..., flipped=...)`, written
        /// at `source`, or its `RowsError`, after its source.
        fn resistors(
            &self,
            py: Python<'_>,
            names: &str,
            name: &Bound<'_, PyAny>,
            flipped: &Bound<'_, PyAny>,
            source: Option<String>,
        ) -> PyResult<(Vec<String>, Option<Vec<String>>)> {
            let name = value(name)?;
            let flipped = flipped.cast::<PyString>().ok().map(|f| f.to_string());
            declared::resistors(names, flipped.as_deref()).map_err(|wrong| {
                let call = declared::resistors_call(names, &name);
                self.rows_error(py, declared::located(&source, &format!("{call}: {wrong}")))
            })
        }

        /// Refuse a row of resistors, `row`, that `Resistors` refuses,
        /// after its source and its code.
        fn check_resistors(&self, py: Python<'_>, row: &Bound<'_, PyAny>) -> PyResult<()> {
            let row = read_resistors(row)?;
            declared::check_resistors(&row).map_err(|wrong| {
                let code = declared::resistors_repr(&row);
                self.rows_error(
                    py,
                    declared::located(&row.source, &format!("{code}: {wrong}")),
                )
            })
        }

        /// A row of resistors as the code that makes it.
        fn resistors_code(&self, row: &Bound<'_, PyAny>) -> PyResult<String> {
            Ok(declared::resistors_repr(&read_resistors(row)?))
        }

        /// Each resistor of a mirrored row and its mirror image.
        fn resistor_images(&self, row: &Bound<'_, PyAny>) -> PyResult<Vec<(String, String)>> {
            Ok(declared::resistor_images(&read_resistors(row)?))
        }

        /// The capacitor of `capacitors(names, name=..., contacts=...)`,
        /// written at `source`, or its `RowsError`, after its source.
        fn capacitors(
            &self,
            py: Python<'_>,
            names: &str,
            name: &Bound<'_, PyAny>,
            contacts: &Bound<'_, PyAny>,
            source: Option<String>,
        ) -> PyResult<Vec<String>> {
            let (name, contacts) = (value(name)?, value(contacts)?);
            declared::capacitors(names, &contacts).map_err(|wrong| {
                let call = declared::capacitors_call(names, &name, &contacts);
                self.rows_error(py, declared::located(&source, &format!("{call}: {wrong}")))
            })
        }

        /// Refuse a row of a capacitor, `row`, that `Capacitors` refuses,
        /// after its source and its code.
        fn check_capacitors(&self, py: Python<'_>, row: &Bound<'_, PyAny>) -> PyResult<()> {
            let row = read_capacitors(row)?;
            declared::check_capacitors(&row).map_err(|wrong| {
                let code = declared::capacitors_repr(&row);
                self.rows_error(
                    py,
                    declared::located(&row.source, &format!("{code}: {wrong}")),
                )
            })
        }

        /// A row of a capacitor as the code that makes it.
        fn capacitors_code(&self, row: &Bound<'_, PyAny>) -> PyResult<String> {
            Ok(declared::capacitors_repr(&read_capacitors(row)?))
        }

        /// Refuse a row of a diode, `row`, that `Diodes` refuses, after its
        /// source and its code.
        fn check_diodes(&self, py: Python<'_>, row: &Bound<'_, PyAny>) -> PyResult<()> {
            let row = read_diodes(row)?;
            declared::check_diodes(&row).map_err(|wrong| {
                let code = declared::diodes_repr(&row);
                self.rows_error(
                    py,
                    declared::located(&row.source, &format!("{code}: {wrong}")),
                )
            })
        }

        /// A row of a diode as the code that makes it.
        fn diodes_code(&self, row: &Bound<'_, PyAny>) -> PyResult<String> {
            Ok(declared::diodes_repr(&read_diodes(row)?))
        }

        /// The places of `capacitor_units(pattern, name=..., legs=...)`,
        /// written at `source`, or its `RowsError`, after its source.
        fn capacitor_units(
            &self,
            py: Python<'_>,
            pattern: &str,
            name: &Bound<'_, PyAny>,
            legs: &Bound<'_, PyAny>,
            source: Option<String>,
        ) -> PyResult<Vec<String>> {
            let (name, legs) = (value(name)?, value(legs)?);
            declared::capacitor_units(pattern, &legs).map_err(|wrong| {
                let call = declared::capacitor_units_call(pattern, &name, &legs);
                self.rows_error(py, declared::located(&source, &format!("{call}: {wrong}")))
            })
        }

        /// Refuse a row of capacitor units, `row`, that `CapacitorUnits`
        /// refuses, after its source and its code.
        fn check_capacitor_units(&self, py: Python<'_>, row: &Bound<'_, PyAny>) -> PyResult<()> {
            let row = read_capacitor_units(row)?;
            declared::check_capacitor_units(&row).map_err(|wrong| {
                let code = declared::capacitor_units_repr(&row);
                self.rows_error(
                    py,
                    declared::located(&row.source, &format!("{code}: {wrong}")),
                )
            })
        }

        /// A row of capacitor units as the code that makes it.
        fn capacitor_units_code(&self, row: &Bound<'_, PyAny>) -> PyResult<String> {
            Ok(declared::capacitor_units_repr(&read_capacitor_units(row)?))
        }

        /// The sides of `instances(names, name=..., ...)`, written at
        /// `source`, or its `RowsError`, after its source.
        fn instances(
            &self,
            py: Python<'_>,
            names: &str,
            name: &Bound<'_, PyAny>,
            source: Option<String>,
        ) -> PyResult<(Vec<String>, Option<Vec<String>>)> {
            let name = value(name)?;
            declared::instances(names).map_err(|wrong| {
                let call = declared::instances_call(names, &name);
                self.rows_error(py, declared::located(&source, &format!("{call}: {wrong}")))
            })
        }

        /// Refuse a row of cells, `row`, that `Instances` refuses, after
        /// its source and its code.
        fn check_instances(&self, py: Python<'_>, row: &Bound<'_, PyAny>) -> PyResult<()> {
            let row = read_instances(row)?;
            declared::check_instances(&row).map_err(|wrong| {
                let code = declared::instances_repr(&row);
                self.rows_error(
                    py,
                    declared::located(&row.source, &format!("{code}: {wrong}")),
                )
            })
        }

        /// A row of cells as the code that makes it.
        fn instances_code(&self, row: &Bound<'_, PyAny>) -> PyResult<String> {
            Ok(declared::instances_repr(&read_instances(row)?))
        }

        /// Refuse a frame named `name` of `rows` rows that `Frame` refuses.
        fn check_frame(
            &self,
            py: Python<'_>,
            name: &Bound<'_, PyAny>,
            rows: usize,
        ) -> PyResult<()> {
            let name = value(name)?;
            declared::check_frame(&name, rows).map_err(|wrong| {
                let call = declared::frame_call(&name);
                self.rows_error(py, format!("{call}: {wrong}"))
            })
        }

        /// Each mirrored device of `rows`, its image and the first row that
        /// mirrors it; or a `RowsError`.
        fn images(&self, py: Python<'_>, rows: &Bound<'_, PyAny>) -> PyResult<mirroring::Images> {
            mirroring::images(&self.read_rows(rows)?)
                .map_err(|message| self.rows_error(py, message))
        }
    }

    // The rows placed (proposals/done/rows_in_rust.md, step 12): the placement
    // on messages, and the declarations written into their message.

    /// The rows placed as the `PlaceRequest` of `request`'s bytes asks,
    /// or why they can't be: its `PlaceResult`'s bytes
    /// (`rows::messages::place`). A request that doesn't decode is a
    /// `ValueError`.
    #[pyfunction]
    fn place<'py>(py: Python<'py>, request: &[u8]) -> PyResult<Bound<'py, PyBytes>> {
        let request = PlaceRequest::decode_from_slice(request)
            .map_err(|e| PyValueError::new_err(format!("the request doesn't decode: {e}")))?;
        let found = py.detach(|| rows::messages::place(&request).encode_to_vec());
        Ok(PyBytes::new(py, &found))
    }

    /// The rows' problems that a placement's result names, the
    /// `Problems` of `problems`' bytes, in words, and each with its path
    /// numbered among its frame's rows (`rows::messages::rendered`,
    /// `numbered`): `DeclarationError`'s message and problems.
    /// `declarations` are the bytes of the `Declarations` placed.
    #[pyfunction]
    fn rendered(problems: &[u8], declarations: &[u8]) -> PyResult<(String, Vec<Problem>)> {
        let problems = decoded::<placement::Problems>(problems, "problems")?;
        let declarations = decoded::<placement::Declarations>(declarations, "declarations")?;
        let numbered = rows::messages::numbered(&problems, &declarations)
            .into_iter()
            .map(|p| (p.path, p.wrong, p.valid))
            .collect();
        Ok((rows::messages::rendered(&problems, &declarations), numbered))
    }

    // The placement's inputs beside the declarations (rows/inputs.rs,
    // proposals/done/procedural_layouts.md, step 2a): the request's derivation
    // and the rows' pairs' check, on messages, a layout's statements as
    // statements.proto's `Statements`, which statements_messages.py writes.

    /// A problem as its path, what is wrong and what would be valid.
    type Problem = (String, String, String);

    /// The message of `bytes`, or a `ValueError` naming `what` where they
    /// don't decode.
    fn decoded<M: Message + Default>(bytes: &[u8], what: &str) -> PyResult<M> {
        M::decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("the {what} don't decode: {e}")))
    }

    /// The statements of a `Statements` message's bytes, each as
    /// `statements::from_message` reads it, its refusal a `ValueError`.
    fn stated(bytes: &[u8]) -> PyResult<Vec<statements::Stated>> {
        let found = decoded::<statements_rust_proto::ledare::Statements>(bytes, "statements")?;
        found
            .statements
            .iter()
            .map(|s| statements::from_message(s).map_err(PyValueError::new_err))
            .collect()
    }

    /// What a drawer's rows step gives: the rows' bytes and the
    /// placement's whole result's, or why they can't be placed, each part
    /// apart (`rows_step::Parts`): its kind ("unplaced", "refused",
    /// "raised" or "unread"), its class, its words (the rows' own of
    /// "unplaced") and its subcell.
    type DrawerRows<'py> = (
        Option<(Bound<'py, PyBytes>, Bound<'py, PyBytes>)>,
        Option<(&'static str, &'static str, String, String)>,
    );

    /// A drawer's inputs of the rows step, as their bytes, each named by
    /// what it is where it doesn't read.
    struct Drawer {
        form: rows_placing::Form,
        block: String,
        text: Vec<u8>,
        descriptors: Vec<u8>,
        parameters: Vec<u8>,
        circuit: Vec<u8>,
        pdk: Vec<u8>,
        declarations: Vec<u8>,
        statements: Vec<u8>,
        cells: Vec<Vec<u8>>,
        part: Option<Vec<u8>>,
        subcells: Vec<(Vec<u8>, Vec<u8>)>,
    }

    fn named(name: &str, bytes: &[u8]) -> rows_step::Named {
        rows_step::Named {
            name: name.to_string(),
            bytes: bytes.to_vec(),
        }
    }

    impl rows_step::Source for Drawer {
        fn form(&self) -> rows_placing::Form {
            self.form
        }
        fn block(&self) -> &str {
            &self.block
        }
        fn parameters_text(&self) -> Result<rows_step::Named, rows_placing::Failed> {
            Ok(named("the parameters' header", &self.text))
        }
        fn descriptors(&self) -> Result<rows_step::Named, rows_placing::Failed> {
            Ok(named("the parameters' descriptors", &self.descriptors))
        }
        fn parameters(&self) -> Result<rows_step::Named, rows_placing::Failed> {
            Ok(named("the parameters", &self.parameters))
        }
        fn cells(
            &self,
        ) -> Box<dyn Iterator<Item = Result<rows_step::Named, rows_placing::Failed>> + '_> {
            Box::new(self.cells.iter().map(|c| Ok(named("a child's cells", c))))
        }
        fn part(&self) -> Result<Option<rows_step::Named>, rows_placing::Failed> {
            Ok(self.part.as_ref().map(|p| named("the part", p)))
        }
        fn subcells(
            &self,
        ) -> Box<dyn Iterator<Item = Result<rows_step::Called, rows_placing::Failed>> + '_>
        {
            Box::new(self.subcells.iter().map(|(part, cells)| {
                Ok(rows_step::Called {
                    at: None,
                    part: Ok(named("a subcell's part", part)),
                    cells: Ok(named("a subcell's cells", cells)),
                })
            }))
        }
        fn circuit(&self) -> Result<rows_step::Named, rows_placing::Failed> {
            Ok(named("the circuit", &self.circuit))
        }
        fn pdk_descriptor(&self) -> Result<rows_step::Named, rows_placing::Failed> {
            Ok(named("the PDK's descriptor", &self.pdk))
        }
        fn declarations(&self) -> Result<rows_step::Named, rows_placing::Failed> {
            Ok(named("the declarations", &self.declarations))
        }
        fn statements(&self) -> Result<rows_step::Named, rows_placing::Failed> {
            Ok(named("the statements", &self.statements))
        }
    }

    /// The rows that a drawer places in its process, by the build's rows
    /// step (the crate `rows_step`, which place_rows runs), of the same
    /// inputs, each as its message's bytes where the step reads a file, the
    /// parameters' message by its full name, the children's cells and the
    /// subcells' parts and cells too; of a script where `script`, as the
    /// drawing program places them again: the bytes of the `ledare.rows.Rows`
    /// that place_rows writes, empty where it places none, and of the
    /// placement's whole result (`ledare.rows.Placed`), or why they can't be
    /// placed, each part apart, of its kind, which inputs.py's `placed_rows`
    /// gives the drawer to raise as the Python's `diagram.place` raised it.
    #[pyfunction]
    #[pyo3(signature = (
        script, block, message, descriptors, parameters, circuit, pdk, declarations,
        statements, cells, part, subcells,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn placed_rows<'py>(
        py: Python<'py>,
        script: bool,
        block: &str,
        message: &str,
        descriptors: &[u8],
        parameters: &[u8],
        circuit: &[u8],
        pdk: &[u8],
        declarations: &[u8],
        statements: &[u8],
        cells: Vec<Vec<u8>>,
        part: Option<Vec<u8>>,
        subcells: Vec<(Vec<u8>, Vec<u8>)>,
    ) -> DrawerRows<'py> {
        use rows_step::Parts;
        let drawer = Drawer {
            form: if script {
                rows_placing::Form::Script
            } else {
                rows_placing::Form::Diagram
            },
            block: block.to_string(),
            text: format!("# proto-message: {message}\n").into_bytes(),
            descriptors: descriptors.to_vec(),
            parameters: parameters.to_vec(),
            circuit: circuit.to_vec(),
            pdk: pdk.to_vec(),
            declarations: declarations.to_vec(),
            statements: statements.to_vec(),
            cells,
            part,
            subcells,
        };
        let found = py.detach(|| rows_step::placed(&drawer));
        match found {
            Ok(found) => (
                Some((
                    PyBytes::new(py, &rows_step::rows(&found)),
                    PyBytes::new(py, &found.placed.encode_to_vec()),
                )),
                None,
            ),
            Err(failed) => (
                None,
                Some(match rows_step::parts(failed) {
                    Parts::Unplaced {
                        diagnostics,
                        subcell,
                    } => ("unplaced", "", diagnostics, subcell),
                    Parts::Refused(class, words) => ("refused", class, words, String::new()),
                    Parts::Raised(class, words) => ("raised", class, words, String::new()),
                    Parts::Unread(words) => ("unread", "", words, String::new()),
                }),
            ),
        }
    }

    /// The rows' figures that the statements of `statements`' bytes keep
    /// at the PDK's least, sorted (`rows_inputs::least_rows`).
    #[pyfunction]
    fn least_rows(statements: &[u8]) -> PyResult<Vec<String>> {
        Ok(rows_inputs::least_rows(&stated(statements)?)
            .into_iter()
            .collect())
    }

    /// The devices of the module of `module`'s bytes whose cuts the rows
    /// enclose as a matched device's, with the statements of
    /// `statements`' bytes, sorted (`rows_inputs::matched`).
    #[pyfunction]
    fn matched(module: &[u8], statements: &[u8]) -> PyResult<Vec<String>> {
        let module = decoded::<Module>(module, "module")?;
        Ok(rows_inputs::matched(&module, &stated(statements)?)
            .into_iter()
            .collect())
    }

    /// The bytes of each module of the package of `package`'s bytes that
    /// the module of `module`'s instances name, and those that theirs name
    /// in turn, each once, sorted by name: what a request carries of the
    /// blocks that rows of cells place (`rows_inputs::modules`,
    /// `PlaceRequest.modules`).
    #[pyfunction]
    fn modules<'py>(
        py: Python<'py>,
        package: &[u8],
        module: &[u8],
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        let package = decoded::<Package>(package, "package")?;
        let module = decoded::<Module>(module, "module")?;
        Ok(rows_inputs::modules(&package, &module)
            .iter()
            .map(|m| PyBytes::new(py, &m.encode_to_vec()))
            .collect())
    }

    /// The bytes of the request that places the declarations of the
    /// `PlaceRequest` of `declared`'s bytes, which holds what no
    /// derivation gives (the declarations, the legacy rail widths and the
    /// gaps that a lowering found), on the PDK of `rules`' bytes, of the
    /// module of `module`'s, with the statements of `statements`'
    /// (`rows_inputs::request`), the rail widths and the gaps found kept.
    #[pyfunction]
    fn request<'py>(
        py: Python<'py>,
        declared: &[u8],
        rules: &[u8],
        module: &[u8],
        statements: &[u8],
    ) -> PyResult<Bound<'py, PyBytes>> {
        let declared = decoded::<PlaceRequest>(declared, "declarations")?;
        let rules = decoded::<Pdk>(rules, "rules")?;
        let module = decoded::<Module>(module, "module")?;
        let statements = stated(statements)?;
        let declarations = declared
            .declarations
            .as_option()
            .cloned()
            .unwrap_or_default();
        let mut found = rows_inputs::request(&rules, &declarations, &module, &statements);
        found.rail_widths = declared.rail_widths;
        found.again = declared.again;
        Ok(PyBytes::new(py, &found.encode_to_vec()))
    }

    /// The rows' pairs' check (`rows_inputs::check_pairs`), which knows
    /// the errors that it raises, Python's classes: `RowsError` for what
    /// is wrong with the rows' pairs and `SymmetryError` for the circuit's
    /// pairs that are no pairs.
    #[pyclass(frozen)]
    struct Pairs {
        rows_error: Py<PyType>,
        symmetry_error: Py<PyType>,
    }

    #[pymethods]
    impl Pairs {
        #[new]
        fn new(rows_error: Bound<'_, PyType>, symmetry_error: Bound<'_, PyType>) -> Self {
            Pairs {
                rows_error: rows_error.unbind(),
                symmetry_error: symmetry_error.unbind(),
            }
        }

        /// Checks the pairs of the rows that the `Declarations` of
        /// `declarations`' bytes declare against those of the module of
        /// `module`'s bytes, in the package of `package`'s, rows of cells
        /// placing the subcells of `subcells`' bytes, each a `Subcell`
        /// (`rows_inputs::check_pairs_among`): a `RowsError` of what is
        /// wrong with them, a `SymmetryError` where the module's pairs are
        /// no pairs, a `KeyError` of a part that it lacks, and a
        /// `ValueError` of a circuit that no caller gives.
        #[pyo3(signature = (package, module, declarations, subcells = Vec::new()))]
        fn check(
            &self,
            py: Python<'_>,
            package: &[u8],
            module: &[u8],
            declarations: &[u8],
            subcells: Vec<Vec<u8>>,
        ) -> PyResult<()> {
            use circuit::symmetry::Failure as Symmetry;
            use rows_inputs::Failure;
            let package = decoded::<Package>(package, "package")?;
            let module = decoded::<Module>(module, "module")?;
            let declarations = decoded::<placement::Declarations>(declarations, "declarations")?;
            let subcells = subcells
                .iter()
                .map(|bytes| decoded::<placement::Subcell>(bytes, "subcell"))
                .collect::<PyResult<Vec<_>>>()?;
            let found = py.detach(|| {
                rows_inputs::check_pairs_among(&package, &module, &declarations, &subcells)
            });
            found.map_err(|failure| match failure {
                Failure::Rows(words) => PyErr::from_type(self.rows_error.bind(py).clone(), words),
                Failure::Circuit(Symmetry::Symmetry(words)) => {
                    PyErr::from_type(self.symmetry_error.bind(py).clone(), words)
                }
                Failure::Circuit(Symmetry::Missing(missing)) => PyKeyError::new_err(missing.0),
                Failure::Circuit(Symmetry::Unsupported(unsupported)) => {
                    PyValueError::new_err(unsupported.0)
                }
            })
        }
    }

    /// Python's classes of the declarations that a placement's request
    /// holds: rows of taps, of transistors, of resistors, of a capacitor,
    /// of capacitor units, of a diode and of cells, a frame, and a gap at least a
    /// value; of which `request` writes Python's declarations into their
    /// message.
    #[pyclass(frozen)]
    struct Requests {
        taps: Py<PyType>,
        transistors: Py<PyType>,
        resistors: Py<PyType>,
        capacitors: Py<PyType>,
        capacitor_units: Py<PyType>,
        diodes: Py<PyType>,
        instances: Py<PyType>,
        frame: Py<PyType>,
        at_least: Py<PyType>,
    }

    impl Requests {
        fn row(&self, item: &Bound<'_, PyAny>) -> PyResult<rows::native::Native> {
            let py = item.py();
            Ok(if item.is_instance(self.taps.bind(py))? {
                Native::Cell(CellRow::Taps(read_taps(item)?))
            } else if item.is_instance(self.transistors.bind(py))? {
                Native::Cell(CellRow::Transistors(read_transistors(item)?))
            } else if item.is_instance(self.resistors.bind(py))? {
                Native::Resistors(read_resistors(item)?)
            } else if item.is_instance(self.capacitors.bind(py))? {
                Native::Capacitors(read_capacitors(item)?)
            } else if item.is_instance(self.capacitor_units.bind(py))? {
                Native::CapacitorUnits(read_capacitor_units(item)?)
            } else if item.is_instance(self.diodes.bind(py))? {
                Native::Diodes(read_diodes(item)?)
            } else if item.is_instance(self.instances.bind(py))? {
                Native::Instances(read_instances(item)?)
            } else {
                let name = item.getattr_opt(intern!(py, "name"))?;
                Native::Other(match name {
                    Some(name) => value(&name)?,
                    None => Value::None,
                })
            })
        }

        fn gaps(&self, gaps: &Bound<'_, PyAny>) -> PyResult<Vec<StatedGap>> {
            let py = gaps.py();
            gaps.try_iter()?
                .map(|gap| {
                    let gap = gap?;
                    if gap.is_instance(self.at_least.bind(py))? {
                        return Ok(StatedGap::AtLeast(
                            gap.getattr(intern!(py, "nm"))?.extract()?,
                        ));
                    }
                    Ok(match value(&gap)? {
                        Value::Int(nm) => StatedGap::Nm(nm),
                        other => StatedGap::Other(other),
                    })
                })
                .collect()
        }

        fn rows(&self, rows: &Bound<'_, PyAny>) -> PyResult<Vec<placement::DeclaredRow>> {
            rows.try_iter()?
                .map(|row| Ok(rows::messages::row_message(&self.row(&row?)?)))
                .collect()
        }
    }

    #[pymethods]
    impl Requests {
        #[new]
        #[allow(clippy::too_many_arguments)]
        fn new(
            taps: Bound<'_, PyType>,
            transistors: Bound<'_, PyType>,
            resistors: Bound<'_, PyType>,
            capacitors: Bound<'_, PyType>,
            capacitor_units: Bound<'_, PyType>,
            diodes: Bound<'_, PyType>,
            instances: Bound<'_, PyType>,
            frame: Bound<'_, PyType>,
            at_least: Bound<'_, PyType>,
        ) -> Self {
            Requests {
                taps: taps.unbind(),
                transistors: transistors.unbind(),
                resistors: resistors.unbind(),
                capacitors: capacitors.unbind(),
                capacitor_units: capacitor_units.unbind(),
                diodes: diodes.unbind(),
                instances: instances.unbind(),
                frame: frame.unbind(),
                at_least: at_least.unbind(),
            }
        }

        /// The bytes of a `PlaceRequest` that holds the declarations and
        /// the legacy rail widths alone, of which the caller fills in the
        /// rest: `place_rows`'s `rows`, with their `gaps`, where `frames`
        /// is None, else `place_frames`'s `frames`, the gaps between them
        /// and `align`; each as Python gave it, an item that is no
        /// declaration by the name that it has, a gap or an alignment
        /// that is none as its value. `rail_widths` is a mapping of the
        /// tap rows' names, in its order.
        #[pyo3(signature = (rows, frames, gaps, align, rail_widths))]
        fn request<'py>(
            &self,
            py: Python<'py>,
            rows: Option<&Bound<'py, PyAny>>,
            frames: Option<&Bound<'py, PyAny>>,
            gaps: &Bound<'py, PyAny>,
            align: &Bound<'py, PyAny>,
            rail_widths: &Bound<'py, PyAny>,
        ) -> PyResult<Bound<'py, PyBytes>> {
            let gaps: Vec<placement::StatedGap> = self
                .gaps(gaps)?
                .iter()
                .map(rows::messages::gap_message)
                .collect();
            let mut declarations = placement::Declarations::default();
            match (rows, frames) {
                (Some(rows), _) => declarations.frames.push(placement::DeclaredFrame {
                    rows: self.rows(rows)?,
                    gaps,
                    ..Default::default()
                }),
                (None, Some(frames)) => {
                    for frame in frames.try_iter()? {
                        let frame = frame?;
                        if !frame.is_instance(self.frame.bind(py))? {
                            declarations.frames.push(placement::DeclaredFrame {
                                other: true,
                                ..Default::default()
                            });
                            continue;
                        }
                        let own: Vec<placement::StatedGap> = self
                            .gaps(&frame.getattr(intern!(py, "gaps"))?)?
                            .iter()
                            .map(rows::messages::gap_message)
                            .collect();
                        declarations.frames.push(placement::DeclaredFrame {
                            name: frame.getattr(intern!(py, "name"))?.extract()?,
                            rows: self.rows(&frame.getattr(intern!(py, "rows"))?)?,
                            gaps: own,
                            ..Default::default()
                        });
                    }
                    declarations.gaps = gaps;
                    declarations.align =
                        buffa::MessageField::some(rows::messages::value_message(&value(align)?));
                }
                (None, None) => {
                    return Err(PyTypeError::new_err("rows or frames to place"));
                }
            }
            let mut request = PlaceRequest {
                declarations: buffa::MessageField::some(declarations),
                ..Default::default()
            };
            for item in rail_widths.call_method0(intern!(py, "items"))?.try_iter()? {
                let (row, nm): (String, Bound<'_, PyAny>) = item?.extract()?;
                request.rail_widths.push(placement::RailWidth {
                    row,
                    nm: buffa::MessageField::some(rows::messages::value_message(&value(&nm)?)),
                    ..Default::default()
                });
            }
            Ok(PyBytes::new(py, &request.encode_to_vec()))
        }

        /// The nets of `rows`, rows of transistors and of taps, whose metal
        /// may cross them where they are kept clear, sorted
        /// (`rows::native::own_nets`); `devices` the schematic's MOSFETs.
        fn own_nets(
            &self,
            rows: &Bound<'_, PyAny>,
            devices: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<String>> {
            let read: Vec<CellRow> = rows
                .try_iter()?
                .map(|row| match self.row(&row?)? {
                    Native::Cell(row) => Ok(Some(row)),
                    _ => Ok(None),
                })
                .collect::<PyResult<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
            let devices = self::devices(devices)?;
            let refs: Vec<&CellRow> = read.iter().collect();
            Ok(rows::native::own_nets(&refs, &devices)
                .into_iter()
                .collect())
        }
    }

    // The stages from the building on (proposals/done/rows_in_rust.md, step 11):
    // building, stacking, rings and the rows' taps, of the crate `rows`,
    // with the placement's own copy of a PDK's rules (`Rules`).

    /// A rectangle as its four ints.
    type RectOut = (i64, i64, i64, i64);

    /// A shape as its layer, its rectangle's four ints and its net.
    type ShapeOut = (String, i64, i64, i64, i64, String);

    /// A terminal as its net, side, strap and whether matched.
    type TerminalOut = (String, &'static str, RectOut, bool);

    /// A dummy group's MOSFET as its fields, in circuit.proto's order: d,
    /// g, s, b, cell, device_class, polarity, finger_width_nm, length_nm,
    /// fingers and multiplier.
    type MosfetOut = (
        String,
        String,
        String,
        String,
        String,
        String,
        i32,
        i64,
        i64,
        i64,
        i64,
    );

    /// A row as mos.py's `Row` holds it, as `_core` gives one, of which
    /// mos.py makes its `Row`: its shapes; its terminals; its bottom and
    /// top; its active region; its kind; its net; its rail; its rows of
    /// contacts; its fingers by device; its dummies, each a group given, by
    /// its index, or the MOSFET of one made; its end; and its butted taps.
    type RowOut = (
        Vec<ShapeOut>,
        Vec<TerminalOut>,
        (i64, i64),
        RectOut,
        String,
        String,
        Option<RectOut>,
        i64,
        Vec<(String, i64)>,
        Vec<(Option<usize>, Option<MosfetOut>)>,
        i64,
        Vec<RectOut>,
    );

    /// What moving or turning a row changes of it, of which the wrapper
    /// makes the row with every other field kept: its shapes' rectangles,
    /// in their order, its terminals' straps, its bottom, top, active
    /// region, rail, end and butted taps.
    type MovedOut = (
        Vec<RectOut>,
        Vec<RectOut>,
        i64,
        i64,
        RectOut,
        Option<RectOut>,
        i64,
        Vec<RectOut>,
    );

    fn rect_out(rect: &Rect) -> RectOut {
        (rect.x0, rect.y0, rect.x1, rect.y1)
    }

    fn shape_out(shape: devices::Shape) -> ShapeOut {
        let r = shape.rect;
        (shape.layer, r.x0, r.y0, r.x1, r.y1, shape.net)
    }

    fn shapes_out(shapes: Vec<devices::Shape>) -> Vec<ShapeOut> {
        shapes.into_iter().map(shape_out).collect()
    }

    fn terminals_out(terminals: Vec<mos::Terminal>) -> Vec<TerminalOut> {
        terminals
            .into_iter()
            .map(|t| (t.net, t.side, rect_out(&t.strap), t.matched))
            .collect()
    }

    fn mosfet_out(group: Group) -> MosfetOut {
        (
            group.d,
            group.g,
            group.s,
            group.b,
            group.cell,
            group.device_class,
            group.polarity,
            group.width,
            group.length,
            group.fingers,
            1,
        )
    }

    fn row_out(row: mos::Row) -> RowOut {
        (
            shapes_out(row.shapes),
            terminals_out(row.terminals),
            (row.bottom, row.top),
            rect_out(&row.active),
            row.kind,
            row.net,
            row.rail.as_ref().map(rect_out),
            row.contact_rows,
            row.fingers,
            row.dummies
                .into_iter()
                .map(|dummy| match dummy {
                    mos::Dummy::Given(index) => (Some(index), None),
                    mos::Dummy::Made(group) => (None, Some(mosfet_out(group))),
                })
                .collect(),
            row.end,
            row.butts.iter().map(rect_out).collect(),
        )
    }

    fn moved_out(row: mos::Row) -> MovedOut {
        (
            row.shapes.iter().map(|s| rect_out(&s.rect)).collect(),
            row.terminals.iter().map(|t| rect_out(&t.strap)).collect(),
            row.bottom,
            row.top,
            rect_out(&row.active),
            row.rail.as_ref().map(rect_out),
            row.end,
            row.butts.iter().map(rect_out).collect(),
        )
    }

    /// A Python `Rect`, by its four ints.
    fn rect_of(rect: &Bound<'_, PyAny>) -> PyResult<Rect> {
        let py = rect.py();
        Ok(Rect::new(
            rect.getattr(intern!(py, "x0"))?.extract()?,
            rect.getattr(intern!(py, "y0"))?.extract()?,
            rect.getattr(intern!(py, "x1"))?.extract()?,
            rect.getattr(intern!(py, "y1"))?.extract()?,
        ))
    }

    /// An iterable's `Rect`s, in its order.
    fn rects_of(rects: &Bound<'_, PyAny>) -> PyResult<Vec<Rect>> {
        rects.try_iter()?.map(|r| rect_of(&r?)).collect()
    }

    /// What a reader reads of a row: every shape whole (`All`); or every
    /// shape's rectangle and every terminal's strap alone, which moving and
    /// turning read, the wrapper keeping each shape's layer and net and
    /// each terminal's other fields (`Geometry`).
    #[derive(Clone, Copy)]
    enum Read {
        All,
        Geometry,
    }

    /// An iterable's `Shape`s, as `read` reads them.
    fn shapes_of(shapes: &Bound<'_, PyAny>, read: Read) -> PyResult<Vec<devices::Shape>> {
        let py = shapes.py();
        let mut found = Vec::new();
        for shape in shapes.try_iter()? {
            let shape = shape?;
            let rect = || rect_of(&shape.getattr(intern!(py, "rect"))?);
            match read {
                Read::All => found.push(devices::Shape {
                    layer: shape.getattr(intern!(py, "layer"))?.extract()?,
                    rect: rect()?,
                    net: shape.getattr(intern!(py, "net"))?.extract()?,
                }),
                Read::Geometry => found.push(devices::Shape {
                    layer: String::new(),
                    rect: rect()?,
                    net: String::new(),
                }),
            }
        }
        Ok(found)
    }

    /// mos.py's `Row`, by its attributes, its shapes as `read` reads them;
    /// its terminals' straps alone, where it reads its geometry, and else
    /// none, as no stage from the building on reads a terminal of a row that
    /// it is given; and none of its fingers and dummies, which a wrapper
    /// keeps where it moves or turns one.
    fn row_of(row: &Bound<'_, PyAny>, read: Read) -> PyResult<mos::Row> {
        let py = row.py();
        let int = |name: &Bound<'_, PyString>| -> PyResult<i64> { row.getattr(name)?.extract() };
        let terminals = match read {
            Read::Geometry => row
                .getattr(intern!(py, "terminals"))?
                .try_iter()?
                .map(|t| {
                    Ok(mos::Terminal {
                        net: String::new(),
                        side: "sd",
                        strap: rect_of(&t?.getattr(intern!(py, "strap"))?)?,
                        matched: false,
                    })
                })
                .collect::<PyResult<_>>()?,
            Read::All => Vec::new(),
        };
        let rail = row.getattr(intern!(py, "rail"))?;
        let shapes = shapes_of(&row.getattr(intern!(py, "shapes"))?, read)?;
        Ok(mos::Row {
            shapes,
            terminals,
            bottom: int(intern!(py, "bottom"))?,
            top: int(intern!(py, "top"))?,
            active: rect_of(&row.getattr(intern!(py, "active"))?)?,
            kind: row.getattr(intern!(py, "kind"))?.extract()?,
            net: row.getattr(intern!(py, "net"))?.extract()?,
            rail: if rail.is_none() {
                None
            } else {
                Some(rect_of(&rail)?)
            },
            contact_rows: int(intern!(py, "contact_rows"))?,
            fingers: Vec::new(),
            dummies: Vec::new(),
            end: int(intern!(py, "end"))?,
            butts: rects_of(&row.getattr(intern!(py, "butts"))?)?,
        })
    }

    /// Rows of transistors or taps, by their attributes, as `read` reads
    /// them.
    fn rows_of(rows: &Bound<'_, PyAny>, read: Read) -> PyResult<Vec<mos::Row>> {
        rows.try_iter()?.map(|r| row_of(&r?, read)).collect()
    }

    /// A passive row's drawing, passives.py's `Drawing`: its shapes, whole,
    /// and its clearance alone.
    fn passive_drawing_of(drawing: &Bound<'_, PyAny>) -> PyResult<devices::passives::Drawing> {
        let py = drawing.py();
        Ok(devices::passives::Drawing {
            shapes: shapes_of(&drawing.getattr(intern!(py, "shapes"))?, Read::All)?,
            terminals: Vec::new(),
            turnable: drawing.getattr(intern!(py, "turnable"))?.is_truthy()?,
            clearance: drawing.getattr(intern!(py, "clearance"))?.extract()?,
        })
    }

    /// A planned row of transistors, native.py's `MosRow`, by its
    /// attributes.
    fn planned_of(row: &Bound<'_, PyAny>) -> PyResult<planning::MosRow> {
        let py = row.py();
        Ok(planning::MosRow {
            source: row.getattr(intern!(py, "source"))?.extract()?,
            groups: groups(&row.getattr(intern!(py, "groups"))?)?,
            symmetric: row.getattr(intern!(py, "symmetric"))?.is_truthy()?,
            images: groups(&row.getattr(intern!(py, "images"))?)?,
            up: row.getattr(intern!(py, "up"))?.is_truthy()?,
            dummies: row.getattr(intern!(py, "dummies"))?.extract()?,
            butted: row.getattr(intern!(py, "butted"))?.is_truthy()?,
            marks: strs(row, "marks")?,
        })
    }

    /// Python's error for a stage's, without its rules: Python's own as
    /// Python raised them, a rule's as `TechError` would be but with no
    /// class to raise it by, which `Rules` raises instead.
    fn own(failure: rows::Error) -> PyErr {
        match failure {
            rows::Error::Devices(failure) => match failure {
                devices::Error::Tech(failure) => match failure {
                    tech::Error::Rules(words) => PyValueError::new_err(words),
                    tech::Error::NoGrid => PyZeroDivisionError::new_err(failure.to_string()),
                    tech::Error::Overflow => PyOverflowError::new_err(failure.to_string()),
                    tech::Error::NoStep => PyIndexError::new_err(failure.to_string()),
                },
                devices::Error::Key(key) => PyKeyError::new_err(key),
                devices::Error::KeyInt(key) => PyKeyError::new_err(key),
                devices::Error::Index(words) => PyIndexError::new_err(words),
                failure => PyValueError::new_err(failure.to_string()),
            },
            rows::Error::Rows(words) => PyRuntimeError::new_err(words),
            rows::Error::Assertion(words) => PyAssertionError::new_err(words),
            rows::Error::Overflow(words) => PyOverflowError::new_err(words),
        }
    }

    /// `row` moved by (dx, dy): what that changes of it
    /// (`building::shifted`).
    #[pyfunction]
    fn shifted(row: &Bound<'_, PyAny>, dx: i64, dy: i64) -> PyResult<MovedOut> {
        let row = row_of(row, Read::Geometry)?;
        Ok(moved_out(building::shifted(&row, dx, dy)))
    }

    /// The placement's own copy of a PDK's layout rules, `tech::Tech`, from
    /// its descriptor's bytes, as tech.py's `Tech` holds `_core`'s (no Rust
    /// value crosses between the extensions), with the errors that the
    /// stages raise as the callers' classes: `TechError` for a rule's,
    /// `MosError` for a row that can't be drawn and `RowsError` for rows
    /// beyond their taps. Each stage that reads the rows' figures that a
    /// layout keeps at the least takes them with its call (`least_rows`),
    /// as `_core` does.
    #[pyclass(frozen)]
    struct Rules {
        tech: tech::Tech,
        tech_error: Py<PyType>,
        mos_error: Py<PyType>,
        rows_error: Py<PyType>,
    }

    impl Rules {
        fn fail(&self, py: Python<'_>, failure: rows::Error) -> PyErr {
            match failure {
                rows::Error::Devices(devices::Error::Tech(tech::Error::Rules(words))) => {
                    PyErr::from_type(self.tech_error.bind(py).clone(), words)
                }
                rows::Error::Devices(devices::Error::Mos(words)) => {
                    PyErr::from_type(self.mos_error.bind(py).clone(), words)
                }
                rows::Error::Rows(words) => {
                    PyErr::from_type(self.rows_error.bind(py).clone(), words)
                }
                failure => own(failure),
            }
        }

        fn check<T>(&self, py: Python<'_>, found: rows::Result<T>) -> PyResult<T> {
            found.map_err(|failure| self.fail(py, failure))
        }
    }

    /// The rows' figures that `least_rows`, a collection of str, keeps at
    /// the PDK's least.
    fn least(least_rows: &Bound<'_, PyAny>) -> PyResult<LeastRows> {
        if least_rows.len()? == 0 {
            return Ok(LeastRows::default());
        }
        let names = least_rows
            .try_iter()?
            .map(|name| name?.extract::<String>())
            .collect::<PyResult<Vec<_>>>()?;
        Ok(LeastRows::of(names.iter().map(String::as_str)))
    }

    #[pymethods]
    impl Rules {
        #[new]
        fn new(
            descriptor: &[u8],
            tech_error: Bound<'_, PyType>,
            mos_error: Bound<'_, PyType>,
            rows_error: Bound<'_, PyType>,
        ) -> PyResult<Self> {
            let pdk = Pdk::decode_from_slice(descriptor).map_err(|e| {
                PyValueError::new_err(format!("the descriptor doesn't decode: {e}"))
            })?;
            let tech = tech::Tech::new(pdk).map_err(|failure| match failure {
                tech::Error::Rules(words) => PyErr::from_type(tech_error.clone(), words),
                failure => own(failure.into()),
            })?;
            Ok(Rules {
                tech,
                tech_error: tech_error.unbind(),
                mos_error: mos_error.unbind(),
                rows_error: rows_error.unbind(),
            })
        }

        /// The least width that a tap row of `width`, around a ring where
        /// `around`, is drawn at across its length
        /// (`rows::native::tap_width`).
        fn tap_width(&self, width: &Bound<'_, PyAny>, around: bool) -> PyResult<i64> {
            Ok(rows::native::tap_width(&self.tech, &value(width)?, around))
        }

        /// The transistor row of `row`, a plan that a cell records, drawn
        /// again, turned as it stands and moved so that its diffusion's
        /// lower left corner stands at `corner` (`building::redrawn`).
        fn redrawn(
            &self,
            py: Python<'_>,
            least_rows: &Bound<'_, PyAny>,
            row: &Bound<'_, PyAny>,
            single: Vec<String>,
            corner: (i64, i64),
        ) -> PyResult<RowOut> {
            let row = planned_of(row)?;
            let found = building::redrawn(&self.tech, least(least_rows)?, &row, &single, corner);
            Ok(row_out(self.check(py, found)?))
        }

        /// The shapes of a ring's columns that stand from `across`, the
        /// left column's tap's left and the right one's, between its net's
        /// tap rows `taps` (`rings::recorded`).
        #[allow(clippy::too_many_arguments)]
        fn ring_columns(
            &self,
            py: Python<'_>,
            least_rows: &Bound<'_, PyAny>,
            across: (i64, i64),
            kind: &str,
            net: &str,
            contact_rows: i64,
            rail_width: i64,
            tap_width: i64,
            taps: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<ShapeOut>> {
            let column = rings::Column {
                kind,
                net,
                contact_rows,
                rail_width,
                tap_width,
            };
            let found = rings::recorded(
                &self.tech,
                least(least_rows)?,
                across,
                &column,
                &rows_of(taps, Read::All)?,
            );
            Ok(shapes_out(self.check(py, found)?))
        }

        /// The least gap between rows `a` and `b` above it
        /// (`stacking::least_gap`).
        fn least_gap(
            &self,
            py: Python<'_>,
            least_rows: &Bound<'_, PyAny>,
            a: &Bound<'_, PyAny>,
            b: &Bound<'_, PyAny>,
        ) -> PyResult<i64> {
            let (a, b) = (row_of(a, Read::All)?, row_of(b, Read::All)?);
            let found = stacking::least_gap(&self.tech, least(least_rows)?, &a, &b);
            self.check(py, found)
        }
    }

    /// The rows' crate's copies of Python's value types' methods, each with
    /// the Python that it copies, for the test that holds each to it
    /// (mirrored_test.py; decisions/layout_library.md, "A value type's data
    /// may be in both languages, ..."), through `_testing_copies` and
    /// `_testing_call`, apart from the extension's API, which no layout
    /// calls. `_core` lists its own; the rows' crate isn't among its.
    mod testing {
        use devices::mos::Group;
        use pyo3::IntoPyObjectExt;
        use pyo3::exceptions::PyValueError;
        use pyo3::prelude::*;
        use pyo3::types::PyTuple;
        use rows::declarations::{CapacitorUnits, Instances, Resistors, Taps, Transistors};

        /// A mos.py `Group`, read as the extension reads one.
        struct G(Group);

        impl<'py> FromPyObject<'_, 'py> for G {
            type Error = PyErr;

            fn extract(group: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                Ok(G(super::group_of(&group)?))
            }
        }

        /// A group's fields: its device, its MOSFET's nets, cell, class,
        /// polarity, width and length, its fingers, and whether flipped, a
        /// dummy and matched.
        type GroupFields = (
            String,
            (String, String, String, String),
            (String, String, i32, i64, i64),
            (i64, bool, bool, bool),
        );

        fn group_fields(g: Group) -> GroupFields {
            (
                g.device,
                (g.d, g.g, g.s, g.b),
                (g.cell, g.device_class, g.polarity, g.width, g.length),
                (g.fingers, g.flipped, g.dummy, g.matched),
            )
        }

        /// A `Transistors`, read as the extension reads one.
        struct T(Transistors);

        impl<'py> FromPyObject<'_, 'py> for T {
            type Error = PyErr;

            fn extract(row: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                Ok(T(super::read_transistors(&row)?))
            }
        }

        /// A native.py `Resistors`, read as the extension reads one.
        struct R(Resistors);

        impl<'py> FromPyObject<'_, 'py> for R {
            type Error = PyErr;

            fn extract(row: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                Ok(R(super::read_resistors(&row)?))
            }
        }

        /// A native.py `Instances`, read as the extension reads one.
        struct I(Instances);

        impl<'py> FromPyObject<'_, 'py> for I {
            type Error = PyErr;

            fn extract(row: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                Ok(I(super::read_instances(&row)?))
            }
        }

        /// A native.py `CapacitorUnits`, read as the extension reads one.
        struct U(CapacitorUnits);

        impl<'py> FromPyObject<'_, 'py> for U {
            type Error = PyErr;

            fn extract(row: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                Ok(U(super::read_capacitor_units(&row)?))
            }
        }

        /// A row of taps' fields, its options by their reprs.
        type Fields = (
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            Option<String>,
        );

        fn fields(taps: Taps) -> Fields {
            (
                taps.name,
                taps.net,
                taps.rail_width.repr(),
                taps.contact_rows.repr(),
                taps.width.repr(),
                taps.ring,
                taps.around,
                taps.source,
            )
        }

        /// A mos.py `Row`, read as the extension reads one.
        struct Built(devices::mos::Row);

        impl<'py> FromPyObject<'_, 'py> for Built {
            type Error = PyErr;

            fn extract(row: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                Ok(Built(super::row_of(&row, super::Read::All)?))
            }
        }

        /// A passives.py `Drawing`, read as the extension reads one.
        struct Drawn(devices::passives::Drawing);

        impl<'py> FromPyObject<'_, 'py> for Drawn {
            type Error = PyErr;

            fn extract(drawing: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                Ok(Drawn(super::passive_drawing_of(&drawing)?))
            }
        }

        /// A native.py `MosRow`, read as the extension reads one.
        struct Planned(rows::planning::MosRow);

        impl<'py> FromPyObject<'_, 'py> for Planned {
            type Error = PyErr;

            fn extract(row: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                Ok(Planned(super::planned_of(&row)?))
            }
        }

        /// native.py's `NativeContact`, as its name alone reads it.
        struct NC(rows::native::Contact);

        impl<'py> FromPyObject<'_, 'py> for NC {
            type Error = PyErr;

            fn extract(contact: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                Ok(NC(rows::native::Contact {
                    name: contact.getattr("name")?.extract()?,
                    shape: devices::Shape::new("", devices::Rect::new(0, 0, 1, 1), ""),
                    region: devices::Rect::new(0, 0, 1, 1),
                    kind: "sd",
                    up: None,
                    matched: false,
                    upright: false,
                    no_cuts: Vec::new(),
                    scope: String::new(),
                }))
            }
        }

        /// native.py's `TapDistance`, by its furthest point, limit and tap
        /// rows.
        struct TD(rows::native::TapDistance);

        impl<'py> FromPyObject<'_, 'py> for TD {
            type Error = PyErr;

            fn extract(found: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                let far = found.getattr("furthest")?;
                Ok(TD(rows::native::TapDistance {
                    furthest: ::taps::Furthest {
                        distance: far.getattr("distance")?.extract()?,
                        x: far.getattr("x")?.extract()?,
                        y: far.getattr("y")?.extract()?,
                        tolerance: far.getattr("tolerance")?.extract()?,
                    },
                    limit: found.getattr("limit")?.extract()?,
                    taps: found.getattr("taps")?.extract()?,
                }))
            }
        }

        /// A tap distance's fields: its furthest point's distance, x, y and
        /// tolerance, its limit and its tap rows.
        type TapFields = (f64, f64, f64, f64, i64, Vec<String>);

        fn tap_fields(t: rows::native::TapDistance) -> TapFields {
            (
                t.furthest.distance,
                t.furthest.x,
                t.furthest.y,
                t.furthest.tolerance,
                t.limit,
                t.taps,
            )
        }

        /// native.py's `NativeRing`, by its fields.
        struct NR(rows::native::Ring);

        impl<'py> FromPyObject<'_, 'py> for NR {
            type Error = PyErr;

            fn extract(ring: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                let (left, right): (Bound<'_, PyAny>, Bound<'_, PyAny>) =
                    ring.getattr("columns")?.extract()?;
                let (top, bottom): (String, String) = ring.getattr("taps")?.extract()?;
                Ok(NR(rows::native::Ring {
                    name: ring.getattr("name")?.extract()?,
                    net: ring.getattr("net")?.extract()?,
                    kind: ring.getattr("kind")?.extract()?,
                    taps: (top, bottom),
                    rows: ring.getattr("rows")?.extract()?,
                    columns: (super::rect_of(&left)?, super::rect_of(&right)?),
                    shapes: super::shapes_of(&ring.getattr("shapes")?, super::Read::All)?,
                    around: ring.getattr("around")?.extract()?,
                }))
            }
        }

        /// A ring's columns' sides and its shapes, each its layer, sides
        /// and net.
        type RingFields = (
            ((i64, i64, i64, i64), (i64, i64, i64, i64)),
            Vec<(String, (i64, i64, i64, i64), String)>,
        );

        fn ring_fields(r: rows::native::Ring) -> RingFields {
            (
                (sides(r.columns.0), sides(r.columns.1)),
                r.shapes
                    .into_iter()
                    .map(|s| (s.layer, sides(s.rect), s.net))
                    .collect(),
            )
        }

        /// A rectangle's sides.
        fn sides(r: devices::Rect) -> (i64, i64, i64, i64) {
            (r.x0, r.y0, r.x1, r.y1)
        }

        /// Python's answer as a copy gives it: its value and no words, or
        /// none and the words of its error.
        type Answer<T> = (Option<T>, Option<String>);

        mirrored::mirrored! {
            devices::mos::Row::extent as "Row.extent"
                => |row: Built| sides(row.0.extent());
            devices::passives::Drawing::bbox as "Drawing.bbox"
                => |drawing: Drawn| {
                    let found: Answer<(i64, i64, i64, i64)> = match drawing.0.bbox() {
                        Ok(r) => (Some(sides(r)), None),
                        Err(e) => (None, Some(e.to_string())),
                    };
                    found
                };
            rows::native::Contact::obstacle as "NativeContact.obstacle"
                => |c: NC| c.0.obstacle();
            rows::native::TapDistance::moved as "TapDistance.moved"
                => |t: TD, dx: i64, dy: i64| tap_fields(t.0.moved(dx, dy));
            rows::native::TapDistance::describe as "TapDistance.describe"
                => |t: TD| t.0.describe();
            rows::native::Ring::moved as "NativeRing.moved"
                => |r: NR, dx: i64, dy: i64| ring_fields(r.0.moved(dx, dy));
            rows::planning::MosRow::bulk as "MosRow.bulk"
                => |row: Planned| row.0.bulk().map(str::to_string);
            rows::declarations::Transistors::names as "Transistors.left + (Transistors.right or ())"
                => |row: T| row.0.names().cloned().collect::<Vec<_>>();
            rows::declarations::Resistors::names as "Resistors.names"
                => |row: R| row.0.names();
            rows::declarations::Instances::names as "Instances.names"
                => |row: I| row.0.names();
            rows::declarations::CapacitorUnits::names as "CapacitorUnits.names"
                => |row: U| row.0.names();
            rows::declarations::Taps::on as "Taps(net, source=None)"
                => |net: String| fields(Taps::on(&net));
            devices::mos::Group::flip as "Group.flip"
                => |g: G| group_fields(g.0.flip());
        }
    }

    /// Each Rust copy of a value type's method in the rows' crate: its path
    /// and the Python that it copies (`testing`). For mirrored_test.py
    /// alone.
    #[pyfunction]
    fn _testing_copies() -> Vec<(&'static str, &'static str)> {
        testing::copies()
    }

    /// The Rust copy at `path` on `args` (`testing`). For mirrored_test.py
    /// alone.
    #[pyfunction]
    #[pyo3(signature = (path, *args))]
    fn _testing_call<'py>(
        py: Python<'py>,
        path: &str,
        args: &Bound<'py, PyTuple>,
    ) -> PyResult<Bound<'py, PyAny>> {
        testing::call(py, path, args)
    }
}
