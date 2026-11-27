//! `ledare.signoff.electromigration._network`: each net's mesh and
//! resistor network, of the crate `em_network`, which network.py's
//! `networks` calls (proposals/layout_in_rust.md, step 16g). A flat cell
//! crosses once, as plain data that network.py reads of it, element by
//! element: each shape's layer, rectangle and net; its pins; the faces
//! where a capacitor's or a device's current enters; and the PDK's rules
//! that the network reads. Each name is made once and shared. Each network
//! crosses back as a `Built` as soon as it is built, to a converter that
//! network.py passes, so that neither side holds every net's twice. Its
//! arrays are `Buffer`s: writable memory of the Rust's own, which NumPy's
//! views read in place and which each view keeps alive. What the build
//! refused it raises as the Python raised it, with its words:
//! network.py's `ElectromigrationError`, an `AssertionError`, or the
//! errors of the Python's arithmetic past 2^53 nm; and a `MemoryError` for
//! a count past the crate's bounds. solving.py's `factor` factors a piece
//! of a network here (`factor`), its edges read in place through the
//! buffer protocol, and solves for its currents (`Solver`).

#[pyo3::pymodule]
mod _network {
    use std::cell::UnsafeCell;
    use std::collections::{HashMap, HashSet};
    use std::os::raw::{c_int, c_void};

    use buffa::Message;
    use em_network::{Amount, Cell, CutRule, Face, Name, Pin, Raised, Rules, Shape};
    use pyo3::buffer::{Element, PyBuffer};
    use pyo3::exceptions::{
        PyAssertionError, PyBaseException, PyIndexError, PyKeyError, PyMemoryError,
        PyOverflowError, PyRuntimeError, PyTypeError, PyValueError, PyZeroDivisionError,
    };
    use pyo3::prelude::*;
    use pyo3::types::{PyBool, PyBytes, PyDict, PyInt, PyList, PyString, PyTuple, PyType};

    /// A rectangle as the Python gives it, (x0, y0, x1, y1).
    type Box4 = (i64, i64, i64, i64);

    fn rect((x0, y0, x1, y1): Box4) -> geometry::Rect {
        geometry::Rect { x0, y0, x1, y1 }
    }

    /// An array's memory, 8 bytes to an element, an int64's or a float64's
    /// bits, which NumPy reads through the buffer protocol: writable, as
    /// the arrays that network.py made were, and owned here, so that a view
    /// keeps it alive however long its `Built` lives.
    #[pyclass(frozen, weakref)]
    struct Buffer {
        data: UnsafeCell<Box<[u64]>>,
    }

    // SAFETY: the memory is written only through the buffer protocol's
    // views, by Python's code under the interpreter's lock, as any
    // writable buffer's is; the Rust reads none of it after it is made.
    unsafe impl Sync for Buffer {}

    impl Buffer {
        fn of(data: Vec<u64>) -> Buffer {
            Buffer {
                data: UnsafeCell::new(data.into_boxed_slice()),
            }
        }
    }

    #[pymethods]
    impl Buffer {
        /// The memory as a writable buffer of bytes, its owner this
        /// object, which the view holds a reference to.
        unsafe fn __getbuffer__(
            slf: Bound<'_, Self>,
            view: *mut pyo3::ffi::Py_buffer,
            flags: c_int,
        ) -> PyResult<()> {
            let data = slf.get().data.get();
            // SAFETY: the pointer is the boxed slice's, alive as long as
            // this object, which PyBuffer_FillInfo makes the view's owner;
            // the box is never moved or resized once made.
            let slice: &mut [u64] = unsafe { &mut *data };
            let (pointer, bytes) = (
                slice.as_mut_ptr().cast::<c_void>(),
                (slice.len() * 8) as isize,
            );
            // SAFETY: `view` is the exporter's view to fill, as the
            // protocol gives it.
            let filled = unsafe {
                pyo3::ffi::PyBuffer_FillInfo(view, slf.as_ptr(), pointer, bytes, 0, flags)
            };
            if filled == -1 {
                return Err(PyErr::fetch(slf.py()));
            }
            Ok(())
        }

        unsafe fn __releasebuffer__(&self, _view: *mut pyo3::ffi::Py_buffer) {}
    }

    fn ints(values: &[i64]) -> impl Iterator<Item = u64> + '_ {
        values.iter().map(|&v| v as u64)
    }

    fn floats(values: &[f64]) -> impl Iterator<Item = u64> + '_ {
        values.iter().map(|v| v.to_bits())
    }

    /// A cut as network.py's `Cut` takes it, but for which cell draws it,
    /// which the Python reads of its shapes' indices: its layer, cuts,
    /// conductor below, implant, middle, and shapes.
    type CutRead = (String, usize, String, String, f64, f64, Vec<usize>);

    /// A cross-section: its layer, axis, place and span.
    type SectionRead = (String, &'static str, f64, f64, f64);

    /// A share of a region's current: a node, and its cuts or area, a
    /// float where the Python's was one.
    type ShareRead = (i64, Option<i128>, Option<f64>);

    /// A net's network, built: its arrays in two buffers, `arrays`, of
    /// `a` and `b`, `edges` each, then `face_layer` and `face_factor`,
    /// `faces` each, which its `Network` keeps; and `crossing`, the rows
    /// and then the columns of its cross-sections' faces, `entries` each,
    /// of which network.py builds the CSR matrix.
    #[pyclass(frozen)]
    struct Built {
        #[pyo3(get)]
        net: String,
        #[pyo3(get)]
        nodes: usize,
        #[pyo3(get)]
        edges: usize,
        #[pyo3(get)]
        faces: usize,
        #[pyo3(get)]
        entries: usize,
        #[pyo3(get)]
        arrays: Py<Buffer>,
        #[pyo3(get)]
        crossing: Py<Buffer>,
        #[pyo3(get)]
        cuts: Vec<CutRead>,
        #[pyo3(get)]
        layers: Vec<String>,
        #[pyo3(get)]
        sections: Vec<SectionRead>,
        #[pyo3(get)]
        shapes: Vec<(String, Vec<usize>)>,
        #[pyo3(get)]
        pins: Vec<[(Vec<i64>, String); 3]>,
        #[pyo3(get)]
        contacts: Vec<(i64, Vec<ShareRead>)>,
    }

    fn built(py: Python<'_>, n: em_network::Network) -> PyResult<Built> {
        let arrays = (ints(&n.a).chain(ints(&n.b)))
            .chain(ints(&n.face_layer))
            .chain(floats(&n.face_factor))
            .collect();
        let crossing = ints(&n.rows).chain(ints(&n.columns)).collect();
        Ok(Built {
            net: n.net,
            nodes: n.nodes,
            edges: n.a.len(),
            faces: n.face_layer.len(),
            entries: n.rows.len(),
            arrays: Py::new(py, Buffer::of(arrays))?,
            crossing: Py::new(py, Buffer::of(crossing))?,
            cuts: (n.cuts.into_iter())
                .map(|c| {
                    let cuts = c.shapes.len();
                    (c.layer, cuts, c.below, c.implant, c.x_nm, c.y_nm, c.shapes)
                })
                .collect(),
            layers: n.layers,
            sections: (n.sections.into_iter())
                .map(|s| (s.layer, s.axis.name(), s.at, s.low, s.high))
                .collect(),
            shapes: n.shapes,
            pins: (n.pins.into_iter())
                .map(|exits| exits.map(|e| (e.nodes, e.name)))
                .collect(),
            contacts: (n.contacts.into_iter())
                .map(|(region, shares)| {
                    let shares = (shares.into_iter())
                        .map(|(node, amount)| match amount {
                            Amount::Int(n) => (node, Some(n), None),
                            Amount::Float(f) => (node, None, Some(f)),
                        })
                        .collect();
                    (region, shares)
                })
                .collect(),
        })
    }

    /// The PDK's rules as network.py gives them: the wire layers, the node
    /// layers, each cut layer's below, above, space and array space, and
    /// each wire layer's least width.
    type RulesRead = (
        Vec<String>,
        Vec<String>,
        Vec<(String, Vec<String>, String, i64, i64)>,
        Vec<(String, i64)>,
    );

    /// Each element of the iterable `of`, given to `f`.
    fn each<'py>(
        of: &Bound<'py, PyAny>,
        mut f: impl FnMut(Bound<'py, PyAny>) -> PyResult<()>,
    ) -> PyResult<()> {
        for item in of.try_iter()? {
            f(item?)?;
        }
        Ok(())
    }

    /// The names of a cell's layers and nets, each made once and shared.
    #[derive(Default)]
    struct Names(HashSet<Name>);

    impl Names {
        fn of(&mut self, name: &Bound<'_, PyString>) -> PyResult<Name> {
            let name = name.to_str()?;
            if let Some(found) = self.0.get(name) {
                return Ok(found.clone());
            }
            let made: Name = name.into();
            self.0.insert(made.clone());
            Ok(made)
        }
    }

    /// Each net's network, sorted by net, of the flat cell whose `shapes`,
    /// (layer, rectangle, net) each, `pins`, (net, layer, rectangle) each,
    /// and `faces`, (key, plate, layer, rectangle) each, are given, read
    /// element by element; by `rules`, within `size` and `aspect`; only
    /// `nets`' where given. Each is given to `convert` as a `Built` as soon
    /// as it is built, so that the crate holds one at a time. Raises
    /// `error`, network.py's ElectromigrationError, an AssertionError, or
    /// what the Python's arithmetic raised, as the Python did, and what
    /// `convert` raises.
    #[pyfunction]
    #[allow(clippy::too_many_arguments)]
    fn networks(
        py: Python<'_>,
        shapes: &Bound<'_, PyAny>,
        pins: &Bound<'_, PyAny>,
        faces: &Bound<'_, PyAny>,
        rules: RulesRead,
        size: f64,
        aspect: f64,
        nets: Option<HashSet<String>>,
        error: Bound<'_, PyType>,
        convert: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        let cell = cell_of(shapes, pins, faces)?;
        let rules = rules_of(rules);
        let sink = |network| -> PyResult<()> {
            convert.call1((Py::new(py, built(py, network)?)?,))?;
            Ok(())
        };
        em_network::each_network(&cell, &rules, size, aspect, nets.as_ref(), sink).map_err(
            |stopped| match stopped {
                em_network::Stopped::Sink(error) => error,
                em_network::Stopped::Raised(raised) => python_error(&error, raised),
            },
        )
    }

    /// The flat cell whose `shapes`, (layer, rectangle, net) each, `pins`,
    /// (net, layer, rectangle) each, and `faces`, (key, plate, layer,
    /// rectangle) each, are given, read element by element, each name made
    /// once and shared.
    fn cell_of(
        shapes: &Bound<'_, PyAny>,
        pins: &Bound<'_, PyAny>,
        faces: &Bound<'_, PyAny>,
    ) -> PyResult<Cell> {
        let mut names = Names::default();
        let mut cell = Cell {
            shapes: Vec::new(),
            pins: Vec::new(),
            faces: Vec::new(),
        };
        type Named<'py> = Bound<'py, PyString>;
        each(shapes, |item| {
            let (layer, r, net): (Named<'_>, Box4, Named<'_>) = item.extract()?;
            cell.shapes.push(Shape {
                layer: names.of(&layer)?,
                rect: rect(r),
                net: names.of(&net)?,
            });
            Ok(())
        })?;
        each(pins, |item| {
            let (net, layer, r): (Named<'_>, Named<'_>, Box4) = item.extract()?;
            cell.pins.push(Pin {
                net: names.of(&net)?,
                layer: names.of(&layer)?,
                rect: rect(r),
            });
            Ok(())
        })?;
        each(faces, |item| {
            let (key, plate, layer, r): (i64, usize, Named<'_>, Box4) = item.extract()?;
            if plate >= cell.shapes.len() {
                return Err(PyValueError::new_err(format!(
                    "no shape {plate} for a face"
                )));
            }
            cell.faces.push(Face {
                key,
                plate,
                layer: names.of(&layer)?,
                rect: rect(r),
            });
            Ok(())
        })?;
        Ok(cell)
    }

    /// The PDK's rules that the network reads, as network.py's `_rules`
    /// gives them.
    fn rules_of((wires, node_layers, cuts, widths): RulesRead) -> Rules {
        Rules {
            wires,
            node_layers,
            cuts: (cuts.into_iter())
                .map(|(name, below, above, space_nm, array_space_nm)| {
                    let rule = CutRule {
                        below,
                        above,
                        space_nm,
                        array_space_nm,
                    };
                    (name, rule)
                })
                .collect::<HashMap<_, _>>(),
            min_width_nm: widths.into_iter().collect(),
        }
    }

    /// What enters a cell's regions at a state or an activity at a
    /// condition, as measure.py gives it: the state, the condition, the
    /// times of an activity's period, none at a DC state, and by region
    /// what enters it, the sizes of what makes it up and what the floor
    /// left out, each a float64 vector.
    type EnteringRead<'py> = (
        String,
        String,
        Option<Bound<'py, PyAny>>,
        Vec<(i64, Bound<'py, PyAny>)>,
        Vec<(i64, Bound<'py, PyAny>)>,
        Vec<(i64, Bound<'py, PyAny>)>,
    );

    /// A state's or an activity's `Entering` (measuring.rs), its vectors
    /// copied whole.
    fn entering_of(
        py: Python<'_>,
        read: EnteringRead<'_>,
    ) -> PyResult<em_network::measuring::Entering> {
        let (state, condition, times, amperes, gross, left_out) = read;
        let values = |given: Vec<(i64, Bound<'_, PyAny>)>| -> PyResult<Vec<(i64, Vec<f64>)>> {
            (given.into_iter())
                .map(|(region, v)| Ok((region, vector::<f64>(&v, "currents")?.to_vec(py)?)))
                .collect()
        };
        let times = match times {
            Some(t) => Some(vector::<f64>(&t, "times")?.to_vec(py)?),
            None => None,
        };
        Ok(em_network::measuring::Entering {
            state,
            condition,
            times,
            amperes: values(amperes)?,
            gross: values(gross)?.into_iter().collect(),
            left_out: values(left_out)?.into_iter().collect(),
        })
    }

    /// measure.py's `measure_entering` (measuring.rs): the current in each
    /// wire and cut of the flat cell given as `networks` takes it, held as
    /// `held` says, at each of `states`, against the limits of the PDK's
    /// `descriptor` at a junction of `temperature_c`, its metal meshed
    /// within `size` and `aspect`: an ElectromigrationReport's bytes, of
    /// its nets alone, and the problems, in their order. Raises `error`,
    /// network.py's ElectromigrationError, `tech_error`, tech.py's
    /// TechError, the solve's errors as solving.py raised them, and what
    /// the Python's arithmetic raised.
    #[pyfunction]
    #[allow(clippy::too_many_arguments)]
    fn measure<'py>(
        py: Python<'py>,
        shapes: &Bound<'_, PyAny>,
        pins: &Bound<'_, PyAny>,
        faces: &Bound<'_, PyAny>,
        rules: RulesRead,
        held: Vec<(String, String)>,
        descriptor: &[u8],
        temperature_c: f64,
        states: Vec<EnteringRead<'_>>,
        size: f64,
        aspect: f64,
        error: Bound<'_, PyType>,
        tech_error: Bound<'_, PyType>,
    ) -> PyResult<(Bound<'py, PyBytes>, Vec<String>)> {
        let cell = cell_of(shapes, pins, faces)?;
        let rules = rules_of(rules);
        let states = (states.into_iter())
            .map(|read| entering_of(py, read))
            .collect::<PyResult<Vec<_>>>()?;
        let pdk = decoded::<pdk_rust_proto::ledare::Pdk>(descriptor, "the descriptor")?;
        let tech = tech::Tech::new(pdk).map_err(|failure| tech_raised(&tech_error, failure))?;
        // Every input read: no Python code runs from here.
        let (nets, problems) = em_network::measuring::measure_entering(
            &cell,
            &held,
            &rules,
            &tech,
            temperature_c,
            &states,
            size,
            aspect,
        )
        .map_err(|stopped| match stopped {
            em_network::measuring::Refused::Raised(raised) => python_error(&error, raised),
            em_network::measuring::Refused::Tech(failure) => tech_raised(&tech_error, failure),
            em_network::measuring::Refused::Solve(failure) => refused(failure),
        })?;
        // The column's temperature, of the rules that the crate held.
        let limits_c = em_network::measuring::limits_c(&tech, temperature_c).map_err(
            |failure| match failure {
                em_network::measuring::Refused::Tech(failure) => tech_raised(&tech_error, failure),
                em_network::measuring::Refused::Raised(raised) => python_error(&error, raised),
                em_network::measuring::Refused::Solve(failure) => refused(failure),
            },
        )?;
        let report = electromigration_report_rust_proto::ledare::ElectromigrationReport {
            nets,
            limits_c,
            ..Default::default()
        };
        Ok((PyBytes::new(py, &report.encode_to_vec()), problems))
    }

    /// What check.rs raised, as the Python raised it: `symmetry_error`,
    /// circuit/symmetry.py's SymmetryError, or Python's own of its class.
    fn check_raised(
        py: Python<'_>,
        symmetry_error: &Bound<'_, PyType>,
        raised: signoff_readings::Raised,
    ) -> PyErr {
        use signoff_readings::Class;
        match raised.class {
            Class::SymmetryError => PyErr::from_type(symmetry_error.clone(), raised.words),
            Class::TechError => match py
                .import("ledare.layout.tech")
                .and_then(|m| m.getattr("TechError"))
                .and_then(|error| error.call1((raised.words,)))
            {
                Ok(error) => PyErr::from_value(error),
                Err(error) => error,
            },
            Class::KeyError => PyKeyError::new_err(raised.words),
            Class::ValueError => PyValueError::new_err(raised.words),
            class => match py
                .import("builtins")
                .and_then(|m| m.getattr(class.name()))
                .and_then(|error| error.call1((raised.words,)))
            {
                Ok(error) => PyErr::from_value(error),
                Err(error) => error,
            },
        }
    }

    /// check.py's `differential_inputs` (check.rs): the differential pairs
    /// at the inputs of the circuit whose `Package` is `package`, each its
    /// input, its image and the pair's MOSFETs on each, with the terminal
    /// that carries its side of the tail. Raises `symmetry_error` where the
    /// schematic's pairs are no symmetry.
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn differential_inputs(
        py: Python<'_>,
        package: &[u8],
        symmetry_error: Bound<'_, PyType>,
    ) -> PyResult<Vec<(String, String, Vec<(String, String)>, Vec<(String, String)>)>> {
        let package = decoded::<circuit_rust_proto::ledare::Package>(package, "the circuit")?;
        let found = signoff_electromigration::differential_inputs(&package)
            .map_err(|raised| check_raised(py, &symmetry_error, raised))?;
        Ok((found.into_iter())
            .map(|p| (p.input, p.image, p.on_input, p.on_image))
            .collect())
    }

    /// check.py's `steering_problem` (check.rs): what is wrong with what
    /// `target`'s spec says of its steered states, as its readings,
    /// `readings`, a `PoolReadings`, give them, given its circuit,
    /// `package`; None where nothing is.
    #[pyfunction]
    fn steering_problem(
        py: Python<'_>,
        readings: &[u8],
        package: &[u8],
        target: &str,
        symmetry_error: Bound<'_, PyType>,
    ) -> PyResult<Option<String>> {
        let readings = decoded::<signoff_readings::PoolReadings>(readings, "the readings")?;
        let package = decoded::<circuit_rust_proto::ledare::Package>(package, "the circuit")?;
        signoff_electromigration::steering_problem(&readings, &package, target)
            .map_err(|raised| check_raised(py, &symmetry_error, raised))
    }

    /// check.py's `steered_splits` (check.rs): how the pair of the circuit
    /// `package` splits its current at each steered DC state of `readings`,
    /// of `currents`, each DC state's at a condition, (state, condition,
    /// devices), each device its name and its terminals' currents, in
    /// order, a period's as none: each split a `SteeredSplit`'s bytes.
    #[pyfunction]
    #[allow(clippy::type_complexity)]
    fn steered_splits<'py>(
        py: Python<'py>,
        readings: &[u8],
        package: &[u8],
        currents: Vec<(String, String, Option<Vec<(String, Vec<(String, f64)>)>>)>,
        symmetry_error: Bound<'_, PyType>,
    ) -> PyResult<Vec<Bound<'py, PyBytes>>> {
        use signoff_electromigration::Measured;
        use signoff_readings::{At, Dict};
        let readings = decoded::<signoff_readings::PoolReadings>(readings, "the readings")?;
        let package = decoded::<circuit_rust_proto::ledare::Package>(package, "the circuit")?;
        let currents: Dict<At, Measured> = (currents.into_iter())
            .map(|(state, condition, devices)| {
                let measured = match devices {
                    Some(devices) => Measured::Held(
                        (devices.into_iter())
                            .map(|(name, terminals)| (name, terminals.into_iter().collect()))
                            .collect(),
                    ),
                    None => Measured::Cycled {
                        times: Vec::new(),
                        currents: Dict::new(),
                    },
                };
                (At { state, condition }, measured)
            })
            .collect();
        let found = signoff_electromigration::steered_splits(&readings, &package, &currents)
            .map_err(|raised| check_raised(py, &symmetry_error, raised))?;
        Ok((found.iter())
            .map(|split| PyBytes::new(py, &split.encode_to_vec()))
            .collect())
    }

    /// The rules' refusal as tech.py's: `error`, its TechError, with the
    /// rules' words, or the Python's arithmetic's (core_extension.rs's
    /// `raised`).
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

    /// An int or a float, as the Python's was.
    fn amount<'py>(py: Python<'py>, amount: &Amount) -> PyResult<Bound<'py, PyAny>> {
        Ok(match amount {
            Amount::Int(n) => n.into_pyobject(py)?.into_any(),
            Amount::Float(f) => f.into_pyobject(py)?.into_any(),
        })
    }

    /// `bytes` decoded as `M`, or a ValueError naming `what`.
    fn decoded<M: buffa::Message>(bytes: &[u8], what: &str) -> PyResult<M> {
        buffa::DecodeOptions::new()
            .with_element_memory_limit(usize::MAX)
            .decode_from_slice(bytes)
            .map_err(|e| PyValueError::new_err(format!("{what}: {e}")))
    }

    /// One of the inlets: device, terminal, region, part and parts.
    type InletRead<'py> = (String, String, i64, Bound<'py, PyAny>, Bound<'py, PyAny>);

    /// A face: its key, its plate, its layer and its rectangle.
    type FaceRead = (i64, usize, String, Box4);

    /// The name of `value`'s type, for a TypeError.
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

    /// `value`, exactly a bool.
    fn bool_of(value: &Bound<'_, PyAny>, what: &str) -> PyResult<bool> {
        if !value.is_exact_instance_of::<PyBool>() {
            return Err(not_a(what, "a bool", value));
        }
        value.is_truthy()
    }

    /// `value`, exactly bytes, its bytes.
    fn bytes_of<'a>(value: &'a Bound<'_, PyAny>, what: &str) -> PyResult<&'a [u8]> {
        if !value.is_exact_instance_of::<PyBytes>() {
            return Err(not_a(what, "bytes", value));
        }
        Ok(value.cast::<PyBytes>()?.as_bytes())
    }

    /// `value`, exactly a tuple of four ints, a rectangle's (x0, y0, x1,
    /// y1).
    fn box_of(value: &Bound<'_, PyAny>, what: &str) -> PyResult<Box4> {
        let items = tuple_of(value, 4, what)?;
        Ok((
            int_of(&items[0], what)?,
            int_of(&items[1], what)?,
            int_of(&items[2], what)?,
            int_of(&items[3], what)?,
        ))
    }

    /// The first shape whose layer or net isn't text, and what reading it
    /// raised.
    type Unread = (usize, PyErr);

    /// The flat cell's shapes, `given` exactly a list of exactly tuples of
    /// a str, a rectangle (`box_of`) and a str, each name made once and
    /// shared. A name that isn't text, as a lone surrogate, is read as its
    /// replacement, and the first such shape's error is kept, to raise
    /// where the Python first read the names as text (`Read::unread`).
    fn shapes_of(given: &Bound<'_, PyAny>) -> PyResult<(Vec<Shape>, Option<Unread>)> {
        let mut found = Vec::new();
        let mut unread: Option<Unread> = None;
        let mut names: HashMap<String, Name> = HashMap::new();
        let mut name = |text: &Bound<'_, PyAny>, k: usize, unread: &mut Option<Unread>| {
            if !text.is_exact_instance_of::<PyString>() {
                return Err(not_a("a shape's layer and net", "a str", text));
            }
            let text = text.cast::<PyString>()?;
            let read = match text.to_str() {
                Ok(read) => read.to_string(),
                Err(error) => {
                    if unread.is_none() {
                        *unread = Some((k, error));
                    }
                    text.to_string_lossy().into_owned()
                }
            };
            Ok::<Name, PyErr>(
                names
                    .entry(read)
                    .or_insert_with_key(|k| k.as_str().into())
                    .clone(),
            )
        };
        for item in list_of(given, "shapes")? {
            let k = found.len();
            let fields = tuple_of(&item, 3, "a shape")?;
            let layer = name(&fields[0], k, &mut unread)?;
            let rect_read = box_of(&fields[1], "a shape's rectangle")?;
            let net = name(&fields[2], k, &mut unread)?;
            found.push(Shape {
                layer,
                rect: rect(rect_read),
                net,
            });
        }
        Ok((found, unread))
    }

    /// entering.py's `inlets_of` of what it read, with `poly` and
    /// `held_heads` as there (entering.rs), each argument of exactly its
    /// type, read before anything else: `shapes`, the flat cell's (layer,
    /// rectangle, net) each, and their `paths`; `walk`, the cells placed,
    /// (path, cell's name) each; `package`, the circuit's bytes; `ends`, a
    /// dict of each placed device's terminals' nets as the top names them,
    /// by (path, net); `fingers`, (path, device, channel, source's and
    /// drain's diffusions, dummy) each, or `refused`, what finding them
    /// raised; `rules`, `Tech.rules`' bytes; `holds`, each resistor class's
    /// name and whether its model holds its heads; `junctions`, each diode
    /// class's cell and junction. Gives each inlet, each device's kind by
    /// its flat name, each passive's words, the passives drawn, the poly's
    /// faces, each inlet's entry and the faces of heads held. Raises as the
    /// Python did, at its point: `error`, ElectromigrationError; a KeyError
    /// or an OverflowError; what finding the fingers raised; and what
    /// reading the first name that isn't text raised.
    #[pyfunction]
    #[allow(clippy::type_complexity, clippy::too_many_arguments)]
    fn inlets<'py>(
        py: Python<'py>,
        shapes: &Bound<'py, PyAny>,
        paths: &Bound<'py, PyAny>,
        walk: &Bound<'py, PyAny>,
        package: &Bound<'py, PyAny>,
        ends: &Bound<'py, PyAny>,
        fingers: &Bound<'py, PyAny>,
        refused: &Bound<'py, PyAny>,
        rules: &Bound<'py, PyAny>,
        holds: &Bound<'py, PyAny>,
        junctions: &Bound<'py, PyAny>,
        poly: bool,
        held_heads: bool,
        error: Bound<'py, PyType>,
    ) -> PyResult<(
        Vec<InletRead<'py>>,
        Vec<(String, Option<&'static str>)>,
        Vec<(String, String)>,
        Vec<String>,
        Vec<FaceRead>,
        Vec<Box4>,
        Vec<i64>,
    )> {
        let (shapes, unread) = shapes_of(shapes)?;
        let paths = (list_of(paths, "paths")?.iter())
            .map(|path| text_of(path, "a path"))
            .collect::<PyResult<Vec<String>>>()?;
        if paths.len() != shapes.len() {
            return Err(PyValueError::new_err(format!(
                "{} paths for {} shapes",
                paths.len(),
                shapes.len()
            )));
        }
        let walk = (list_of(walk, "walk")?.iter())
            .map(|item| {
                let pair = tuple_of(item, 2, "a cell placed")?;
                Ok((
                    text_of(&pair[0], "a path")?,
                    text_of(&pair[1], "a cell's name")?,
                ))
            })
            .collect::<PyResult<Vec<(String, String)>>>()?;
        let package: circuit_rust_proto::ledare::Package =
            decoded(bytes_of(package, "package")?, "the circuit")?;
        if !ends.is_exact_instance_of::<PyDict>() {
            return Err(not_a("ends", "a dict", ends));
        }
        let mut terminals: HashMap<(String, String), String> = HashMap::new();
        for (key, net) in ends.cast::<PyDict>()?.iter() {
            let pair = tuple_of(&key, 2, "a terminal's key")?;
            terminals.insert(
                (text_of(&pair[0], "a path")?, text_of(&pair[1], "a net")?),
                text_of(&net, "a net")?,
            );
        }
        let mut found_fingers = Vec::new();
        for item in list_of(fingers, "fingers")? {
            let fields = tuple_of(&item, 6, "a finger")?;
            // A diffusion of no shape is the Python's KeyError where it
            // looked its region up (entering.rs).
            found_fingers.push(em_network::entering::Finger {
                path: text_of(&fields[0], "a finger's path")?,
                device: text_of(&fields[1], "a finger's device")?,
                channel: rect(box_of(&fields[2], "a finger's channel")?),
                source_diffusion: int_of(&fields[3], "a finger's source")?,
                drain_diffusion: int_of(&fields[4], "a finger's drain")?,
                dummy: bool_of(&fields[5], "whether a finger is a dummy")?,
            });
        }
        if !refused.is_none() && !refused.is_instance_of::<PyBaseException>() {
            return Err(not_a("refused", "an exception or None", refused));
        }
        let rules: pdk_rust_proto::ledare::LayoutRules =
            decoded(bytes_of(rules, "rules")?, "the rules")?;
        let holds = (list_of(holds, "holds")?.iter())
            .map(|item| {
                let pair = tuple_of(item, 2, "a resistor class")?;
                Ok((
                    text_of(&pair[0], "a class's name")?,
                    bool_of(&pair[1], "whether it holds")?,
                ))
            })
            .collect::<PyResult<Vec<(String, bool)>>>()?;
        let junctions = (list_of(junctions, "junctions")?.iter())
            .map(|item| {
                let pair = tuple_of(item, 2, "a diode class")?;
                Ok((
                    text_of(&pair[0], "a class's cell")?,
                    int_of(&pair[1], "a junction")?,
                ))
            })
            .collect::<PyResult<Vec<(String, i32)>>>()?;
        let read = em_network::entering::Read {
            shapes: &shapes,
            paths: &paths,
            unread: unread.as_ref().map(|(k, _)| *k),
            walk: &walk,
            package: &package,
            ends: &terminals,
            fingers: if refused.is_none() {
                Some(&found_fingers)
            } else {
                None
            },
            rules: &rules,
            holds: &holds,
            junctions: &junctions,
        };
        let found = em_network::entering::inlets_of(&read, poly, held_heads).map_err(|failed| {
            use em_network::entering::Refused;
            match failed {
                Refused::Raised(raised) => python_error(&error, raised),
                Refused::Fingers => PyErr::from_value(refused.clone()),
                Refused::Unread => match &unread {
                    Some((_, raised)) => raised.clone_ref(py),
                    None => PyValueError::new_err("no name's error"),
                },
            }
        })?;
        let boxed = |r: &geometry::Rect| (r.x0, r.y0, r.x1, r.y1);
        let inlets = (found.inlets.iter())
            .map(|i| {
                Ok((
                    i.device.clone(),
                    i.terminal.clone(),
                    i.region,
                    amount(py, &i.part)?,
                    amount(py, &i.parts)?,
                ))
            })
            .collect::<PyResult<Vec<_>>>()?;
        Ok((
            inlets,
            found.kinds,
            found.passives,
            found.drawn,
            (found.faces.iter())
                .map(|f| (f.key, f.plate, f.layer.clone(), boxed(&f.rect)))
                .collect(),
            found.entries.iter().map(boxed).collect(),
            found.held,
        ))
    }

    /// A float64 matrix, `array` exactly two-dimensional and contiguous,
    /// copied (`PyBuffer::to_vec`): its elements, row after row, its rows
    /// and its columns. The binding holds the interpreter's lock and runs
    /// no Python code while the crate reads its copies and writes its own,
    /// so nothing else reads or writes NumPy's memory meanwhile.
    fn matrix_of(
        py: Python<'_>,
        array: &Bound<'_, PyAny>,
        what: &str,
    ) -> PyResult<(Vec<f64>, usize, usize)> {
        let buffer = buffer_of::<f64>(array, what)?;
        if buffer.dimensions() != 2 || !buffer.is_c_contiguous() {
            return Err(PyValueError::new_err(format!(
                "{what} of shape {:?}, not a contiguous matrix",
                buffer.shape()
            )));
        }
        let (rows, columns) = (buffer.shape()[0], buffer.shape()[1]);
        Ok((buffer.to_vec(py)?, rows, columns))
    }

    /// figures.py's `over_periods` (figures.rs): the `FIGURES` of the
    /// current through each cross-section or cut, `response` a float64
    /// matrix of a row each and a column for each region, over each of
    /// `periods`, exactly a list of exactly tuples of what enters each
    /// region, a float64 matrix of a row each, and the times, a float64
    /// vector, as many as its columns: a buffer each, of four figures a
    /// row. Raises a ValueError for arrays of other shapes or kinds, and an
    /// IndexError for a period of no time, as NumPy did.
    #[pyfunction]
    fn over_periods(
        py: Python<'_>,
        response: &Bound<'_, PyAny>,
        periods: &Bound<'_, PyAny>,
    ) -> PyResult<Vec<Py<Buffer>>> {
        let (response, rows, regions) = matrix_of(py, response, "response")?;
        let mut read = Vec::new();
        for item in list_of(periods, "periods")? {
            let pair = tuple_of(&item, 2, "a period")?;
            let (w, w_rows, w_columns) = matrix_of(py, &pair[0], "a period's currents")?;
            let times = vector::<f64>(&pair[1], "a period's times")?.to_vec(py)?;
            if times.is_empty() {
                return Err(PyIndexError::new_err(
                    "index -1 is out of bounds for axis 0 with size 0",
                ));
            }
            if w_rows != regions || w_columns != times.len() {
                return Err(PyValueError::new_err(format!(
                    "a period's currents of shape ({w_rows}, {w_columns}) for {regions} regions \
                     and {} times",
                    times.len()
                )));
            }
            read.push((w, w_rows, w_columns, times));
        }
        let periods: Vec<em_network::figures::Period<'_>> = (read.iter())
            .map(|(w, rows, columns, times)| em_network::figures::Period {
                w: em_network::worst::Matrix {
                    values: w,
                    rows: *rows,
                    columns: *columns,
                },
                times,
            })
            .collect();
        let response = em_network::worst::Matrix {
            values: &response,
            rows,
            columns: regions,
        };
        (em_network::figures::over_periods(response, &periods).into_iter())
            .map(|figures| Py::new(py, Buffer::of(floats(&figures).collect())))
            .collect()
    }

    /// figures.py's `period_carried` (figures.rs): what a net carries over
    /// a period, of what enters its regions, `w`, a float64 matrix of a row
    /// each, at each of `times`, a float64 vector: its average and its
    /// most.
    #[pyfunction]
    fn period_carried(
        py: Python<'_>,
        times: &Bound<'_, PyAny>,
        w: &Bound<'_, PyAny>,
    ) -> PyResult<(f64, f64)> {
        let times = vector::<f64>(times, "times")?.to_vec(py)?;
        let (w, rows, columns) = matrix_of(py, w, "w")?;
        if rows == 0 {
            return Ok((0.0, 0.0));
        }
        if times.is_empty() || columns != times.len() {
            return Err(PyValueError::new_err(format!(
                "currents of {columns} times at {} times",
                times.len()
            )));
        }
        Ok(em_network::figures::period_carried(
            &times,
            em_network::worst::Matrix {
                values: &w,
                rows,
                columns,
            },
        ))
    }

    /// worst.py's `Names` (worst.rs): for each row, a cross-section or a
    /// cut, the figures that may name it, chosen once every figure is in.
    #[pyclass(name = "Names")]
    struct PyNames {
        names: em_network::worst::Names,
    }

    #[pymethods]
    impl PyNames {
        /// Names of `rows` rows. Raises a MemoryError, in NumPy's words,
        /// where they don't fit, before anything is made.
        #[new]
        fn new(rows: usize) -> PyResult<Self> {
            Ok(PyNames {
                names: em_network::worst::Names::new(rows).map_err(raised_plainly)?,
            })
        }

        /// The figures of `rows`, an int64 vector of rows each given once,
        /// of `current`, `value` and `limit`, float64 matrices of a row
        /// each and a column for each of the worst's from `first` on, 0 or
        /// more. Raises an IndexError for a row that the names don't have,
        /// and a ValueError for arguments of another kind or shape, rows
        /// given twice or a negative row or `first`.
        fn add(
            &mut self,
            py: Python<'_>,
            rows: &Bound<'_, PyAny>,
            current: &Bound<'_, PyAny>,
            value: &Bound<'_, PyAny>,
            limit: &Bound<'_, PyAny>,
            first: i64,
        ) -> PyResult<()> {
            if first < 0 {
                return Err(PyValueError::new_err(format!(
                    "a first column of {first}, not 0 or more"
                )));
            }
            let rows = vector::<i64>(rows, "rows")?;
            let rows = (rows.to_vec(py)?.into_iter())
                .map(|row| {
                    usize::try_from(row)
                        .map_err(|_| PyValueError::new_err(format!("row {row}, not 0 or more")))
                })
                .collect::<PyResult<Vec<usize>>>()?;
            let (current, current_rows, columns) = matrix_of(py, current, "current")?;
            let (value, value_rows, value_columns) = matrix_of(py, value, "value")?;
            let (limit, limit_rows, limit_columns) = matrix_of(py, limit, "limit")?;
            let matrix = |values, rows, columns| em_network::worst::Matrix {
                values,
                rows,
                columns,
            };
            self.names
                .add(
                    &rows,
                    matrix(&current, current_rows, columns),
                    matrix(&value, value_rows, value_columns),
                    matrix(&limit, limit_rows, limit_columns),
                    first,
                )
                .map_err(raised_plainly)
        }

        /// The figure that names `row`, of its judged verdict, `over`, as
        /// (key, value, limit, by), or None (`Names::named`). Raises an
        /// IndexError for a row it doesn't have, NumPy's negative rows
        /// counted from the end.
        fn named(&self, row: i64, zero: f64, over: bool) -> PyResult<Option<(f64, f64, f64, i64)>> {
            let rows = self.names.len() as i64;
            let at = if row < 0 { row + rows } else { row };
            if !(0..rows).contains(&at) {
                return Err(PyIndexError::new_err(format!(
                    "index {row} is out of bounds for axis 0 with size {rows}"
                )));
            }
            Ok(self
                .names
                .named(at as usize, zero, over)
                .map(|n| (n.key, n.value, n.limit, n.by)))
        }

        /// The floor of nought: the noise of the largest figure of the rows.
        fn zero(&self) -> f64 {
            self.names.zero()
        }
    }

    /// What the crate refused, of the errors that NumPy and the Python's
    /// arithmetic raised.
    fn raised_plainly(raised: Raised) -> PyErr {
        match raised {
            Raised::Index(words) => PyIndexError::new_err(words),
            Raised::Value(words) => PyValueError::new_err(words),
            Raised::ZeroDivision(words) => PyZeroDivisionError::new_err(words),
            Raised::Memory(words) => PyMemoryError::new_err(words),
            other => PyValueError::new_err(format!("{other:?}")),
        }
    }

    /// worst.py's `record` of one kind of row (worst.rs): `values`, a
    /// float64 matrix of a row each, against `limits`, whose columns repeat
    /// across them, kept in `key`, `value` and `limit`, float64 vectors,
    /// and `by`, an int64 vector, a row each, in place, and given to
    /// `names`. The kept vectors are writable and contiguous, and share no
    /// memory with each other or with the figures, as worst.py holds them;
    /// they are copied, the copies written, and written back once all is
    /// found, so that nothing is written where the crate refuses. Raises a
    /// ValueError, an IndexError or a ZeroDivisionError as the Python did,
    /// and a ValueError for arguments of another kind or shape.
    #[pyfunction]
    #[allow(clippy::too_many_arguments)]
    fn record(
        py: Python<'_>,
        key: &Bound<'_, PyAny>,
        value: &Bound<'_, PyAny>,
        limit: &Bound<'_, PyAny>,
        by: &Bound<'_, PyAny>,
        names: &mut PyNames,
        values: &Bound<'_, PyAny>,
        limits: &Bound<'_, PyAny>,
        first: i64,
    ) -> PyResult<()> {
        if first < 0 {
            return Err(PyValueError::new_err(format!(
                "a first column of {first}, not 0 or more"
            )));
        }
        let buffers = (
            vector::<f64>(key, "key")?,
            vector::<f64>(value, "value")?,
            vector::<f64>(limit, "limit")?,
            vector::<i64>(by, "by")?,
        );
        if [&buffers.0, &buffers.1, &buffers.2]
            .iter()
            .any(|b| b.readonly())
            || buffers.3.readonly()
        {
            return Err(PyValueError::new_err("the kept figures must be writable"));
        }
        let mut kept = (
            buffers.0.to_vec(py)?,
            buffers.1.to_vec(py)?,
            buffers.2.to_vec(py)?,
            buffers.3.to_vec(py)?,
        );
        let (values, rows, columns) = matrix_of(py, values, "values")?;
        let (limits, limit_rows, limit_columns) = matrix_of(py, limits, "limits")?;
        em_network::worst::record(
            em_network::worst::Kept {
                key: &mut kept.0,
                value: &mut kept.1,
                limit: &mut kept.2,
                by: &mut kept.3,
            },
            &mut names.names,
            em_network::worst::Matrix {
                values: &values,
                rows,
                columns,
            },
            em_network::worst::Matrix {
                values: &limits,
                rows: limit_rows,
                columns: limit_columns,
            },
            first,
        )
        .map_err(raised_plainly)?;
        buffers.0.copy_from_slice(py, &kept.0)?;
        buffers.1.copy_from_slice(py, &kept.1)?;
        buffers.2.copy_from_slice(py, &kept.2)?;
        buffers.3.copy_from_slice(py, &kept.3)?;
        Ok(())
    }

    /// A piece of a network with an exit's nodes at 0 V, its unknowns'
    /// conductance matrix factored (solve.rs).
    #[pyclass(frozen)]
    struct Solver {
        factored: em_network::solve::Factored,
    }

    /// The solve's refusal as the Python's: a ValueError for arrays that
    /// aren't a network's, a MemoryError for one too large to hold, and a
    /// RuntimeError for a matrix that won't factor, in SciPy's words where
    /// a piece reaches no node at 0 V, naming a node of it.
    fn refused(error: em_network::solve::Error) -> PyErr {
        match em_network::solve::python(&error) {
            ("ValueError", words) => PyValueError::new_err(words),
            ("MemoryError", words) => PyMemoryError::new_err(words),
            (_, words) => PyRuntimeError::new_err(words),
        }
    }

    /// `array`'s buffer of `T`, native-endian: a ValueError, naming it
    /// `what`, for one of another type or of another byte order.
    fn buffer_of<T: Element>(array: &Bound<'_, PyAny>, what: &str) -> PyResult<PyBuffer<T>> {
        let buffer = PyBuffer::<T>::get(array)
            .map_err(|error| PyValueError::new_err(format!("{what}: {error}")))?;
        if matches!(buffer.format().to_bytes().first(), Some(b'>' | b'!')) {
            return Err(PyValueError::new_err(format!(
                "{what} of the format {:?}, big-endian, not native",
                buffer.format()
            )));
        }
        Ok(buffer)
    }

    #[pymethods]
    impl Solver {
        /// The number of unknowns, the matrix's rows.
        #[getter]
        fn size(&self) -> usize {
            self.factored.n()
        }

        /// Solves for each column of `right`, a writable float64 array of
        /// `size` rows, what enters each unknown node, in place: the
        /// unknowns' potentials. Raises a ValueError for an array of
        /// another shape, and a RuntimeError for a column that isn't finite
        /// or a solution that overflows.
        fn solve(&self, py: Python<'_>, right: &Bound<'_, PyAny>) -> PyResult<()> {
            let buffer = buffer_of::<f64>(right, "the right-hand sides")?;
            let shape = buffer.shape().to_vec();
            if shape.len() != 2 || shape[0] != self.factored.n() {
                return Err(PyValueError::new_err(format!(
                    "right-hand sides of shape {shape:?} for {} unknowns",
                    self.factored.n()
                )));
            }
            let mut values = buffer.to_fortran_vec(py)?;
            self.factored
                .solve(&mut values, shape[1])
                .map_err(refused)?;
            buffer.copy_from_fortran_slice(py, &values)?;
            Ok(())
        }
    }

    /// `array`'s buffer, 1-D and C-contiguous, of `T`: a ValueError, naming
    /// it `what`, for any other.
    fn vector<T: Element>(array: &Bound<'_, PyAny>, what: &str) -> PyResult<PyBuffer<T>> {
        let buffer = buffer_of::<T>(array, what)?;
        if buffer.dimensions() != 1 || !buffer.is_c_contiguous() {
            return Err(PyValueError::new_err(format!(
                "{what} of shape {:?}, not a contiguous vector",
                buffer.shape()
            )));
        }
        Ok(buffer)
    }

    /// The elements of `buffer`, read in place, while it and the
    /// interpreter's lock are held and no Python code runs, so that nothing
    /// writes them meanwhile.
    fn elements<'a, T: Element>(py: Python<'a>, buffer: &'a PyBuffer<T>) -> &'a [T] {
        let cells = buffer.as_slice(py).expect("a contiguous vector");
        // SAFETY: a `ReadOnlyCell<T>` is a transparent `T`; only Python's
        // code, which the caller doesn't run while it reads, could write
        // them.
        unsafe { std::slice::from_raw_parts(cells.as_ptr().cast::<T>(), cells.len()) }
    }

    /// The piece of a network of `nodes` nodes, whose edges run from `a` to
    /// `b`, int64 vectors, that `component` names, with the nodes of
    /// `grounded` at 0 V, at `conductances`, a float64 vector of an edge's
    /// each (solve.rs's `factor`). The vectors are read in place, through
    /// the buffer protocol: a network's `a` and `b` are views of the
    /// crate's memory, read without a copy. None where no node is unknown.
    /// Raises a ValueError for a vector of another kind, a node outside the
    /// network or vectors of other lengths, and a RuntimeError for a matrix
    /// that won't factor: a piece that reaches no node at 0 V, or whose LU
    /// meets a pivot of exactly zero, in SciPy's words.
    #[pyfunction]
    fn factor(
        py: Python<'_>,
        a: &Bound<'_, PyAny>,
        b: &Bound<'_, PyAny>,
        nodes: usize,
        component: Vec<usize>,
        grounded: Vec<usize>,
        conductances: &Bound<'_, PyAny>,
    ) -> PyResult<Option<Solver>> {
        let (a, b) = (vector::<i64>(a, "a")?, vector::<i64>(b, "b")?);
        let conductances = vector::<f64>(conductances, "conductances")?;
        // Every input read: no Python code runs from here.
        em_network::solve::factor(
            nodes,
            elements(py, &a),
            elements(py, &b),
            &component,
            &grounded,
            elements(py, &conductances),
        )
        .map(|found| found.map(|factored| Solver { factored }))
        .map_err(refused)
    }
}
