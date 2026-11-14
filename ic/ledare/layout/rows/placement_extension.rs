//! `ic.ledare.layout.rows._placement`: the rows' placement's stages, as the
//! rows' port moves them to Rust (proposals/done/rows_in_rust.md, "The
//! extension"), which the routing lowering may not import. Where the stages
//! read the crates of the layout's core (`_core`), it links its own copy of
//! them: no Rust value crosses between the two extensions. Each function
//! converts Python's values and calls the crate that holds the logic, which
//! comes with its stage: the declarations' checks and patterns, the rows'
//! checks, the mirroring and the planning, of the crate `rows`.
//!
//! A declaration crosses as Python's `Taps` or `Transistors`, whose fields
//! this reads by their attributes; an argument that a check may find of the
//! wrong type as a `rows::text::Value`, with its repr where it is none of
//! Python's plain values. The circuit's MOSFETs cross as their messages'
//! bytes, which the crate reads as the circuit's buffa messages. A problem
//! comes back as its path, what is wrong and what would be valid, of which
//! the wrapper makes its `Problem`; an error is the caller's Python class,
//! which `Declarations` was made with. A row's group crosses as mos.py's
//! `Group`, read by its attributes, and a planned group comes back as its
//! device, fingers, turning and matching, of which the wrapper makes its
//! `Group` with the device's MOSFET as it was given. The assembly crosses
//! once, on messages: `Requests` writes Python's declarations, as given,
//! into a `PlaceRequest`'s bytes, of which native.py fills in the rest, and
//! `place` takes a request's bytes and returns its `PlaceResult`'s.

#[pyo3::pymodule]
mod _placement {
    use std::collections::BTreeMap;
    use std::collections::BTreeSet;

    use ::taps::Furthest;
    use buffa::Message;
    use circuit_rust_proto::ledare::Mosfet;
    use devices::Rect;
    use devices::mos::{self, Group};
    use pdk_rust_proto::ledare::Pdk;
    use placement_rust_proto::ledare::rows::{self as placement, PlaceRequest};
    use pyo3::exceptions::{
        PyAssertionError, PyIndexError, PyKeyError, PyOverflowError, PyRuntimeError,
        PyStopIteration, PyTypeError, PyValueError, PyZeroDivisionError,
    };
    use pyo3::intern;
    use pyo3::prelude::*;
    use pyo3::types::{PyBool, PyBytes, PyInt, PyList, PyString, PyTuple, PyType};
    use rows::building;
    use rows::checking::{self, Devices};
    use rows::declarations::{
        self as declared, Capacitors, CellRow, Item, Resistors, Taps, Transistors,
    };
    use rows::mirroring;
    use rows::native::{Native, StatedGap};
    use rows::planning;
    use rows::rings::{self, Columns};
    use rows::stacking::{self, RingColumns, Second, Setter, Stacked};
    use rows::taps::{Held, Hold, Limits};
    use rows::text::{Value, quote};
    use tech::LeastRows;

    /// `names` as given, as the stages name rows and devices: so that a
    /// test sees values cross the extension both ways.
    #[pyfunction]
    fn echo(names: Vec<String>) -> Vec<String> {
        names
    }

    /// Whether a row of `kind`, as `mos.Row.kind`, is in an n-well.
    #[pyfunction]
    fn in_well(kind: &str) -> bool {
        checking::in_well(kind)
    }

    /// `text` after where its declaration was written, "ota_layout.py:31:
    /// ..."; `text` alone without a source.
    #[pyfunction]
    #[pyo3(signature = (source, text))]
    fn located(source: Option<String>, text: &str) -> String {
        declared::located(&source, text)
    }

    /// A row of taps on `net` as a declaration writes it, tap("vss").
    #[pyfunction]
    fn tap_item(net: &str) -> String {
        declared::tap_item(net)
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

    /// A value that a check may find of the wrong type.
    fn value(obj: &Bound<'_, PyAny>) -> PyResult<Value> {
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
        if let Ok(items) = obj.cast::<PyTuple>() {
            return Ok(Value::Tuple(
                items.iter().map(|i| value(&i)).collect::<PyResult<_>>()?,
            ));
        }
        if let Ok(items) = obj.cast::<PyList>() {
            return Ok(Value::List(
                items.iter().map(|i| value(&i)).collect::<PyResult<_>>()?,
            ));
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

    /// A mapping of strs to strs, by its items.
    fn names(mapping: &Bound<'_, PyAny>) -> PyResult<BTreeMap<String, String>> {
        mapping
            .call_method0("items")?
            .try_iter()?
            .map(|item| item?.extract())
            .collect()
    }

    /// A collection of strs.
    fn set(items: &Bound<'_, PyAny>) -> PyResult<BTreeSet<String>> {
        items.try_iter()?.map(|item| item?.extract()).collect()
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

    /// A planned group: its device, fingers, whether flipped and whether
    /// matched, of which the wrapper makes mos.py's `Group`.
    type GroupOut = (String, i64, bool, bool);

    fn group_out(group: Group) -> GroupOut {
        (group.device, group.fingers, group.flipped, group.matched)
    }

    /// A planned row: a tap row's kind ("" for a transistor row), and a
    /// transistor row's groups, images, whether symmetric, whether up and
    /// its marks.
    type PlannedOut = (
        String,
        Vec<GroupOut>,
        Vec<GroupOut>,
        bool,
        bool,
        Vec<String>,
    );

    fn planned_out(row: planning::Row) -> PlannedOut {
        match row {
            planning::Row::Tap(row) => (row.kind, Vec::new(), Vec::new(), false, true, Vec::new()),
            planning::Row::Mos(row) => (
                String::new(),
                row.groups.into_iter().map(group_out).collect(),
                row.images.into_iter().map(group_out).collect(),
                row.symmetric,
                row.up,
                row.marks,
            ),
        }
    }

    /// Python's own error of the planning's, which a `RowsError` isn't.
    fn planning_error(error: planning::Error) -> PyErr {
        match error {
            planning::Error::Rows(words) => PyRuntimeError::new_err(words),
            planning::Error::Key(key) => PyKeyError::new_err(key),
            planning::Error::Index(words) => PyIndexError::new_err(words),
            planning::Error::Value(words) => PyValueError::new_err(words),
            planning::Error::StopIteration => PyStopIteration::new_err(()),
            planning::Error::Unshared { index, facing } => {
                PyRuntimeError::new_err(format!("unshared at {index}, facing {facing:?}"))
            }
        }
    }

    /// By device, the fingers of a row of `groups` and `images` that
    /// conduct: (those with their source on the left, all), in the order
    /// of planning.py's dict (`planning::directions`).
    #[pyfunction]
    fn directions(
        groups: &Bound<'_, PyAny>,
        images: &Bound<'_, PyAny>,
    ) -> PyResult<planning::Counts> {
        Ok(planning::directions(
            &self::groups(groups)?,
            &self::groups(images)?,
        ))
    }

    /// How often a row of `groups` and `images` shares diffusion as drawn
    /// (`planning::shared`).
    #[pyfunction]
    fn shared(
        groups: &Bound<'_, PyAny>,
        images: &Bound<'_, PyAny>,
        marks: Vec<String>,
    ) -> PyResult<i64> {
        planning::shared(&self::groups(groups)?, &self::groups(images)?, &marks)
            .map_err(planning_error)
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
        })
    }

    /// A row of a capacitor, native.py's `Capacitors`, by its attributes.
    fn read_capacitors(obj: &Bound<'_, PyAny>) -> PyResult<Capacitors> {
        Ok(Capacitors {
            names: strs(obj, "names")?,
            name: attribute(obj, "name")?,
            contacts: attribute(obj, "contacts")?,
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

        /// The sides of `resistors(names, name=..., flipped=...)`, or its
        /// `RowsError`.
        fn resistors(
            &self,
            py: Python<'_>,
            names: &str,
            name: &Bound<'_, PyAny>,
            flipped: &Bound<'_, PyAny>,
        ) -> PyResult<(Vec<String>, Option<Vec<String>>)> {
            let name = value(name)?;
            let flipped = flipped.cast::<PyString>().ok().map(|f| f.to_string());
            declared::resistors(names, flipped.as_deref()).map_err(|wrong| {
                let call = declared::resistors_call(names, &name);
                self.rows_error(py, format!("{call}: {wrong}"))
            })
        }

        /// Refuse a row of resistors, `row`, that `Resistors` refuses.
        fn check_resistors(&self, py: Python<'_>, row: &Bound<'_, PyAny>) -> PyResult<()> {
            let row = read_resistors(row)?;
            declared::check_resistors(&row).map_err(|wrong| {
                let code = declared::resistors_repr(&row);
                self.rows_error(py, format!("{code}: {wrong}"))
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

        /// The capacitor of `capacitors(names, name=..., contacts=...)`, or
        /// its `RowsError`.
        fn capacitors(
            &self,
            py: Python<'_>,
            names: &str,
            name: &Bound<'_, PyAny>,
            contacts: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<String>> {
            let (name, contacts) = (value(name)?, value(contacts)?);
            declared::capacitors(names, &contacts).map_err(|wrong| {
                let call = declared::capacitors_call(names, &name, &contacts);
                self.rows_error(py, format!("{call}: {wrong}"))
            })
        }

        /// Refuse a row of a capacitor, `row`, that `Capacitors` refuses.
        fn check_capacitors(&self, py: Python<'_>, row: &Bound<'_, PyAny>) -> PyResult<()> {
            let row = read_capacitors(row)?;
            declared::check_capacitors(&row).map_err(|wrong| {
                let code = declared::capacitors_repr(&row);
                self.rows_error(py, format!("{code}: {wrong}"))
            })
        }

        /// A row of a capacitor as the code that makes it.
        fn capacitors_code(&self, row: &Bound<'_, PyAny>) -> PyResult<String> {
            Ok(declared::capacitors_repr(&read_capacitors(row)?))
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

        /// The rows' problems (`checking.native_problems`): each a path,
        /// what is wrong and what would be valid.
        fn native_problems(
            &self,
            rows: &Bound<'_, PyAny>,
            devices: &Bound<'_, PyAny>,
            breaks: BTreeSet<usize>,
        ) -> PyResult<Vec<(String, String, String)>> {
            let rows = self.read_rows(rows)?;
            let devices = self::devices(devices)?;
            Ok(checking::native_problems(&rows, &devices, &breaks)
                .into_iter()
                .map(|p| (p.path, p.wrong, p.valid))
                .collect())
        }

        /// The planned rows of `rows` (from the top down), bottom up, one
        /// for each (`planning::plan`); or a `RowsError`, or Python's own
        /// error where planning.py raised one.
        #[allow(clippy::too_many_arguments)]
        fn plan(
            &self,
            py: Python<'_>,
            rows: &Bound<'_, PyAny>,
            devices: &Bound<'_, PyAny>,
            net_image: &Bound<'_, PyAny>,
            device_image: &Bound<'_, PyAny>,
            matched: &Bound<'_, PyAny>,
            current: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<PlannedOut>> {
            let rows = self.read_rows(rows)?;
            let devices = self::devices(devices)?;
            let (net_image, device_image) = (names(net_image)?, names(device_image)?);
            let matched = set(matched)?;
            let current: Vec<Vec<String>> = current
                .try_iter()?
                .map(|members| members?.try_iter()?.map(|m| m?.extract()).collect())
                .collect::<PyResult<_>>()?;
            let given = planning::Given {
                devices: &devices,
                net_image: &net_image,
                device_image: &device_image,
                matched: &matched,
                current: &current,
            };
            match planning::plan(&rows, &given) {
                Ok(planned) => Ok(planned.into_iter().map(planned_out).collect()),
                Err(planning::Error::Rows(words)) => Err(self.rows_error(py, words)),
                Err(error) => Err(planning_error(error)),
            }
        }

        /// Each mirrored device of `rows`, its image and the first row that
        /// mirrors it; or a `RowsError`.
        fn images(&self, py: Python<'_>, rows: &Bound<'_, PyAny>) -> PyResult<mirroring::Images> {
            mirroring::images(&self.read_rows(rows)?)
                .map_err(|message| self.rows_error(py, message))
        }

        /// The device images and the net images of `rows`, each in its
        /// dict's order; or a `RowsError`.
        fn mirror_map(
            &self,
            py: Python<'_>,
            rows: &Bound<'_, PyAny>,
            devices: &Bound<'_, PyAny>,
        ) -> PyResult<(mirroring::Map, mirroring::Map)> {
            let rows = self.read_rows(rows)?;
            let devices = self::devices(devices)?;
            mirroring::mirror_map(&rows, &devices).map_err(|message| self.rows_error(py, message))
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

    /// Python's classes of the declarations that a placement's request
    /// holds: rows of taps, of transistors, of resistors and of a
    /// capacitor, a frame, and a gap at least a value; of which `request`
    /// writes Python's declarations into their message.
    #[pyclass(frozen)]
    struct Requests {
        taps: Py<PyType>,
        transistors: Py<PyType>,
        resistors: Py<PyType>,
        capacitors: Py<PyType>,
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
        fn new(
            taps: Bound<'_, PyType>,
            transistors: Bound<'_, PyType>,
            resistors: Bound<'_, PyType>,
            capacitors: Bound<'_, PyType>,
            frame: Bound<'_, PyType>,
            at_least: Bound<'_, PyType>,
        ) -> Self {
            Requests {
                taps: taps.unbind(),
                transistors: transistors.unbind(),
                resistors: resistors.unbind(),
                capacitors: capacitors.unbind(),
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

    /// A pair of `Rect`s.
    fn rect_pair(pair: &Bound<'_, PyAny>) -> PyResult<(Rect, Rect)> {
        let (a, b): (Bound<'_, PyAny>, Bound<'_, PyAny>) = pair.extract()?;
        Ok((rect_of(&a)?, rect_of(&b)?))
    }

    /// What a reader reads of a row: every shape whole (`All`); every
    /// shape's rectangle and every terminal's strap alone, which moving and
    /// turning read, the wrapper keeping each shape's layer and net and
    /// each terminal's other fields (`Geometry`); or the shapes of some
    /// layers alone, all that a stage reads of a row given
    /// (`stacking::IMPLANT_LAYERS`), or of a tap row's, one with a rail, and
    /// none of another row's (`Tapped`, `rows::taps::TAP_LAYERS`), so that a
    /// call that reads little of many rows doesn't cost their every shape.
    #[derive(Clone, Copy)]
    enum Read {
        All,
        Geometry,
        Only(&'static [&'static str]),
        Tapped(&'static [&'static str]),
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
                Read::Only(layers) | Read::Tapped(layers) => {
                    let layer = shape.getattr(intern!(py, "layer"))?;
                    let layer = layer.cast::<PyString>()?.to_str()?;
                    if layers.contains(&layer) {
                        found.push(devices::Shape {
                            layer: layer.to_string(),
                            rect: rect()?,
                            net: shape.getattr(intern!(py, "net"))?.extract()?,
                        });
                    }
                }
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
            Read::All | Read::Only(_) | Read::Tapped(_) => Vec::new(),
        };
        let rail = row.getattr(intern!(py, "rail"))?;
        let shapes = match read {
            Read::Tapped(_) if rail.is_none() => Vec::new(),
            _ => shapes_of(&row.getattr(intern!(py, "shapes"))?, read)?,
        };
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

    /// A row as stacking reads it: passives.py's `Drawing`, which has a
    /// clearance, its shapes and clearance alone; else mos.py's `Row`; its
    /// shapes as `read` reads them, but a drawing's none where `read` reads
    /// some layers, which no stage reads of a drawing.
    fn stacked_of(row: &Bound<'_, PyAny>, read: Read) -> PyResult<Stacked> {
        let py = row.py();
        if row.hasattr(intern!(py, "clearance"))? {
            let shapes = match read {
                Read::All | Read::Geometry => {
                    shapes_of(&row.getattr(intern!(py, "shapes"))?, read)?
                }
                Read::Only(_) | Read::Tapped(_) => Vec::new(),
            };
            return Ok(Stacked::Drawing(devices::passives::Drawing {
                shapes,
                terminals: Vec::new(),
                turnable: row.getattr(intern!(py, "turnable"))?.is_truthy()?,
                clearance: row.getattr(intern!(py, "clearance"))?.extract()?,
            }));
        }
        Ok(Stacked::Row(row_of(row, read)?))
    }

    fn stacked(rows: &Bound<'_, PyAny>, read: Read) -> PyResult<Vec<Stacked>> {
        rows.try_iter()?.map(|r| stacked_of(&r?, read)).collect()
    }

    /// No shape of a row: all that a stage reads of it is its kind, its
    /// diffusion and its butted taps.
    const NONE: Read = Read::Only(&[]);
    const IMPLANTS: Read = Read::Only(&stacking::IMPLANT_LAYERS);
    const TAPS: Read = Read::Tapped(&rows::taps::TAP_LAYERS);

    /// A planned row, planning.py's `MosRow`, which has groups, or
    /// `TapRow`, by its attributes.
    fn planned_of(row: &Bound<'_, PyAny>) -> PyResult<planning::Row> {
        let py = row.py();
        let source: Option<String> = row.getattr(intern!(py, "source"))?.extract()?;
        if row.hasattr(intern!(py, "groups"))? {
            return Ok(planning::Row::Mos(planning::MosRow {
                source,
                groups: groups(&row.getattr(intern!(py, "groups"))?)?,
                symmetric: row.getattr(intern!(py, "symmetric"))?.is_truthy()?,
                images: groups(&row.getattr(intern!(py, "images"))?)?,
                up: row.getattr(intern!(py, "up"))?.is_truthy()?,
                dummies: row.getattr(intern!(py, "dummies"))?.extract()?,
                butted: row.getattr(intern!(py, "butted"))?.is_truthy()?,
                marks: strs(row, "marks")?,
            }));
        }
        Ok(planning::Row::Tap(planning::TapRow {
            source,
            net: row.getattr(intern!(py, "net"))?.extract()?,
            kind: row.getattr(intern!(py, "kind"))?.extract()?,
            ring: row.getattr(intern!(py, "ring"))?.extract()?,
            around: row.getattr(intern!(py, "around"))?.extract()?,
        }))
    }

    fn planned(rows: &Bound<'_, PyAny>) -> PyResult<Vec<planning::Row>> {
        rows.try_iter()?.map(|r| planned_of(&r?)).collect()
    }

    /// stacking.py's `RingColumns`, by its attributes.
    fn ring_columns_of(ring: &Bound<'_, PyAny>) -> PyResult<RingColumns> {
        let py = ring.py();
        let (low, high): (Bound<'_, PyAny>, Bound<'_, PyAny>) =
            ring.getattr(intern!(py, "rows"))?.extract()?;
        Ok(RingColumns {
            taps: rect_pair(&ring.getattr(intern!(py, "taps"))?)?,
            layer: ring.getattr(intern!(py, "layer"))?.extract()?,
            meeting: ring.getattr(intern!(py, "meeting"))?.extract()?,
            rows: (row_of(&low, NONE)?, row_of(&high, NONE)?),
        })
    }

    /// stacking.py's `Second`, by its attributes.
    fn second_of(second: &Bound<'_, PyAny>) -> PyResult<Second> {
        let py = second.py();
        let (low, high): (Bound<'_, PyAny>, Bound<'_, PyAny>) =
            second.getattr(intern!(py, "taps"))?.extract()?;
        Ok(Second {
            kind: second.getattr(intern!(py, "kind"))?.extract()?,
            columns: rect_pair(&second.getattr(intern!(py, "columns"))?)?,
            taps: (row_of(&low, NONE)?, row_of(&high, NONE)?),
            inner: rect_of(&second.getattr(intern!(py, "inner"))?)?,
        })
    }

    /// An edge's row by where it was given ([`Setter`]): 0 for a row of
    /// those placed, 1 for a ring's columns' tap row and 2 for a ring around
    /// a ring's, each with its index and, of a ring's, 0 for the bottom.
    type SetterOut = (u8, usize, usize);

    /// A shape with its bottom and top edges, each its row and where it
    /// stands.
    type EdgedOut = (ShapeOut, (SetterOut, i64), (SetterOut, i64));

    fn setter_out(setter: Setter) -> SetterOut {
        match setter {
            Setter::Placed(i) => (0, i, 0),
            Setter::Column(k, end) => (1, k, end),
            Setter::Second(k, end) => (2, k, end),
        }
    }

    fn edged_out(found: Vec<stacking::Edged>) -> Vec<EdgedOut> {
        found
            .into_iter()
            .map(|(shape, (low, high))| {
                (
                    shape_out(shape),
                    (setter_out(low.row), low.y),
                    (setter_out(high.row), high.y),
                )
            })
            .collect()
    }

    /// rings.py's `Columns` as its fields, in its order.
    type ColumnsOut = (
        i64,
        i64,
        i64,
        i64,
        i64,
        (i64, i64),
        String,
        String,
        i64,
        i64,
        i64,
    );

    fn columns_out(c: Columns) -> ColumnsOut {
        (
            c.left,
            c.right,
            c.width,
            c.outer_left,
            c.outer_right,
            c.inner,
            c.kind,
            c.net,
            c.contact_rows,
            c.rail_width,
            c.tap_width,
        )
    }

    /// rings.py's `Columns`, by its attributes.
    fn columns_of(columns: &Bound<'_, PyAny>) -> PyResult<Columns> {
        let py = columns.py();
        let int =
            |name: &Bound<'_, PyString>| -> PyResult<i64> { columns.getattr(name)?.extract() };
        Ok(Columns {
            left: int(intern!(py, "left"))?,
            right: int(intern!(py, "right"))?,
            width: int(intern!(py, "width"))?,
            outer_left: int(intern!(py, "outer_left"))?,
            outer_right: int(intern!(py, "outer_right"))?,
            inner: columns.getattr(intern!(py, "inner"))?.extract()?,
            kind: columns.getattr(intern!(py, "kind"))?.extract()?,
            net: columns.getattr(intern!(py, "net"))?.extract()?,
            contact_rows: int(intern!(py, "contact_rows"))?,
            rail_width: int(intern!(py, "rail_width"))?,
            tap_width: int(intern!(py, "tap_width"))?,
        })
    }

    /// A furthest point as its distance, x and y.
    type FurthestOut = (f64, f64, f64);

    fn furthest_out(f: Furthest) -> FurthestOut {
        (f.distance, f.x, f.y)
    }

    /// taps.py's `Furthest`, by its attributes.
    fn furthest_of(f: &Bound<'_, PyAny>) -> PyResult<Furthest> {
        let py = f.py();
        Ok(Furthest {
            distance: f.getattr(intern!(py, "distance"))?.extract()?,
            x: f.getattr(intern!(py, "x"))?.extract()?,
            y: f.getattr(intern!(py, "y"))?.extract()?,
        })
    }

    fn maybe_furthest(f: &Bound<'_, PyAny>) -> PyResult<Option<Furthest>> {
        if f.is_none() {
            return Ok(None);
        }
        Ok(Some(furthest_of(f)?))
    }

    /// rows/taps.py's `Held` as its fields, in its order.
    type HeldOut = (
        usize,
        i64,
        Vec<usize>,
        Vec<FurthestOut>,
        Option<FurthestOut>,
        Option<FurthestOut>,
        FurthestOut,
    );

    fn held_out(h: Held) -> HeldOut {
        (
            h.row,
            h.limit,
            h.sides,
            h.alone.into_iter().map(furthest_out).collect(),
            h.both.map(furthest_out),
            h.summed.map(furthest_out),
            furthest_out(h.actual),
        )
    }

    /// rows/taps.py's `Held`, by its attributes.
    fn held_of(h: &Bound<'_, PyAny>) -> PyResult<Held> {
        let py = h.py();
        Ok(Held {
            row: h.getattr(intern!(py, "row"))?.extract()?,
            limit: h.getattr(intern!(py, "limit"))?.extract()?,
            sides: h.getattr(intern!(py, "sides"))?.extract()?,
            alone: h
                .getattr(intern!(py, "alone"))?
                .try_iter()?
                .map(|f| furthest_of(&f?))
                .collect::<PyResult<_>>()?,
            both: maybe_furthest(&h.getattr(intern!(py, "both"))?)?,
            summed: maybe_furthest(&h.getattr(intern!(py, "summed"))?)?,
            actual: furthest_of(&h.getattr(intern!(py, "actual"))?)?,
        })
    }

    fn helds_of(held: &Bound<'_, PyAny>) -> PyResult<Vec<Held>> {
        held.try_iter()?.map(|h| held_of(&h?)).collect()
    }

    /// rows/taps.py's `Hold` as its fields, in its order.
    type HoldOut = (usize, usize, usize, i64, Vec<usize>, i64);

    fn hold_out(h: Hold) -> HoldOut {
        (h.row, h.lower, h.upper, h.slack, h.taps, h.limit)
    }

    /// rows/taps.py's `Limits` as its row and its steps, each its limit,
    /// needs and hold.
    type LimitsOut = (usize, Vec<(i64, Vec<(i64, i64)>, HoldOut)>);

    fn limits_out(l: Limits) -> LimitsOut {
        (
            l.row,
            l.steps
                .into_iter()
                .map(|s| (s.limit, s.needs, hold_out(s.hold)))
                .collect(),
        )
    }

    /// taps.py's `Drawing`, by its rectangles.
    fn drawing_of(drawing: &Bound<'_, PyAny>) -> PyResult<::taps::Drawing> {
        let py = drawing.py();
        Ok(::taps::Drawing {
            wells: rects_of(&drawing.getattr(intern!(py, "wells"))?)?,
            contacts: rects_of(&drawing.getattr(intern!(py, "contacts"))?)?,
            ncomp: rects_of(&drawing.getattr(intern!(py, "ncomp"))?)?,
        })
    }

    /// A collection of row indices.
    fn indices(items: &Bound<'_, PyAny>) -> PyResult<BTreeSet<usize>> {
        items.try_iter()?.map(|item| item?.extract()).collect()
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

    /// `row` turned over: what that changes of it (`building::turned`).
    #[pyfunction]
    fn turned(row: &Bound<'_, PyAny>) -> PyResult<MovedOut> {
        let row = row_of(row, Read::Geometry)?;
        Ok(moved_out(building::turned(&row).map_err(own)?))
    }

    /// Of `rows`, as `drawn` upright, what turning changes of each that is
    /// turned over, None for the rest, which it doesn't read
    /// (`building::facing`).
    #[pyfunction]
    fn facing(
        rows: &Bound<'_, PyAny>,
        drawn: Vec<Bound<'_, PyAny>>,
    ) -> PyResult<Vec<Option<MovedOut>>> {
        let turns = building::facing(&planned(rows)?, drawn.len()).map_err(own)?;
        turns
            .into_iter()
            .zip(&drawn)
            .map(|(turn, row)| {
                if !turn {
                    return Ok(None);
                }
                let row = row_of(row, Read::Geometry)?;
                Ok(Some(moved_out(building::turned(&row).map_err(own)?)))
            })
            .collect()
    }

    /// Of dummies, each by its key and fingers, those of one key as one:
    /// the first of each, by its index, and their fingers added up, in the
    /// order of Python's str of their keys (`building::gathered`).
    #[pyfunction]
    fn gathered(dummies: Vec<(building::DummyKey, i64)>) -> Vec<(usize, i64)> {
        building::gathered(&dummies)
    }

    /// The implant of a row of `kind` (`stacking::implant_of`).
    #[pyfunction]
    fn implant_of(kind: &str) -> &'static str {
        stacking::implant_of(kind)
    }

    /// A row's contacts on poly (`stacking::poly_contacts`).
    #[pyfunction]
    fn poly_contacts(row: &Bound<'_, PyAny>) -> PyResult<Vec<RectOut>> {
        Ok(stacking::poly_contacts(&row_of(row, IMPLANTS)?)
            .iter()
            .map(rect_out)
            .collect())
    }

    /// The tap rows of `bulk` that reach transistor row `i`
    /// (`rows::taps::reaching`).
    #[pyfunction]
    fn reaching(
        rows: &Bound<'_, PyAny>,
        placed: &Bound<'_, PyAny>,
        i: usize,
        bulk: &str,
        breaks: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<usize>> {
        let placed = rows_of(placed, NONE)?;
        rows::taps::reaching(&planned(rows)?, &placed, i, bulk, &indices(breaks)?).map_err(own)
    }

    /// What holds each row of `held` as the rows move apart
    /// (`rows::taps::holds`).
    #[pyfunction]
    fn holds(held: &Bound<'_, PyAny>) -> PyResult<Vec<HoldOut>> {
        let found = rows::taps::holds(&helds_of(held)?).map_err(own)?;
        Ok(found.into_iter().map(hold_out).collect())
    }

    /// How far `held`'s furthest point is from the tap rows that hold it
    /// (`rows::taps::furthest`).
    #[pyfunction]
    fn held_furthest(held: &Bound<'_, PyAny>) -> PyResult<FurthestOut> {
        Ok(furthest_out(
            rows::taps::furthest(&held_of(held)?).map_err(own)?,
        ))
    }

    /// The tap rows that `held`'s furthest point is measured from
    /// (`rows::taps::holding`).
    #[pyfunction]
    fn held_holding(held: &Bound<'_, PyAny>) -> PyResult<Vec<usize>> {
        rows::taps::holding(&held_of(held)?).map_err(own)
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

    /// A transistor row's widths, of its groups and of its images, in the
    /// order of Python's sets of them.
    type WidthsIn = (Vec<i64>, Vec<i64>);

    fn widths(found: WidthsIn) -> building::Widths {
        building::Widths {
            groups: found.0,
            images: found.1,
        }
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

        /// How far from the axis a mirrored row's halves' straps keep
        /// (`building::axis_clearance`).
        fn axis_clearance(
            &self,
            py: Python<'_>,
            least_rows: &Bound<'_, PyAny>,
            matched: bool,
        ) -> PyResult<i64> {
            let found = building::axis_clearance(&self.tech, least(least_rows)?, matched);
            self.check(py, found)
        }

        /// Each of `rows` drawn in its own coordinates, each transistor
        /// row's widths `widths`' in its order (`building::upright`).
        fn upright(
            &self,
            py: Python<'_>,
            least_rows: &Bound<'_, PyAny>,
            rows: &Bound<'_, PyAny>,
            single: Vec<String>,
            widths: Vec<WidthsIn>,
        ) -> PyResult<Vec<RowOut>> {
            let widths: Vec<_> = widths.into_iter().map(self::widths).collect();
            let found = building::upright(
                &self.tech,
                least(least_rows)?,
                &planned(rows)?,
                &single,
                &widths,
            );
            Ok(self.check(py, found)?.into_iter().map(row_out).collect())
        }

        /// A transistor row, centred on x = 0, sources and drains up
        /// (`building::build_mos`).
        fn build_mos(
            &self,
            py: Python<'_>,
            least_rows: &Bound<'_, PyAny>,
            row: &Bound<'_, PyAny>,
            single: Vec<String>,
            widths: WidthsIn,
        ) -> PyResult<RowOut> {
            let planning::Row::Mos(row) = planned_of(row)? else {
                return Err(PyTypeError::new_err("a row of transistors as planned"));
            };
            let found = building::build_mos(
                &self.tech,
                least(least_rows)?,
                &row,
                &single,
                &self::widths(widths),
            );
            Ok(row_out(self.check(py, found)?))
        }

        /// Each row's offset, bottom up (`stacking::native_offsets`).
        fn native_offsets(
            &self,
            py: Python<'_>,
            least_rows: &Bound<'_, PyAny>,
            built: &Bound<'_, PyAny>,
            gaps: Vec<i64>,
        ) -> PyResult<Vec<i64>> {
            let built = stacked(built, Read::All)?;
            let found = stacking::native_offsets(&self.tech, least(least_rows)?, &built, &gaps);
            self.check(py, found)
        }

        /// How far above each row the next stands at least
        /// (`stacking::least_apart`).
        fn least_apart(
            &self,
            py: Python<'_>,
            least_rows: &Bound<'_, PyAny>,
            built: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<i64>> {
            let built = stacked(built, Read::All)?;
            let found = stacking::least_apart(&self.tech, least(least_rows)?, &built);
            self.check(py, found)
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

        /// The space at which rows' shapes on layers `a` and `b` are placed
        /// (`stacking::space_between`).
        fn space_between(
            &self,
            py: Python<'_>,
            least_rows: &Bound<'_, PyAny>,
            a: &str,
            b: &str,
        ) -> PyResult<i64> {
            let found = stacking::space_between(&self.tech, least(least_rows)?, a, b);
            self.check(py, found)
        }

        /// How far a row's implant reaches below and above its diffusion
        /// (`stacking::implant_reach`).
        fn implant_reach(&self, py: Python<'_>, row: &Bound<'_, PyAny>) -> PyResult<(i64, i64)> {
            let found = stacking::implant_reach(&self.tech, &row_of(row, IMPLANTS)?);
            self.check(py, found)
        }

        /// The implants and wells over the rows, each with its edges
        /// (`stacking::edged`).
        fn edged(
            &self,
            py: Python<'_>,
            placed: &Bound<'_, PyAny>,
            columns: &Bound<'_, PyAny>,
            seconds: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<EdgedOut>> {
            let columns = columns
                .try_iter()?
                .map(|c| ring_columns_of(&c?))
                .collect::<PyResult<Vec<_>>>()?;
            let seconds = seconds
                .try_iter()?
                .map(|s| second_of(&s?))
                .collect::<PyResult<Vec<_>>>()?;
            let placed = stacked(placed, IMPLANTS)?;
            let found = stacking::edged(&self.tech, &placed, &columns, &seconds);
            Ok(edged_out(self.check(py, found)?))
        }

        /// The wells over the rows, each with its edges (`stacking::wells`).
        fn wells(&self, py: Python<'_>, placed: &Bound<'_, PyAny>) -> PyResult<Vec<EdgedOut>> {
            let found = stacking::wells(&self.tech, &stacked(placed, NONE)?);
            Ok(edged_out(self.check(py, found)?))
        }

        /// Where a ring's columns stand across (`rings::of`).
        #[allow(clippy::too_many_arguments)]
        fn columns_of(
            &self,
            py: Python<'_>,
            least_rows: &Bound<'_, PyAny>,
            inner: &Bound<'_, PyAny>,
            kind: &str,
            net: &str,
            contact_rows: i64,
            rail_width: i64,
            tap_width: i64,
        ) -> PyResult<ColumnsOut> {
            let column = rings::Column {
                kind,
                net,
                contact_rows,
                rail_width,
                tap_width,
            };
            let inner = rows_of(inner, Read::All)?;
            let found = rings::of(&self.tech, least(least_rows)?, &inner, &column);
            Ok(columns_out(self.check(py, found)?))
        }

        /// A ring's columns that stand from `left` and `right`
        /// (`rings::standing`).
        #[allow(clippy::too_many_arguments)]
        fn columns_standing(
            &self,
            py: Python<'_>,
            least_rows: &Bound<'_, PyAny>,
            left: i64,
            right: i64,
            kind: &str,
            net: &str,
            contact_rows: i64,
            rail_width: i64,
            tap_width: i64,
        ) -> PyResult<ColumnsOut> {
            let column = rings::Column {
                kind,
                net,
                contact_rows,
                rail_width,
                tap_width,
            };
            let found = rings::standing(&self.tech, least(least_rows)?, left, right, &column);
            Ok(columns_out(self.check(py, found)?))
        }

        /// Where a ring's columns' implant meets the rows' (`rings::meeting`).
        fn meeting(&self, py: Python<'_>, columns: &Bound<'_, PyAny>) -> PyResult<(i64, i64)> {
            let found = rings::meeting(&columns_of(columns)?, &self.tech);
            self.check(py, found)
        }

        /// A ring's columns' shapes between its net's tap rows `taps`
        /// (`rings::drawn`).
        fn columns_drawn(
            &self,
            py: Python<'_>,
            least_rows: &Bound<'_, PyAny>,
            columns: &Bound<'_, PyAny>,
            taps: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<ShapeOut>> {
            let found = rings::drawn(
                &columns_of(columns)?,
                &self.tech,
                least(least_rows)?,
                &rows_of(taps, Read::All)?,
            );
            Ok(shapes_out(self.check(py, found)?))
        }

        /// Where a ring's column may stand its contacts between two tap
        /// rows' (`rings::contact_span`).
        fn contact_span(
            &self,
            py: Python<'_>,
            lower: &Bound<'_, PyAny>,
            upper: &Bound<'_, PyAny>,
            contact_rows: i64,
        ) -> PyResult<(i64, i64)> {
            let found = rings::contact_span(
                &self.tech,
                &rects_of(lower)?,
                &rects_of(upper)?,
                contact_rows,
            );
            self.check(py, found)
        }

        /// What the tap distance reads of the rows as placed: their wells,
        /// tap rows' contacts and NMOS rows' diffusion (`rows::taps::drawing`).
        #[allow(clippy::type_complexity)]
        fn drawing(
            &self,
            py: Python<'_>,
            placed: &Bound<'_, PyAny>,
        ) -> PyResult<(Vec<RectOut>, Vec<RectOut>, Vec<RectOut>)> {
            let placed = stacked(placed, TAPS)?;
            let found = self.check(py, rows::taps::drawing(&self.tech, &placed))?;
            let out = |rects: Vec<Rect>| rects.iter().map(rect_out).collect();
            Ok((out(found.wells), out(found.contacts), out(found.ncomp)))
        }

        /// How each transistor row is held within its latch-up distance, or
        /// a `RowsError` for the first that isn't
        /// (`rows::taps::check_distances`).
        fn check_distances(
            &self,
            py: Python<'_>,
            rows: &Bound<'_, PyAny>,
            placed: &Bound<'_, PyAny>,
            drawn: &Bound<'_, PyAny>,
            breaks: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<HeldOut>> {
            let found = rows::taps::check_distances(
                &self.tech,
                &planned(rows)?,
                &rows_of(placed, TAPS)?,
                &drawing_of(drawn)?,
                &indices(breaks)?,
            );
            Ok(self.check(py, found)?.into_iter().map(held_out).collect())
        }

        /// Each transistor row's steps of its latch-up limit
        /// (`rows::taps::limits`).
        fn limits(
            &self,
            py: Python<'_>,
            rows: &Bound<'_, PyAny>,
            placed: &Bound<'_, PyAny>,
            drawn: &Bound<'_, PyAny>,
            breaks: &Bound<'_, PyAny>,
            held: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<LimitsOut>> {
            let found = rows::taps::limits(
                &self.tech,
                &planned(rows)?,
                &rows_of(placed, TAPS)?,
                &drawing_of(drawn)?,
                &indices(breaks)?,
                &helds_of(held)?,
            );
            Ok(self.check(py, found)?.into_iter().map(limits_out).collect())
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
        use rows::declarations::{Resistors, Taps, Transistors};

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
                match super::stacked_of(&drawing, super::Read::All)? {
                    rows::stacking::Stacked::Drawing(d) => Ok(Drawn(d)),
                    rows::stacking::Stacked::Row(_) => {
                        Err(PyValueError::new_err("a drawing of passive devices"))
                    }
                }
            }
        }

        /// A planning.py `MosRow`, read as the extension reads one.
        struct Planned(rows::planning::MosRow);

        impl<'py> FromPyObject<'_, 'py> for Planned {
            type Error = PyErr;

            fn extract(row: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
                match super::planned_of(&row)? {
                    rows::planning::Row::Mos(row) => Ok(Planned(row)),
                    rows::planning::Row::Tap(_) => {
                        Err(PyValueError::new_err("a row of transistors as planned"))
                    }
                }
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
                    },
                    limit: found.getattr("limit")?.extract()?,
                    taps: found.getattr("taps")?.extract()?,
                }))
            }
        }

        /// A tap distance's fields: its furthest point's distance, x and y,
        /// its limit and its tap rows.
        type TapFields = (f64, f64, f64, i64, Vec<String>);

        fn tap_fields(t: rows::native::TapDistance) -> TapFields {
            (
                t.furthest.distance,
                t.furthest.x,
                t.furthest.y,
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
    fn _testing_copies() -> Vec<(String, &'static str)> {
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
