// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Removes the entries of a `map_directory` template's output directory
//! that no current action declares, which Bazel leaves there when the
//! template's inputs change (stale_results.bzl says why, and how to remove
//! the workaround).
//!
//! Each current request's session is a directory of its own, named by the
//! request's digest, its name less `.binpb`, of its result and its plots
//! (ledare/toolbox/ngspice/solver). It keeps such a directory of each
//! current request and removes every other entry directly in the directory:
//! a file or a symlink, never what a symlink points to, and a directory of
//! no current request with what it holds, following no symlink in it; but
//! not an entry whose name differs from a current one only in case, as on a
//! case-insensitive filesystem it is the current session's own, nor one
//! whose name has the form of the directory that a kernel writes a session
//! in beside the session's ([`is_staging`]), which a kernel running outside
//! a sandbox may be writing as this runs. A directory given as a symlink or
//! that resolves outside `bazel-out`, or an entry that it can't remove or
//! won't, it leaves, and says so.

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::ErrorKind;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::Path;

/// What a removal did: the entries that it removed, by name and sorted, and
/// what it left that it might have removed, and why.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Removal {
    pub removed: Vec<OsString>,
    pub warnings: Vec<String>,
}

/// The current sessions' directories' names: of each line of `listing`, a
/// request's path, as Bazel writes a directory's expansion in a parameter
/// file, its last component less `.binpb`, the request's digest.
fn current(listing: &[u8]) -> HashSet<OsString> {
    listing
        .split(|&byte| byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| {
            let name = line.rsplit(|&byte| byte == b'/').next().unwrap_or(line);
            let name = name.strip_suffix(b".binpb").unwrap_or(name);
            OsString::from_vec(name.to_vec())
        })
        .collect()
}

fn folded(name: &OsStr) -> Vec<u8> {
    name.as_bytes().to_ascii_lowercase()
}

/// Whether `name` has the form of the name of the directory that the
/// kernel writes a session in, beside the session's, before it renames it
/// to the session's (ledare/toolbox/ngspice/solver, `Session::numbered`):
/// `.<pid>-<n>.writing`, a dot, the process's number, a hyphen, a count,
/// `.writing`, both numbers decimal digits without a leading zero, as the
/// kernel spells them. It is the spelling that this recognizes, not the
/// numbers' sizes: a number of more digits than a process's or a count's
/// can be is spared too. The one statement of the form:
/// `kernel_staging_test` runs the kernel and holds the name that it takes
/// to it, as the kernel's own tests hold its numbering.
///
/// The removal never removes such an entry. Where solver actions run
/// without a sandbox (path mapping off and a local strategy), a running
/// kernel writes it in the very directory that the removal reads, and the
/// two may run at once; and one that a kernel which was killed left stays
/// until the output tree is cleaned, which no reader takes for a session
/// (stale_results.bzl says why).
pub fn is_staging(name: &OsStr) -> bool {
    // A number as the kernel writes one: decimal, without a leading zero
    // but of zero itself.
    let number = |digits: &[u8]| {
        !digits.is_empty()
            && digits.iter().all(u8::is_ascii_digit)
            && (digits.len() == 1 || digits[0] != b'0')
    };
    name.as_bytes()
        .strip_prefix(b".")
        .and_then(|rest| rest.strip_suffix(b".writing"))
        .and_then(|rest| {
            let at = rest.iter().position(|&byte| byte == b'-')?;
            Some((&rest[..at], &rest[at + 1..]))
        })
        .is_some_and(|(process, n)| number(process) && number(n))
}

/// Removes every entry of `directory` but the session's directory of each
/// request that `listing` names, where `directory` resolves inside `root`,
/// the tree of Bazel's outputs that holds it (`bazel-out`), as Bazel's
/// actions resolve them: so that a symlink on the way, of `directory` itself
/// or of a directory between it and `root`, leads it nowhere else. Nothing in
/// a build replaces a directory of the tree while it runs, which it doesn't
/// guard against.
///
/// A missing directory has nothing to remove.
pub fn remove_stale(root: &Path, directory: &Path, listing: &[u8]) -> Removal {
    let mut removal = Removal::default();
    let shown = directory.display();
    match fs::symlink_metadata(directory) {
        Err(error) if error.kind() == ErrorKind::NotFound => return removal,
        Err(error) => {
            removal
                .warnings
                .push(format!("{shown}: {error}; removed nothing"));
            return removal;
        }
        Ok(found) if !found.file_type().is_dir() => {
            removal
                .warnings
                .push(format!("{shown} is not a directory; removed nothing"));
            return removal;
        }
        Ok(_) => {}
    }
    let directory = match (fs::canonicalize(root), fs::canonicalize(directory)) {
        (Ok(top), Ok(found)) if found.starts_with(&top) && found != top => found,
        (Ok(top), Ok(found)) => {
            removal.warnings.push(format!(
                "{shown} is {}, outside {}; removed nothing",
                found.display(),
                top.display()
            ));
            return removal;
        }
        (Err(error), _) | (_, Err(error)) => {
            removal
                .warnings
                .push(format!("{shown}: {error}; removed nothing"));
            return removal;
        }
    };
    let directory = directory.as_path();
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) => {
            removal
                .warnings
                .push(format!("{shown}: {error}; removed nothing"));
            return removal;
        }
    };
    let keep = current(listing);
    let keep_folded: HashSet<Vec<u8>> = keep.iter().map(|name| folded(name)).collect();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                removal.warnings.push(format!("{shown}: {error}"));
                continue;
            }
        };
        let name = entry.file_name();
        let path = entry.path();
        if is_staging(&name) {
            removal.warnings.push(format!(
                "left {}, of the form of the directory that a kernel writes a session in, \
                 which a kernel may be writing",
                path.display()
            ));
            continue;
        }
        // The entry's own type: a symlink is a symlink, not what it names.
        let directory = match entry.file_type() {
            Ok(kind) => kind.is_dir(),
            Err(error) => {
                removal
                    .warnings
                    .push(format!("left {}: {error}", path.display()));
                continue;
            }
        };
        if keep.contains(&name) {
            if directory {
                continue;
            }
            // A file or a symlink where a current session's directory goes,
            // which no current action wrote.
        } else if keep_folded.contains(&folded(&name)) {
            removal.warnings.push(format!(
                "left {}, whose name differs from a current one only in case",
                path.display()
            ));
            continue;
        }
        // A directory's removal follows no symlink in it, which it removes
        // as it removes a file.
        let removed = if directory {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        match removed {
            Ok(()) => removal.removed.push(name),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => removal
                .warnings
                .push(format!("left {}: {error}", path.display())),
        }
    }
    removal.removed.sort();
    removal
}

#[cfg(test)]
mod tests;
