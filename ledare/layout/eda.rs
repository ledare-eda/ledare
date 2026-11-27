//! Runs the PDKs' tools for Ledare's Rust programs, as eda.py runs them for
//! the Python: KLayout's strmrun on a script with its variables
//! (`run_klayout`) and batch Magic with a tech file of the PDK's own
//! (`run_magic_with_tech`), which the fill runs (fill/fill.rs), each in a
//! working directory of its own, its output in a log there; and Tcl's
//! quoting of a word and its loading of a GDS's top cell (`tcl_string`,
//! `load_top_cell`). The extraction's runners join it when the extraction
//! moves (proposals/layout_in_rust.md, step 11).
//!
//! A tool runs in this process's environment, with the variables that
//! Python's runfiles give a process that it starts (`EnvVars`), of the
//! runfiles that a Python program finds, started by rules_python's launcher
//! (`Runfiles`), the PDK's root as `PDK_ROOT`, and in UTC, as Magic writes
//! a GDS cell's date into what it writes in the local time zone
//! (decisions/pdks_and_tools.md, "Tools run in UTC"). A tool's output is
//! what `subprocess.run(text=True)` read of it, UTF-8 with its line ends
//! made "\n", and what that raised, eda.py let through: the OSError of a
//! tool that can't be started, and the UnicodeDecodeError of output that
//! isn't UTF-8, each in its class and words (`Raised`).

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::MetadataExt;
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

/// What Python raised where eda.py ran a tool, which no ToolError wraps:
/// its class's name, as a traceback ends with it, and its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raised {
    pub class: &'static str,
    pub words: String,
}

impl fmt::Display for Raised {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.class, self.words)
    }
}

/// Why a tool's run failed: the tool failed, or Python raised.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Tool(ToolError),
    Raised(Raised),
}

/// A program's runfiles as a Python program's are: found as rules_python's
/// script launcher finds them (`launcher_root`) and read as its runfiles
/// library reads them (`runfiles.Create`), of the manifest that
/// `RUNFILES_MANIFEST_FILE` names where the program's caller names one,
/// else of the directory that the launcher found, each file under it, not
/// where the tree's link leads.
pub struct Runfiles {
    files: runfiles::Runfiles,
    variables: Vec<(OsString, OsString)>,
}

impl Runfiles {
    /// This program's runfiles, of `own`, its own path in them, by which
    /// the launcher tells its runfiles from its caller's, as it does by its
    /// second stage's.
    pub fn of_program(own: &str) -> Result<Runfiles, String> {
        let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
        let argv0 = std::env::args_os().next().unwrap_or_default();
        let root = launcher_root(&set, &argv0, &shell_directory(), own)?;
        Runfiles::of(set("RUNFILES_MANIFEST_FILE"), root)
    }

    /// The runfiles of the manifest `manifest`, where there is one, else of
    /// the directory `root`.
    pub fn of(manifest: Option<OsString>, root: OsString) -> Result<Runfiles, String> {
        let built = match &manifest {
            Some(file) => {
                let text = std::fs::read_to_string(file)
                    .map_err(|error| format!("{}: {error}", Path::new(file).display()))?;
                runfiles::Runfiles::builder().manifest(text).build()
            }
            None => runfiles::Runfiles::builder()
                .directory(PathBuf::from(&root))
                .build(),
        }
        .map_err(|error| format!("the runfiles: {error}"))?;
        let variables = match manifest {
            Some(file) => {
                let directory = manifest_directory(&file);
                vec![
                    ("RUNFILES_MANIFEST_FILE".into(), file),
                    ("RUNFILES_DIR".into(), directory.clone()),
                    ("JAVA_RUNFILES".into(), directory),
                ]
            }
            None => vec![
                ("RUNFILES_DIR".into(), root.clone()),
                ("JAVA_RUNFILES".into(), root),
            ],
        };
        Ok(Runfiles {
            files: built,
            variables,
        })
    }

    /// Where they have `path`, its first name an apparent repository's of
    /// the main repository's mapping, as `Rlocation` gives it, whether or
    /// not a file is there, as a `pathlib.Path` keeps it.
    pub fn rlocation(&self, path: &str) -> Option<PathBuf> {
        self.files
            .rlocation_from(path, "")
            .map(|found| pathlib(found.as_os_str()))
    }

    /// The variables that `EnvVars` gives a process that the program
    /// starts: of a manifest, the manifest and its directory beside it;
    /// else the directory.
    pub fn variables(&self) -> &[(OsString, OsString)] {
        &self.variables
    }
}

/// The runfiles' root as rules_python's script launcher finds it
/// (`find_runfiles_root` in python/private/stage1_bootstrap_template.sh),
/// each variable as `set` gives it, where it isn't empty: `RUNFILES_DIR`,
/// else the directory of the manifest that `RUNFILES_MANIFEST_FILE` names,
/// a `.runfiles_manifest`'s or a `.runfiles/MANIFEST`'s, where it holds
/// `own`; else of the program's path, `argv0`, made absolute in the shell's
/// directory, `pwd`: its `.runfiles` beside it, or the tree that it is in,
/// its links followed one at a time, as `readlink` gives each.
fn launcher_root(
    set: &dyn Fn(&str) -> Option<OsString>,
    argv0: &OsStr,
    pwd: &[u8],
    own: &str,
) -> Result<OsString, String> {
    let maybe: Option<Vec<u8>> = if let Some(directory) = set("RUNFILES_DIR") {
        Some(directory.into_vec())
    } else if let Some(manifest) = set("RUNFILES_MANIFEST_FILE") {
        let manifest = manifest.into_vec();
        (manifest.strip_suffix(b".runfiles_manifest"))
            .or_else(|| manifest.strip_suffix(b".runfiles/MANIFEST"))
            .map(|stem| [stem, b".runfiles"].concat())
    } else {
        None
    };
    if let Some(root) = maybe
        && Path::new(OsStr::from_bytes(
            &[&root[..], b"/", own.as_bytes()].concat(),
        ))
        .exists()
    {
        return Ok(OsString::from_vec(root));
    }
    let mut stub = argv0.as_bytes().to_vec();
    if !stub.starts_with(b"/") {
        stub = [pwd, b"/", &stub[..]].concat();
    }
    loop {
        let space = [&stub[..], b".runfiles"].concat();
        if Path::new(OsStr::from_bytes(&space)).is_dir() {
            return Ok(OsString::from_vec(space));
        }
        // `${stub%.runfiles*}.runfiles`, of a path in a tree.
        if stub.windows(10).any(|w| w == b".runfiles/")
            && let Some(last) = stub.windows(9).rposition(|w| w == b".runfiles")
        {
            return Ok(OsString::from_vec([&stub[..last], b".runfiles"].concat()));
        }
        let path = PathBuf::from(OsString::from_vec(stub.clone()));
        if !path
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
        {
            break;
        }
        stub = std::fs::read_link(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?
            .into_os_string()
            .into_vec();
    }
    Err(format!(
        "Unable to find runfiles directory for {}",
        argv0.to_string_lossy()
    ))
}

/// The shell's working directory, as bash takes it: `PWD` where it names
/// the working directory from the root, without its `.` and `..`; else the
/// system's.
fn shell_directory() -> Vec<u8> {
    let here = std::fs::metadata(".");
    if let Some(pwd) = std::env::var_os("PWD")
        && pwd.as_bytes().starts_with(b"/")
        && let (Ok(named), Ok(here)) = (std::fs::metadata(&pwd), &here)
        && (named.dev(), named.ino()) == (here.dev(), here.ino())
    {
        let mut parts: Vec<&[u8]> = Vec::new();
        for part in pwd.as_bytes().split(|&b| b == b'/') {
            match part {
                b"" | b"." => {}
                b".." => {
                    parts.pop();
                }
                _ => parts.push(part),
            }
        }
        return [b"/", &parts.join(&b'/')[..]].concat();
    }
    std::env::current_dir()
        .map(|at| at.into_os_string().into_vec())
        .unwrap_or_default()
}

/// `path` as `pathlib.PurePosixPath` keeps it: its names but the empty
/// ones and `.`, from its root, two slashes where it begins with exactly
/// two; `.` of nothing.
pub fn pathlib(path: &OsStr) -> PathBuf {
    let bytes = path.as_bytes();
    let root: &[u8] = if bytes.starts_with(b"//") && !bytes.starts_with(b"///") {
        b"//"
    } else if bytes.starts_with(b"/") {
        b"/"
    } else {
        b""
    };
    let parts: Vec<&[u8]> = (bytes.split(|&b| b == b'/'))
        .filter(|part| !part.is_empty() && *part != b".")
        .collect();
    let mut kept = root.to_vec();
    kept.extend(parts.join(&b'/'));
    if kept.is_empty() {
        kept.push(b'.');
    }
    PathBuf::from(OsString::from_vec(kept))
}

/// The runfiles' directory of the manifest `path`, as Python's runfiles
/// find it (`_GetRunfilesDir`): beside a `MANIFEST`, or a
/// `.runfiles_manifest`'s `.runfiles`; none of another name.
fn manifest_directory(path: &OsStr) -> OsString {
    let bytes = path.as_bytes();
    let found: &[u8] = if let Some(stripped) = bytes
        .strip_suffix(b"/MANIFEST")
        .or_else(|| bytes.strip_suffix(b"\\MANIFEST"))
    {
        stripped
    } else if let Some(stripped) = bytes.strip_suffix(b"_manifest")
        && stripped.ends_with(b".runfiles")
    {
        stripped
    } else {
        b""
    };
    OsStr::from_bytes(found).to_owned()
}

/// The environment that a tool runs in beside this process's own: the
/// runfiles' variables (`Runfiles::variables`), the PDK's root and UTC
/// (eda.py's `_environment`).
pub fn environment(
    runfiles: &[(OsString, OsString)],
    pdk_root: &Path,
) -> Vec<(OsString, OsString)> {
    let mut found = runfiles.to_vec();
    found.push(("PDK_ROOT".into(), pdk_root.as_os_str().to_owned()));
    found.push(("TZ".into(), "UTC".into()));
    found
}

/// The class of Python's OSError of the system's error `code`, as Python
/// maps codes to classes (PEP 3151).
fn os_class(code: i32) -> &'static str {
    match code {
        1 | 13 => "PermissionError",
        2 => "FileNotFoundError",
        3 => "ProcessLookupError",
        4 => "InterruptedError",
        10 => "ChildProcessError",
        11 | 114 | 115 => "BlockingIOError",
        17 => "FileExistsError",
        20 => "NotADirectoryError",
        21 => "IsADirectoryError",
        32 | 108 => "BrokenPipeError",
        103 => "ConnectionAbortedError",
        104 => "ConnectionResetError",
        110 => "TimeoutError",
        111 => "ConnectionRefusedError",
        _ => "OSError",
    }
}

/// `path` as Python's repr writes the str that `os.fsdecode` makes of it:
/// each byte that isn't UTF-8 a surrogate, written `\udcXX`; each
/// character else as `python_format::repr` writes it, in the quotes that
/// it chooses of the whole.
fn path_repr(path: &Path) -> String {
    let bytes = path.as_os_str().as_bytes();
    let valid: String = bytes.utf8_chunks().map(|chunk| chunk.valid()).collect();
    let quote = if valid.contains('\'') && !valid.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut written = String::from(quote);
    for chunk in bytes.utf8_chunks() {
        for c in chunk.valid().chars() {
            if c == quote {
                written.push('\\');
                written.push(c);
            } else if c == '\'' || c == '"' {
                written.push(c);
            } else {
                let alone = python_format::repr(&c.to_string());
                written.push_str(&alone[1..alone.len() - 1]);
            }
        }
        for byte in chunk.invalid() {
            written.push_str(&format!("\\udc{byte:02x}"));
        }
    }
    written.push(quote);
    written
}

/// What Python raised of the system's `error` at the file `path`: its
/// OSError, by the error's code, `[Errno N] <words>: '<path>'`, the path as
/// Python's str of it (`path_repr`).
pub fn os_raised(error: &std::io::Error, path: &Path) -> Raised {
    let Some(code) = error.raw_os_error() else {
        return Raised {
            class: "OSError",
            words: error.to_string(),
        };
    };
    let words = std::io::Error::from_raw_os_error(code).to_string();
    let words = words.split(" (os error").next().unwrap_or_default();
    Raised {
        class: os_class(code),
        words: format!("[Errno {code}] {words}: {}", path_repr(path)),
    }
}

/// CPython's UnicodeDecodeError of the UTF-8 decoder's `input`, refused at
/// `at`: the bytes of a sequence that isn't UTF-8, `length` of them, or one
/// cut short by the end.
fn undecodable(input: &[u8], at: usize, length: Option<usize>) -> Raised {
    let (end, reason) = match length {
        Some(length) if (0xC2..=0xF4).contains(&input[at]) => {
            (at + length, "invalid continuation byte")
        }
        Some(length) => (at + length, "invalid start byte"),
        None => (input.len(), "unexpected end of data"),
    };
    let words = if end - at == 1 {
        format!(
            "'utf-8' codec can't decode byte 0x{:02x} in position {at}: {reason}",
            input[at]
        )
    } else {
        format!(
            "'utf-8' codec can't decode bytes in position {at}-{}: {reason}",
            end - 1
        )
    };
    Raised {
        class: "UnicodeDecodeError",
        words,
    }
}

/// A tool's output as `subprocess.run(text=True)` read it: UTF-8, strictly,
/// each "\r\n" and then each "\r" made "\n"; the UnicodeDecodeError of what
/// isn't UTF-8.
fn decoded(bytes: &[u8]) -> Result<String, Raised> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| undecodable(bytes, error.valid_up_to(), error.error_len()))?;
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}

/// Runs `command`, of `program`, in `workdir`, of no input, in the tools'
/// environment (`environment`), its output read as Python read it
/// (`decoded`), its output and then its errors, each so, written to `log`
/// there; the ToolError of `failed` where it doesn't exit successfully, and
/// what Python raised.
fn run(
    mut command: Command,
    program: &Path,
    environment: &[(OsString, OsString)],
    workdir: &Path,
    log: &str,
    failed: &str,
) -> Result<String, Failure> {
    let logged = workdir.join(log);
    let output = command
        .current_dir(workdir)
        .envs(environment.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::null())
        .output()
        .map_err(|error| Failure::Raised(os_raised(&error, program)))?;
    let stdout = decoded(&output.stdout).map_err(Failure::Raised)?;
    let stderr = decoded(&output.stderr).map_err(Failure::Raised)?;
    std::fs::write(&logged, format!("{stdout}{stderr}"))
        .map_err(|error| Failure::Raised(os_raised(&error, &logged)))?;
    if !output.status.success() {
        return Err(Failure::Tool(ToolError(format!(
            "{failed}; see {}",
            logged.display()
        ))));
    }
    Ok(stdout)
}

/// `workdir` made, with the directories above it, as `mkdir(parents=True,
/// exist_ok=True)` makes it; what Python raised where it can't be.
fn made(workdir: &Path) -> Result<(), Failure> {
    std::fs::create_dir_all(workdir).map_err(|error| Failure::Raised(os_raised(&error, workdir)))
}

/// Runs a KLayout script, `script`, by `klayout`, strmrun, in `workdir`,
/// with `variables` as its globals, in their names' order (`-v
/// name=value`), in the tools' environment of the runfiles' variables,
/// `runfiles`, and the PDK's root, `pdk_root`, which fails unless KLayout
/// exits successfully; KLayout writes its output to `klayout.log` there
/// (eda.py's `run_klayout`).
pub fn run_klayout(
    klayout: &Path,
    runfiles: &[(OsString, OsString)],
    pdk_root: &Path,
    script: &Path,
    variables: &BTreeMap<String, String>,
    workdir: &Path,
) -> Result<(), Failure> {
    made(workdir)?;
    let mut command = Command::new(klayout);
    command.arg(script);
    for (name, value) in variables {
        command.arg("-v").arg(format!("{name}={value}"));
    }
    let environment = environment(runfiles, pdk_root);
    run(
        command,
        klayout,
        &environment,
        workdir,
        "klayout.log",
        "KLayout failed",
    )
    .map(|_| ())
}

/// Runs a Tcl script, `script`, in batch Magic, in `workdir`, with the
/// PDK's tech file `tech`, relative to its root, `pdk_root`, alone, without
/// an rc file, as the PDK's own scripts run Magic, in the tools'
/// environment of the runfiles' variables, `runfiles` (eda.py's
/// `run_magic_with_tech`): which fails unless Magic exits successfully,
/// Magic's output and then its errors in `magic.log` there. The lines that
/// the script printed starting with `MARK`, without it.
pub fn run_magic_with_tech(
    magic: &Path,
    runfiles: &[(OsString, OsString)],
    pdk_root: &Path,
    tech: &str,
    script: &str,
    workdir: &Path,
) -> Result<Vec<String>, Failure> {
    made(workdir)?;
    let source = workdir.join("script.tcl");
    std::fs::write(&source, format!("{script}\nquit -noprompt\n"))
        .map_err(|error| Failure::Raised(os_raised(&error, &source)))?;
    let mut command = Command::new(magic);
    command
        .args(["-dnull", "-noconsole", "-norcfile", "-T"])
        .arg(pathlib(pdk_root.join(tech).as_os_str()))
        .arg("script.tcl");
    let environment = environment(runfiles, pdk_root);
    let printed = run(
        command,
        magic,
        &environment,
        workdir,
        "magic.log",
        "magic failed",
    )?;
    Ok(marked(&printed))
}

/// The lines of `printed`, as Python's `splitlines` parts them, that start
/// with `MARK` and a space, without them.
fn marked(printed: &str) -> Vec<String> {
    let prefix = format!("{MARK} ");
    python_format::splitlines(printed)
        .into_iter()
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

/// A new directory of the program's own in `root`, the system's temporary
/// directory as a program gives it, named after `prefix`, the process and
/// the time: made at once, of its owner's alone, mode 0700 as the umask
/// leaves it, as Python's `tempfile.mkdtemp` makes one, so that no other
/// user reads what a tool writes there; a name that is taken tried again,
/// and what Python raised where none can be made.
pub fn temporary_directory(root: &Path, prefix: &str) -> Result<PathBuf, Raised> {
    use std::os::unix::fs::DirBuilderExt;
    let mut tried = 0u32;
    loop {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = absolute(&root.join(format!("{prefix}_{}_{stamp}_{tried}", std::process::id())));
        match std::fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && tried < 100 => {
                tried += 1;
            }
            Err(error) => return Err(os_raised(&error, &path)),
        }
    }
}

/// A path as `pathlib.Path(path).absolute()` makes it: joined to the
/// working directory where it is relative, and kept as a `Path` keeps it,
/// not resolved, as a tool's wrapper finds its tool in its runfiles beside
/// it.
pub fn absolute(path: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map_or_else(|_| path.to_path_buf(), |here| here.join(path))
    };
    pathlib(joined.as_os_str())
}
