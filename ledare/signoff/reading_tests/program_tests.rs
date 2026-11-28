//! The tests of what the tests' programs share: running `main_with` as a
//! native Rust program without CPython startup or text-I/O refusals.

use std::ffi::OsString;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

/// Restores environment variables when dropped, even on panic.
struct EnvGuard {
    saved: Vec<(&'static str, Option<OsString>)>,
}

impl EnvGuard {
    fn set(vars: &[(&'static str, &str)]) -> Self {
        let mut saved = Vec::with_capacity(vars.len());
        for &(name, value) in vars {
            saved.push((name, std::env::var_os(name)));
            // SAFETY: tests_program_rust_test runs with `--test-threads=1`.
            unsafe { std::env::set_var(name, value) };
        }
        Self { saved }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (name, previous) in self.saved.drain(..).rev() {
            // SAFETY: tests_program_rust_test runs with `--test-threads=1`.
            unsafe {
                match previous {
                    Some(value) => std::env::set_var(name, value),
                    None => std::env::remove_var(name),
                }
            }
        }
    }
}

/// `main_with` ignores CPython's startup and text-I/O environment variables
/// (`PYTHONUTF8`, `PYTHONINTMAXSTRDIGITS`, `PYTHONIOENCODING`,
/// `PYTHONCOERCECLOCALE`, `PYTHONUNBUFFERED`) and a legacy non-UTF-8 locale,
/// invoking `run_into` and returning its exit status.
#[test]
fn main_with_ignores_python_startup_and_text_io_environment() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn record_ok(argv: &[OsString], out: &mut dyn Write) -> (i32, Vec<u8>) {
        CALLS.fetch_add(1, Ordering::SeqCst);
        assert_eq!(argv, [OsString::from("lvs")]);
        files::print(out, "ok").unwrap();
        (0, Vec::new())
    }
    fn record_status(argv: &[OsString], _out: &mut dyn Write) -> (i32, Vec<u8>) {
        CALLS.fetch_add(1, Ordering::SeqCst);
        assert!(argv.is_empty());
        (7, Vec::new())
    }

    CALLS.store(0, Ordering::SeqCst);
    let _guard = EnvGuard::set(&[
        ("PYTHONUTF8", "2"),
        ("PYTHONINTMAXSTRDIGITS", "100"),
        ("PYTHONIOENCODING", "ascii"),
        ("PYTHONCOERCECLOCALE", "0"),
        ("PYTHONUNBUFFERED", "1"),
        ("LC_ALL", "C"),
        ("LC_CTYPE", "C"),
    ]);

    let status = main_with(&[OsString::from("lvs")], record_ok);
    assert_eq!(status, 0);
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);

    let status = main_with(&[], record_status);
    assert_eq!(status, 7);
    assert_eq!(CALLS.load(Ordering::SeqCst), 2);
}

#[test]
fn ended_reports_verdict_and_raised_error() {
    assert_eq!(
        ended(Ok(true), b"ok\n".to_vec()),
        Ended {
            status: 0,
            stdout: b"ok\n".to_vec(),
            stderr: Vec::new(),
        }
    );
    assert_eq!(
        ended(Ok(false), b"fail\n".to_vec()),
        Ended {
            status: 1,
            stdout: b"fail\n".to_vec(),
            stderr: Vec::new(),
        }
    );
    assert_eq!(
        ended(
            Err(files::Raised::new("ValueError", "bad input")),
            b"before\n".to_vec()
        ),
        Ended {
            status: 1,
            stdout: b"before\n".to_vec(),
            stderr: b"ValueError: bad input\n".to_vec(),
        }
    );
}
