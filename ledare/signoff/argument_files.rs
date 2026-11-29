// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A program's files of arguments read in place, as ledare/arguments.py's
//! `expanded` reads them: the crate `argument_files`, which every Rust
//! program of Ledare's whose command line arguments.py read uses, the
//! sign-off table's (table/arguments.rs) and the tests' programs'
//! (reading_tests/program.rs).

use std::path::PathBuf;

use python_format::splitlines;

#[cfg(test)]
#[path = "argument_files_tests.rs"]
mod tests;

/// `argv` with each `@<rlocation>` in it replaced by the arguments in that
/// file, one a line, as ledare/arguments.py's `expanded` reads them, its
/// lines split as `str.splitlines` splits them; `find` gives a file's path
/// by its path in the runfiles, None where it is none. The words of a bare
/// `@` and of a file that isn't there are the Python's.
pub fn expanded(
    argv: &[String],
    find: &dyn Fn(&str) -> Option<PathBuf>,
) -> Result<Vec<String>, String> {
    let mut result = Vec::new();
    for arg in argv {
        if arg == "@" {
            return Err("@ names no file of arguments: give its path, @<rlocation>".into());
        }
        let Some(rlocation) = arg.strip_prefix('@') else {
            result.push(arg.clone());
            continue;
        };
        let path = find(rlocation)
            .filter(|path| path.exists())
            .ok_or_else(|| format!("{rlocation} is not in the runfiles"))?;
        let bytes = std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let text = String::from_utf8(bytes)
            .map_err(|error| format!("{} isn't UTF-8: {error}", path.display()))?;
        result.extend(splitlines(&text).into_iter().map(str::to_string));
    }
    Ok(result)
}
