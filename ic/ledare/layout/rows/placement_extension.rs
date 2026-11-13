//! `ic.ledare.layout.rows._placement`: the rows' placement's stages, as the
//! rows' port moves them to Rust (proposals/rows_in_rust.md, "The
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
//! `Group` with the device's MOSFET as it was given.

#[pyo3::pymodule]
mod _placement {
    use std::collections::BTreeSet;

    use buffa::Message;
    use circuit_rust_proto::ledare::Mosfet;
    use std::collections::BTreeMap;

    use devices::mos::Group;
    use pyo3::exceptions::{
        PyIndexError, PyKeyError, PyRuntimeError, PyStopIteration, PyTypeError, PyValueError,
    };
    use pyo3::intern;
    use pyo3::prelude::*;
    use pyo3::types::{PyBool, PyInt, PyList, PyString, PyTuple, PyType};
    use rows::checking::{self, Devices};
    use rows::declarations::{
        self as declared, Capacitors, CellRow, Item, Resistors, Taps, Transistors,
    };
    use rows::mirroring;
    use rows::planning;
    use rows::text::{Value, quote};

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
        Ok(Value::Other {
            repr: obj.repr()?.to_str()?.to_string(),
            truthy: obj.is_truthy()?,
            zero: obj.eq(0)?,
            one: obj.eq(1)?,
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

        mirrored::mirrored! {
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
