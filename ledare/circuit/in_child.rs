// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tests' runner of a case in a child process on a small stack, so that
//! a test holds that no depth of a function's calls follows from its input
//! (proposals/done/procedural_schematics.md, "What moves"): a stack overflow
//! aborts its process, which fails the test rather than ending the runner
//! of every test.

/// The environment variable that tells this crate's test binary that it is
/// the child of one of its own tests ([`in_child`]).
const CHILD: &str = "CIRCUIT_TESTS_CHILD";

/// The stack of the thread that a child runs its case on: far less than
/// any recursion that follows the cases' sizes would take (a block on an
/// axis took some 8 KiB a level, and the searches near 2 KiB a guess, when
/// they recursed), and enough for calls whose depth is the code's alone.
const STACK: usize = 256 * 1024;

/// Runs `case` in a child process of this test binary, the test `name`
/// alone, on a thread of [`STACK`].
pub(crate) fn in_child(name: &str, case: impl FnOnce() + Send + 'static) {
    if std::env::var_os(CHILD).is_some() {
        let ran = std::thread::Builder::new()
            .stack_size(STACK)
            .spawn(case)
            .map(|thread| thread.join());
        assert!(matches!(ran, Ok(Ok(()))), "the case failed: {ran:?}");
        return;
    }
    let program = std::env::current_exe().expect("this test's program");
    let output = std::process::Command::new(program)
        .args([name, "--exact", "--test-threads=1"])
        .env(CHILD, "1")
        .output()
        .expect("the child runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{name} in a child: {}\n{stdout}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}
