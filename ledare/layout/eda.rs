//! Runs the PDKs' tools for Ledare's Rust programs, as eda.py runs them for
//! the Python: KLayout's strmrun on a script with its variables
//! (`run_klayout`) and batch Magic with a tech file of the PDK's own
//! (`run_magic_with_tech`), which the fill runs (fill/fill.rs), each in a
//! working directory of its own, its output in a log there; and Tcl's
//! quoting of a word and its loading of a GDS's top cell (`tcl_string`,
//! `load_top_cell`). The extraction's runners join it when the extraction
//! moves (proposals/layout_in_rust.md, step 11).
//!
//! A tool runs in this process's environment, with this program's runfiles
//! as Python's runfiles give them to a process that it starts (`EnvVars`),
//! the PDK's root as `PDK_ROOT`, and in UTC, as Magic writes a GDS cell's
//! date into what it writes in the local time zone
//! (decisions/pdks_and_tools.md, "Tools run in UTC").

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(test)]
#[path = "eda_tests.rs"]
mod tests;

/// The prefix of the lines that a script prints for its caller.
pub const MARK: &str = "LEDARE";

/// What stopped a tool: its words, which name its log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolError(pub String);

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ToolError {}

/// This program's runfiles as Python's `runfiles.Create().EnvVars()` gives
/// them: of the manifest that `RUNFILES_MANIFEST_FILE` names, its
/// directory beside it; else of the runfiles' directory; none where it has
/// neither.
pub fn runfiles_variables() -> Vec<(String, String)> {
    let manifest = std::env::var("RUNFILES_MANIFEST_FILE").unwrap_or_default();
    if !manifest.is_empty() {
        let directory = manifest_directory(&manifest);
        return vec![
            ("RUNFILES_MANIFEST_FILE".to_string(), manifest),
            ("RUNFILES_DIR".to_string(), directory.clone()),
            ("JAVA_RUNFILES".to_string(), directory),
        ];
    }
    match runfiles::find_runfiles_dir() {
        Ok(directory) => {
            let directory = absolute(&directory).display().to_string();
            vec![
                ("RUNFILES_DIR".to_string(), directory.clone()),
                ("JAVA_RUNFILES".to_string(), directory),
            ]
        }
        Err(_) => Vec::new(),
    }
}

/// The runfiles' directory of the manifest `path`, as Python's runfiles
/// find it (`_GetRunfilesDir`): beside a `MANIFEST`, or a
/// `.runfiles_manifest`'s `.runfiles`; none of another name.
fn manifest_directory(path: &str) -> String {
    if let Some(stripped) = path
        .strip_suffix("/MANIFEST")
        .or_else(|| path.strip_suffix("\\MANIFEST"))
    {
        stripped.to_string()
    } else if let Some(stripped) = path.strip_suffix("_manifest")
        && stripped.ends_with(".runfiles")
    {
        stripped.to_string()
    } else {
        String::new()
    }
}

/// The environment that a tool runs in beside this process's own: the
/// runfiles' variables, the PDK's root and UTC (eda.py's `_environment`).
pub fn environment(pdk_root: &Path) -> Vec<(OsString, OsString)> {
    let mut found: Vec<(OsString, OsString)> = runfiles_variables()
        .into_iter()
        .map(|(name, value)| (name.into(), value.into()))
        .collect();
    found.push(("PDK_ROOT".into(), pdk_root.as_os_str().to_owned()));
    found.push(("TZ".into(), "UTC".into()));
    found
}

/// Runs `command` in `workdir`, of no input, in the tools' environment, its
/// output and then its errors written to `log` there; the ToolError of
/// `failed` where it doesn't exit successfully.
fn run(
    mut command: Command,
    pdk_root: &Path,
    workdir: &Path,
    log: &str,
    failed: &str,
) -> Result<Vec<u8>, ToolError> {
    let logged = workdir.join(log);
    let output = command
        .current_dir(workdir)
        .envs(environment(pdk_root))
        .stdin(Stdio::null())
        .output()
        .map_err(|error| ToolError(format!("{failed}: {error}; see {}", logged.display())))?;
    let mut written = output.stdout.clone();
    written.extend_from_slice(&output.stderr);
    std::fs::write(&logged, written)
        .map_err(|error| ToolError(format!("{}: {error}", logged.display())))?;
    if !output.status.success() {
        return Err(ToolError(format!("{failed}; see {}", logged.display())));
    }
    Ok(output.stdout)
}

/// Runs a KLayout script, `script`, by `klayout`, strmrun, in `workdir`,
/// with `variables` as its globals, in their names' order (`-v
/// name=value`), which fails unless KLayout exits successfully; KLayout
/// writes its output to `klayout.log` there (eda.py's `run_klayout`).
pub fn run_klayout(
    klayout: &Path,
    pdk_root: &Path,
    script: &Path,
    variables: &BTreeMap<String, String>,
    workdir: &Path,
) -> Result<(), ToolError> {
    std::fs::create_dir_all(workdir)
        .map_err(|error| ToolError(format!("{}: {error}", workdir.display())))?;
    let mut command = Command::new(klayout);
    command.arg(script);
    for (name, value) in variables {
        command.arg("-v").arg(format!("{name}={value}"));
    }
    run(command, pdk_root, workdir, "klayout.log", "KLayout failed").map(|_| ())
}

/// Runs a Tcl script, `script`, in batch Magic, in `workdir`, with the
/// PDK's tech file `tech`, relative to its root, alone, without an rc file,
/// as the PDK's own scripts run Magic (eda.py's `run_magic_with_tech`):
/// which fails unless Magic exits successfully, Magic's output and then its
/// errors in `magic.log` there. The lines that the script printed starting
/// with `MARK`, without it.
pub fn run_magic_with_tech(
    magic: &Path,
    pdk_root: &Path,
    tech: &str,
    script: &str,
    workdir: &Path,
) -> Result<Vec<String>, ToolError> {
    std::fs::create_dir_all(workdir)
        .map_err(|error| ToolError(format!("{}: {error}", workdir.display())))?;
    let source = workdir.join("script.tcl");
    std::fs::write(&source, format!("{script}\nquit -noprompt\n"))
        .map_err(|error| ToolError(format!("{}: {error}", source.display())))?;
    let mut command = Command::new(magic);
    command
        .args(["-dnull", "-noconsole", "-norcfile", "-T"])
        .arg(pdk_root.join(tech))
        .arg("script.tcl");
    let printed = run(command, pdk_root, workdir, "magic.log", "magic failed")?;
    Ok(marked(&String::from_utf8_lossy(&printed)))
}

/// The lines of `printed` that start with `MARK` and a space, without them.
fn marked(printed: &str) -> Vec<String> {
    let prefix = format!("{MARK} ");
    printed
        .lines()
        .filter_map(|line| line.strip_prefix(&prefix).map(str::to_string))
        .collect()
}

/// `value` as a Tcl word in braces, which Tcl takes literally; the words of
/// the ValueError of one that braces can't quote.
pub fn tcl_string(value: &str) -> Result<String, String> {
    if value.contains(['{', '}', '\\', '\n']) {
        return Err(format!("cannot quote {value:?} for Tcl"));
    }
    Ok(format!("{{{value}}}"))
}

/// Tcl that reads `gds` and loads its single top cell as `cell`
/// (eda.py's `load_top_cell`).
pub fn load_top_cell(gds: &Path) -> Result<String, String> {
    let quoted = tcl_string(&gds.display().to_string())?;
    Ok(format!(
        "
gds read {quoted}
set tops {{}}
foreach name [cellname list top] {{
    if {{$name != \"(UNNAMED)\"}} {{ lappend tops $name }}
}}
if {{[llength $tops] != 1}} {{
    puts \"{MARK} TOPS $tops\"
    quit -noprompt
}}
set cell [lindex $tops 0]
load $cell
puts \"{MARK} CELL $cell\"
"
    ))
}

/// A tool's path as the action gives it, made absolute, not resolved, as
/// its wrapper finds its tool in its runfiles beside it (fill_layout.py's
/// `Tools`).
pub fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}
