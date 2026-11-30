// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

//! Tests for shutil's diagnostic formatting and Linux sendfile fallback.

use super::*;

#[cfg(target_os = "linux")]
/// A new directory of the test's own, in Bazel's TEST_TMPDIR.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = root.join(name);
    if made.exists() {
        let _ = std::process::Command::new("chmod")
            .args(["-R", "u+w"])
            .arg(&made)
            .status();
    }
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

#[cfg(target_os = "linux")]
thread_local! {
    /// The stand-in sendfile's errno, and how many calls it lets send.
    static FAILING: std::cell::Cell<(i32, usize)> = const { std::cell::Cell::new((0, 0)) };
    /// The offsets of the stand-in's calls.
    static OFFSETS: std::cell::RefCell<Vec<libc::off_t>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A sendfile that sends two bytes at a call for its first calls, then
/// fails of its errno (`FAILING`), as the review's injection into CPython's
/// `os.sendfile` did.
#[cfg(target_os = "linux")]
fn failing_sendfile(to: libc::c_int, from: libc::c_int, offset: libc::off_t, _: usize) -> isize {
    let (code, sends) = FAILING.with(std::cell::Cell::get);
    let calls = OFFSETS.with(|offsets| {
        offsets.borrow_mut().push(offset);
        offsets.borrow().len()
    });
    if calls > sends {
        // SAFETY: the thread's errno, set as a failed call sets it.
        unsafe { *libc::__errno_location() = code };
        return -1;
    }
    super::sendfile(to, from, offset, 2)
}

/// A file's bytes copied as CPython 3.12.12's `copyfile` copies them on
/// Linux, each case as CPython gave it of a sendfile that fails so
/// (scratch's probe of `_fastcopy_sendfile`): a full device's OSError of
/// both files' names; a failure of the first call, which sent nothing,
/// given up for a copy by reads and writes, that copies them all; a failure
/// after one that sent some, of both files' names, what was sent copied;
/// and sendfile unknown between files, given up from then on.
#[cfg(target_os = "linux")]
#[test]
fn a_file_is_sent_as_fastcopy_sendfile_sends_it() {
    let at = directory("sendfile");
    let src = at.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("a"), b"abcdef").unwrap();
    SENDFILE.with(|send| send.set(failing_sendfile));
    let cases = [
        (
            libc::ENOSPC,
            0,
            Some("No space left on device (os error 28)"),
            "",
            vec![0],
        ),
        (libc::EIO, 0, None, "abcdef", vec![0]),
        (
            libc::EIO,
            1,
            Some("Input/output error (os error 5)"),
            "ab",
            vec![0, 2],
        ),
        (libc::EINVAL, 0, None, "abcdef", vec![0]),
        (libc::ENOTSOCK, 0, None, "abcdef", vec![0]),
    ];
    for (code, sends, failed, copied, offsets) in cases {
        FAILING.with(|failing| failing.set((code, sends)));
        OFFSETS.with(|calls| calls.borrow_mut().clear());
        let dst = at.join(format!("out_{code}_{sends}"));
        let found = copytree(&src, &dst);
        match failed {
            Some(words) => {
                let src_a = src.join("a").display().to_string();
                let dst_a = dst.join("a").display().to_string();
                let detail = format!("{words}: {src_a} -> {dst_a}");
                assert_eq!(
                    found.unwrap_err().1,
                    format!("[({src_a:?}, {dst_a:?}, {detail:?})]"),
                    "{code} after {sends}"
                );
            }
            None => found.unwrap_or_else(|raised| panic!("{code} after {sends}: {raised:?}")),
        }
        assert_eq!(
            std::fs::read(dst.join("a")).unwrap(),
            copied.as_bytes(),
            "{code}"
        );
        assert_eq!(
            OFFSETS.with(|calls| calls.borrow().clone()),
            offsets,
            "{code}"
        );
    }
    // Given up between files, sendfile is made no more.
    OFFSETS.with(|calls| calls.borrow_mut().clear());
    copytree(&src, &at.join("after")).expect("copied");
    assert!(OFFSETS.with(|calls| calls.borrow().is_empty()));
    USE_SENDFILE.store(true, std::sync::atomic::Ordering::Relaxed);
    SENDFILE.with(|send| send.set(super::sendfile));
}

/// `errors_words` formats copytree entries and same-file errors with Rust `{:?}`
/// quoting (no `PosixPath`, `<DirEntry>`, or `fs_repr`).
#[test]
fn a_copy_s_errors_are_formatted_with_rust_quoting() {
    assert_eq!(
        errors_words(&[
            Uncopied::Entry("/a/x".into(), "/b/x".into(), "why".into()),
            Uncopied::Same("/a/y and /b/y are the same file".into()),
        ]),
        "[(\"/a/x\", \"/b/x\", \"why\"), \"/a/y and /b/y are the same file\"]"
    );
}
