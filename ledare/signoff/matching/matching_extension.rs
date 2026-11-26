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
        PyAssertionError, PyIndexError, PyKeyError, PyOverflowError, PyValueError,
        PyZeroDivisionError,
    };
    use pyo3::prelude::*;
    use pyo3::types::{PyDict, PyString};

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
}
