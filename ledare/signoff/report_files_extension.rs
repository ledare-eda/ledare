//! `ledare.signoff._report_files`: the crate `report_files`'s report as
//! text, by its own descriptors (`text`), and the refusal of a report that
//! names no cell (`unnamed`), which report_files.py gives until the tests'
//! programs are Rust (proposals/layout_in_rust.md, step 16i-15, where this
//! binding goes). A judge's binding, which no action's program loads. A
//! message is given as the bytes of its known fields, with those of a
//! `FileDescriptorSet` of its file and of those that it imports, and a str
//! as its code points.

#[pyo3::pymodule]
mod _report_files {
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyBytes;

    /// `report_files.text`, of a `FileDescriptorSet`'s bytes, the message's
    /// full name and its bytes: a ValueError of why it can't be read.
    #[pyfunction]
    fn text(descriptors: &[u8], name: &str, bytes: &[u8]) -> PyResult<String> {
        report_files::text(descriptors, name, bytes).map_err(PyValueError::new_err)
    }

    /// `report_files.unnamed`'s words, of the code points of the
    /// rlocation and the message's name (`str.encode("utf-8",
    /// "surrogatepass")`), a str decoded as they were encoded.
    #[pyfunction]
    fn unnamed<'py>(py: Python<'py>, rlocation: &[u8], name: &[u8]) -> PyResult<Bound<'py, PyAny>> {
        PyBytes::new(py, &report_files::unnamed_of(rlocation, name))
            .call_method1("decode", ("utf-8", "surrogatepass"))
    }
}
