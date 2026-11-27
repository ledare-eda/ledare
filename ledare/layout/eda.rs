//! Runs the PDKs' tools for Ledare's Rust programs, as eda.py runs them for
//! the Python: KLayout's strmrun on a script with its variables
//! (`run_klayout`) and batch Magic with a tech file of the PDK's own
//! (`run_magic_with_tech`), which the fill runs (fill/fill.rs); batch Magic
//! with the PDK's rc file (`run_magic`) and netgen's comparison (`lvs`),
//! which LVS runs (signoff/lvs/lvs.rs); each in a working directory of its
//! own, its output in a log there; and Tcl's quoting of a word, its loading
//! of a GDS's top cell and the cell that it loaded (`tcl_string`,
//! `load_top_cell`, `loaded_cell`). The extraction with parasitics runs
//! them too when it moves (proposals/layout_in_rust.md, step 11).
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

use std::collections::{BTreeMap, HashMap};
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
            fs_str(logged.as_os_str())
        ))));
    }
    Ok(stdout)
}

/// `path` as Python's str of it (`os.fsdecode`) is written to stderr, as a
/// traceback's words write it: each byte that isn't UTF-8 a surrogate,
/// which stderr writes as `\udcXX`; the rest as it is.
pub fn fs_str(path: &OsStr) -> String {
    let mut written = String::new();
    for chunk in path.as_bytes().utf8_chunks() {
        written.push_str(chunk.valid());
        for byte in chunk.invalid() {
            written.push_str(&format!("\\udc{byte:02x}"));
        }
    }
    written
}

/// Python's UnicodeEncodeError of writing the str of `text`'s bytes as
/// UTF-8, as `write_text` writes it, where a byte isn't UTF-8 and so is a
/// surrogate in the str (`os.fsdecode`): of the first run of surrogates, at
/// its place in the str's code points; None where `text` is UTF-8.
fn unencodable(text: &[u8]) -> Option<Raised> {
    let mut at = 0;
    let mut run: Option<(usize, usize, u8)> = None;
    for chunk in text.utf8_chunks() {
        if let Some((start, length, first)) = run {
            if !chunk.valid().is_empty() {
                return Some(surrogates(start, length, first));
            }
            run = Some((start, length + chunk.invalid().len(), first));
            continue;
        }
        at += chunk.valid().chars().count();
        if let Some(&first) = chunk.invalid().first() {
            run = Some((at, chunk.invalid().len(), first));
        }
    }
    run.map(|(start, length, first)| surrogates(start, length, first))
}

/// The UnicodeEncodeError of `length` surrogates from `start`, the first of
/// the byte `first`, as CPython's UTF-8 encoder words it.
fn surrogates(start: usize, length: usize, first: u8) -> Raised {
    let words = if length == 1 {
        format!(
            "'utf-8' codec can't encode character '\\udc{first:02x}' in position {start}: \
             surrogates not allowed"
        )
    } else {
        format!(
            "'utf-8' codec can't encode characters in position {start}-{}: surrogates not \
             allowed",
            start + length - 1
        )
    };
    Raised {
        class: "UnicodeEncodeError",
        words,
    }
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
    variables: &BTreeMap<String, OsString>,
    workdir: &Path,
) -> Result<(), Failure> {
    made(workdir)?;
    let mut command = Command::new(klayout);
    command.arg(script);
    for (name, value) in variables {
        let mut given = OsString::from(format!("{name}="));
        given.push(value);
        command.arg("-v").arg(given);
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
/// the script printed starting with `MARK`, without it. A script and a path
/// are bytes, as Python gave a tool a path's (`os.fsencode`).
pub fn run_magic_with_tech(
    magic: &Path,
    runfiles: &[(OsString, OsString)],
    pdk_root: &Path,
    tech: &Path,
    script: &[u8],
    workdir: &Path,
) -> Result<Vec<String>, Failure> {
    let start = [
        OsString::from("-norcfile"),
        OsString::from("-T"),
        pathlib(pdk_root.join(tech).as_os_str()).into_os_string(),
    ];
    magic_script(magic, runfiles, pdk_root, &start, script, workdir)
}

/// Runs a Tcl script, `script`, in batch Magic, in `workdir`, with the
/// PDK's rc file `rc`, relative to its root, `pdk_root`, which loads its
/// tech file, in the tools' environment of the runfiles' variables,
/// `runfiles` (eda.py's `run_magic`, of the rc file that the caller names,
/// the descriptor's `magicrc` or its `extraction_magicrc`): which fails
/// unless Magic exits successfully, Magic's output and then its errors in
/// `magic.log` there. The lines that the script printed starting with
/// `MARK`, without it.
pub fn run_magic(
    magic: &Path,
    runfiles: &[(OsString, OsString)],
    pdk_root: &Path,
    rc: &str,
    script: &[u8],
    workdir: &Path,
) -> Result<Vec<String>, Failure> {
    let start = [
        OsString::from("-rcfile"),
        pathlib(pdk_root.join(rc).as_os_str()).into_os_string(),
    ];
    magic_script(magic, runfiles, pdk_root, &start, script, workdir)
}

/// Runs `script` in batch Magic, in `workdir`, started with `start`, its
/// rc file or its tech file (eda.py's `_magic`): the UnicodeEncodeError
/// that `write_text` raised of a script whose path's bytes aren't UTF-8,
/// which no tool is given.
fn magic_script(
    magic: &Path,
    runfiles: &[(OsString, OsString)],
    pdk_root: &Path,
    start: &[OsString],
    script: &[u8],
    workdir: &Path,
) -> Result<Vec<String>, Failure> {
    made(workdir)?;
    let source = workdir.join("script.tcl");
    if let Some(raised) = unencodable(script) {
        return Err(Failure::Raised(raised));
    }
    std::fs::write(&source, [script, b"\nquit -noprompt\n"].concat())
        .map_err(|error| Failure::Raised(os_raised(&error, &source)))?;
    let mut command = Command::new(magic);
    command
        .args(["-dnull", "-noconsole"])
        .args(start)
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

/// The text of the file at `path` as `Path.read_text` reads it, UTF-8, its
/// line ends made "\n" (`decoded`); what Python raised where it can't be
/// read.
pub fn read_text(path: &Path) -> Result<String, Raised> {
    let bytes = std::fs::read(path).map_err(|error| os_raised(&error, path))?;
    decoded(&bytes)
}

/// `text` written to the file at `path`, as `Path.write_text` writes it;
/// what Python raised where it can't be.
pub fn write_text(path: &Path, text: &str) -> Result<(), Raised> {
    std::fs::write(path, text).map_err(|error| os_raised(&error, path))
}

/// `value`, the bytes of a str or a path's, as a Tcl word in braces, which
/// Tcl takes literally; the words of the ValueError of one that braces
/// can't quote, `value` as Python's repr writes the str of it.
pub fn tcl_string(value: &[u8]) -> Result<Vec<u8>, String> {
    if value.iter().any(|b| b"{}\\\n".contains(b)) {
        return Err(format!(
            "cannot quote {} for Tcl",
            path_repr(Path::new(OsStr::from_bytes(value)))
        ));
    }
    Ok([b"{", value, b"}"].concat())
}

/// Tcl that reads `gds` and loads its single top cell as `cell`
/// (eda.py's `load_top_cell`), the path's bytes as they are.
pub fn load_top_cell(gds: &Path) -> Result<Vec<u8>, String> {
    let quoted = tcl_string(gds.as_os_str().as_bytes())?;
    let rest = format!(
        "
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
    );
    Ok([b"\ngds read ", &quoted[..], rest.as_bytes()].concat())
}

/// The cell that `load_top_cell` loaded, of the lines that Magic printed
/// (`run_magic`), of the GDS `gds` (eda.py's `loaded_cell`): the ToolError
/// of a GDS of other than one top cell, or of none that Magic read.
pub fn loaded_cell(lines: &[String], gds: &Path) -> Result<String, ToolError> {
    for line in lines {
        if let Some(tops) = line.strip_prefix("TOPS ") {
            return Err(ToolError(format!(
                "{} must have one top cell, not {}",
                fs_str(gds.as_os_str()),
                python_format::repr(tops)
            )));
        }
        if let Some(cell) = line.strip_prefix("CELL ") {
            return Ok(cell.to_string());
        }
    }
    Err(ToolError(format!(
        "magic did not read {}",
        fs_str(gds.as_os_str())
    )))
}

/// netgen's verdict of LVS: whether the netlists match, whether their
/// devices' properties do, and its final result's words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lvs {
    pub netlists_match: bool,
    pub properties_match: bool,
    pub result: String,
}

/// Compares the subcircuit `layout` with the subcircuit `schematic` in
/// netgen, each a netlist's file and the subcircuit's name in it, with the
/// PDK's setup file `setup`, relative to its root, `pdk_root`, in
/// `workdir`, in the tools' environment of the runfiles' variables,
/// `runfiles` (eda.py's `lvs`): netgen's report `lvs.report` there, and its
/// output and then its errors in `netgen.log`. netgen exits successfully
/// even where the netlists differ, so only its report tells: its last
/// "Final result: " line, and whether it found property errors. The
/// ToolError of a netgen that fails, or that writes no report or no
/// result.
pub fn lvs(
    netgen: &Path,
    runfiles: &[(OsString, OsString)],
    pdk_root: &Path,
    setup: &str,
    layout: (&Path, &str),
    schematic: (&Path, &str),
    workdir: &Path,
) -> Result<Lvs, Failure> {
    made(workdir)?;
    let report = workdir.join("lvs.report");
    let mut command = Command::new(netgen);
    // As Python gave it, `f"{file} {cell}"`, the path's bytes as they are.
    let circuit = |(file, cell): (&Path, &str)| {
        OsString::from_vec([file.as_os_str().as_bytes(), b" ", cell.as_bytes()].concat())
    };
    command
        .args(["-batch", "lvs"])
        .arg(circuit(layout))
        .arg(circuit(schematic))
        .arg(pathlib(pdk_root.join(setup).as_os_str()))
        .arg(&report);
    let environment = environment(runfiles, pdk_root);
    run(
        command,
        netgen,
        &environment,
        workdir,
        "netgen.log",
        "netgen failed",
    )?;
    if !report.exists() {
        return Err(Failure::Tool(ToolError(format!(
            "netgen failed; see {}",
            fs_str(workdir.join("netgen.log").as_os_str())
        ))));
    }
    let text = read_text(&report).map_err(Failure::Raised)?;
    // `^Final result: (.*)$` of each line, as a multiline match reads it:
    // at "\n" alone.
    let last = text
        .split('\n')
        .filter_map(|line| line.strip_prefix("Final result: "))
        .next_back()
        .ok_or_else(|| {
            Failure::Tool(ToolError(format!(
                "netgen gave no result; see {}",
                fs_str(report.as_os_str())
            )))
        })?;
    let result = last.trim_matches(python_format::is_space).to_string();
    Ok(Lvs {
        netlists_match: result == "Circuits match uniquely.",
        properties_match: !text.contains("Property errors were found"),
        result,
    })
}

/// `a` joined to `b` as `posixpath.join` joins them: `b` alone where it is
/// absolute, else after a slash that `a` doesn't end with, but of an empty
/// `a`.
fn posix_join(a: &[u8], b: &[u8]) -> Vec<u8> {
    if b.starts_with(b"/") {
        b.to_vec()
    } else if a.is_empty() || a.ends_with(b"/") {
        [a, b].concat()
    } else {
        [a, b"/", b].concat()
    }
}

/// `path` as `posixpath.normpath` makes it: its names but the empty ones
/// and `.`, each `..` taking the name before it, from its root, two
/// slashes where it begins with exactly two; `.` of nothing.
fn normpath(path: &[u8]) -> Vec<u8> {
    let root: &[u8] = if path.starts_with(b"//") && !path.starts_with(b"///") {
        b"//"
    } else if path.starts_with(b"/") {
        b"/"
    } else {
        b""
    };
    let mut kept: Vec<&[u8]> = Vec::new();
    for name in path.split(|&b| b == b'/') {
        match name {
            b"" | b"." => {}
            b".." if !root.is_empty() && kept.is_empty() => {}
            b".." if kept.last().is_some_and(|last| *last != b"..") => {
                kept.pop();
            }
            _ => kept.push(name),
        }
    }
    let written = [root, &kept.join(&b'/')[..]].concat();
    if written.is_empty() {
        b".".to_vec()
    } else {
        written
    }
}

/// `path` as `pathlib.Path(path).resolve()` makes it, CPython 3.12's: each
/// link followed as `os.path.realpath(strict=False)` follows them, a name
/// that isn't there kept as it is, and, where links loop, the path kept
/// from the loop on; made absolute and normal (`os.path.abspath`); and the
/// RuntimeError "Symlink loop from <path>" where the resolved path still
/// loops. What reading a link raised, raised. Walked on a stack of its
/// own, as realpath's recursion into each link's target.
pub fn resolve(path: &Path) -> Result<PathBuf, Raised> {
    struct Frame {
        rest: Vec<u8>,
        link: Option<Vec<u8>>,
        started: bool,
    }
    let mut seen: HashMap<Vec<u8>, Option<Vec<u8>>> = HashMap::new();
    let mut frames = vec![Frame {
        rest: path.as_os_str().as_bytes().to_vec(),
        link: None,
        started: false,
    }];
    let mut current: Vec<u8> = Vec::new();
    let mut looped: Option<Vec<u8>> = None;
    while let Some(frame) = frames.last_mut() {
        if !frame.started {
            frame.started = true;
            if let Some(rest) = frame.rest.strip_prefix(b"/") {
                frame.rest = rest.to_vec();
                current = b"/".to_vec();
            }
        }
        if frame.rest.is_empty() {
            let done = frames.pop().expect("the frame");
            if let Some(link) = done.link {
                seen.insert(link, Some(current.clone()));
            }
            continue;
        }
        let (name, rest) = match frame.rest.iter().position(|&b| b == b'/') {
            Some(at) => (frame.rest[..at].to_vec(), frame.rest[at + 1..].to_vec()),
            None => (std::mem::take(&mut frame.rest), Vec::new()),
        };
        frame.rest = rest;
        match &name[..] {
            b"" | b"." => continue,
            b".." => {
                if current.is_empty() {
                    current = b"..".to_vec();
                } else {
                    // `posixpath.split`: the head, its slashes stripped but
                    // of a root of slashes alone, and the tail.
                    let at = current
                        .iter()
                        .rposition(|&b| b == b'/')
                        .map_or(0, |at| at + 1);
                    let (head, tail) = (current[..at].to_vec(), current[at..].to_vec());
                    let head = if !head.is_empty() && head.iter().any(|&b| b != b'/') {
                        let end = head.iter().rposition(|&b| b != b'/').map_or(0, |at| at + 1);
                        head[..end].to_vec()
                    } else {
                        head
                    };
                    current = if tail == b".." {
                        posix_join(&posix_join(&head, b".."), b"..")
                    } else {
                        head
                    };
                }
                continue;
            }
            _ => {}
        }
        let newpath = posix_join(&current, &name);
        let linked = std::fs::symlink_metadata(OsStr::from_bytes(&newpath))
            .is_ok_and(|meta| meta.file_type().is_symlink());
        if !linked {
            current = newpath;
            continue;
        }
        match seen.get(&newpath) {
            Some(Some(resolved)) => {
                current = resolved.clone();
                continue;
            }
            Some(None) => {
                // A loop: the path kept from the link on, with what each
                // frame below has left.
                let mut kept = newpath;
                for frame in frames.iter().rev() {
                    kept = posix_join(&kept, &frame.rest);
                }
                looped = Some(kept);
                break;
            }
            None => {}
        }
        seen.insert(newpath.clone(), None);
        let place = Path::new(OsStr::from_bytes(&newpath));
        let target = std::fs::read_link(place).map_err(|error| loop_or(&error, place))?;
        frames.push(Frame {
            rest: target.into_os_string().into_vec(),
            link: Some(newpath),
            started: false,
        });
    }
    let found = looped.unwrap_or(current);
    let joined = if found.starts_with(b"/") {
        found
    } else {
        let here = std::env::current_dir()
            .map_err(|error| os_raised(&error, Path::new(".")))?
            .into_os_string()
            .into_vec();
        posix_join(&here, &found)
    };
    let resolved = pathlib(OsStr::from_bytes(&normpath(&joined)));
    if let Err(error) = std::fs::metadata(&resolved)
        && error.raw_os_error() == Some(ELOOP)
    {
        return Err(loop_or(&error, &resolved));
    }
    Ok(resolved)
}

/// The system's error code of a symlink loop, ELOOP, on Linux.
const ELOOP: i32 = 40;

/// What `pathlib.Path.resolve` raised of the system's `error` at `path`:
/// the RuntimeError "Symlink loop from <path>" of a loop, the path as
/// Python's repr writes it; else its OSError.
fn loop_or(error: &std::io::Error, path: &Path) -> Raised {
    if error.raw_os_error() == Some(ELOOP) {
        return Raised {
            class: "RuntimeError",
            words: format!("Symlink loop from {}", path_repr(path)),
        };
    }
    os_raised(error, path)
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
