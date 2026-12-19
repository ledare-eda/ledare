// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.layout.model._cell_tree_testing`: the crate `cell_tree` reached
//! from Python, for cell_tree_test, which holds it to `Library.FromString`,
//! cell.py's `from_library`, `Cell.walk`, `Cell.flat`, `Cell.external` and
//! `Nets`, a caller's composition of the walk's transforms, and names.py's
//! `flat_name`. It gives the tree as plain values; no library but the test's
//! links it, and `_core` doesn't. For the tests alone.

#[pyo3::pymodule]
mod _cell_tree_testing {
    use buffa::Message;
    use cell_tree::{Nets, Refusal, Tree, rect};
    use circuit_rust_proto::ledare::Package;
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyList, PyTuple};

    /// The tree of `library`, the bytes of a `Library`, as plain values:
    /// `("refused", kind, words)` where it isn't made, as the Python's
    /// error's type's name and words; else `("made", cells, walk, flat)`:
    ///
    /// - each cell made, the top first, then in the order that the making
    ///   began them: its name, its instances (their names, the places of
    ///   their cells among the cells made, and their transforms, `(x, y,
    ///   rotation, mirror)`), its shapes and its pins (each of their fields,
    ///   a rectangle as its edges), where it was drawn elsewhere its GDS and
    ///   the cell in it, else None, and its geometry as buffa writes it of
    ///   the message that it read, records and all;
    /// - its walk at `path` from the cell made at `at`, the top's 0, each
    ///   cell's path and place among the cells;
    /// - its shapes, from that cell, where they are in it, each with its path, its
    ///   cell's place and the fields of its shape, its rectangle where it
    ///   is; where a shape passes 64 bits, `("overflow", words)` last.
    #[pyfunction]
    #[pyo3(signature = (library, path, at = 0))]
    fn read<'py>(
        py: Python<'py>,
        library: &[u8],
        path: &str,
        at: usize,
    ) -> PyResult<Bound<'py, PyTuple>> {
        let tree = match Tree::read(library.to_vec()) {
            Ok(tree) => tree,
            Err(refusal) => return refused(py, &refusal),
        };
        let root = made(&tree, at)?;
        let cells = PyList::empty(py);
        for (at, made) in tree.cells().iter().enumerate() {
            let instances = PyList::empty(py);
            for instance in &made.instances {
                let t = instance.transform;
                instances.append((
                    instance.name.as_str(),
                    instance.cell,
                    (t.x, t.y, t.rotation, t.mirror),
                ))?;
            }
            let geometry = tree.geometry(at);
            let shapes = PyList::empty(py);
            for shape in &geometry.shapes {
                let rect = rect(shape.rect.as_option());
                shapes.append((
                    shape.layer.as_str(),
                    (rect.x0, rect.y0, rect.x1, rect.y1),
                    shape.net.as_str(),
                    shape.source.to_i32(),
                    shape.relaxed_strip,
                    shape.scope.as_str(),
                ))?;
            }
            let message = tree.message(at);
            let pins = match &message.body {
                Some(cell_rust_proto::ledare::cell::Body::ExternalGds(external)) => {
                    external.pins.as_slice()
                }
                _ => geometry.pins.as_slice(),
            };
            let external = tree
                .external(at)
                .map(|(gds, cell)| (PyBytes::new(py, gds), cell));
            let pinned = PyList::empty(py);
            for pin in pins {
                let rect = rect(pin.rect.as_option());
                pinned.append((
                    pin.net.as_str(),
                    pin.layer.as_str(),
                    (rect.x0, rect.y0, rect.x1, rect.y1),
                    pin.scope.as_str(),
                ))?;
            }
            cells.append((
                tree.name(at),
                instances,
                shapes,
                pinned,
                external,
                PyBytes::new(py, &geometry.encode_to_vec()),
            ))?;
        }
        let walk = PyList::empty(py);
        for (path, at) in tree.walk(root, path) {
            walk.append((&*path, at))?;
        }
        let flat = PyList::empty(py);
        for item in tree.flat(root) {
            match item {
                Ok(found) => {
                    let shape = found.message(&tree);
                    let r = found.rect;
                    flat.append((
                        &*found.path,
                        found.cell,
                        shape.layer.as_str(),
                        (r.x0, r.y0, r.x1, r.y1),
                        shape.net.as_str(),
                        shape.source.to_i32(),
                        shape.relaxed_strip,
                        shape.scope.as_str(),
                    ))?;
                }
                Err(overflow) => flat.append(("overflow", overflow.to_string()))?,
            }
        }
        PyTuple::new(
            py,
            [
                "made".into_pyobject(py)?.into_any(),
                cells.into_any(),
                walk.into_any(),
                flat.into_any(),
            ],
        )
    }

    /// `at`, a place among `tree`'s cells made; a ValueError past them.
    fn made(tree: &Tree, at: usize) -> PyResult<usize> {
        if at < tree.cells().len() {
            Ok(at)
        } else {
            Err(PyValueError::new_err(format!("no cell made at {at}")))
        }
    }

    fn refused<'py>(py: Python<'py>, refusal: &Refusal) -> PyResult<Bound<'py, PyTuple>> {
        PyTuple::new(py, ["refused", refusal.kind(), &refusal.to_string()])
    }

    /// The names that `Nets` of the cell made at `at` gives the nets
    /// `asked`, each a path and a net, of the tree of `library` and the
    /// circuit `package`, a `Package`'s bytes; or `("refused", kind,
    /// words)` of the library.
    #[pyfunction]
    #[pyo3(signature = (library, package, asked, at = 0))]
    fn nets<'py>(
        py: Python<'py>,
        library: &[u8],
        package: &[u8],
        asked: Vec<(String, String)>,
        at: usize,
    ) -> PyResult<Bound<'py, PyAny>> {
        let tree = match Tree::read(library.to_vec()) {
            Ok(tree) => tree,
            Err(refusal) => return Ok(refused(py, &refusal)?.into_any()),
        };
        let package = Package::decode_from_slice(package)
            .map_err(|error| PyValueError::new_err(format!("the package: {error}")))?;
        let nets = Nets::new(&tree, made(&tree, at)?, &package);
        let named: Vec<String> = asked
            .iter()
            .map(|(path, net)| nets.net(path, net))
            .collect();
        Ok(PyList::new(py, named)?.into_any())
    }

    /// The tree of `library`'s cells with where each stands in the top
    /// (`Tree::placed`), each its path, its place among the cells made and
    /// its transform, `(x, y, rotation, mirror)`, and where a composition
    /// passes 64 bits, `("overflow", words)` last; or `("refused", kind,
    /// words)` of the library.
    #[pyfunction]
    #[pyo3(signature = (library, path, at = 0))]
    fn placed<'py>(
        py: Python<'py>,
        library: &[u8],
        path: &str,
        at: usize,
    ) -> PyResult<Bound<'py, PyAny>> {
        let tree = match Tree::read(library.to_vec()) {
            Ok(tree) => tree,
            Err(refusal) => return Ok(refused(py, &refusal)?.into_any()),
        };
        let found = PyList::empty(py);
        for item in tree.placed(made(&tree, at)?, path) {
            match item {
                Ok((path, at, t)) => {
                    found.append((&*path, at, (t.x, t.y, t.rotation, t.mirror)))?
                }
                Err(overflow) => found.append(("overflow", overflow.to_string()))?,
            }
        }
        Ok(found.into_any())
    }

    /// `child_cells::Children::of_module` of the children `given`, each a
    /// library's bytes and its source: `("found", source, top, pdk)` of the
    /// child found, or `("refused", words)`; and how many children were
    /// kept.
    #[pyfunction]
    fn of_module<'py>(
        py: Python<'py>,
        given: Vec<(Vec<u8>, String)>,
        name: &str,
        module: &str,
        pdk: &str,
    ) -> PyResult<(Bound<'py, PyTuple>, usize)> {
        let mut children = Vec::new();
        for (bytes, source) in given {
            let library = Tree::decoded(&bytes)
                .map_err(|refusal| PyValueError::new_err(refusal.to_string()))?;
            children.push(child_cells::Child::new(library, bytes, source));
        }
        let mut children = child_cells::Children::new(children);
        let found = match children.of_module(name, module, pdk) {
            Ok(at) => {
                let found = children.child(at);
                PyTuple::new(py, ["found", found.source(), found.top(), found.pdk()])?
            }
            Err(words) => PyTuple::new(py, ["refused", words.as_str()])?,
        };
        Ok((found, children.len()))
    }

    /// The records of `geometry`, a `Geometry`'s bytes, as the crate
    /// `cell_records` writes them: a ValueError in buffa's words where it
    /// refuses them.
    #[pyfunction]
    fn records(geometry: &[u8]) -> PyResult<Vec<u8>> {
        let mut geometry = cell_rust_proto::ledare::Geometry::decode_from_slice(geometry)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        cell_records::records(&mut geometry)
            .map_err(|error| PyValueError::new_err(error.to_string()))
    }

    /// A cell's name and its bytes.
    type Named = (String, Vec<u8>);

    /// The cells that the tree of `library`, a `Library`'s bytes, made, the
    /// top first, each its name and its bytes as read (`Tree::bytes`); and
    /// the library of them written back, sorted by name
    /// (`cell_records::written_back`).
    #[pyfunction]
    fn written_back(library: &[u8]) -> PyResult<(Vec<Named>, Vec<u8>)> {
        let tree = Tree::read(library.to_vec())
            .map_err(|refusal| PyValueError::new_err(refusal.to_string()))?;
        let cells = (0..tree.cells().len())
            .map(|at| (tree.name(at).to_string(), tree.bytes(at).to_vec()))
            .collect();
        Ok((cells, cell_records::written_back(&tree)))
    }

    /// names.py's `flat_name`, as the crate names a placed block's net.
    #[pyfunction]
    fn flat_name(path: &str, name: &str) -> String {
        cell_tree::flat_name(path, name)
    }
}
