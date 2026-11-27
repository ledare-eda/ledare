//! The program's files as main.py read and wrote them: a path of the
//! command line as `pathlib.Path` took it, its bytes as Python decoded them
//! (`os.fsdecode`), an error of the system's in the class and the words
//! that Python raised, and a file of the program's runfiles, as pdk.py's
//! `_runfile` found it by rules_python's runfiles library.
//!
//! The runfiles are found by python_runfiles.rs's port of rules_python's
//! library (`Runfiles`, `rlocation`, `exists`), which the tests' files
//! share (report_files.rs).

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::Raised;

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;

pub use python_os::{fs_repr, fs_words, os_class, pathlib};
pub use python_runfiles::Runfiles;

/// Python's `OSError` of `error`, of the file at `path`, as `open` raises
/// it (python_os.rs's, which the pool checks' programs share).
pub fn os_error(error: &std::io::Error, path: &Path) -> Raised {
    python_os::os_error(error, path).into()
}

/// The bytes of the file at `path`, as `Path(path).read_bytes()` read them.
pub fn read(path: &OsStr) -> Result<Vec<u8>, Raised> {
    let path = pathlib(path);
    std::fs::read(&path).map_err(|e| os_error(&e, &path))
}

/// `bytes` written to the file at `path`, as `Path(path).write_bytes()`
/// wrote them.
pub fn write(path: &OsStr, bytes: &[u8]) -> Result<(), Raised> {
    let path = pathlib(path);
    std::fs::write(&path, bytes).map_err(|e| os_error(&e, &path))
}

/// The file of the runfiles at `path`, a path under the runfiles' root,
/// as pdk.py's `_runfile` located it, as a `Path` keeps it: where
/// rules_python's `Rlocation` gives it (python_runfiles.rs's `located`),
/// the manifest and the repository mapping read first, and missing where
/// the runfiles don't have it or `Path.exists()` finds no file. `found`
/// locates it where the program finds its own runfiles
/// (`Runfiles::Found`).
pub fn runfile(
    runfiles: &Runfiles,
    path: &OsStr,
    found: impl FnOnce(&OsStr) -> Option<PathBuf>,
) -> Result<PathBuf, Raised> {
    python_runfiles::located(runfiles, path, python_runfiles::MAIN, found)?.ok_or_else(|| {
        Raised::new(
            "FileNotFoundError",
            format!(
                "{} is not in the runfiles; is the PDK a dependency?",
                fs_words(path.as_bytes())
            ),
        )
    })
}
