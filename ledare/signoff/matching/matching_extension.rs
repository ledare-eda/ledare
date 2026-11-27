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

    use matching_measures::{
        Axis, Devices, Edge, Finger, Kind, Member, Outcome, Part, Raised, Shape, Sizes, Unit,
    };
    use pyo3::exceptions::{
        PyAssertionError, PyIndexError, PyKeyError, PyMemoryError, PyOverflowError, PyRuntimeError,
        PyTypeError, PyValueError, PyZeroDivisionError,
    };
    use pyo3::prelude::*;
    use pyo3::types::{
        PyBool, PyBytes, PyDict, PyFloat, PyInt, PyList, PySet, PyString, PyTuple, PyType,
    };

    /// A rectangle as the Python gives it, (x0, y0, x1, y1).
    type Box4 = (i64, i64, i64, i64);

    fn rect((x0, y0, x1, y1): Box4) -> geometry::Rect {
        geometry::Rect { x0, y0, x1, y1 }
    }

    fn axis(name: &str) -> PyResult<Axis> {
        match name {
            "x" => Ok(Axis::X),
            "y" => Ok(Axis::Y),
            _ => Err(PyValueError::new_err(format!("no direction {name:?}"))),
        }
    }

    fn side(name: &str) -> PyResult<matching_measures::Side> {
        use matching_measures::Side;
        match name {
            "left" => Ok(Side::Left),
            "right" => Ok(Side::Right),
            "bottom" => Ok(Side::Bottom),
            "top" => Ok(Side::Top),
            _ => Err(PyValueError::new_err(format!("no side {name:?}"))),
        }
    }

    fn within(name: &str) -> PyResult<geometry::Within> {
        match name {
            "in" => Ok(geometry::Within::In),
            "out" => Ok(geometry::Within::Out),
            "across" => Ok(geometry::Within::Across),
            _ => Err(PyValueError::new_err(format!("no lying {name:?}"))),
        }
    }

    /// A finger as matching_measures.py gives it: its path, device,
    /// channel, direction, source's side, run of diffusion, how it lies
    /// against the n-wells and in which, the n-wells' edges within reach,
    /// and whether its device is a dummy (`Measured.dummies`).
    type FingerRead = (
        String,
        String,
        Box4,
        String,
        Option<String>,
        Box4,
        (String, Option<i64>),
        Vec<Box4>,
        bool,
    );

    /// A unit as matching_measures.py gives it: its path, device, kind,
    /// body, strip's direction, terminal a's side, each head's cuts, how
    /// it lies against the n-wells and in which, the layers over a top
    /// plate (None over a strip), and whether it is a dummy.
    type UnitRead = (
        String,
        String,
        String,
        Box4,
        Option<String>,
        Option<String>,
        Vec<i64>,
        (String, Option<i64>),
        Option<Vec<String>>,
        bool,
    );

    fn kind(name: &str) -> Option<Kind> {
        match name {
            "resistor" => Some(Kind::Resistor),
            "capacitor" => Some(Kind::Capacitor),
            _ => None,
        }
    }

    fn finger(read: FingerRead) -> PyResult<Finger> {
        let (path, device, channel, direction, source, diffusion, (well, region), wells, dummy) =
            read;
        Ok(Finger {
            path,
            device,
            channel: rect(channel),
            direction: axis(&direction)?,
            source: source.as_deref().map(side).transpose()?,
            diffusion: rect(diffusion),
            well: within(&well)?,
            region,
            wells: (wells.into_iter())
                .map(|(x0, y0, x1, y1)| Edge { x0, y0, x1, y1 })
                .collect(),
            dummy,
        })
    }

    fn unit(read: UnitRead) -> PyResult<Unit> {
        let (path, device, named, body, direction, a_side, contacts, (well, region), over, dummy) =
            read;
        let kind =
            kind(&named).ok_or_else(|| PyValueError::new_err(format!("no kind {named:?}")))?;
        Ok(Unit {
            path,
            device,
            kind,
            body: rect(body),
            direction: direction.as_deref().map(axis).transpose()?,
            a_side: a_side.as_deref().map(side).transpose()?,
            contacts,
            well: within(&well)?,
            region,
            over,
            dummy,
        })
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

    /// A cell as the rules see it, handed across once
    /// (matching_measures.py's `Measured.crossed`).
    #[pyclass(frozen)]
    struct Measured {
        measured: matching_measures::Measured,
    }

    #[pymethods]
    impl Measured {
        /// The cell from three iterables, each element read and converted
        /// as it is given, so that no list of them all is built first:
        /// the fingers, the units, and the shapes, each (kind, layer,
        /// rectangle, net, drawing), the kind 0 for metal, 1 for a
        /// conductor under it, 2 for diffusion and 3 for a contact, each
        /// layer's in the order of its first shape.
        #[new]
        fn new(
            fingers: &Bound<'_, PyAny>,
            units: &Bound<'_, PyAny>,
            shapes: &Bound<'_, PyAny>,
        ) -> PyResult<Self> {
            let fingers = (fingers.try_iter()?)
                .map(|f| finger(f?.extract()?))
                .collect::<PyResult<Vec<_>>>()?;
            let units = (units.try_iter()?)
                .map(|u| unit(u?.extract()?))
                .collect::<PyResult<Vec<_>>>()?;
            let mut layers: [Vec<(String, Vec<Shape>)>; 2] = [Vec::new(), Vec::new()];
            let mut at: [HashMap<String, usize>; 2] = [HashMap::new(), HashMap::new()];
            let (mut diffusion, mut contacts) = (Vec::new(), Vec::new());
            // The nets and drawings, each held once by the cell, its
            // shapes naming it by its index.
            let mut names: Vec<String> = Vec::new();
            let mut ids: HashMap<String, u32> = HashMap::new();
            let mut id = |name: &Bound<'_, PyString>| -> PyResult<u32> {
                let name = name.to_str()?;
                if let Some(&found) = ids.get(name) {
                    return Ok(found);
                }
                let found = u32::try_from(names.len())
                    .map_err(|_| PyValueError::new_err("more than 2^32 names"))?;
                ids.insert(name.to_string(), found);
                names.push(name.to_string());
                Ok(found)
            };
            for read in shapes.try_iter()? {
                #[allow(clippy::type_complexity)]
                let (kind, layer, r, net, scope): (
                    u8,
                    Bound<'_, PyString>,
                    Box4,
                    Bound<'_, PyString>,
                    Bound<'_, PyString>,
                ) = read?.extract()?;
                match kind {
                    0 | 1 => {
                        let (layers, at) = (&mut layers[kind as usize], &mut at[kind as usize]);
                        let layer = layer.to_str()?;
                        let i = match at.get(layer) {
                            Some(&i) => i,
                            None => {
                                at.insert(layer.to_string(), layers.len());
                                layers.push((layer.to_string(), Vec::new()));
                                layers.len() - 1
                            }
                        };
                        layers[i].1.push(Shape {
                            rect: rect(r),
                            net: id(&net)?,
                            scope: id(&scope)?,
                        });
                    }
                    2 => diffusion.push(rect(r)),
                    3 => contacts.push(rect(r)),
                    _ => return Err(PyValueError::new_err(format!("no kind of shape {kind}"))),
                }
            }
            let [metal, under] = layers;
            Ok(Measured {
                measured: matching_measures::Measured::new(
                    fingers, units, metal, under, diffusion, contacts, names,
                ),
            })
        }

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

    /// `value`, exactly an int, as `T`.
    fn int_of<T: for<'a, 'py> FromPyObject<'a, 'py>>(
        value: &Bound<'_, PyAny>,
        what: &str,
    ) -> PyResult<T> {
        if !value.is_exact_instance_of::<PyInt>() {
            return Err(not_a(what, "an int", value));
        }
        value.extract::<T>().map_err(Into::into)
    }

    /// `value`, a float, its own or a subclass's, its value as stored,
    /// running no code of its own.
    fn float_of(value: &Bound<'_, PyAny>, what: &str) -> PyResult<f64> {
        match value.cast::<PyFloat>() {
            Ok(float) => Ok(float.value()),
            Err(_) => Err(not_a(what, "a float", value)),
        }
    }

    /// `value`, exactly a bool.
    fn bool_of(value: &Bound<'_, PyAny>, what: &str) -> PyResult<bool> {
        if !value.is_exact_instance_of::<PyBool>() {
            return Err(not_a(what, "a bool", value));
        }
        Ok(value.cast::<PyBool>()?.is_true())
    }

    /// `value`, exactly a tuple of four ints, a rectangle's.
    fn box_of(value: &Bound<'_, PyAny>, what: &str) -> PyResult<geometry::Rect> {
        let items = tuple_of(value, 4, what)?;
        Ok(rect((
            int_of(&items[0], what)?,
            int_of(&items[1], what)?,
            int_of(&items[2], what)?,
            int_of(&items[3], what)?,
        )))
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

    /// A cell's nets as the same wiring reads them (matching_wiring.py's
    /// `Wiring.crossed`), with the classes of network.py's
    /// ElectromigrationError and tech.py's TechError, which it raises as
    /// the Python raised them.
    #[pyclass(unsendable)]
    struct Wiring {
        wiring: matching_measures::wiring::Wiring,
        electromigration: Py<PyType>,
        tech_error: Py<PyType>,
    }

    #[pymethods]
    impl Wiring {
        /// The flat cell, poly meshed, as network.py's `crossed` reads it,
        /// its shapes, (layer, rectangle, net) each, its pins, (net, layer,
        /// rectangle) each, the faces where a capacitor's or a device's
        /// current enters, (key, plate, layer, rectangle) each, and the
        /// PDK's rules that the network reads; on the PDK of `descriptor`,
        /// poly's typical resistance per square `poly`, where each device's
        /// terminals enter its regions (`inlets`, (device, terminal,
        /// region, entry, whether it is the device's body) each), and the
        /// regions of the resistors' heads that their models hold (`held`).
        /// Every argument is read whole, of exact types, so that no Python
        /// code runs as it is read.
        #[new]
        #[allow(clippy::too_many_arguments)]
        fn new(
            shapes: &Bound<'_, PyAny>,
            pins: &Bound<'_, PyAny>,
            faces: &Bound<'_, PyAny>,
            rules: &Bound<'_, PyAny>,
            descriptor: &Bound<'_, PyAny>,
            poly: &Bound<'_, PyAny>,
            inlets: &Bound<'_, PyAny>,
            held: &Bound<'_, PyAny>,
            electromigration: Bound<'_, PyType>,
            tech_error: Bound<'_, PyType>,
        ) -> PyResult<Self> {
            let name = |s: String| -> em_network::Name { s.into() };
            let mut cell = em_network::Cell::default();
            for item in list_of(shapes, "the shapes")? {
                let each = tuple_of(&item, 3, "a shape")?;
                cell.shapes.push(em_network::Shape {
                    layer: name(text_of(&each[0], "a shape's layer")?),
                    rect: box_of(&each[1], "a shape's rectangle")?,
                    net: name(text_of(&each[2], "a shape's net")?),
                });
            }
            for item in list_of(pins, "the pins")? {
                let each = tuple_of(&item, 3, "a pin")?;
                cell.pins.push(em_network::Pin {
                    net: name(text_of(&each[0], "a pin's net")?),
                    layer: name(text_of(&each[1], "a pin's layer")?),
                    rect: box_of(&each[2], "a pin's rectangle")?,
                });
            }
            for item in list_of(faces, "the faces")? {
                let each = tuple_of(&item, 4, "a face")?;
                cell.faces.push(em_network::Face {
                    key: int_of(&each[0], "a face's key")?,
                    plate: int_of(&each[1], "a face's plate")?,
                    layer: name(text_of(&each[2], "a face's layer")?),
                    rect: box_of(&each[3], "a face's rectangle")?,
                });
            }
            let rules = tuple_of(rules, 4, "the rules")?;
            let mut cuts = HashMap::new();
            for item in list_of(&rules[2], "the cut layers")? {
                let each = tuple_of(&item, 5, "a cut layer's rule")?;
                let rule = em_network::CutRule {
                    below: texts_of(&each[1], "a cut layer's layers below")?,
                    above: text_of(&each[2], "a cut layer's layer above")?,
                    space_nm: int_of(&each[3], "a cut layer's space")?,
                    array_space_nm: int_of(&each[4], "a cut layer's space in an array")?,
                };
                cuts.insert(text_of(&each[0], "a cut layer")?, rule);
            }
            let mut min_width_nm = HashMap::new();
            for item in list_of(&rules[3], "the least widths")? {
                let each = tuple_of(&item, 2, "a least width")?;
                min_width_nm.insert(
                    text_of(&each[0], "a least width's layer")?,
                    int_of(&each[1], "a least width")?,
                );
            }
            let rules = em_network::Rules {
                wires: texts_of(&rules[0], "the wire layers")?,
                node_layers: texts_of(&rules[1], "the node layers")?,
                cuts,
                min_width_nm,
            };
            if !descriptor.is_exact_instance_of::<PyBytes>() {
                return Err(not_a("the descriptor", "bytes", descriptor));
            }
            let poly = float_of(poly, "poly's sheet")?;
            let mut read = Vec::new();
            for item in list_of(inlets, "the inlets")? {
                let each = tuple_of(&item, 5, "an inlet")?;
                read.push(matching_measures::wiring::Inlet {
                    device: text_of(&each[0], "an inlet's device")?,
                    terminal: text_of(&each[1], "an inlet's terminal")?,
                    region: int_of(&each[2], "an inlet's region")?,
                    entry: box_of(&each[3], "an inlet's entry")?,
                    body: bool_of(&each[4], "whether an inlet is a body's")?,
                });
            }
            if !held.is_exact_instance_of::<PySet>() {
                return Err(not_a("the held heads", "a set", held));
            }
            let held = (held.cast::<PySet>()?.iter())
                .map(|key| int_of(&key, "a held head"))
                .collect::<PyResult<HashSet<i64>>>()?;
            let descriptor = descriptor.cast::<PyBytes>()?.as_bytes();
            let pdk: pdk_rust_proto::ledare::Pdk = buffa::DecodeOptions::new()
                .with_element_memory_limit(usize::MAX)
                .decode_from_slice(descriptor)
                .map_err(|e| PyValueError::new_err(format!("the descriptor: {e}")))?;
            let tech = tech::Tech::new(pdk).map_err(|f| tech_raised(&tech_error, f))?;
            Ok(Wiring {
                wiring: matching_measures::wiring::Wiring::new(cell, rules, tech, poly, read, held),
                electromigration: electromigration.unbind(),
                tech_error: tech_error.unbind(),
            })
        }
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
        let inner = wiring.as_deref_mut().map(|w| &mut w.wiring);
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
