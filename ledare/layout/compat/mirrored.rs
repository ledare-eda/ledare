// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The registry of the Rust copies of Python's value types' methods, which
//! each extension lists for the test that holds each to Python's
//! (mirrored_test.py; decisions/layout_library.md, "A value type's data may
//! be in both languages, ..."): `_core`'s in core_extension.rs, and
//! `_placement`'s, the rows' crate's, in placement_extension.rs, as the
//! lowering may import the one but not the other.

use std::cell::Cell;
use std::panic;
use std::sync::Once;

thread_local! {
    static QUIET: Cell<bool> = const { Cell::new(false) };
}

/// Expected overflows in the parity test still unwind to PyO3, which raises
/// their PanicException, without printing each one into Bazel's log and XML.
/// Only the calling thread's test call is quiet; other panics use the old hook.
pub fn without_panic_output<T>(call: impl FnOnce() -> T) -> T {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if !QUIET.try_with(Cell::get).unwrap_or(false) {
                previous(info);
            }
        }));
    });

    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            QUIET.with(|quiet| quiet.set(self.0));
        }
    }

    // Restore on unwinding too, before PyO3 catches the panic. Remember the
    // previous value so nested calls do not unmute their caller.
    let _restore = Restore(QUIET.with(|quiet| quiet.replace(true)));
    call()
}

/// Each copy, `crate::Type::method as "the Python it copies" => its call on
/// the arguments`, by its path, a module's too: `copies` lists them, and
/// `call` calls one. Where it is used, `Python`, `Bound`, `PyAny`,
/// `PyResult`, `PyTuple`, `PyValueError` and `IntoPyObjectExt` are in
/// scope.
#[macro_export]
macro_rules! mirrored {
    ($($first:ident $(::$rest:ident)* as $python:literal
        => |$($arg:ident : $at:ty),*| $body:expr;)*) => {
        /// Each copy: its path and the Python that it copies.
        pub fn copies() -> Vec<(&'static str, &'static str)> {
            vec![$((concat!(stringify!($first) $(, "::", stringify!($rest))*), $python)),*]
        }

        /// The copy at `path` on `args`.
        pub fn call<'py>(
            py: Python<'py>,
            path: &str,
            args: &Bound<'py, PyTuple>,
        ) -> PyResult<Bound<'py, PyAny>> {
            $crate::without_panic_output(|| {
                // Join the identifiers at compile time: stringify! of a whole
                // path can insert spaces. A string match needs no temporary
                // allocation for any candidate on the parity test's hot path.
                match path {
                    $(concat!(stringify!($first) $(, "::", stringify!($rest))*) => {
                        let ($($arg,)*): ($($at,)*) = args.extract()?;
                        ($body).into_bound_py_any(py)
                    },)*
                    _ => Err(PyValueError::new_err(format!("no copy {path}"))),
                }
            })
        }
    };
}

#[cfg(test)]
mod tests {
    use super::without_panic_output;
    use std::panic;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn panic_output_is_scoped_to_the_call_and_thread() {
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = calls.clone();
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |_| {
            counted.fetch_add(1, Ordering::SeqCst);
        }));

        assert_eq!(without_panic_output(|| 7), 7);
        let error = panic::catch_unwind(|| without_panic_output(|| panic!("overflow")))
            .expect_err("the panic must still reach the caller");
        assert_eq!(error.downcast_ref::<&str>(), Some(&"overflow"));
        assert_eq!(calls.load(Ordering::SeqCst), 0);

        // A quiet call that unwinds must not quiet the next ordinary call.
        assert!(panic::catch_unwind(|| panic!("outside")).is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        without_panic_output(|| {
            assert!(
                panic::catch_unwind(|| {
                    without_panic_output(|| panic!("nested"));
                })
                .is_err()
            );
            assert!(panic::catch_unwind(|| panic!("still quiet")).is_err());
            assert_eq!(calls.load(Ordering::SeqCst), 1);

            // Another thread keeps its diagnostics even while this one is quiet.
            std::thread::spawn(|| {
                assert!(panic::catch_unwind(|| panic!("other thread")).is_err());
            })
            .join()
            .unwrap();
        });
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert!(panic::catch_unwind(|| panic!("after return")).is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        panic::set_hook(previous);
    }
}
