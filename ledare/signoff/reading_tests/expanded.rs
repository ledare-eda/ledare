//! TEMPORARY: a stand-in for the shared expansion of files of arguments,
//! which the sign-off table's crate moves into a crate of its own
//! (ledare/signoff/table/arguments.rs's `expanded`, the Mac thread's MR 2).
//! It is that function, copied with its name and its signature, so that the
//! switch to the shared crate deletes this file and changes the program's
//! `use` alone. Private to the program; nothing else may depend on it.

use std::path::PathBuf;

use python_format::splitlines;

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
        let bytes = std::fs::read(&path).map_err(|error| python_os::os_error(&error, &path).1)?;
        let text = String::from_utf8(bytes)
            .map_err(|error| format!("{} isn't UTF-8: {error}", path.display()))?;
        result.extend(splitlines(&text).into_iter().map(str::to_string));
    }
    Ok(result)
}
