//! `ledare._listing`: the crate `listing`'s reading of what a block lists,
//! which listing.py gives, until the tests' program is Rust and reads it
//! itself (proposals/layout_in_rust.md, step 16i-15, where this binding
//! goes). A judge's binding, which no action's program loads
//! (decisions/verification.md, "No action's program contains a test's
//! judging code"). Each str is given as `str.encode("utf-8",
//! "surrogatepass")` writes it, in an exact list of exact bytes, which the
//! binding reads, and refuses another's, before it reads anything; and each
//! str that it gives back, decoded so, so that its code points are the
//! ones that listing.py kept, whatever the filesystem's encoding. A refusal
//! comes back as a value, its parts, which listing.py raises, so that its
//! chain, from an OSError or protobuf's DecodeError, is Python's own: a
//! tuple of its kind, "value", "unreadable" or "corrupt", and its parts. An
//! error of the file's reader that isn't an OSError is raised as it was.

#[pyo3::pymodule]
mod _listing {
    use std::cell::RefCell;

    use listing::{Bytes, Dict, Entry, Failure, Read, Unread};
    use pyo3::exceptions::{PyOSError, PyTypeError};
    use pyo3::prelude::*;
    use pyo3::types::{PyBytes, PyDict, PyList, PyString, PyTuple};

    /// The str of `bytes`, decoded as they were encoded.
    fn text<'py>(py: Python<'py>, bytes: &[u8]) -> PyResult<Bound<'py, PyAny>> {
        PyBytes::new(py, bytes).call_method1("decode", ("utf-8", "surrogatepass"))
    }

    /// Each of `value`'s bytes, of an exact list of exact bytes, read whole
    /// before anything of it is used.
    fn bytes_list(value: &Bound<'_, PyAny>) -> PyResult<Vec<Bytes>> {
        let list = exact::<PyList>(value, "expected a list of bytes")?;
        list.iter().map(|item| bytes_of(&item)).collect()
    }

    /// `value` as a `T`, where it is one exactly, not of a subclass; else a
    /// TypeError of `words`.
    fn exact<'a, 'py, T: pyo3::PyTypeInfo>(
        value: &'a Bound<'py, PyAny>,
        words: &'static str,
    ) -> PyResult<&'a Bound<'py, T>> {
        value
            .cast_exact::<T>()
            .map_err(|_| PyTypeError::new_err(words))
    }

    /// Each of `value`'s strs, of an exact list of exact strs.
    fn str_list(value: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
        let list = exact::<PyList>(value, "expected a list of str")?;
        list.iter()
            .map(|item| {
                exact::<PyString>(&item, "expected a list of str")
                    .and_then(|s| s.to_str().map(str::to_string))
            })
            .collect()
    }

    fn bytes_of(value: &Bound<'_, PyAny>) -> PyResult<Bytes> {
        Ok(exact::<PyBytes>(value, "expected bytes")?
            .as_bytes()
            .to_vec())
    }

    /// The refusal of `failure`, as listing.py raises it: a tuple of its kind
    /// and its parts; the reader's own error, raised as it was.
    fn refused<'py>(
        py: Python<'py>,
        failure: Failure<PyErr>,
        last: Option<Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyTuple>> {
        match failure {
            Failure::Value(words) => PyTuple::new(
                py,
                [PyString::new(py, "value").into_any(), text(py, &words)?],
            ),
            Failure::Unreadable {
                cause,
                check,
                rlocation,
                ..
            } => PyTuple::new(
                py,
                [
                    PyString::new(py, "unreadable").into_any(),
                    cause.value(py).clone().into_any(),
                    text(py, &check)?,
                    text(py, &rlocation)?,
                ],
            ),
            Failure::Corrupt { decode, check, .. } => PyTuple::new(
                py,
                [
                    PyString::new(py, "corrupt").into_any(),
                    PyString::new(py, &decode).into_any(),
                    text(py, &check)?,
                    last.unwrap_or_else(|| py.None().into_bound(py)),
                ],
            ),
            Failure::Raised(error) => Err(error),
        }
    }

    /// A refusal of an argument's words, `("value", words)`.
    fn value_refused<'py>(py: Python<'py>, words: &[u8]) -> PyResult<Bound<'py, PyTuple>> {
        PyTuple::new(
            py,
            [PyString::new(py, "value").into_any(), text(py, words)?],
        )
    }

    /// `("ok", found...)`.
    fn ok<'py>(py: Python<'py>, found: Vec<Bound<'py, PyAny>>) -> PyResult<Bound<'py, PyTuple>> {
        let mut items = vec![PyString::new(py, "ok").into_any()];
        items.extend(found);
        PyTuple::new(py, items)
    }

    /// The reader of a file of an argument, of `read`, Python's: a path and
    /// its bytes, the path kept in `last`, where a refusal of the bytes
    /// names it, as listing.py named it only there; or the error that it
    /// raised, an OSError marked as one, which listing.py took.
    fn reader<'py, 'a>(
        read: &Bound<'py, PyAny>,
        last: &'a RefCell<Option<Bound<'py, PyAny>>>,
    ) -> impl FnMut(&[u8]) -> Result<Read, Unread<PyErr>> + 'a
    where
        'py: 'a,
    {
        let read = read.clone();
        move |rlocation: &[u8]| {
            let py = read.py();
            let found = PyBytes::new(py, rlocation);
            let read_found = read.call1((found,)).and_then(|found| {
                let pair = exact::<PyTuple>(&found, "expected a path and its bytes")?;
                let data = bytes_of(&pair.get_item(1)?)?;
                *last.borrow_mut() = Some(pair.get_item(0)?);
                Ok((Vec::new(), data))
            });
            read_found.map_err(|error| Unread {
                words: error.is_instance_of::<PyOSError>(py).then(Vec::new),
                cause: error,
            })
        }
    }

    fn slices(arguments: &[Bytes]) -> Vec<&[u8]> {
        arguments.iter().map(Vec::as_slice).collect()
    }

    fn entries<'py>(py: Python<'py>, listed: &Dict<Entry>) -> PyResult<Bound<'py, PyDict>> {
        let out = PyDict::new(py);
        for (name, entry) in &listed.items {
            out.set_item(text(py, name)?, (entry.why.as_str(), entry.at_most))?;
        }
        Ok(out)
    }

    fn whys<'py>(py: Python<'py>, dict: &Dict<String>) -> PyResult<Bound<'py, PyDict>> {
        let out = PyDict::new(py);
        for (key, why) in &dict.items {
            out.set_item(text(py, key)?, PyString::new(py, why))?;
        }
        Ok(out)
    }

    fn texts<'py>(py: Python<'py>, dict: &Dict<Bytes>) -> PyResult<Bound<'py, PyDict>> {
        let out = PyDict::new(py);
        for (key, value) in &dict.items {
            out.set_item(text(py, key)?, text(py, value)?)?;
        }
        Ok(out)
    }

    fn floats<'py>(py: Python<'py>, dict: &Dict<f64>) -> PyResult<Bound<'py, PyDict>> {
        let out = PyDict::new(py);
        for (key, value) in &dict.items {
            out.set_item(text(py, key)?, *value)?;
        }
        Ok(out)
    }

    /// `listing.listed`: of `arguments`, `checks` and `read`, a file's path and
    /// bytes of its rlocation, `("ok", entries, unchecked)`, each
    /// entry `(why, at_most)`, or its refusal.
    #[pyfunction]
    fn listed<'py>(
        py: Python<'py>,
        arguments: &Bound<'py, PyAny>,
        checks: &Bound<'py, PyAny>,
        read: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyTuple>> {
        let checks = str_list(checks)?;
        let arguments = bytes_list(arguments)?;
        let checks: Vec<&str> = checks.iter().map(String::as_str).collect();
        let last = RefCell::new(None);
        let found = listing::listed(&slices(&arguments), &checks, &mut reader(read, &last));
        match found {
            Ok((found, opted_out)) => {
                let out = PyDict::new(py);
                for (check, listed) in &found.items {
                    out.set_item(text(py, check)?, entries(py, listed)?)?;
                }
                ok(py, vec![out.into_any(), whys(py, &opted_out)?.into_any()])
            }
            Err(failure) => refused(py, failure, last.into_inner()),
        }
    }

    /// `listing.listed_children`, of `listed`'s arguments.
    #[pyfunction]
    fn listed_children<'py>(
        py: Python<'py>,
        arguments: &Bound<'py, PyAny>,
        checks: &Bound<'py, PyAny>,
        read: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyTuple>> {
        let checks = str_list(checks)?;
        let arguments = bytes_list(arguments)?;
        let checks: Vec<&str> = checks.iter().map(String::as_str).collect();
        let last = RefCell::new(None);
        let found =
            listing::listed_children(&slices(&arguments), &checks, &mut reader(read, &last));
        match found {
            Ok((found, opted_out)) => {
                let entries_by = PyDict::new(py);
                for (target, by_check) in &found.items {
                    let checks = PyDict::new(py);
                    for (check, listed) in &by_check.items {
                        checks.set_item(text(py, check)?, entries(py, listed)?)?;
                    }
                    entries_by.set_item(text(py, target)?, checks)?;
                }
                let unchecked_by = PyDict::new(py);
                for (target, why) in &opted_out.items {
                    unchecked_by.set_item(text(py, target)?, whys(py, why)?)?;
                }
                ok(py, vec![entries_by.into_any(), unchecked_by.into_any()])
            }
            Err(failure) => refused(py, failure, last.into_inner()),
        }
    }

    /// `listing.declined`: `("ok", declines)` or its refusal.
    #[pyfunction]
    fn declined<'py>(
        py: Python<'py>,
        arguments: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyTuple>> {
        match listing::declined(&slices(&bytes_list(arguments)?)) {
            Ok(found) => ok(py, vec![texts(py, &found)?.into_any()]),
            Err(words) => value_refused(py, &words),
        }
    }

    /// `listing.overridden`: `("ok", overrides)` or its refusal.
    #[pyfunction]
    fn overridden<'py>(
        py: Python<'py>,
        arguments: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyTuple>> {
        match listing::overridden(&slices(&bytes_list(arguments)?)) {
            Ok(found) => {
                let out = PyDict::new(py);
                for (pdk, by) in &found.items {
                    out.set_item(text(py, pdk)?, texts(py, by)?)?;
                }
                ok(py, vec![out.into_any()])
            }
            Err(words) => value_refused(py, &words),
        }
    }

    /// `listing.figures`: `("ok", figures)` or its refusal.
    #[pyfunction]
    fn figures<'py>(
        py: Python<'py>,
        arguments: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyTuple>> {
        match listing::figures(&slices(&bytes_list(arguments)?)) {
            Ok(found) => {
                let out = PyDict::new(py);
                for (pdk, by) in &found.items {
                    let estimates = PyDict::new(py);
                    for (estimate, given) in &by.items {
                        estimates.set_item(text(py, estimate)?, floats(py, given)?)?;
                    }
                    out.set_item(text(py, pdk)?, estimates)?;
                }
                ok(py, vec![out.into_any()])
            }
            Err(words) => value_refused(py, &words),
        }
    }

    /// `listing.stale`, of a `Taken`'s declines and overrides, by name, and
    /// of `held`, each estimate's name and the truth of its count.
    #[pyfunction]
    fn stale<'py>(
        py: Python<'py>,
        declined: &Bound<'py, PyAny>,
        overridden: &Bound<'py, PyAny>,
        held: &Bound<'py, PyAny>,
        any: Vec<bool>,
        check: &Bound<'py, PyAny>,
        pdk: &Bound<'py, PyAny>,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let mut taken = listing::Taken::default();
        for name in bytes_list(declined)? {
            taken.declined.set(&name, Vec::new());
        }
        for name in bytes_list(overridden)? {
            taken.overridden.set(&name, Vec::new());
        }
        let mut counted = Dict::new();
        for (name, any) in bytes_list(held)?.iter().zip(any) {
            counted.set(name, any);
        }
        listing::stale(&taken, &counted, &bytes_of(check)?, &bytes_of(pdk)?)
            .iter()
            .map(|problem| text(py, problem))
            .collect()
    }

    /// `listing.transient_figures`: `("ok", figures)`, each `(peak, duty,
    /// why)`, or its refusal.
    #[pyfunction]
    fn transient_figures<'py>(
        py: Python<'py>,
        arguments: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyTuple>> {
        match listing::transient_figures(&slices(&bytes_list(arguments)?)) {
            Ok(found) => {
                let out = PyDict::new(py);
                for (pdk, by) in &found.items {
                    let classes = PyDict::new(py);
                    for (class, figure) in &by.items {
                        classes.set_item(
                            text(py, class)?,
                            (figure.peak, figure.duty, text(py, &figure.why)?),
                        )?;
                    }
                    out.set_item(text(py, pdk)?, classes)?;
                }
                ok(py, vec![out.into_any()])
            }
            Err(words) => value_refused(py, &words),
        }
    }
}
