// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Runfiles paths for files owned by Ledare.

/// The runfiles key for `path`, relative to Ledare's repository.
pub fn own_path(path: &str) -> String {
    let repository = env!("REPOSITORY_NAME");
    let prefix = if repository.is_empty() {
        "_main"
    } else {
        repository
    };
    format!("{prefix}/{path}")
}
