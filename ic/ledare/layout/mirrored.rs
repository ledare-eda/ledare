//! The registry of the Rust copies of Python's value types' methods, which
//! each extension lists for the test that holds each to Python's
//! (mirrored_test.py; decisions/layout_library.md, "A value type's data may
//! be in both languages, ..."): `_core`'s in core_extension.rs, and
//! `_placement`'s, the rows' crate's, in placement_extension.rs, as the
//! lowering may import the one but not the other.

/// Each copy, `crate::Type::method as "the Python it copies" => its call on
/// the arguments`, by its path, a module's too: `copies` lists them, and
/// `call` calls one. Where it is used, `Python`, `Bound`, `PyAny`,
/// `PyResult`, `PyTuple`, `PyValueError` and `IntoPyObjectExt` are in
/// scope.
#[macro_export]
macro_rules! mirrored {
    ($($($path:ident)::+ as $python:literal
        => |$($arg:ident : $at:ty),*| $body:expr;)*) => {
        /// Each copy: its path and the Python that it copies.
        pub fn copies() -> Vec<(String, &'static str)> {
            vec![$((stringify!($($path)::+).replace(' ', ""), $python)),*]
        }

        /// The copy at `path` on `args`.
        pub fn call<'py>(
            py: Python<'py>,
            path: &str,
            args: &Bound<'py, PyTuple>,
        ) -> PyResult<Bound<'py, PyAny>> {
            $(
                if path == stringify!($($path)::+).replace(' ', "") {
                    let ($($arg,)*): ($($at,)*) = args.extract()?;
                    return ($body).into_bound_py_any(py);
                }
            )*
            Err(PyValueError::new_err(format!("no copy {path}")))
        }
    };
}
