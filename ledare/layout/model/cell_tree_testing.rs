//! `ledare.layout.model._cell_tree_testing`: the crate `cell_tree` reached
//! from Python, for cell_tree_test, which holds it to `Library.FromString`,
//! cell.py's `from_library`, `Cell.walk`, `Cell.flat` and names.py's
//! `flat_name`. It gives the tree as plain values; no library but the test's
//! links it, and `_core` doesn't. For the tests alone.

#[pyo3::pymodule]
mod _cell_tree_testing {
    use buffa::Message;
    use cell_tree::{Refusal, Tree};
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
    /// - its walk at `path`, each cell's path and place among the cells;
    /// - its shapes where they are in the top, each with its path, its
    ///   cell's place and the fields of its shape, its rectangle where it
    ///   is; where a shape passes 64 bits, `("overflow", words)` last.
    #[pyfunction]
    fn read<'py>(py: Python<'py>, library: &[u8], path: &str) -> PyResult<Bound<'py, PyTuple>> {
        let tree = match Tree::read(library) {
            Ok(tree) => tree,
            Err(refusal) => return refused(py, &refusal),
        };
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
                let rect = shape.rect.as_option().cloned().unwrap_or_default();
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
            let (pins, external) = match &message.body {
                Some(cell_rust_proto::ledare::cell::Body::ExternalGds(external)) => (
                    external.pins.as_slice(),
                    Some((PyBytes::new(py, &external.gds), external.cell.as_str())),
                ),
                _ => (geometry.pins.as_slice(), None),
            };
            let pinned = PyList::empty(py);
            for pin in pins {
                let rect = pin.rect.as_option().cloned().unwrap_or_default();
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
        for (path, at) in tree.walk(path) {
            walk.append((&*path, at))?;
        }
        let flat = PyList::empty(py);
        for item in tree.flat() {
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

    fn refused<'py>(py: Python<'py>, refusal: &Refusal) -> PyResult<Bound<'py, PyTuple>> {
        PyTuple::new(py, ["refused", refusal.kind(), &refusal.to_string()])
    }

    /// names.py's `flat_name`, as the crate names a placed block's net.
    #[pyfunction]
    fn flat_name(path: &str, name: &str) -> String {
        cell_tree::flat_name(path, name)
    }
}
