// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The syntax-highlighted code view CLI: writes a source file as a
//! self-contained HTML page, or with `--fragment` the view alone
//! (`code_view::USAGE`).
//!
//! Relative user paths (`<file>`, `--output`, `--formats`) resolve against
//! `BUILD_WORKING_DIRECTORY` when invoked via `bazel run`; `--default-formats`
//! resolves relative to the process working directory so Bazel `args` pointing
//! at a `data` runfile work without linking a Bazel runfiles library or
//! conflicting with caller-relative paths.

use std::env;
use std::fs;
use std::io::{self, Read as _, Seek as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use code_view::highlight::{Format, FormatTable};

/// An opened input file whose inode is protected from being overwritten by the
/// output write. Keeping the handle open prevents inode recycling while the
/// CLI renders.
struct ProtectedInput<'a> {
    path: &'a Path,
    meta: fs::Metadata,
    kind: &'static str,
    file: fs::File,
}

/// Resolves `path` against `BUILD_WORKING_DIRECTORY` when relative and running
/// under `bazel run`.
fn resolve(path: &Path) -> PathBuf {
    match env::var_os("BUILD_WORKING_DIRECTORY") {
        Some(directory) if path.is_relative() => Path::new(&directory).join(path),
        _ => path.to_path_buf(),
    }
}

/// Returns whether `input` and the opened output file (`out_meta`) refer to
/// the same file (including through symlinks or hard links).
fn same_file(
    input: &ProtectedInput<'_>,
    output: &Path,
    out_meta: &fs::Metadata,
) -> io::Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let _ = output;
        Ok(input.meta.dev() == out_meta.dev() && input.meta.ino() == out_meta.ino())
    }
    #[cfg(not(unix))]
    {
        let _ = out_meta;
        Ok(fs::canonicalize(input.path)? == fs::canonicalize(output)?)
    }
}

fn reject_same_output(
    protected: &[ProtectedInput<'_>],
    output: &Path,
    out_meta: &fs::Metadata,
) -> Result<(), String> {
    for input in protected {
        if same_file(input, output, out_meta)
            .map_err(|error| format!("{}: {error}", output.display()))?
        {
            return Err(format!(
                "{}: refusing to overwrite {} {}",
                output.display(),
                input.kind,
                input.path.display()
            ));
        }
    }
    Ok(())
}

/// Early path check before reading or rendering so static conflicts (including
/// read-only inputs) fail cleanly before touching the filesystem.
fn reject_same_existing_output(
    protected: &[ProtectedInput<'_>],
    output: &Path,
) -> Result<(), String> {
    let out_meta = match fs::metadata(output) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("{}: {error}", output.display())),
    };
    reject_same_output(protected, output, &out_meta)
}

/// Rejects writes whose final size would exceed `RLIMIT_FSIZE` before creating
/// or truncating a regular output file.
#[cfg(unix)]
fn check_fsize_limit(path: &Path, required_len: u64) -> Result<(), String> {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `limit` is a valid mutable pointer to `libc::rlimit`.
    let rc = unsafe { libc::getrlimit(libc::RLIMIT_FSIZE, &mut limit) };
    if rc == 0
        && limit.rlim_cur != libc::RLIM_INFINITY
        && !libc::rlim_t::try_from(required_len).is_ok_and(|size| size <= limit.rlim_cur)
    {
        let error = io::Error::from_raw_os_error(libc::EFBIG);
        return Err(format!("{}: {error}", path.display()));
    }
    Ok(())
}

#[cfg(not(unix))]
fn check_fsize_limit(_path: &Path, _required_len: u64) -> Result<(), String> {
    Ok(())
}

/// Returns whether `file` has `O_APPEND` set (for example, an inherited
/// `/dev/fd/1` opened with `>>`).
#[cfg(unix)]
fn is_append_handle(file: &fs::File) -> bool {
    use std::os::fd::AsRawFd;
    // SAFETY: `file` owns a valid open file descriptor; `F_GETFL` takes no
    // extra arguments.
    let flags = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFL) };
    flags >= 0 && (flags & libc::O_APPEND) != 0
}

#[cfg(not(unix))]
fn is_append_handle(_file: &fs::File) -> bool {
    false
}

/// RAII guard for a whole-file POSIX `fcntl(F_SETLKW)` write lock.
///
/// Unlike `flock`, `fcntl` locks are scoped to `(pid, inode)` rather than the
/// open file description: they serialize separate processes sharing an
/// inherited `/dev/fd/*` descriptor and are released on drop or process exit
/// even if a parent shell keeps that descriptor open.
#[cfg(unix)]
struct FileWriteLock<'a> {
    file: &'a fs::File,
    locked: bool,
}

#[cfg(unix)]
impl<'a> FileWriteLock<'a> {
    #[allow(clippy::unnecessary_cast)] // F_WRLCK and SEEK_SET are c_short on macOS, c_int on Linux.
    fn acquire(file: &'a fs::File) -> io::Result<Self> {
        use std::os::fd::AsRawFd;
        let lock = libc::flock {
            l_start: 0,
            l_len: 0,
            l_pid: 0,
            l_type: libc::F_WRLCK as libc::c_short,
            l_whence: libc::SEEK_SET as libc::c_short,
        };
        loop {
            // SAFETY: `file` owns a valid fd and `&lock` is a valid `libc::flock`.
            let rc = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETLKW, &lock) };
            if rc == 0 {
                return Ok(Self { file, locked: true });
            }
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            if matches!(error.raw_os_error(), Some(libc::ENOSYS | libc::EOPNOTSUPP)) {
                return Ok(Self {
                    file,
                    locked: false,
                });
            }
            return Err(error);
        }
    }
}

#[cfg(unix)]
impl Drop for FileWriteLock<'_> {
    #[allow(clippy::unnecessary_cast)] // F_UNLCK and SEEK_SET are c_short on macOS, c_int on Linux.
    fn drop(&mut self) {
        if !self.locked {
            return;
        }
        use std::os::fd::AsRawFd;
        let unlock = libc::flock {
            l_start: 0,
            l_len: 0,
            l_pid: 0,
            l_type: libc::F_UNLCK as libc::c_short,
            l_whence: libc::SEEK_SET as libc::c_short,
        };
        // SAFETY: `self.file` remains open for the lifetime of this guard.
        unsafe {
            libc::fcntl(self.file.as_raw_fd(), libc::F_SETLK, &unlock);
        }
    }
}

#[cfg(unix)]
fn is_positive_decimal_id(component: &std::ffi::OsStr) -> bool {
    let Some(text) = component.to_str() else {
        return false;
    };
    !text.is_empty() && !text.starts_with('0') && text.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(unix)]
fn is_self_fd_dir_literal(dir: &Path, pid: &str) -> bool {
    let parts: Vec<std::path::Component<'_>> = dir.components().collect();
    match parts.as_slice() {
        [
            std::path::Component::RootDir,
            std::path::Component::Normal(dev),
            std::path::Component::Normal(fd),
        ] if *dev == "dev" && *fd == "fd" => true,
        [
            std::path::Component::RootDir,
            std::path::Component::Normal(proc_dir),
            std::path::Component::Normal(who),
            std::path::Component::Normal(fd),
        ] if *proc_dir == "proc"
            && (*who == "self" || *who == "thread-self" || *who == pid)
            && *fd == "fd" =>
        {
            true
        }
        // On Linux, `/proc/thread-self/fd` canonicalizes to
        // `/proc/<pid>/task/<tid>/fd`; all threads in this process share the
        // same descriptor table.
        [
            std::path::Component::RootDir,
            std::path::Component::Normal(proc_dir),
            std::path::Component::Normal(who),
            std::path::Component::Normal(task),
            std::path::Component::Normal(tid),
            std::path::Component::Normal(fd),
        ] if *proc_dir == "proc"
            && (*who == "self" || *who == pid)
            && *task == "task"
            && is_positive_decimal_id(tid)
            && *fd == "fd" =>
        {
            true
        }
        _ => false,
    }
}

#[cfg(unix)]
fn is_self_fd_dir(parent: &Path, pid: &str) -> bool {
    // Require `parent` to actually exist and resolve on the live filesystem so
    // nonexistent paths (such as `/proc/self/task/2147483647/fd/1` or `/proc/*`
    // on macOS) fail cleanly instead of silently duplicating a live descriptor.
    fs::canonicalize(parent)
        .is_ok_and(|canon| canon.is_dir() && is_self_fd_dir_literal(&canon, pid))
}

#[cfg(unix)]
fn parse_fd_number(name: &std::ffi::OsStr) -> Option<std::os::fd::RawFd> {
    let text = name.to_str()?;
    if text.is_empty()
        || (text.len() > 1 && text.starts_with('0'))
        || !text.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    text.parse::<std::os::fd::RawFd>().ok()
}

#[cfg(unix)]
fn has_trailing_dir_syntax(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let bytes = path.as_os_str().as_bytes();
    bytes == b"."
        || bytes == b".."
        || bytes.ends_with(b"/")
        || bytes.ends_with(b"/.")
        || bytes.ends_with(b"/..")
}

/// If `path` names one of this process's own inherited file descriptors
/// (`/dev/fd/<N>`, `/dev/stdout`, `/dev/stderr`, `/proc/self/fd/<N>`,
/// `/proc/thread-self/fd/<N>`, `/proc/<pid>/fd/<N>`,
/// `/proc/<pid>/task/<tid>/fd/<N>`, or a symlink chain to one),
/// returns `Ok(Some(fd))` so we can duplicate it directly.
///
/// Returns `Err` with `ENOTDIR` if `path` (or any symlink target along its
/// chain) uses trailing directory syntax (`/`, `/.`, `/..`), preventing
/// platform-specific `open(2)` quirks (such as macOS accepting `/dev/stdout/`)
/// from writing through a directory-suffixed output path.
///
/// On Linux, reopening `/proc/self/fd/<N>` with `open(2)` creates a brand-new
/// open file description at offset 0 without `O_APPEND`, which would truncate
/// earlier output in `{ printf prefix; code_view --output=/proc/self/fd/1; } > out`.
/// Duplicating the inherited descriptor preserves its offset and flags on both
/// Linux and macOS.
#[cfg(unix)]
fn resolve_self_fd(path: &Path) -> Result<Option<std::os::fd::RawFd>, String> {
    const MAX_SYMLINK_HOPS: usize = 40;
    let pid = std::process::id().to_string();
    let mut current = path.to_path_buf();
    for _ in 0..MAX_SYMLINK_HOPS {
        if has_trailing_dir_syntax(&current) {
            let error = io::Error::from_raw_os_error(libc::ENOTDIR);
            return Err(format!("{}: {error}", path.display()));
        }
        if let (Some(parent), Some(name)) = (current.parent(), current.file_name())
            && let Some(fd) = parse_fd_number(name)
            && is_self_fd_dir(parent, &pid)
        {
            return Ok(Some(fd));
        }
        let Ok(meta) = fs::symlink_metadata(&current) else {
            return Ok(None);
        };
        if !meta.file_type().is_symlink() {
            return Ok(None);
        }
        let Ok(target) = fs::read_link(&current) else {
            return Ok(None);
        };
        current = if target.is_absolute() {
            target
        } else {
            current.parent().unwrap_or(Path::new("")).join(target)
        };
    }
    Ok(None)
}

/// Duplicates an inherited writable file descriptor with `F_DUPFD_CLOEXEC`,
/// preserving its shared open file description (file offset and `O_APPEND`).
#[cfg(unix)]
fn dup_self_fd(
    output: &Path,
    raw_fd: std::os::fd::RawFd,
    protected: &[ProtectedInput<'_>],
) -> Result<fs::File, String> {
    use std::os::fd::{AsRawFd, FromRawFd};

    for input in protected {
        if input.file.as_raw_fd() == raw_fd {
            return Err(format!(
                "{}: refusing to overwrite {} {}",
                output.display(),
                input.kind,
                input.path.display()
            ));
        }
    }

    // SAFETY: `F_GETFL` takes no extra arguments and returns `-1` (`EBADF`) if
    // `raw_fd` is not an open descriptor.
    let flags = unsafe { libc::fcntl(raw_fd, libc::F_GETFL) };
    if flags < 0 {
        let error = io::Error::last_os_error();
        return Err(format!("{}: {error}", output.display()));
    }
    #[cfg(target_os = "linux")]
    if (flags & libc::O_PATH) != 0 {
        let error = io::Error::from_raw_os_error(libc::EACCES);
        return Err(format!("{}: {error}", output.display()));
    }
    if !matches!(flags & libc::O_ACCMODE, libc::O_WRONLY | libc::O_RDWR) {
        let error = io::Error::from_raw_os_error(libc::EACCES);
        return Err(format!("{}: {error}", output.display()));
    }

    // SAFETY: `raw_fd` is open and writable; `F_DUPFD_CLOEXEC` returns a fresh
    // owned descriptor (or `-1` on failure) sharing `raw_fd`'s open file
    // description.
    let dup_fd = unsafe { libc::fcntl(raw_fd, libc::F_DUPFD_CLOEXEC, 0) };
    if dup_fd < 0 {
        let error = io::Error::last_os_error();
        return Err(format!("{}: {error}", output.display()));
    }
    // SAFETY: `dup_fd` is a newly created, owned file descriptor.
    Ok(unsafe { fs::File::from_raw_fd(dup_fd) })
}

/// Verifies an already-opened output handle against `protected` inputs, locks
/// regular files with a process-scoped write lock so concurrent renders cannot
/// mix, checks `RLIMIT_FSIZE` against the effective write offset, and writes
/// `contents` through that handle.
fn write_to_opened_handle(
    output: &Path,
    out_file: &fs::File,
    created_new: bool,
    contents: &[u8],
    protected: &[ProtectedInput<'_>],
) -> Result<(), String> {
    let out_meta = out_file
        .metadata()
        .map_err(|error| format!("{}: {error}", output.display()))?;
    reject_same_output(protected, output, &out_meta)?;

    let contents_len = u64::try_from(contents.len()).unwrap_or(u64::MAX);
    let mut write_start = 0u64;
    let mut append = false;
    #[cfg(unix)]
    let _lock = if out_meta.is_file() {
        Some(
            FileWriteLock::acquire(out_file)
                .map_err(|error| format!("{}: {error}", output.display()))?,
        )
    } else {
        None
    };

    if out_meta.is_file() {
        append = is_append_handle(out_file);
        write_start = if append {
            out_file
                .metadata()
                .map_err(|error| format!("{}: {error}", output.display()))?
                .len()
        } else {
            let mut cursor = out_file;
            cursor
                .stream_position()
                .map_err(|error| format!("{}: {error}", output.display()))?
        };
        let required_len = write_start.saturating_add(contents_len);
        check_fsize_limit(output, required_len)?;
        if !append && write_start == 0 && !created_new {
            out_file
                .set_len(0)
                .map_err(|error| format!("{}: {error}", output.display()))?;
        }
    }

    let mut writer = out_file;
    writer
        .write_all(contents)
        .and_then(|()| writer.flush())
        .map_err(|error| format!("{}: {error}", output.display()))?;
    if out_meta.is_file() && !append && write_start == 0 {
        out_file
            .set_len(contents_len)
            .map_err(|error| format!("{}: {error}", output.display()))?;
    }
    Ok(())
}

/// Writes `contents` to `output` through an opened, verified file handle.
///
/// Opening existing targets directly without `O_TRUNC` avoids a TOCTOU window
/// against `protected` inputs, preserves mode bits, ACLs, extended attributes,
/// and symlinks without creating temporary files that inherit parent ACLs, and
/// delegates symlink chains and special files (such as `/dev/null`) to the OS
/// kernel while duplicating inherited `/dev/fd/*` / `/proc/self/fd/*` handles
/// so offsets and `O_APPEND` are preserved on both Linux and macOS.
fn write_verified_output(
    output: &Path,
    contents: &[u8],
    protected: &[ProtectedInput<'_>],
) -> Result<(), String> {
    #[cfg(unix)]
    if let Some(raw_fd) = resolve_self_fd(output)? {
        let out_file = dup_self_fd(output, raw_fd, protected)?;
        return write_to_opened_handle(output, &out_file, false, contents, protected);
    }

    let contents_len = u64::try_from(contents.len()).unwrap_or(u64::MAX);
    let existing = match fs::metadata(output) {
        Ok(meta) => {
            reject_same_output(protected, output, &meta)?;
            if meta.is_file() {
                check_fsize_limit(output, contents_len)?;
            }
            true
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            check_fsize_limit(output, contents_len)?;
            false
        }
        Err(error) => return Err(format!("{}: {error}", output.display())),
    };

    let (out_file, created_new) = if existing {
        let file = fs::OpenOptions::new()
            .write(true)
            .truncate(false)
            .open(output)
            .map_err(|error| format!("{}: {error}", output.display()))?;
        (file, false)
    } else {
        let is_dangling_symlink = match fs::symlink_metadata(output) {
            Ok(meta) => meta.file_type().is_symlink(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            Err(error) => return Err(format!("{}: {error}", output.display())),
        };
        if is_dangling_symlink {
            let file = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .open(output)
                .map_err(|error| format!("{}: {error}", output.display()))?;
            (file, false)
        } else {
            if let Some(parent) = output.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("{}: {error}", parent.display()))?;
            }
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(output)
            {
                Ok(file) => (file, true),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    let file = fs::OpenOptions::new()
                        .write(true)
                        .create(true)
                        .truncate(false)
                        .open(output)
                        .map_err(|error| format!("{}: {error}", output.display()))?;
                    (file, false)
                }
                Err(error) => return Err(format!("{}: {error}", output.display())),
            }
        }
    };

    write_to_opened_handle(output, &out_file, created_new, contents, protected)
}

#[cfg(unix)]
fn ignore_sigxfsz() {
    // SAFETY: `SIG_IGN` is a stateless process-wide disposition. Ignoring
    // `SIGXFSZ` makes writes past `RLIMIT_FSIZE` return `EFBIG` (mirroring
    // Rust's `SIGPIPE` setup) rather than terminating the process with a signal.
    unsafe {
        libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
    }
}

fn main() -> ExitCode {
    #[cfg(unix)]
    ignore_sigxfsz();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("code_view: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let arguments = code_view::parse(env::args_os().skip(1))
        .map_err(|error| format!("{error}\n{}", code_view::USAGE))?;
    let input = resolve(&arguments.input);
    let output = resolve(&arguments.output);
    let input_file =
        fs::File::open(&input).map_err(|error| format!("{}: {error}", input.display()))?;
    let in_meta = input_file
        .metadata()
        .map_err(|error| format!("{}: {error}", input.display()))?;
    let mut protected = vec![ProtectedInput {
        path: &input,
        meta: in_meta,
        kind: "input file",
        file: input_file,
    }];
    reject_same_existing_output(&protected, &output)?;
    let mut source = String::new();
    protected[0]
        .file
        .read_to_string(&mut source)
        .map_err(|error| format!("{}: {error}", input.display()))?;

    let formats_path = if arguments.language.is_none() {
        arguments
            .formats
            .as_deref()
            .map(resolve)
            .or(arguments.default_formats)
    } else {
        None
    };
    let format = if let Some(language) = arguments.language.as_deref() {
        Format::from_grammar(language)
    } else {
        let table = match formats_path.as_deref() {
            Some(path) => {
                let file =
                    fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
                let meta = file
                    .metadata()
                    .map_err(|error| format!("{}: {error}", path.display()))?;
                protected.push(ProtectedInput {
                    path,
                    meta,
                    kind: "formats table",
                    file,
                });
                reject_same_existing_output(&protected[1..], &output)?;
                let mut bytes = Vec::new();
                protected[1]
                    .file
                    .read_to_end(&mut bytes)
                    .map_err(|error| format!("{}: {error}", path.display()))?;
                FormatTable::decode(&bytes)?
            }
            None => FormatTable::default(),
        };
        table.detect(&input)
    };
    let file_name = input
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let title = arguments.title.unwrap_or(file_name);
    let html = code_view::render(
        &code_view::Inputs {
            source: &source,
            title: &title,
            format: &format,
        },
        arguments.fragment,
        &arguments.options,
    )?;
    write_verified_output(&output, html.as_bytes(), &protected)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = PathBuf::from(env::var("TEST_TMPDIR").expect("TEST_TMPDIR env")).join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn write_verified_output_refuses_swapped_handle_without_truncating() {
        let dir = temp_dir("handle_check");
        let input_path = dir.join("source.py");
        let original = b"important = True\n";
        fs::write(&input_path, original).expect("write input");

        let file = fs::File::open(&input_path).expect("open input");
        let meta = file.metadata().expect("metadata");
        let protected = [ProtectedInput {
            path: &input_path,
            meta,
            kind: "input file",
            file,
        }];

        // Exercise the post-open handle check directly (simulating a path swap
        // after the initial path metadata check): opening without truncation
        // must reject the matching handle and leave the original bytes intact.
        let opened_input = fs::OpenOptions::new()
            .write(true)
            .truncate(false)
            .open(&input_path)
            .expect("open input for write");
        let err = write_to_opened_handle(
            &input_path,
            &opened_input,
            false,
            b"<html>clobbered</html>",
            &protected,
        )
        .expect_err("expected refusal");
        assert!(err.contains("refusing to overwrite input file"), "{err}");
        assert_eq!(fs::read(&input_path).expect("read input"), original);

        #[cfg(unix)]
        {
            let swapped = dir.join("swapped.html");
            std::os::unix::fs::symlink(&input_path, &swapped).expect("symlink");
            let opened_sym = fs::OpenOptions::new()
                .write(true)
                .truncate(false)
                .open(&swapped)
                .expect("open symlink for write");
            // Repoint `swapped` to an unrelated file AFTER opening it so a
            // regression that re-stats the pathname instead of inspecting
            // `opened_sym.metadata()` would fail this test.
            let unrelated = dir.join("unrelated.html");
            fs::write(&unrelated, b"unrelated").expect("write unrelated");
            fs::remove_file(&swapped).expect("unlink symlink");
            std::os::unix::fs::symlink(&unrelated, &swapped).expect("repoint symlink");

            let sym_err = write_to_opened_handle(
                &swapped,
                &opened_sym,
                false,
                b"<html>clobbered</html>",
                &protected,
            )
            .expect_err("expected refusal");
            assert!(
                sym_err.contains("refusing to overwrite input file"),
                "{sym_err}"
            );
            assert_eq!(fs::read(&input_path).expect("read input"), original);
            assert_eq!(fs::read(&unrelated).expect("read unrelated"), b"unrelated");
        }

        // An existing longer unrelated output file is truncated cleanly.
        let out_path = dir.join("out.html");
        fs::write(&out_path, b"0123456789abcdefghijklmnopqrstuvwxyz").expect("write old out");
        write_verified_output(&out_path, b"short", &protected).expect("write short");
        assert_eq!(fs::read(&out_path).expect("read out"), b"short");

        // Writing through an open handle with a non-zero offset (as with
        // `/dev/fd/1` on macOS after earlier stdout writes) preserves the
        // prefix rather than truncating it into NUL bytes.
        let prefixed = dir.join("prefixed.html");
        fs::write(&prefixed, b"prefix").expect("write prefix");
        let mut handle = fs::OpenOptions::new()
            .write(true)
            .truncate(false)
            .open(&prefixed)
            .expect("open prefixed");
        handle.seek(io::SeekFrom::End(0)).expect("seek end");
        write_to_opened_handle(&prefixed, &handle, false, b"<html>", &protected)
            .expect("append after prefix");
        drop(handle);
        assert_eq!(fs::read(&prefixed).expect("read prefixed"), b"prefix<html>");

        // Writing through an `O_APPEND` handle preserves existing bytes even
        // when the handle's seek offset starts at 0.
        let appended = dir.join("appended.html");
        fs::write(&appended, b"first").expect("write first");
        let append_handle = fs::OpenOptions::new()
            .append(true)
            .open(&appended)
            .expect("open append");
        write_to_opened_handle(&appended, &append_handle, false, b"second", &protected)
            .expect("append second");
        drop(append_handle);
        assert_eq!(fs::read(&appended).expect("read appended"), b"firstsecond");
    }

    #[cfg(unix)]
    #[test]
    fn resolve_self_fd_recognizes_fd_paths_and_ignores_regular_or_missing_paths() {
        let pid = std::process::id();
        let pid_str = pid.to_string();

        // Pattern matcher accepts canonical process fd directories and rejects
        // other PIDs and malformed IDs.
        assert!(is_self_fd_dir_literal(Path::new("/dev/fd"), &pid_str));
        assert!(is_self_fd_dir_literal(
            &PathBuf::from(format!("/proc/{pid}/fd")),
            &pid_str
        ));
        assert!(is_self_fd_dir_literal(
            &PathBuf::from(format!("/proc/{pid}/task/{pid}/fd")),
            &pid_str
        ));
        assert!(!is_self_fd_dir_literal(
            &PathBuf::from(format!("/proc/{}/task/1/fd", pid.saturating_add(1))),
            &pid_str
        ));
        assert!(!is_self_fd_dir_literal(
            &PathBuf::from(format!("/proc/{pid}/task/01/fd")),
            &pid_str
        ));

        // Live resolution requires the parent directory to exist on disk and
        // rejects directory suffixes (`/.`, `/`, `/..`) as errors rather than
        // falling through to platform-permissive `open(2)`.
        assert_eq!(resolve_self_fd(Path::new("/dev/fd/1")), Ok(Some(1)));
        assert_eq!(resolve_self_fd(Path::new("/dev/stdout")), Ok(Some(1)));
        assert_eq!(resolve_self_fd(Path::new("/dev/fd/01")), Ok(None));
        assert!(resolve_self_fd(Path::new("/dev/fd/1/.")).is_err());
        assert!(resolve_self_fd(Path::new("/dev/fd/1/")).is_err());
        assert!(resolve_self_fd(Path::new("/dev/fd/1/..")).is_err());
        assert!(resolve_self_fd(Path::new("/dev/stdout/.")).is_err());
        assert!(resolve_self_fd(Path::new("/dev/stdout/")).is_err());
        assert_eq!(
            resolve_self_fd(Path::new("/proc/self/task/2147483647/fd/1")),
            Ok(None)
        );
        assert_eq!(
            resolve_self_fd(&PathBuf::from(format!("/proc/{pid}/task/2147483647/fd/1"))),
            Ok(None)
        );

        #[cfg(target_os = "linux")]
        {
            assert_eq!(resolve_self_fd(Path::new("/proc/self/fd/3")), Ok(Some(3)));
            assert_eq!(
                resolve_self_fd(Path::new("/proc/thread-self/fd/1")),
                Ok(Some(1))
            );
            assert_eq!(
                resolve_self_fd(&PathBuf::from(format!("/proc/{pid}/fd/2"))),
                Ok(Some(2))
            );
            assert_eq!(
                resolve_self_fd(&PathBuf::from(format!("/proc/{pid}/task/{pid}/fd/1"))),
                Ok(Some(1))
            );
        }

        let dir = temp_dir("self_fd_paths");
        let regular_num = dir.join("1");
        fs::write(&regular_num, b"not an fd").expect("write regular numeric file");
        assert_eq!(resolve_self_fd(&regular_num), Ok(None));

        let fd_link = dir.join("to_stdout");
        std::os::unix::fs::symlink("/dev/fd/1", &fd_link).expect("symlink to /dev/fd/1");
        assert_eq!(resolve_self_fd(&fd_link), Ok(Some(1)));

        let bad_link = dir.join("to_stdout_slash");
        std::os::unix::fs::symlink("/dev/stdout/", &bad_link).expect("symlink to /dev/stdout/");
        assert!(resolve_self_fd(&bad_link).is_err());
    }
}
