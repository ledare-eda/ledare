//! `ledare.signoff.electromigration._poly`: the current in a cell's poly,
//! of the crate `em_poly` (poly.rs), which poly.py's `measure_poly_entering`
//! calls (proposals/layout_in_rust.md, step 16g), an extension apart from
//! the electromigration check's, as the crate is. The flat cell crosses
//! once, as network.py's `crossed` reads it, poly meshed: its shapes, its
//! pins, the faces where a capacitor's or a device's current enters, and
//! the PDK's rules that the network reads; then what enters its regions at
//! each DC state, the PDK's descriptor and poly's resistance per square.
//! Every argument is read whole, of exact types, before the crate runs, so
//! that no Python code runs as it is read. A state crosses by its place,
//! and each run and problem crosses back naming it so, for the Python to
//! name it by its own strings. What the crate refused it raises as the
//! Python raised it, with its words.

#[pyo3::pymodule]
mod _poly {
    use std::collections::{HashMap, HashSet};

    use em_network::measuring::{Entering, Refused};
    use em_network::{Cell, CutRule, Face, Name, Pin, Raised, Rules, Shape};
    use pyo3::exceptions::{
        PyAssertionError, PyIndexError, PyKeyError, PyMemoryError, PyOverflowError, PyRuntimeError,
        PyTypeError, PyValueError, PyZeroDivisionError,
    };
    use pyo3::prelude::*;
    use pyo3::types::{PyBool, PyBytes, PyDict, PyFloat, PyInt, PyList, PyString, PyTuple, PyType};

    /// A rectangle as the Python gives it, (x0, y0, x1, y1).
    type Box4 = (i64, i64, i64, i64);

    /// A run, as poly.py's `Run` takes its fields, grouped: its net; its
    /// current per um, its width, its narrowest and its middle; its state's
    /// place; its set of resistances and its exit; its shapes; its holder
    /// and the holder's net; its drop, the drop's state's place (None of
    /// none), set and exit; and the judged figures.
    type RunMade = (
        String,
        (f64, f64, f64, f64, f64),
        usize,
        (String, String),
        Vec<String>,
        (String, String),
        (f64, Option<usize>, String, String),
        (Option<f64>, Option<f64>),
    );

    fn type_name(value: &Bound<'_, PyAny>) -> String {
        (value.get_type().name())
            .map(|name| name.to_string())
            .unwrap_or_else(|_| "?".to_string())
    }

    /// A TypeError: `what` must be `kind`, not `value`'s type.
    fn not_a(what: &str, kind: &str, value: &Bound<'_, PyAny>) -> PyErr {
        PyTypeError::new_err(format!("{what} must be {kind}, not {}", type_name(value)))
    }

    /// `value`'s items, exactly a list's.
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

    /// `value`, a float, its own or a subclass's, as NumPy's float64 is, its
    /// value as stored, or exactly an int or a bool, as Python's `float`
    /// reads them, running no code of theirs: a TypeError of anything else.
    fn float_of(value: &Bound<'_, PyAny>, what: &str) -> PyResult<f64> {
        if let Ok(float) = value.cast::<PyFloat>() {
            return Ok(float.value());
        }
        if integer(value) {
            return value.extract::<f64>();
        }
        Err(not_a(what, "a float or an int", value))
    }

    /// Whether `value` is exactly an int or a bool, which the Python reads
    /// as an int in C, running no code of its own.
    fn integer(value: &Bound<'_, PyAny>) -> bool {
        value.is_exact_instance_of::<PyInt>() || value.is_exact_instance_of::<PyBool>()
    }

    /// `value`, exactly a tuple of four ints, a rectangle's.
    fn box_of(value: &Bound<'_, PyAny>, what: &str) -> PyResult<Box4> {
        let items = tuple_of(value, 4, what)?;
        Ok((
            int_of(&items[0], what)?,
            int_of(&items[1], what)?,
            int_of(&items[2], what)?,
            int_of(&items[3], what)?,
        ))
    }

    fn rect((x0, y0, x1, y1): Box4) -> geometry::Rect {
        geometry::Rect { x0, y0, x1, y1 }
    }

    /// What enters each region, exactly a dict of a value by region: each
    /// region that an int names that a region's key can be, 64 bits, its one
    /// value (`float_of`); a key past 64 bits names no region, and is passed
    /// over, as poly.py read each region's alone; a key of another kind, as
    /// 100.0, which Python's dict reads as 100, is refused.
    fn regions_of(value: &Bound<'_, PyAny>, what: &str) -> PyResult<Vec<(i64, Vec<f64>)>> {
        if !value.is_exact_instance_of::<PyDict>() {
            return Err(not_a(what, "a dict", value));
        }
        let mut found = Vec::new();
        for (key, amperes) in value.cast::<PyDict>()?.iter() {
            if !integer(&key) {
                return Err(not_a("a region's key", "an int", &key));
            }
            let Ok(region) = key.extract::<i64>() else {
                continue;
            };
            found.push((region, vec![float_of(&amperes, what)?]));
        }
        Ok(found)
    }

    /// The names of a cell, each made once and shared.
    #[derive(Default)]
    struct Names(HashSet<Name>);

    impl Names {
        fn of(&mut self, text: String) -> Name {
            if let Some(found) = self.0.get(text.as_str()) {
                return found.clone();
            }
            let made: Name = text.into();
            self.0.insert(made.clone());
            made
        }
    }

    /// poly.py's `measure_poly_entering` (poly.rs): each run of poly of the
    /// flat cell of `shapes`, (layer, rectangle, net) each, `pins`, (net,
    /// layer, rectangle) each, and `faces`, (key, plate, layer, rectangle)
    /// each, by `rules` (the wire layers, the node layers, the cut layers,
    /// each its layers below and above and its spaces, and each wire's
    /// least width), held as `held` says, at each of `states`, DC states,
    /// each what enters each region, the sizes of what makes it up and
    /// what the floor left out, on the PDK of `descriptor`, poly's
    /// resistance per square `sheets`, typical, high and low, its metal and
    /// poly meshed within `size` and `aspect`: each run, and each problem,
    /// (state's place, what is left, net). Raises `error`, network.py's
    /// ElectromigrationError, `tech_error`, tech.py's TechError, the solve's
    /// errors as solving.py raised them, and what the Python's arithmetic
    /// raised; a TypeError of an argument of another kind.
    #[pyfunction]
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn measure(
        shapes: &Bound<'_, PyAny>,
        pins: &Bound<'_, PyAny>,
        faces: &Bound<'_, PyAny>,
        rules: &Bound<'_, PyAny>,
        held: &Bound<'_, PyAny>,
        descriptor: &Bound<'_, PyAny>,
        states: &Bound<'_, PyAny>,
        sheets: &Bound<'_, PyAny>,
        size: &Bound<'_, PyAny>,
        aspect: &Bound<'_, PyAny>,
        error: Bound<'_, PyType>,
        tech_error: Bound<'_, PyType>,
    ) -> PyResult<(Vec<RunMade>, Vec<(usize, f64, String)>)> {
        let mut names = Names::default();
        let mut cell = Cell::default();
        for item in list_of(shapes, "shapes")? {
            let items = tuple_of(&item, 3, "a shape")?;
            cell.shapes.push(Shape {
                layer: names.of(text_of(&items[0], "a shape's layer")?),
                rect: rect(box_of(&items[1], "a shape's rectangle")?),
                net: names.of(text_of(&items[2], "a shape's net")?),
            });
        }
        for item in list_of(pins, "pins")? {
            let items = tuple_of(&item, 3, "a pin")?;
            cell.pins.push(Pin {
                net: names.of(text_of(&items[0], "a pin's net")?),
                layer: names.of(text_of(&items[1], "a pin's layer")?),
                rect: rect(box_of(&items[2], "a pin's rectangle")?),
            });
        }
        for item in list_of(faces, "faces")? {
            let items = tuple_of(&item, 4, "a face")?;
            let plate: usize = int_of(&items[1], "a face's plate")?;
            if plate >= cell.shapes.len() {
                return Err(PyValueError::new_err(format!(
                    "no shape {plate} for a face"
                )));
            }
            cell.faces.push(Face {
                key: int_of(&items[0], "a face's key")?,
                plate,
                layer: names.of(text_of(&items[2], "a face's layer")?),
                rect: rect(box_of(&items[3], "a face's rectangle")?),
            });
        }
        let rules = tuple_of(rules, 4, "the rules")?;
        let texts = |value: &Bound<'_, PyAny>, what: &str| -> PyResult<Vec<String>> {
            list_of(value, what)?
                .iter()
                .map(|v| text_of(v, what))
                .collect()
        };
        let mut cuts = HashMap::new();
        for item in list_of(&rules[2], "the cut rules")? {
            let rule = tuple_of(&item, 5, "a cut rule")?;
            cuts.insert(
                text_of(&rule[0], "a cut layer")?,
                CutRule {
                    below: texts(&rule[1], "a cut's layers below")?,
                    above: text_of(&rule[2], "a cut's layer above")?,
                    space_nm: int_of(&rule[3], "a cut's space")?,
                    array_space_nm: int_of(&rule[4], "a cut array's space")?,
                },
            );
        }
        let mut min_width_nm = HashMap::new();
        for item in list_of(&rules[3], "the least widths")? {
            let width = tuple_of(&item, 2, "a least width")?;
            min_width_nm.insert(
                text_of(&width[0], "a wire layer")?,
                int_of(&width[1], "a least width")?,
            );
        }
        let rules = Rules {
            wires: texts(&rules[0], "the wire layers")?,
            node_layers: texts(&rules[1], "the node layers")?,
            cuts,
            min_width_nm,
        };
        let held = (list_of(held, "held")?.iter())
            .map(|item| {
                let pair = tuple_of(item, 2, "a holder")?;
                Ok((
                    text_of(&pair[0], "a holder's instance")?,
                    text_of(&pair[1], "a holder's net")?,
                ))
            })
            .collect::<PyResult<Vec<_>>>()?;
        if !descriptor.is_exact_instance_of::<PyBytes>() {
            return Err(not_a("the descriptor", "bytes", descriptor));
        }
        let descriptor = descriptor.cast::<PyBytes>()?.as_bytes();
        let states = (list_of(states, "states")?.iter())
            .map(|item| {
                let each = tuple_of(item, 3, "a state")?;
                Ok(Entering {
                    state: String::new(),
                    condition: String::new(),
                    times: None,
                    amperes: regions_of(&each[0], "a current")?,
                    gross: regions_of(&each[1], "a current's size")?
                        .into_iter()
                        .collect(),
                    left_out: regions_of(&each[2], "a current left out")?
                        .into_iter()
                        .collect(),
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let sheets = tuple_of(sheets, 3, "poly's sheets")?;
        let sheets = em_poly::Sheets {
            typical: float_of(&sheets[0], "poly's sheet")?,
            high: float_of(&sheets[1], "poly's sheet")?,
            low: float_of(&sheets[2], "poly's sheet")?,
        };
        let size = float_of(size, "the mesh's size")?;
        let aspect = float_of(aspect, "the mesh's aspect")?;
        let pdk: pdk_rust_proto::ledare::Pdk = buffa::DecodeOptions::new()
            .with_element_memory_limit(usize::MAX)
            .decode_from_slice(descriptor)
            .map_err(|e| PyValueError::new_err(format!("the descriptor: {e}")))?;
        let tech = tech::Tech::new(pdk).map_err(|failure| tech_raised(&tech_error, failure))?;
        // Every input read: no Python code runs from here.
        let (runs, problems) = em_poly::measure_poly_entering(
            &cell, &held, &rules, &tech, &states, sheets, size, aspect,
        )
        .map_err(|refusal| match refusal {
            Refused::Raised(raised) => python_error(&error, raised),
            Refused::Tech(failure) => tech_raised(&tech_error, failure),
            Refused::Solve(failure) => refused(failure),
        })?;
        let made = (runs.into_iter())
            .map(|run| {
                (
                    run.net,
                    (
                        run.ma_per_um,
                        run.width_um,
                        run.narrowest_um,
                        run.x_um,
                        run.y_um,
                    ),
                    run.at,
                    (run.resistances.to_string(), run.exit),
                    run.shapes,
                    (run.instance, run.instance_net),
                    (
                        run.drop_mv,
                        run.drop_at,
                        run.drop_resistances.to_string(),
                        run.drop_exit,
                    ),
                    (run.judged_ma_per_um, run.judged_drop_mv),
                )
            })
            .collect();
        let problems = (problems.into_iter())
            .map(|p| (p.at, p.left, p.net))
            .collect();
        Ok((made, problems))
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

    /// What the crate refused, raised as the Python raised it: `error` is
    /// network.py's ElectromigrationError.
    fn python_error(error: &Bound<'_, PyType>, raised: Raised) -> PyErr {
        match raised {
            Raised::Electromigration(words) => PyErr::from_type(error.clone(), words),
            Raised::Assertion(words) => PyAssertionError::new_err(words),
            Raised::Overflow(words) => PyOverflowError::new_err(words),
            Raised::Value(words) => PyValueError::new_err(words),
            Raised::Index(words) => PyIndexError::new_err(words),
            Raised::ZeroDivision(words) => PyZeroDivisionError::new_err(words),
            Raised::Memory(words) => PyMemoryError::new_err(words),
            Raised::Key(key) => PyKeyError::new_err(key),
        }
    }

    /// The solve's refusal, as solving.py's `factor` raised it (solve.rs).
    fn refused(error: em_network::solve::Error) -> PyErr {
        use em_network::solve::Error;
        match error {
            Error::Shape(_) => PyValueError::new_err(error.to_string()),
            Error::OutOfMemory => PyMemoryError::new_err(error.to_string()),
            Error::Singular => PyRuntimeError::new_err("Factor is exactly singular"),
            Error::Ungrounded(node) => PyRuntimeError::new_err(format!(
                "Factor is exactly singular: the piece of the network that holds node {node} \
                 reaches no node held at 0 V"
            )),
            _ => PyRuntimeError::new_err(error.to_string()),
        }
    }
}
