// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Removes the entries of a `map_directory` template's output directory
//! that no current action declares, which Bazel leaves there when the
//! template's inputs change (stale_results.bzl says why, and how to remove
//! the workaround).
//!
//! It removes only what it is sure is stale: a file or a symlink directly in
//! the directory, never what a symlink points to, whose name is not a current
//! one and differs from every current one by more than case, as on a
//! case-insensitive filesystem a name that differs only in case is the
//! current file. A directory given as a symlink or that resolves outside
//! `bazel-out`, a subdirectory, or an entry that it can't remove, it leaves,
//! and says so.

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

/// The current entries' names: the last component of each line of `listing`,
/// a path a line, as Bazel writes a directory's expansion in a parameter file.
fn current(listing: &[u8]) -> HashSet<OsString> {
    listing
        .split(|&byte| byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| {
            let name = line.rsplit(|&byte| byte == b'/').next().unwrap_or(line);
            OsString::from_vec(name.to_vec())
        })
        .collect()
}

fn folded(name: &OsStr) -> Vec<u8> {
    name.as_bytes().to_ascii_lowercase()
}

/// Removes every entry of `directory` that `listing` doesn't name, where
/// `directory` resolves inside `root`, the tree of Bazel's outputs that holds
/// it (`bazel-out`), as Bazel's actions resolve them: so that a symlink on
/// the way, of `directory` itself or of a directory between it and `root`,
/// leads it nowhere else. Nothing in a build replaces a directory of the tree
/// while it runs, which it doesn't guard against.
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
        if keep.contains(&name) {
            continue;
        }
        let path = entry.path();
        if keep_folded.contains(&folded(&name)) {
            removal.warnings.push(format!(
                "left {}, whose name differs from a current one only in case",
                path.display()
            ));
            continue;
        }
        // The entry's own type: a symlink is a symlink, not what it names.
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => {
                removal
                    .warnings
                    .push(format!("left {}, a directory", path.display()));
                continue;
            }
            Ok(_) => {}
            Err(error) => {
                removal
                    .warnings
                    .push(format!("left {}: {error}", path.display()));
                continue;
            }
        }
        match fs::remove_file(&path) {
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
