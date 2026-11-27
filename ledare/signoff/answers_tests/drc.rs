//! The DRC test, as answers_reading.py's `check_drc` judged its report: by
//! what the target lists for `drc` and for each hazard of the catalogue,
//! under its key, which it tells by the PDK's answers, its descriptor's and
//! its sign-off file's, read by the PDK's name from the program's runfiles
//! as pdk.py's `load` and signoff.py's `load` read them; and by the package
//! guidelines that the block declines.

use std::io::Write;
use std::path::{Path, PathBuf};

use answers_reading::{
    DRC, Items, Known, deck_name, describe_antenna, describe_drc_rule, drc_finding, drc_problems,
};
use buffa::{DecodeOptions, Message};
use buffa_descriptor::reflect::DynamicMessage;
use drc_report_rust_proto::ledare::DrcReport;
use exceptions_rust_proto::ledare::GuidelineDeclines;
use listing::{Bytes, Dict};
use pdk_rust_proto::ledare::Pdk;
use python_os::{fs_repr, os_error};
use report_rust_proto::ledare::SignoffReport;
use signoff_rust_proto::ledare::Signoff;
use tests_program::command::Arguments;
use tests_program::files::{
    Raised, an_os_error, bytes_of, coded, listing_failure, print, read_report, reader, runfile,
    words, write_report,
};

#[cfg(test)]
#[path = "drc_tests.rs"]
mod tests;

/// The descriptors of the reports that the program writes, of their files
/// and of those that they import, which it writes them by.
pub(crate) static DESCRIPTORS: &[u8] = include_bytes!(env!("ANSWERS_REPORT_DESCRIPTORS"));

/// A file of the program's runfiles that a PDK's name names, refused in
/// `missing`'s words where the runfiles don't hold it, as pdk.py and
/// signoff.py refused theirs.
fn pdk_file(rlocation: &str, missing: String) -> Result<PathBuf, Raised> {
    runfile(rlocation).map_err(|raised| {
        if raised.class == "FileNotFoundError"
            && raised.words == format!("{rlocation} is not in the runfiles")
        {
            Raised::new("FileNotFoundError", missing)
        } else {
            raised
        }
    })
}

/// The DecodeError of bytes that aren't a `ledare.<name>`, in protobuf's
/// words.
fn undecoded(name: &str) -> Raised {
    Raised::new(
        "google.protobuf.message.DecodeError",
        format!("Error parsing message with type 'ledare.{name}'"),
    )
}

/// The known fields of `bytes`, a `ledare.<name>`, as Python's protobuf
/// reads them (`report_files::known_fields`), so that no field of another
/// number or wire type than its own reaches what reads them; the
/// DecodeError where upb refuses them.
fn known(bytes: &[u8], name: &str) -> Result<Vec<u8>, Raised> {
    report_files::known_fields(DESCRIPTORS, &format!("ledare.{name}"), bytes)
        .map_err(|_| undecoded(name))
}

/// A message of `bytes`, a `ledare.<name>`, of its known fields alone
/// (`known`), as Python's protobuf reads it; the DecodeError where it
/// refuses them.
fn decoded<M: Message + Default>(bytes: &[u8], name: &str) -> Result<M, Raised> {
    DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(&known(bytes, name)?)
        .map_err(|_| undecoded(name))
}

/// The PDK's whole catalogue of answers, as signoff.py's `load` gives it
/// of `pdk.load(name)`: its descriptor's answers, `_main/ledare/pdk/
/// <name>.binpb`, and the sign-off file of the name that the descriptor
/// gives (`pdk.name`), `<its name>_signoff.binpb`, each of its known fields
/// alone, merged, as the descriptor's fields of `DescriptorSignoff` are
/// `Signoff`'s of the same numbers; the PdkError of a sign-off file that
/// answers one of them. The catalogue's bytes, which catalogue.rs reads,
/// and its message.
fn answers(name: &str) -> Result<(Vec<u8>, Signoff), Raised> {
    let path = format!("_main/ledare/pdk/{name}.binpb");
    let missing = format!("{path} is not in the runfiles; is the PDK a dependency?");
    let descriptor: Pdk = decoded(&bytes_of(&pdk_file(&path, missing)?)?, "Pdk")?;
    let name = descriptor.name.as_str();
    let path = format!("_main/ledare/pdk/{name}_signoff.binpb");
    let missing = format!(
        "{path}, compiled from ledare/pdk/{name}_signoff.txtpb, is not in the runfiles; \
         {name}'s sign-off file is //ledare/pdk:{name}_signoff's"
    );
    let file_bytes = known(&bytes_of(&pdk_file(&path, missing)?)?, "Signoff")?;
    let file: Signoff = decoded(&file_bytes, "Signoff")?;
    signoff_file::whole(&descriptor, &file)
        .map_err(|raised| Raised::new(&raised.class.traceback(), raised.words))?;
    let mut whole = descriptor
        .signoff
        .as_option()
        .map(Message::encode_to_vec)
        .unwrap_or_default();
    whole.extend_from_slice(&file_bytes);
    let merged: Signoff = decoded(&whole, "Signoff")?;
    Ok((whole, merged))
}

/// What a copy of a tree couldn't copy (`_copytree`'s errors): each
/// entry's source and its copy, by their reprs, and why; or, of a
/// SameFileError, which `errors.extend` takes as a str, each of its words'
/// characters.
#[derive(Debug, PartialEq)]
enum Uncopied {
    Entry(String, String, String),
    Character(String),
}

/// Python's repr of a path's str.
fn repr_of(path: &Path) -> String {
    fs_repr(path.as_os_str().as_encoded_bytes())
}

type Errors = Vec<Uncopied>;

/// Python's `str` of `errors`, as `shutil.Error` writes its list.
fn errors_words(errors: &[Uncopied]) -> String {
    let each: Vec<String> = errors
        .iter()
        .map(|error| match error {
            Uncopied::Entry(src, dst, why) => {
                format!("({src}, {dst}, {})", python_format::repr(why))
            }
            Uncopied::Character(character) => python_format::repr(character),
        })
        .collect();
    format!("[{}]", each.join(", "))
}

/// Python's OSError words of `error`, of `path`.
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

    /// Its name's repr in a `DirEntry`'s, `<DirEntry 'name'>`.
    fn repr(&self) -> String {
        let name = self.path.file_name().unwrap_or_default();
        format!("<DirEntry {}>", fs_repr(name.as_encoded_bytes()))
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

    /// Its repr in `_copytree`'s errors: a `DirEntry`'s, or the `Path`'s
    /// that the test gives `copytree`.
    fn repr(&self) -> String {
        match self {
            Source::Entry(entry) => entry.repr(),
            Source::Path(path) => format!("PosixPath({})", repr_of(path)),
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
    copyfile(src, dst)?;
    copystat(&mut Source::Entry(src), dst).map_err(Failed::Os)
}

/// Copies the entry `src`'s bytes to `dst` as `shutil.copyfile` copies
/// them: the SameFileError of a `dst` that is `src`'s file, by their stats,
/// `src`'s kept; the SpecialFileError of either that is a named pipe; then
/// `src` opened, `dst` opened anew, and the bytes copied as the platform's
/// CPython copies them (`fastcopy`), or, where that gives up, read and
/// written as `copyfileobj` copies them, a failure there in its errno's
/// words alone.
fn copyfile(src: &mut Entry, dst: &Path) -> Result<(), Failed> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    let target = std::fs::metadata(dst);
    if let (Ok(source), Ok(target)) = (src.stat(), &target)
        && source.dev() == target.dev()
        && source.ino() == target.ino()
    {
        return Err(Failed::Same(format!(
            "{} and {} are the same file",
            src.repr(),
            fs_repr(dst.as_os_str().as_encoded_bytes())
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
        .map_err(|e| Failed::Os(tests_program::files::os_error_of(&e).words))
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
        "{}: {} -> {}",
        tests_program::files::os_error_of(&error).words,
        repr_of(src),
        repr_of(dst)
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
        let said = format!(
            "{}: {} -> {}",
            tests_program::files::os_error_of(&error).words,
            repr_of(src),
            repr_of(dst)
        );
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
fn copytree(src: &Path, dst: &Path) -> Result<(), Raised> {
    let dst_repr = format!("PosixPath({})", repr_of(dst));
    let errors = copytree_into(&mut Source::Path(src), dst, dst_repr)?;
    if errors.is_empty() {
        Ok(())
    } else {
        Err(Raised::new("shutil.Error", errors_words(&errors)))
    }
}

/// `copytree`'s copy of `src` into `dst`, as `shutil._copytree` copies it,
/// what it couldn't copy: `src` listed (`os.scandir`), its OSError where it
/// can't be; `dst` made where it isn't, its OSError where it can't be;
/// each entry, in the order that the directory lists it, a link's target's
/// as its own, copied (`copy2`), a directory's tree in turn, what fails
/// each one's error; then the directory's mode, times and extended
/// attributes (`copystat`), of its entry's kept stat.
/// `dst_repr` is `dst`'s in the errors, of a `Path` or a str.
fn copytree_into(src: &mut Source, dst: &Path, dst_repr: String) -> Result<Errors, Raised> {
    let listed = src.path().to_path_buf();
    let mut entries: Vec<Entry> = Vec::new();
    for found in std::fs::read_dir(&listed).map_err(|e| Raised::from(os_error(&e, &listed)))? {
        let found = found.map_err(|e| Raised::from(os_error(&e, &listed)))?;
        let kind = found
            .file_type()
            .map_err(|e| Raised::from(os_error(&e, &found.path())))?;
        entries.push(Entry {
            path: found.path(),
            symlink: kind.is_symlink(),
            dir_by_type: kind.is_dir(),
            stat: None,
        });
    }
    std::fs::create_dir_all(dst).map_err(|e| Raised::from(os_error(&e, dst)))?;
    let mut errors = Errors::new();
    for mut entry in entries {
        let to = dst.join(entry.path.file_name().unwrap_or_default());
        if entry.symlink
            && let Err(e) = std::fs::read_link(&entry.path)
        {
            errors.push(Uncopied::Entry(
                repr_of(&entry.path),
                repr_of(&to),
                why(&e, &entry.path),
            ));
            continue;
        }
        if entry.is_dir() {
            let (from, into) = (repr_of(&entry.path), repr_of(&to));
            match copytree_into(&mut Source::Entry(&mut entry), &to, into.clone()) {
                Ok(inner) => errors.extend(inner),
                Err(raised) => errors.push(Uncopied::Entry(from, into, raised.words)),
            }
        } else {
            match copy2(&mut entry, &to) {
                Ok(()) => {}
                Err(Failed::Os(said)) => {
                    errors.push(Uncopied::Entry(repr_of(&entry.path), repr_of(&to), said));
                }
                Err(Failed::Same(said)) => errors.extend(
                    said.chars()
                        .map(|character| Uncopied::Character(character.to_string())),
                ),
            }
        }
    }
    if let Err(said) = copystat(src, dst) {
        errors.push(Uncopied::Entry(src.repr(), dst_repr, said));
    }
    Ok(errors)
}

/// The rules that KLayout's deck checked, of its report at `lyrdb`, as
/// klayout_report.py's `read_klayout_categories` reads them: the OSError of
/// a file that can't be opened, as ElementTree's `parse` opens it first,
/// then the ParseError of one that isn't such a report.
fn checked_rules(lyrdb: &Path) -> Result<Vec<String>, Raised> {
    bytes_of(lyrdb)?;
    klayout_report::read_categories(lyrdb)
        .map_err(|why| Raised::new("xml.etree.ElementTree.ParseError", why))
}

/// Whether the file at `path` exists, as `Path.exists` asks it.
fn exists(path: &Path) -> Result<bool, Raised> {
    python_runfiles::exists(path).map_err(Raised::from)
}

/// The package guidelines that the block declines, of its extracted
/// `GuidelineDeclines` files (guidelines.py's `listed_declines`): by
/// guideline, its outputs' counts and why, the ValueError of a file that
/// can't be read or doesn't decode, and of the crate's refusal.
fn listed_declines(paths: &[&str]) -> Result<Vec<guidelines::Decline>, Raised> {
    let mut found: Vec<guidelines::Decline> = Vec::new();
    for path in paths {
        let unread = |raised: Raised| {
            if an_os_error(&raised.class) {
                Raised::new(
                    "ValueError",
                    format!(
                        "cannot read GuidelineDeclines from {path}: {}",
                        raised.words
                    ),
                )
            } else {
                raised
            }
        };
        let resolved = runfile(path).map_err(unread)?;
        let raw = bytes_of(&resolved).map_err(unread)?;
        let message: GuidelineDeclines = decoded(&raw, "GuidelineDeclines").map_err(|e| {
            Raised::new(
                "ValueError",
                format!(
                    "corrupt GuidelineDeclines in {}: {}",
                    resolved.display(),
                    e.words
                ),
            )
        })?;
        let earlier: Vec<&str> = found.iter().map(|(name, _, _)| name.as_str()).collect();
        let read = guidelines::declines(path.as_bytes(), &message.declines, &earlier)
            .map_err(|said| Raised::new("ValueError", words(&said)))?;
        // Each new: the crate refuses a guideline that an earlier file
        // declines, where guidelines.py's dict would have taken it again.
        found.extend(read);
    }
    Ok(found)
}

/// The DRC test (`check_drc`): the report that its action wrote, by what
/// the target lists for `drc` and for each hazard of the catalogue, each
/// under its key, and by the package guidelines that it declines.
/// The PDK's whole catalogue of answers, of `pdk` (`answers`), as the
/// catalogue's crate reads it, and as a message.
pub(crate) fn catalogue_of(pdk: &str) -> Result<(DynamicMessage, Signoff), Raised> {
    let (catalogue_bytes, whole) = answers(pdk)?;
    let catalogue = catalogue::read(&catalogue_bytes).ok_or_else(|| {
        Raised::new(
            "google.protobuf.message.DecodeError",
            "Error parsing message with type 'ledare.Signoff'",
        )
    })?;
    Ok((catalogue, whole))
}

/// What the target lists of `checks`, of the `--listed` arguments, as
/// listing.py's `listed` reads them, by key, then item.
pub(crate) fn known_of(args: &Arguments, checks: &[&str]) -> Result<Known, Raised> {
    let listed_arguments = args.all("--listed");
    let mut read = reader();
    let (entries, _) =
        listing::listed(&coded(&listed_arguments), checks, &mut read).map_err(listing_failure)?;
    // Each key's items, as `{key: items ... if items}` keeps them: a key of
    // none reads as one that isn't listed, so it is kept as it is.
    let mut listed: Known = Dict::new();
    for (key, items) in &entries.items {
        let mut kept: Items = Dict::new();
        for (item, entry) in &items.items {
            kept.set(item, (entry.why.as_bytes().to_vec(), entry.at_most));
        }
        listed.set(key, kept);
    }
    Ok(listed)
}

pub fn drc(args: &Arguments, outputs: &Path, out: &mut dyn Write) -> Result<bool, Raised> {
    let report: DrcReport = read_report(
        DESCRIPTORS,
        args.one("--report"),
        "DrcReport",
        |r: &DrcReport| r.cell.as_str(),
    )?;
    let (catalogue, whole) = catalogue_of(&report.pdk)?;
    let mut checks: Vec<&str> = vec![DRC];
    checks.extend(
        catalogue::hazards(&catalogue)
            .iter()
            .map(|(hazard, _)| *hazard),
    );
    let listed = known_of(args, &checks)?;
    write_report(
        DESCRIPTORS,
        &report,
        "DrcReport",
        &outputs.join("drc_report.txtpb"),
        out,
    )?;
    copytree(&runfile(args.one("--files"))?, &outputs.join("drc"))?;
    let lyrdb = outputs.join("drc").join("drc.lyrdb");
    let held = exists(&lyrdb)?;
    let checked = if held {
        checked_rules(&lyrdb)?
    } else {
        Vec::new()
    };
    print(
        out,
        &format!(
            "DRC of {} on {}: {} violation(s)",
            report.cell, report.pdk, report.violations
        ),
    )?;
    let decked = catalogue::decked(&catalogue);
    for deck in &report.decks {
        let kind = deck_name(deck.kind.to_i32()).map_err(answers_raised)?;
        let mut named = vec![kind, deck.deck.as_str()];
        named.extend(deck.options.iter().map(String::as_str));
        print(out, &format!("  {}: {}", named.join(" "), deck.violations))?;
        for rule in &deck.rules {
            let finding = drc_finding(&decked, deck, rule).map_err(answers_raised)?;
            let said = describe_drc_rule(
                finding.key.as_bytes(),
                finding.item.as_bytes(),
                rule,
                &listed,
            );
            print(out, &format!("    {}", words(&said)))?;
            // Magic's antenna check's, under the rule of their plane.
            for violation in &deck.antennas {
                if rule.description
                    == format!("Antenna violation detected at plane {}", violation.plane)
                {
                    print(out, &format!("            {}", describe_antenna(violation)))?;
                }
            }
        }
    }
    if report.violations != 0 && held {
        print(
            out,
            "Where each violation is: drc/drc.lyrdb in the test's outputs",
        )?;
    }
    let checked: Vec<&[u8]> = checked.iter().map(|rule| rule.as_bytes()).collect();
    let mut problems: Vec<Bytes> = drc_problems(&report, &decked, &listed, &checked)
        .map_err(answers_raised)?
        .into_iter()
        .flat_map(|(_, found)| found)
        .collect();
    // The package's guideline IDs that Ledare's checks judge, the PDK's.
    let package = whole
        .package_guidelines
        .as_option()
        .cloned()
        .unwrap_or_default();
    let matched: Vec<&[u8]> = package
        .matched_cuts
        .iter()
        .map(|item| item.guideline.as_bytes())
        .collect();
    let accepted = listed_declines(&args.all("--listed-guidelines"))?;
    let mut judged = matched.clone();
    judged.extend(package.redundant_cuts.iter().map(|id| id.as_bytes()));
    let signoff_report = args.one("--signoff-report");
    let signoff: Option<SignoffReport> = if signoff_report.is_empty() {
        None
    } else {
        Some(read_report(
            DESCRIPTORS,
            signoff_report,
            "SignoffReport",
            |r: &SignoffReport| r.cell.as_str(),
        )?)
    };
    let pinned: Vec<guidelines::Pinned<'_>> = accepted
        .iter()
        .map(|(name, counts, _)| {
            (
                name.as_bytes(),
                counts
                    .iter()
                    .map(|(output, count)| (output.as_bytes(), i64::from(*count)))
                    .collect(),
            )
        })
        .collect();
    let relaxed: Vec<&[u8]> = package
        .relaxed_widths
        .iter()
        .map(|id| id.as_bytes())
        .collect();
    let pads: Vec<&[u8]> = package.end_pads.iter().map(|id| id.as_bytes()).collect();
    problems.extend(
        guidelines::problems(
            &report,
            &pinned,
            guidelines::Package {
                judged: &judged,
                matched: &matched,
                relaxed_widths: &relaxed,
                end_pads: &pads,
            },
            signoff.as_ref(),
        )
        .map_err(|said| Raised::new("ValueError", said))?,
    );
    if !problems.is_empty() {
        print(out, "\nThe DRC check fails:")?;
        for problem in &problems {
            print(out, &format!("  {}", words(problem)))?;
        }
    }
    Ok(problems.is_empty())
}

/// What the answers' crate raised, as the Python raised it.
pub(crate) fn answers_raised(raised: answers_reading::Raised) -> Raised {
    Raised::new(raised.class, words(&raised.words))
}
