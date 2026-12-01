// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `ledare._literals`: Ledare's literals for Python, the crate
//! `ledare_literals`'s (decisions/layout_library.md, "Ledare writes floats
//! and names as literals of its own, ..."), which literals.py gives the
//! Python whose words a Rust copy is held to, and which `_core`'s held
//! value calls to write itself (core_extension.rs, `Held::repr`), so that
//! the rule is written once: a name quoted (`quoted`), and a value written
//! as a message writes one (`spelled`).

#[pyo3::pymodule]
mod _literals {
    use pyo3::intern;
    use pyo3::prelude::*;
    use pyo3::types::{PyList, PyString, PyTuple};

    /// How deep `spelled` writes nested tuples and lists item by item;
    /// deeper, Python's repr, which raises its RecursionError where it is
    /// nested past what it writes, rather than this overflowing the stack.
    const DEEPEST: usize = 100;

    /// `text` quoted as Ledare's literal (`ledare_literals::quoted`): in
    /// single quotes, with a backslash before a backslash and a single
    /// quote, `\n`, `\r` and `\t` by their letters, the other ASCII
    /// controls and DEL as `\xNN`, and every other character as it is. It
    /// reads back as a Python literal of the same str for every str of
    /// Unicode scalar values, which is all that valid UTF-8 holds; a str
    /// with a lone surrogate, which no Rust str holds, raises Python's
    /// UnicodeEncodeError.
    #[pyfunction]
    fn quoted(text: &str) -> String {
        ledare_literals::quoted(text)
    }

    /// `value` as a message writes it, in Ledare's literals: a str of str's
    /// own that is UTF-8 quoted (`quoted`); a tuple or a list of tuple's or
    /// list's own of its items so, a list's read as Python's repr reads
    /// them, by their places, its length read again at each, so that an
    /// item's repr that changes the list changes what follows; one that
    /// holds itself `(...)` or `[...]` where it comes again, as Python's
    /// repr writes it; one nested deeper than 100 by Python's repr; and any
    /// other value by Python's repr.
    #[pyfunction]
    fn spelled<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyString>> {
        written(value, &mut Vec::new())
    }

    /// `value` spelled, `writing` the addresses of the tuples and lists
    /// whose items are being written, the outermost first.
    fn written<'py>(
        value: &Bound<'py, PyAny>,
        writing: &mut Vec<usize>,
    ) -> PyResult<Bound<'py, PyString>> {
        let py = value.py();
        if value.is_exact_instance_of::<PyString>() {
            return match value.cast::<PyString>()?.to_str() {
                Ok(text) => Ok(PyString::new(py, &ledare_literals::quoted(text))),
                Err(_) => value.repr(),
            };
        }
        let tuple = value.is_exact_instance_of::<PyTuple>();
        if !tuple && !value.is_exact_instance_of::<PyList>() {
            return value.repr();
        }
        let at = value.as_ptr() as usize;
        if writing.contains(&at) {
            return Ok(PyString::new(py, if tuple { "(...)" } else { "[...]" }));
        }
        if writing.len() >= DEEPEST {
            return value.repr();
        }
        writing.push(at);
        let items = items(value, tuple, writing);
        writing.pop();
        let items = items?;
        let close = if tuple && items.len() == 1 {
            ",)"
        } else if tuple {
            ")"
        } else {
            "]"
        };
        let joined = PyString::new(py, ", ").call_method1(intern!(py, "join"), (items,))?;
        PyString::new(py, if tuple { "(" } else { "[" })
            .add(joined)?
            .add(close)?
            .cast_into::<PyString>()
            .map_err(PyErr::from)
    }

    /// Each item of `value`, a tuple or a list, spelled: a list's by its
    /// place, while the place is within its length, which an item's repr
    /// may change.
    fn items<'py>(
        value: &Bound<'py, PyAny>,
        tuple: bool,
        writing: &mut Vec<usize>,
    ) -> PyResult<Vec<Bound<'py, PyString>>> {
        if tuple {
            return value
                .cast::<PyTuple>()?
                .iter()
                .map(|item| written(&item, writing))
                .collect();
        }
        let list = value.cast::<PyList>()?;
        let mut items = Vec::new();
        let mut place = 0;
        while place < list.len() {
            items.push(written(&list.get_item(place)?, writing)?);
            place += 1;
        }
        Ok(items)
    }
}
