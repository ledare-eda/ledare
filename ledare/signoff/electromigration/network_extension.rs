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
//! a count past the crate's bounds.

#[pyo3::pymodule]
mod _network {
    use std::cell::UnsafeCell;
    use std::collections::{HashMap, HashSet};
    use std::os::raw::{c_int, c_void};

    use em_network::{Amount, Cell, CutRule, Face, Name, Pin, Raised, Rules, Shape};
    use pyo3::exceptions::{
        PyAssertionError, PyIndexError, PyMemoryError, PyOverflowError, PyValueError,
        PyZeroDivisionError,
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
}
