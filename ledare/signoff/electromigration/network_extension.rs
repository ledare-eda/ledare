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

    use em_network::{Amount, Cell, CutRule, Face, Name, Pin, Raised, Rules, Shape};
    use pyo3::buffer::{Element, PyBuffer};
    use pyo3::exceptions::{
        PyAssertionError, PyIndexError, PyMemoryError, PyOverflowError, PyRuntimeError,
        PyValueError, PyZeroDivisionError,
    };
    use pyo3::prelude::*;
    use pyo3::types::{PyString, PyType};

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
        drop(names);
        let (wires, node_layers, cuts, widths) = rules;
        let rules = Rules {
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
        };
        let sink = |network| -> PyResult<()> {
            convert.call1((Py::new(py, built(py, network)?)?,))?;
            Ok(())
        };
        em_network::each_network(&cell, &rules, size, aspect, nets.as_ref(), sink).map_err(
            |stopped| match stopped {
                em_network::Stopped::Sink(error) => error,
                em_network::Stopped::Raised(raised) => match raised {
                    Raised::Electromigration(words) => PyErr::from_type(error.clone(), words),
                    Raised::Assertion(words) => PyAssertionError::new_err(words),
                    Raised::Overflow(words) => PyOverflowError::new_err(words),
                    Raised::Value(words) => PyValueError::new_err(words),
                    Raised::Index(words) => PyIndexError::new_err(words),
                    Raised::ZeroDivision(words) => PyZeroDivisionError::new_err(words),
                    Raised::Memory(words) => PyMemoryError::new_err(words),
                },
            },
        )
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
