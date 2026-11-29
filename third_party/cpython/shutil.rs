// SPDX-License-Identifier: PSF-2.0
// SPDX-FileCopyrightText: Copyright (c) 2001 Python Software Foundation

//! Adapted from CPython 3.12.12's Lib/shutil.py, Copyright (c) 2001 Python
//! Software Foundation; All Rights Reserved. See third_party/licenses/README.md.
//! This Rust port follows symlinks and accepts existing directories, preserves
//! copy2 metadata, and uses the Linux and macOS fast-copy paths where available.
//! It omits ignore callbacks, alternate copy functions and Windows support.

use std::path::{Path, PathBuf};

use os_error::os_error;

/// What a copy of a tree couldn't copy (`copytree_into`'s errors): each
/// entry's source, destination, and reason, or a `SameFileError`'s message.
#[derive(Debug, PartialEq)]
enum Uncopied {
    Entry(String, String, String),
    Same(String),
}

type Errors = Vec<Uncopied>;

/// Formats `errors` for a `shutil.Error` diagnostic, using Rust `{:?}` quoting
/// and lossy UTF-8 paths (no `fs_repr` / `\udcXX`).
fn errors_words(errors: &[Uncopied]) -> String {
    let each: Vec<String> = errors
        .iter()
        .map(|error| match error {
            Uncopied::Entry(src, dst, why) => format!("({src:?}, {dst:?}, {why:?})"),
            Uncopied::Same(why) => format!("{why:?}"),
        })
        .collect();
    format!("[{}]", each.join(", "))
}

/// Rust's `io::Error` words for `path`.
fn why(error: &std::io::Error, path: &Path) -> String {
    os_error(error, path).1
}

/// What a file's copy raised (`copy2`'s): an OSError's words, or a
/// SameFileError's, which `_copytree` takes otherwise.
enum Failed {
    Os(String),
    Same(String),
}

/// An entry of a directory as `os.scandir` gives it, a `DirEntry`: its
/// path, the type that the directory gives it, and its stat, following a
/// link, once taken (`DirEntry.stat`'s cache).
struct Entry {
    path: PathBuf,
    symlink: bool,
    dir_by_type: bool,
    stat: Option<std::fs::Metadata>,
}

impl Entry {
    /// Its stat, following a link, taken once and kept.
    fn stat(&mut self) -> std::io::Result<std::fs::Metadata> {
        if let Some(stat) = &self.stat {
            return Ok(stat.clone());
        }
        let stat = std::fs::metadata(&self.path)?;
        self.stat = Some(stat.clone());
        Ok(stat)
    }

    /// Whether it is a directory, as `DirEntry.is_dir` tells: by its type,
    /// but of a link by its stat, which it keeps; not where that fails.
    fn is_dir(&mut self) -> bool {
        if self.symlink {
            self.stat().is_ok_and(|stat| stat.is_dir())
        } else {
            self.dir_by_type
        }
    }
}

/// The stat of `path`, a directory's or a file's source as `copystat`
/// takes it: an entry's kept stat (`Entry.stat`), or the path's.
enum Source<'a> {
    Entry(&'a mut Entry),
    Path(&'a Path),
}

impl Source<'_> {
    fn path(&self) -> &Path {
        match self {
            Source::Entry(entry) => &entry.path,
            Source::Path(path) => path,
        }
    }

    fn stat(&mut self) -> std::io::Result<std::fs::Metadata> {
        match self {
            Source::Entry(entry) => entry.stat(),
            Source::Path(path) => std::fs::metadata(path),
        }
    }
}

/// Copies the entry `src`'s file to `dst` as `shutil.copy2` copies it:
/// into `dst` where it is a directory, by `src`'s name; its bytes
/// (`copyfile`), then its mode, times and extended attributes
/// (`copystat`).
fn copy2(src: &mut Entry, dst: &Path) -> Result<(), Failed> {
    let into;
    let dst = if std::fs::metadata(dst).is_ok_and(|stat| stat.is_dir()) {
        into = dst.join(src.path.file_name().unwrap_or_default());
        &into
    } else {
        dst
    };
    copy_entry(src, dst)?;
    copystat(&mut Source::Entry(src), dst).map_err(Failed::Os)
}

/// Copies the entry `src`'s bytes to `dst` as `shutil.copyfile` copies
/// them: the SameFileError of a `dst` that is `src`'s file, by their stats,
/// `src`'s kept; the SpecialFileError of either that is a named pipe; then
/// `src` opened, `dst` opened anew, and the bytes copied as the platform's
/// CPython copies them (`fastcopy`), or, where that gives up, read and
/// written as `copyfileobj` copies them, a failure there in its errno's
/// words alone.
fn copy_entry(src: &mut Entry, dst: &Path) -> Result<(), Failed> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    let target = std::fs::metadata(dst);
    if let (Ok(source), Ok(target)) = (src.stat(), &target)
        && source.dev() == target.dev()
        && source.ino() == target.ino()
    {
        return Err(Failed::Same(format!(
            "{} and {} are the same file",
            src.path.display(),
            dst.display()
        )));
    }
    let piped = |stat: std::io::Result<std::fs::Metadata>, path: &Path| match stat {
        Ok(stat) if stat.file_type().is_fifo() => Err(Failed::Os(format!(
            "`{}` is a named pipe",
            String::from_utf8_lossy(path.as_os_str().as_encoded_bytes())
        ))),
        _ => Ok(()),
    };
    piped(src.stat(), &src.path.clone())?;
    piped(target, dst)?;
    let mut from = std::fs::File::open(&src.path).map_err(|e| Failed::Os(why(&e, &src.path)))?;
    let mut to = std::fs::File::create(dst).map_err(|e| {
        if e.raw_os_error() == Some(libc::EISDIR) && std::fs::symlink_metadata(dst).is_err() {
            Failed::Os(format!("Directory does not exist: {}", dst.display()))
        } else {
            Failed::Os(why(&e, dst))
        }
    })?;
    match fastcopy(&from, &to, &src.path, dst) {
        Ok(()) => return Ok(()),
        Err(Some(said)) => return Err(Failed::Os(said)),
        Err(None) => {}
    }
    std::io::copy(&mut from, &mut to)
        .map(|_| ())
        .map_err(|e| Failed::Os(e.to_string()))
}

/// The bytes of `from`, `src`'s, copied to `to`, `dst`'s, as CPython's
/// `copyfile` copies them first on Linux: by sendfile(2), until it learns
/// that the system can't (`fastcopy_sendfile`). A failure's OSError of
/// both files' names (`Some`), or None where it gives up, for
/// `copyfileobj`.
#[cfg(target_os = "linux")]
fn fastcopy(
    from: &std::fs::File,
    to: &std::fs::File,
    src: &Path,
    dst: &Path,
) -> Result<(), Option<String>> {
    if !USE_SENDFILE.load(std::sync::atomic::Ordering::Relaxed) {
        return Err(None);
    }
    fastcopy_sendfile(from, to, src, dst)
}

/// `fastcopy` on macOS, as `_fastcopy_fcopyfile` copies the bytes: by
/// fcopyfile(3) of the data, giving up where it refuses them (EINVAL,
/// ENOTSUP), any other failure its OSError of both files' names.
#[cfg(target_os = "macos")]
fn fastcopy(
    from: &std::fs::File,
    to: &std::fs::File,
    src: &Path,
    dst: &Path,
) -> Result<(), Option<String>> {
    use std::os::fd::AsRawFd;
    // SAFETY: two open descriptors, and no state of the copy's.
    let done = unsafe {
        libc::fcopyfile(
            from.as_raw_fd(),
            to.as_raw_fd(),
            std::ptr::null_mut(),
            libc::COPYFILE_DATA,
        )
    };
    if done == 0 {
        return Ok(());
    }
    let error = errno();
    if matches!(error.raw_os_error(), Some(libc::EINVAL | libc::ENOTSUP)) {
        return Err(None);
    }
    Err(Some(format!(
        "{error}: {} -> {}",
        src.display(),
        dst.display()
    )))
}

/// `fastcopy` elsewhere, where CPython's `copyfile` has no fast copy: none,
/// for `copyfileobj`.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn fastcopy(
    _: &std::fs::File,
    _: &std::fs::File,
    _: &Path,
    _: &Path,
) -> Result<(), Option<String>> {
    Err(None)
}

/// Whether `copyfile` sends a file's bytes by sendfile(2), until it learns
/// that the system can't, as shutil's `_USE_CP_SENDFILE` is.
#[cfg(target_os = "linux")]
static USE_SENDFILE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// One sendfile(2) of up to `count` bytes of `from` at `offset` to `to`,
/// as `os.sendfile` makes it: how many it sent, or -1 of its errno.
#[cfg(target_os = "linux")]
type SendFile = fn(libc::c_int, libc::c_int, libc::off_t, usize) -> isize;

#[cfg(target_os = "linux")]
fn sendfile(to: libc::c_int, from: libc::c_int, offset: libc::off_t, count: usize) -> isize {
    let mut at = offset;
    // SAFETY: two open descriptors and an offset of the call's own.
    unsafe { libc::sendfile(to, from, &mut at, count) }
}

#[cfg(target_os = "linux")]
thread_local! {
    /// The sendfile that `fastcopy_sendfile` makes, which a test stands
    /// in for.
    static SENDFILE: std::cell::Cell<SendFile> = const { std::cell::Cell::new(sendfile) };
}

/// The bytes of `from`, `src`'s, sent to `to`, `dst`'s, as shutil's
/// `_fastcopy_sendfile` sends them: by blocks of the file's size, at least
/// 8 MiB, to its end; a failure's OSError of both files' names (`Some`),
/// but None where it gives up, for `copyfileobj`: sendfile unknown between
/// files (ENOTSOCK), from then on, or a failure of the first call that sent
/// nothing, other than a full device (ENOSPC).
#[cfg(target_os = "linux")]
fn fastcopy_sendfile(
    from: &std::fs::File,
    to: &std::fs::File,
    src: &Path,
    dst: &Path,
) -> Result<(), Option<String>> {
    use std::os::fd::AsRawFd;
    let blocksize = match from.metadata() {
        Ok(stat) => usize::try_from(stat.len())
            .unwrap_or(usize::MAX)
            .max(1 << 23),
        Err(_) => 1 << 27,
    };
    let send = SENDFILE.with(std::cell::Cell::get);
    let mut offset: libc::off_t = 0;
    loop {
        let sent = send(to.as_raw_fd(), from.as_raw_fd(), offset, blocksize);
        if sent == 0 {
            return Ok(());
        }
        if sent > 0 {
            offset += sent as libc::off_t;
            continue;
        }
        let error = errno();
        let code = error.raw_os_error();
        let said = format!("{error}: {} -> {}", src.display(), dst.display());
        if code == Some(libc::ENOTSOCK) {
            USE_SENDFILE.store(false, std::sync::atomic::Ordering::Relaxed);
            return Err(None);
        }
        if code == Some(libc::ENOSPC) {
            return Err(Some(said));
        }
        // SAFETY: an open descriptor's position, which lseek moves not.
        if offset == 0 && unsafe { libc::lseek(to.as_raw_fd(), 0, libc::SEEK_CUR) } == 0 {
            return Err(None);
        }
        return Err(Some(said));
    }
}

/// A path as the C string that a system call takes, or Python's
/// ValueError's words of one of a NUL.
fn c_path(path: &Path) -> Result<std::ffi::CString, String> {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|_| "embedded null byte".to_string())
}

/// The errno of the last failed system call.
fn errno() -> std::io::Error {
    std::io::Error::last_os_error()
}

/// `src`'s mode, times and extended attributes set on `dst`, as
/// `shutil.copystat` sets them: of `src`'s stat, an entry's kept, its times
/// by `dst`'s path, as `os.utime` sets them, then its extended attributes
/// on Linux (`_copyxattr`, which CPython has only where `os.listxattr`
/// is), then its mode, then on macOS its flags (`chflags`, where the stat
/// has `st_flags`), what the file system can't hold of them left out.
fn copystat(src: &mut Source, dst: &Path) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let metadata = src.stat().map_err(|e| why(&e, src.path()))?;
    let times = [
        libc::timespec {
            tv_sec: metadata.atime(),
            tv_nsec: metadata.atime_nsec(),
        },
        libc::timespec {
            tv_sec: metadata.mtime(),
            tv_nsec: metadata.mtime_nsec(),
        },
    ];
    let path = c_path(dst)?;
    // SAFETY: `path` is a NUL-ended path and `times` two timespecs, which
    // utimensat reads alone.
    let done = unsafe { libc::utimensat(libc::AT_FDCWD, path.as_ptr(), times.as_ptr(), 0) };
    if done != 0 {
        return Err(why(&errno(), dst));
    }
    #[cfg(target_os = "linux")]
    copyxattr(src.path(), dst)?;
    std::fs::set_permissions(dst, metadata.permissions()).map_err(|e| why(&e, dst))?;
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt as _;
        // SAFETY: `path` is a NUL-ended path, which chflags reads alone.
        let done = unsafe { libc::chflags(path.as_ptr(), metadata.st_flags()) };
        if done != 0 {
            let error = errno();
            if !matches!(error.raw_os_error(), Some(libc::EOPNOTSUPP | libc::ENOTSUP)) {
                return Err(why(&error, dst));
            }
        }
    }
    Ok(())
}

/// The bytes that `call` fills of a buffer of the size that it asks for
/// (`call` of none), as `os.listxattr` and `os.getxattr` take them: asked
/// again where they grew meanwhile (ERANGE); the errno where it fails.
#[cfg(target_os = "linux")]
fn sized(call: &dyn Fn(&mut [u8]) -> isize) -> std::io::Result<Vec<u8>> {
    loop {
        let wanted = call(&mut []);
        if wanted < 0 {
            return Err(errno());
        }
        let mut found = vec![0u8; wanted as usize];
        if found.is_empty() {
            return Ok(found);
        }
        let size = call(&mut found);
        if size >= 0 {
            found.truncate(size as usize);
            return Ok(found);
        }
        let error = errno();
        if error.raw_os_error() != Some(libc::ERANGE) {
            return Err(error);
        }
    }
}

/// `src`'s extended attributes set on `dst`, as `shutil._copyxattr` sets
/// them on Linux, following links: none where `src` holds none it can list
/// (ENOTSUP, ENODATA, EINVAL); each that can't be read or set left out
/// where Python leaves out its errno (EPERM, ENOTSUP, ENODATA, EINVAL,
/// EACCES); any other error's words, of the path that failed.
#[cfg(target_os = "linux")]
fn copyxattr(src: &Path, dst: &Path) -> Result<(), String> {
    let (from, to) = (c_path(src)?, c_path(dst)?);
    let errno_of = |error: &std::io::Error, of: &[i32]| {
        error.raw_os_error().is_some_and(|code| of.contains(&code))
    };
    // SAFETY: each call fills at most the buffer's length of bytes, or
    // asks its size of a buffer of none.
    let names = sized(&|buffer: &mut [u8]| unsafe {
        libc::listxattr(from.as_ptr(), buffer.as_mut_ptr().cast(), buffer.len())
    });
    let names = match names {
        Ok(names) => names,
        Err(error) if errno_of(&error, &[libc::ENOTSUP, libc::ENODATA, libc::EINVAL]) => {
            return Ok(());
        }
        Err(error) => return Err(why(&error, src)),
    };
    for name in names.split(|&b| b == 0).filter(|name| !name.is_empty()) {
        let name = std::ffi::CString::new(name).map_err(|_| "embedded null byte".to_string())?;
        // SAFETY: as `names`'.
        let value = sized(&|buffer: &mut [u8]| unsafe {
            libc::getxattr(
                from.as_ptr(),
                name.as_ptr(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
            )
        });
        let set = value.map_err(|error| (error, src)).and_then(|value| {
            // SAFETY: `value` holds the value's bytes, of its length.
            let done = unsafe {
                libc::setxattr(
                    to.as_ptr(),
                    name.as_ptr(),
                    value.as_ptr().cast(),
                    value.len(),
                    0,
                )
            };
            if done == 0 {
                Ok(())
            } else {
                Err((errno(), dst))
            }
        });
        if let Err((error, path)) = set
            && !errno_of(
                &error,
                &[
                    libc::EPERM,
                    libc::ENOTSUP,
                    libc::ENODATA,
                    libc::EINVAL,
                    libc::EACCES,
                ],
            )
        {
            return Err(why(&error, path));
        }
    }
    Ok(())
}

/// Copies the tree at `src` into `dst`, as `shutil.copytree(src, dst,
/// dirs_exist_ok=True)` copies it (`copytree_into`); the shutil.Error of
/// what couldn't be copied.
pub fn copytree(src: &Path, dst: &Path) -> Result<(), (&'static str, String)> {
    let errors = copytree_into(&mut Source::Path(src), dst)?;
    if errors.is_empty() {
        Ok(())
    } else {
        Err(("shutil.Error", errors_words(&errors)))
    }
}

/// `copytree`'s copy of `src` into `dst`, as `shutil._copytree` copies it,
/// what it couldn't copy: `src` listed (`os.scandir`), its OSError where it
/// can't be; `dst` made where it isn't, its OSError where it can't be;
/// each entry, in the order that the directory lists it, a link's target's
/// as its own, copied (`copy2`), a directory's tree in turn, what fails
/// each one's error; then the directory's mode, times and extended
/// attributes (`copystat`), of its entry's kept stat.
fn copytree_into(src: &mut Source, dst: &Path) -> Result<Errors, (&'static str, String)> {
    let listed = src.path().to_path_buf();
    let mut entries: Vec<Entry> = Vec::new();
    for found in std::fs::read_dir(&listed).map_err(|e| os_error(&e, &listed))? {
        let found = found.map_err(|e| os_error(&e, &listed))?;
        let kind = found.file_type().map_err(|e| os_error(&e, &found.path()))?;
        entries.push(Entry {
            path: found.path(),
            symlink: kind.is_symlink(),
            dir_by_type: kind.is_dir(),
            stat: None,
        });
    }
    std::fs::create_dir_all(dst).map_err(|e| os_error(&e, dst))?;
    let mut errors = Errors::new();
    for mut entry in entries {
        let to = dst.join(entry.path.file_name().unwrap_or_default());
        if entry.symlink
            && let Err(e) = std::fs::read_link(&entry.path)
        {
            errors.push(Uncopied::Entry(
                entry.path.display().to_string(),
                to.display().to_string(),
                why(&e, &entry.path),
            ));
            continue;
        }
        if entry.is_dir() {
            let (from, into) = (entry.path.display().to_string(), to.display().to_string());
            match copytree_into(&mut Source::Entry(&mut entry), &to) {
                Ok(inner) => errors.extend(inner),
                Err(raised) => errors.push(Uncopied::Entry(from, into, raised.1)),
            }
        } else {
            match copy2(&mut entry, &to) {
                Ok(()) => {}
                Err(Failed::Os(said)) => {
                    errors.push(Uncopied::Entry(
                        entry.path.display().to_string(),
                        to.display().to_string(),
                        said,
                    ));
                }
                Err(Failed::Same(said)) => errors.push(Uncopied::Same(said)),
            }
        }
    }
    if let Err(said) = copystat(src, dst) {
        errors.push(Uncopied::Entry(
            src.path().display().to_string(),
            dst.display().to_string(),
            said,
        ));
    }
    Ok(errors)
}

/// The file at `src` copied to `dst`, as `shutil.copyfile` copies it: the
/// SameFileError of one file, the SpecialFileError of a named pipe, and
/// the OSError of each file that can't be opened, the source's first.
pub fn copyfile(src: &Path, dst: &Path) -> Result<(), (&'static str, String)> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    if let (Ok(a), Ok(b)) = (std::fs::metadata(src), std::fs::metadata(dst))
        && (a.dev(), a.ino()) == (b.dev(), b.ino())
    {
        return Err((
            "shutil.SameFileError",
            format!("{} and {} are the same file", src.display(), dst.display()),
        ));
    }
    for path in [src, dst] {
        if std::fs::metadata(path).is_ok_and(|m| m.file_type().is_fifo()) {
            return Err((
                "shutil.SpecialFileError",
                format!("`{}` is a named pipe", path.display()),
            ));
        }
    }
    let bytes = std::fs::read(src).map_err(|error| os_error(&error, src))?;
    std::fs::write(dst, bytes).map_err(|error| os_error(&error, dst))
}

#[cfg(test)]
#[path = "shutil_tests.rs"]
mod tests;
