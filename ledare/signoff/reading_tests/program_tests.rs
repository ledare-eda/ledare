// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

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

/// `command_line` expands `@<path>` argument files (one argument per line)
/// before parsing with the native `--option=value` parser, refuses bare `@`
/// and nested `@`, and refuses `-h`/`--help` with exit status 2.
#[test]
fn command_line_expands_at_argument_files_and_parses_options() {
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let dir = root.join("command_line_at_file");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let argfile = dir.join("args.txt");
    std::fs::write(
        &argfile,
        "symmetry\n--report=r.binpb\n--listed=a|1\n--listed=b|2\n",
    )
    .unwrap();

    let none = |_: &str| String::new();
    let argv = [OsString::from(format!("@{}", argfile.display()))];
    let parsed = command_line(
        "reading",
        command::READING,
        &command::COMMANDS,
        &none,
        &argv,
    )
    .expect("parsed");
    assert_eq!(parsed.command, "symmetry");
    assert_eq!(parsed.one("--report"), "r.binpb");
    assert_eq!(parsed.all("--listed"), ["a|1", "b|2"]);

    // Bare `@` is refused with exit status 2.
    let err = command_line(
        "reading",
        command::READING,
        &command::COMMANDS,
        &none,
        &[OsString::from("@")],
    )
    .unwrap_err();
    assert_eq!(err.status, 2);
    assert!(
        String::from_utf8_lossy(&err.stderr).contains("@ names no file of arguments"),
        "{err:?}"
    );

    // Nested `@` inside an argument file is refused with exit status 2.
    let nested = dir.join("nested.txt");
    std::fs::write(&nested, "lvs\n@other\n").unwrap();
    let err = command_line(
        "reading",
        command::READING,
        &command::COMMANDS,
        &none,
        &[OsString::from(format!("@{}", nested.display()))],
    )
    .unwrap_err();
    assert_eq!(err.status, 2);
    assert!(
        String::from_utf8_lossy(&err.stderr).contains("a file of arguments names no other"),
        "{err:?}"
    );

    // `-h` inside an argument file is refused with usage and exit status 2,
    // and `COLUMNS` never wraps the single-line usage.
    let _narrow = EnvGuard::set(&[("COLUMNS", "20")]);
    let help_file = dir.join("help.txt");
    std::fs::write(&help_file, "lvs\n-h\n").unwrap();
    let err = command_line(
        "reading",
        command::READING,
        &command::COMMANDS,
        &none,
        &[OsString::from(format!("@{}", help_file.display()))],
    )
    .unwrap_err();
    assert_eq!(err.status, 2);
    let stderr = String::from_utf8_lossy(&err.stderr);
    assert_eq!(
        stderr,
        "usage: reading lvs [-h] --report=REPORT --netgen_report=NETGEN_REPORT\n\
         reading lvs: error: -h prints no help in this program: its usage is above\n"
    );
    assert_eq!(stderr.lines().count(), 2, "{stderr}");
}
