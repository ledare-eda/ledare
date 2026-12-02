// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Removes a `map_directory` output directory's stale entries
//! (`stale_results::remove_stale`), as stale_results.bzl's
//! `LedareRemoveStaleResults` actions run it:
//!
//!     remove_stale <directory> <stamp> <names>
//!
//! `<names>` is a file of the current entries' paths, a line each. It writes
//! the empty `<stamp>` once done. What it can't remove, or a `<names>` that it
//! can't read, it says on stderr and leaves, and exits 0: it fails only where
//! it can't write `<stamp>`, or is given other arguments.

use std::path::{Component, Path};
use std::process::ExitCode;

fn main() -> ExitCode {
    let given: Vec<_> = std::env::args_os().skip(1).collect();
    let [directory, stamp, names] = given.as_slice() else {
        eprintln!("remove_stale: usage: remove_stale <directory> <stamp> <names>");
        return ExitCode::FAILURE;
    };
    let directory = Path::new(directory);
    // The tree of Bazel's outputs that holds it, its path's first component
    // (`bazel-out`), as Bazel gives it relative to the execution root.
    let root = match directory.components().next() {
        Some(Component::Normal(first)) => Path::new(first),
        _ => {
            eprintln!(
                "remove_stale: {} isn't relative to the execution root; removed nothing",
                directory.display()
            );
            Path::new("")
        }
    };
    let warnings = match std::fs::read(names) {
        Ok(_) if root.as_os_str().is_empty() => Vec::new(),
        Ok(listing) => stale_results::remove_stale(root, directory, &listing).warnings,
        Err(error) => vec![format!(
            "{}: {error}; removed nothing from {}",
            Path::new(names).display(),
            directory.display()
        )],
    };
    for warning in warnings {
        eprintln!("remove_stale: {warning}");
    }
    if let Err(error) = std::fs::write(stamp, b"") {
        eprintln!("remove_stale: {}: {error}", Path::new(stamp).display());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
