// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare.signoff._items`: how an item names a device, of the crate
//! `signoff_items`, which items.py gives, an extension of its own, so that
//! the programs of the checks that read the pool, which carry neither the
//! catalogue nor the sign-off report's crate, load nothing else of
//! sign-off's (proposals/layout_in_rust.md, step 14a; Decided 15).

#[pyo3::pymodule]
mod _items {
    use pyo3::prelude::*;
    use pyo3::types::{PyList, PyString};

    /// Device `name` of the module that `instances` place, as an item
    /// names it: "M3", "X1:M3", "X1/X3:M3", as items.py's f-string named
    /// it, of an exact str and an exact list or tuple of them, which alone
    /// items.py gives it: `name` itself where no instance places it, and of
    /// strs of UTF-8 the crate's. Of a str with a lone surrogate, which no
    /// UTF-8 holds, Python's own join and format, as the f-string's.
    #[pyfunction]
    fn device<'py>(
        instances: Vec<Bound<'py, PyAny>>,
        name: Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let py = name.py();
        if instances.is_empty() {
            return Ok(name);
        }
        let utf8 = |value: &Bound<'py, PyAny>| {
            value
                .cast::<PyString>()
                .ok()
                .and_then(|text| text.to_str().ok().map(str::to_owned))
        };
        let path: Option<Vec<String>> = instances.iter().map(utf8).collect();
        if let (Some(path), Some(name)) = (path, utf8(&name)) {
            return Ok(PyString::new(py, &signoff_items::device(&path, &name)).into_any());
        }
        let joined = PyString::new(py, "/").call_method1("join", (PyList::new(py, instances)?,))?;
        PyString::new(py, "{}:{}").call_method1("format", (joined, name))
    }
}
