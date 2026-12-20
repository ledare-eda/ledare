// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.layout.rows._placement`: the rows' placement, of the crate
//! `rows` (proposals/done/rows_in_rust.md, "The extension"), which the
//! routing lowering may not import. Where the crate reads the crates of the
//! layout's core (`_core`), it links its own copy of them: no Rust value
//! crosses between the two extensions. Each function converts Python's
//! values and calls the crate that holds the logic, where a caller outside
//! the crate needs it: the declarations' checks and patterns, and the
//! placement.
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
//! which `Declarations` was made with. The assembly crosses once, on
//! messages: `Requests` writes Python's declarations, as given,
//! into a `PlaceRequest`'s bytes, `request` derives the rest from a
//! layout's module and statements (the crate `rows_inputs`), `place`
//! takes a request's bytes and returns its `PlaceResult`'s, and `rendered`
//! says the rows' problems that a result names. A drawer's rows step,
//! `placed_rows`, places the rows of place_rows' inputs as their bytes, by
//! the build's rows step (the crate `rows_step`).

#[pyo3::pymodule]
mod _placement {
    use std::collections::HashSet;

    use buffa::Message;
    use circuit_rust_proto::ledare::{Module, Package};
    use pdk_rust_proto::ledare::Pdk;
    use placement_rust_proto::ledare::rows::{self as placement, PlaceRequest};
    use pyo3::exceptions::{PyTypeError, PyValueError};
    use pyo3::intern;
    use pyo3::prelude::*;
    use pyo3::types::{PyBool, PyBytes, PyInt, PyList, PyString, PyTuple, PyType};
    use rows::declarations::{
        self as declared, CapacitorUnits, Capacitors, CellRow, Diodes, Instances, Item, Resistors,
        Taps, Transistors,
    };
    use rows::native::{Native, StatedGap};
    use rows::text::{Value, quote};

    /// `text` after where its declaration was written, "ota_layout.py:31:
    /// ..."; `text` alone without a source.
    #[pyfunction]
    #[pyo3(signature = (source, text))]
    fn located(source: Option<String>, text: &str) -> String {
        declared::located(&source, text)
    }

    /// `text`'s words, as Python's `text.split()` gives them.
    #[pyfunction]
    fn split(text: &str) -> Vec<&str> {
        rows::text::split(text)
    }

    /// A value that a check may find of the wrong type, read by a stack of
    /// its own, not by recursion, so that reading a value of any depth costs
    /// the heap alone: one that holds itself, at any depth, or that is
    /// nested more than 1,000 levels deep, is a RecursionError, the refusal
    /// that commit 03c406a0d chose, so that no other reading of a value past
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
            tap: attribute(obj, "tap")?,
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
            right: obj.getattr("right")?.extract()?,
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

        /// The sides of `resistors(names, name=..., tap=..., flipped=...)`,
        /// written at `source`, or its `RowsError`, after its source.
        fn resistors(
            &self,
            py: Python<'_>,
            names: &str,
            name: &Bound<'_, PyAny>,
            flipped: &Bound<'_, PyAny>,
            tap: &Bound<'_, PyAny>,
            source: Option<String>,
        ) -> PyResult<(Vec<String>, Option<Vec<String>>)> {
            let name = value(name)?;
            let tap = value(tap)?;
            let flipped = flipped.cast::<PyString>().ok().map(|f| f.to_string());
            declared::resistors(names, flipped.as_deref(), &tap).map_err(|wrong| {
                let call = declared::resistors_call(names, &name, &tap);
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

        /// Each capacitor of a mirrored row of units and its mirror image, or
        /// a `RowsError` where a capacitor mirrors onto two different ones.
        fn unit_images(
            &self,
            py: Python<'_>,
            row: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<(String, String)>> {
            let row = read_capacitor_units(row)?;
            declared::unit_images(&row).map_err(|wrong| {
                let code = declared::capacitor_units_repr(&row);
                self.rows_error(
                    py,
                    declared::located(&row.source, &format!("{code}: {wrong}")),
                )
            })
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

        /// A row of cells' instances, left to right (`Instances::names`),
        /// read of its halves alone, so that a refusal of what else it
        /// holds can name them.
        fn instances_names(&self, row: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
            let halves = Instances {
                left: strs(row, "left")?,
                right: row.getattr("right")?.extract()?,
                name: Value::None,
                mirrored: Vec::new(),
                turned: Vec::new(),
                source: None,
            };
            Ok(halves.names())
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
    }

    // The rows placed (proposals/done/rows_in_rust.md, step 12): the placement
    // on messages, and the declarations written into their message.

    /// The rows placed as the `PlaceRequest` of `request`'s bytes asks,
    /// or why they can't be: its `PlaceResult`'s bytes
    /// (`rows::messages::place`). A request that doesn't decode is a
    /// `ValueError`.
    #[pyfunction]
    fn place<'py>(py: Python<'py>, request: &[u8]) -> PyResult<Bound<'py, PyBytes>> {
        let request = build_decode::decode::<PlaceRequest>(request)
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
        build_decode::decode(bytes)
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

    type ChildBindingArg = (String, String, Option<Vec<u8>>, Option<Vec<u8>>);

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
        bindings: Option<Vec<u8>>,
        child_bindings: Vec<ChildBindingArg>,
        part: Option<Vec<u8>>,
        subcells: Vec<(Vec<u8>, Vec<u8>)>,
        subcell_interfaces: Vec<Option<Vec<u8>>>,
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
            Box::new(self.subcells.iter().enumerate().map(|(k, (part, cells))| {
                let interface = self
                    .subcell_interfaces
                    .get(k)
                    .and_then(|opt| opt.as_ref())
                    .map(|b| Ok(named("a subcell's physical interface", b)));
                Ok(rows_step::Called {
                    at: None,
                    part: Ok(named("a subcell's part", part)),
                    cells: Ok(named("a subcell's cells", cells)),
                    interface,
                })
            }))
        }
        fn circuit(&self) -> Result<rows_step::Named, rows_placing::Failed> {
            Ok(named("the circuit", &self.circuit))
        }
        fn bindings(&self) -> Result<Option<rows_step::Named>, rows_placing::Failed> {
            Ok(self
                .bindings
                .as_ref()
                .map(|b| named("the schematic bindings", b)))
        }
        fn child_bindings(
            &self,
        ) -> Box<dyn Iterator<Item = Result<rows_step::ChildBindingSpec, rows_placing::Failed>> + '_>
        {
            Box::new(self.child_bindings.iter().map(
                |(field, target_label, interface, expected_identity)| {
                    Ok(rows_step::ChildBindingSpec {
                        field: field.clone(),
                        target_label: target_label.clone(),
                        interface: interface
                            .as_ref()
                            .map(|b| Ok(named("a child's physical interface", b))),
                        expected_identity: expected_identity
                            .as_ref()
                            .map(|b| Ok(named("a child's expected interface identity", b))),
                    })
                },
            ))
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
    /// gives the drawer to raise (drawers/diagram_drawer.py, `rows_refused`).
    #[pyfunction]
    #[pyo3(signature = (
        script, block, message, descriptors, parameters, circuit, pdk, declarations,
        statements, cells, part, subcells, bindings=None, child_bindings=Vec::new(),
        subcell_interfaces=Vec::new(),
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
        bindings: Option<Vec<u8>>,
        child_bindings: Vec<ChildBindingArg>,
        subcell_interfaces: Vec<Option<Vec<u8>>>,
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
            bindings,
            child_bindings,
            part,
            subcells,
            subcell_interfaces,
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
    }
}
