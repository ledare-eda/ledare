// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the native CLI binaries, `merge_parameters` and `write_values`,
//! share: reading a flag's value, reading a file, and writing the output so
//! that a failed run leaves none.

use std::fs;
use std::path::{Path, PathBuf};

use ledare_params::ParamError;

/// The value of `flag`, given inline (`--flag=value`) or as the next
/// argument.
pub fn next_flag_value<I: Iterator<Item = String>>(
    flag: &str,
    inline: Option<&str>,
    iter: &mut I,
) -> Result<String, ParamError> {
    if let Some(v) = inline {
        return Ok(v.to_owned());
    }
    iter.next()
        .ok_or_else(|| ParamError::new(format!("{flag} requires a value")))
}

/// The bytes of `path`, with an error that names what it is (`label`).
pub fn read_bytes(path: &Path, label: &str) -> Result<Vec<u8>, ParamError> {
    fs::read(path).map_err(|e| ParamError::new(format!("reading {label} {}: {e}", path.display())))
}

/// Writes `bytes` to `out_path` through a file beside it, renamed into
/// place, so that a run that fails leaves no output.
pub fn write_atomic(out_path: &Path, bytes: &[u8]) -> Result<(), ParamError> {
    let mut partial_os = out_path.as_os_str().to_os_string();
    partial_os.push(format!(".partial.{}", std::process::id()));
    let partial_path = PathBuf::from(partial_os);

    if let Err(err) = fs::write(&partial_path, bytes) {
        let _ = fs::remove_file(&partial_path);
        return Err(ParamError::new(format!(
            "writing {}: {err}",
            out_path.display()
        )));
    }
    if let Err(err) = fs::rename(&partial_path, out_path) {
        let _ = fs::remove_file(&partial_path);
        return Err(ParamError::new(format!(
            "renaming {} to {}: {err}",
            partial_path.display(),
            out_path.display()
        )));
    }
    Ok(())
}
