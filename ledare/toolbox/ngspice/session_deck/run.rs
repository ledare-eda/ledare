// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Runs ngspice on a directory's `deck.cir`, as the solver's kernel runs a
//! session's deck: in that directory, its environment cleared but for what
//! the launcher needs, HOME the directory, so that ngspice reads the
//! directory's `.spiceinit`, and the bundled ngspice's statements of each
//! analysis on (//third_party/ngspice:analysis_status.patch). It then
//! writes each raw file that the run wrote as Arrow files (`raw`). Nothing
//! here holds the deck to anything: the kernel's checks are the kernel's.
//!
//! What the program writes is in the directory's [`OUTPUT`], which it owns:
//! ngspice's log and the Arrow files, each named in its record of what it
//! wrote ([`RECORD`]) before the program creates it, as [`PENDING`], and
//! with the SHA-256 of what it wrote once it is whole. A run removes the
//! files that the record names, a pending one whatever it holds, as a run
//! cut short leaves it, and any other only where it still holds what the
//! record says; it refuses to run where the directory holds a file that the
//! record doesn't name, where a file that it names has other contents, where
//! the record names other than a plain file name, or where the directory is
//! a link: the program deletes no file that it didn't write, and a run cut
//! short leaves nothing that the next refuses.
//!
//! A run that a signal ends, SIGINT, SIGTERM or SIGHUP, as Ctrl-C or a
//! shell's timeout sends, kills ngspice's process group first, which is
//! ngspice's own and so not the terminal's.
//!
//! A raw file's version is its contents, never its metadata: each raw file
//! is hashed before the run and after it. One of the same contents that
//! ngspice doesn't state that it wrote (`ledare-status: write <file>`) the
//! run didn't write, an earlier run's or one that the deck reads, and it
//! isn't converted; one that it states that it wrote, the same as before,
//! as an unedited deck's run again writes, is converted whole. One that
//! grew, its first bytes the earlier contents, as ngspice's `appendwrite`
//! writes, had the run's plots appended: those alone are converted, by
//! their indexes in the file. Any other, new or rewritten, is converted
//! whole.

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Once;
use std::sync::atomic::{AtomicI32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::raw::{self, Converted};

/// The deck that `run` runs, in its directory.
pub const DECK: &str = "deck.cir";

/// The directory, in the run's, of what the program writes.
pub const OUTPUT: &str = "out";

/// The file, in [`OUTPUT`], that names each other file of it that the
/// program wrote, one a line: the SHA-256 of what it wrote, in hexadecimal,
/// two spaces and its name.
pub const RECORD: &str = ".written";

/// The file, in [`OUTPUT`], that the program writes the record to before it
/// renames it over the record, so that a run cut short leaves the record
/// whole, the earlier or the later; one that a run cut short leaves is the
/// program's, which the next run removes whatever it holds.
pub const RECORD_TEMPORARY: &str = ".written.new";

/// What the record gives in place of a file's SHA-256 before the file is
/// whole: a file that the next run removes whatever it holds.
pub const PENDING: &str = "pending";

/// The file, in [`OUTPUT`], that holds what ngspice wrote, its output and
/// its errors.
pub const LOG: &str = "ngspice.log";

/// The variable of ngspice's environment by which the bundled ngspice
/// states how each analysis ended, on its error stream, as the kernel sets
/// it, and the beginning of each such line.
pub const STATUS_VARIABLE: &str = "LEDARE_STATUS";
pub const STATUS: &str = "ledare-status: ";

/// The ngspice to run, and what its environment holds beside HOME and
/// [`STATUS_VARIABLE`].
#[derive(Clone, Debug)]
pub struct Ngspice {
    pub program: PathBuf,
    pub environment: Vec<(OsString, OsString)>,
}

/// How a run ended: ngspice's exit status, or none where it ran past its
/// deadline and was killed with every process that it started; its
/// statements of each analysis and its lines of an error, in the order in
/// which it wrote them; each Arrow file written; why a raw file, or a plot
/// of one, wasn't converted; the raw files that the run didn't write; and
/// those that it appended plots to, each with the number of an earlier
/// run's plots before them.
#[derive(Debug)]
pub struct Ran {
    pub status: Option<ExitStatus>,
    pub statements: Vec<String>,
    pub errors: Vec<String>,
    pub converted: Vec<Converted>,
    pub unconverted: Vec<String>,
    pub untouched: Vec<String>,
    pub appended: Vec<(String, usize)>,
}

/// The SHA-256 of `data`, in lower-case hexadecimal.
pub fn sha256(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A raw file's version before the run: its length, its contents' SHA-256,
/// and the number of plots that it holds whole, where it reads whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub(crate) length: usize,
    pub(crate) hash: String,
    pub(crate) plots: Option<usize>,
}

/// The names of the raw files in `directory`, sorted.
fn raw_names(directory: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if name.ends_with(".raw") && name != ".raw" && fs::metadata(entry.path())?.is_file() {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// Each raw file in `directory`, by its name, with its version.
fn snapshots(directory: &Path) -> io::Result<BTreeMap<String, Snapshot>> {
    let mut found = BTreeMap::new();
    for name in raw_names(directory)? {
        let data = fs::read(directory.join(&name))?;
        found.insert(
            name,
            Snapshot {
                length: data.len(),
                hash: sha256(&data),
                plots: raw::whole_plots(&data),
            },
        );
    }
    Ok(found)
}

/// What became of a raw file in the run, of its contents `data` after it
/// and its version before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Untouched,
    /// The run appended plots after this many of an earlier run's.
    Appended(usize),
    /// New, or rewritten.
    Written,
}

pub(crate) fn change(data: &[u8], before: Option<&Snapshot>) -> Change {
    let Some(before) = before else {
        return Change::Written;
    };
    if data.len() == before.length && sha256(data) == before.hash {
        return Change::Untouched;
    }
    match before.plots {
        Some(plots)
            if plots > 0
                && data.len() > before.length
                && sha256(&data[..before.length]) == before.hash =>
        {
            Change::Appended(plots)
        }
        _ => Change::Written,
    }
}

/// The names of the files in `directory` that ngspice's statements say that
/// its `write` wrote, `ledare-status: write ./0_0.raw`.
fn stated_writes(directory: &Path, statements: &[String]) -> HashSet<String> {
    let here = fs::canonicalize(directory).ok();
    statements
        .iter()
        .filter_map(|line| line.strip_prefix(STATUS)?.strip_prefix("write "))
        .filter_map(|path| {
            let path = directory.join(path.trim());
            let parent = fs::canonicalize(path.parent()?).ok();
            (parent.is_some() && parent == here)
                .then(|| path.file_name()?.to_str().map(str::to_string))
                .flatten()
        })
        .collect()
}

/// Whether `line` is one by which ngspice states an error or an analysis
/// that didn't complete.
fn is_error(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("Error")
        || line.starts_with("Fatal error")
        || line.starts_with("doAnalyses:")
        || line.contains("simulation(s) aborted")
        || line.contains("simulation interrupted")
}

/// Whether `name` is a plain file's name, of no directory: what a record
/// may name.
fn plain(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && name != RECORD
        && name != RECORD_TEMPORARY
}

/// The program's record in `output` of what it wrote, each file's name and
/// its contents' SHA-256, or [`PENDING`]; refused where a line isn't a hash,
/// or pending, and a plain file's name.
fn recorded(output: &Path) -> io::Result<Vec<(String, String)>> {
    let text = match fs::read_to_string(output.join(RECORD)) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut entries = Vec::new();
    for line in text.lines() {
        let entry = line.split_once("  ").filter(|(hash, name)| {
            let hashed = hash.len() == 64
                && hash
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase());
            (hashed || *hash == PENDING) && plain(name)
        });
        let Some((hash, name)) = entry else {
            return Err(io::Error::other(format!(
                "{} holds {line:?}, which isn't a SHA-256 and a plain file's name; the \
                 program wrote no such line, so it removes nothing by its record: move \
                 what you keep out of {} and remove it",
                output.join(RECORD).display(),
                output.display()
            )));
        };
        entries.push((name.to_string(), hash.to_string()));
    }
    Ok(entries)
}

/// Empties `output` of what the program wrote there, as its record names,
/// creating it where it is absent; refused, with nothing removed, where it
/// is a link or not a directory, where its record names other than plain
/// file names, where it holds anything that the record doesn't name, or
/// where a file that the record names doesn't hold what it says.
fn emptied(output: &Path) -> io::Result<()> {
    match fs::symlink_metadata(output) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return fs::create_dir(output),
        Err(error) => return Err(error),
        Ok(metadata) if !metadata.file_type().is_dir() => {
            return Err(io::Error::other(format!(
                "{} is a link or a file, where the program writes a directory of its own; \
                 move it elsewhere",
                output.display()
            )));
        }
        Ok(_) => {}
    }
    let entries = recorded(output)?;
    let named: HashSet<&str> = entries.iter().map(|(name, _)| name.as_str()).collect();
    let mut foreign = Vec::new();
    for entry in fs::read_dir(output)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if name != RECORD && name != RECORD_TEMPORARY && !named.contains(name.as_str()) {
            foreign.push(name);
        }
    }
    if !foreign.is_empty() {
        foreign.sort();
        return Err(io::Error::other(format!(
            "{} holds {}, which no run wrote; the program writes its output there, \
             so move them elsewhere",
            output.display(),
            foreign.join(", ")
        )));
    }
    let mut changed = Vec::new();
    for (name, hash) in &entries {
        let path = output.join(name);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
            Ok(metadata) if metadata.file_type().is_dir() => changed.push(name.clone()),
            // A file of a run cut short, which it wrote whatever it holds.
            Ok(_) if hash == PENDING => {}
            Ok(metadata) if !metadata.file_type().is_file() => changed.push(name.clone()),
            Ok(_) => {
                if sha256(&fs::read(&path)?) != *hash {
                    changed.push(name.clone());
                }
            }
        }
    }
    if !changed.is_empty() {
        return Err(io::Error::other(format!(
            "{} holds {}, which isn't what the program wrote there: move it out of {}",
            output.display(),
            changed.join(", "),
            output.display()
        )));
    }
    for (name, _) in &entries {
        match fs::remove_file(output.join(name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    match fs::remove_file(output.join(RECORD_TEMPORARY)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    match fs::remove_file(output.join(RECORD)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Records that the program wrote each file of `written` in `output`, with
/// its contents' SHA-256, or as pending: written whole to
/// [`RECORD_TEMPORARY`] and renamed over the record, so that a signal leaves
/// one record or the other, never one torn.
fn record(output: &Path, written: &[(String, String)]) -> io::Result<()> {
    let text: String = written
        .iter()
        .map(|(name, hash)| format!("{hash}  {name}\n"))
        .collect();
    let temporary = output.join(RECORD_TEMPORARY);
    fs::write(&temporary, text)?;
    fs::rename(&temporary, output.join(RECORD))
}

/// The process group of the ngspice that a run waits for, which a signal
/// that ends the program kills first ([`on_signal`]); 0 where none.
static GROUP: AtomicI32 = AtomicI32::new(0);

/// Kills ngspice's group, where a run waits for one, and ends the program
/// as `signal` would have.
extern "C" fn on_signal(signal: libc::c_int) {
    let group = GROUP.load(Ordering::SeqCst);
    // SAFETY: `kill`, `signal` and `raise` are async-signal-safe, and the
    // group is ngspice's, not yet reaped.
    unsafe {
        if group > 0 {
            libc::kill(-group, libc::SIGKILL);
        }
        libc::signal(signal, libc::SIG_DFL);
        libc::raise(signal);
    }
}

/// Has a signal that ends the program, as Ctrl-C or a shell's timeout
/// sends, kill ngspice's group first, which isn't the terminal's.
fn kill_ngspice_on_signals() {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| {
        let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
        for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            // SAFETY: `on_signal` calls async-signal-safe functions alone.
            unsafe { libc::signal(signal, handler) };
        }
    });
}

/// How `child`, ngspice, ended: its exit status, or none where it ran past
/// `deadline` and was killed with its group; a signal that ends the program
/// meanwhile kills its group first ([`GROUP`]).
fn ended_with(child: &mut Child, deadline: Option<Duration>) -> io::Result<Option<ExitStatus>> {
    kill_ngspice_on_signals();
    GROUP.store(
        libc::pid_t::try_from(child.id()).unwrap_or(0),
        Ordering::SeqCst,
    );
    let end = deadline.map(|deadline| Instant::now() + deadline);
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if let Some(end) = end
            && Instant::now() >= end
        {
            killed(child)?;
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// `child`, ngspice in a group of its own, killed with every process of its
/// group, and reaped.
fn killed(child: &mut Child) -> io::Result<()> {
    if let Ok(group) = libc::pid_t::try_from(child.id()) {
        // SAFETY: `kill` sends a signal to the group that ngspice leads,
        // which, not yet reaped, no other group can be.
        unsafe { libc::kill(-group, libc::SIGKILL) };
    }
    let _ = child.kill();
    child.wait().map(drop)
}

/// Runs ngspice on `directory`'s deck ([`DECK`]) and converts the raw
/// files that it creates or changes there into the directory's output
/// ([`OUTPUT`]), emptied of an earlier run's first; past `deadline`,
/// ngspice is killed with every process that it started, and the raw files
/// that it wrote by then converted. What ngspice wrote is in the log
/// ([`LOG`]).
pub fn run(ngspice: &Ngspice, directory: &Path, deadline: Option<Duration>) -> io::Result<Ran> {
    if !directory.join(DECK).is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("{} holds no {DECK}", directory.display()),
        ));
    }
    let output = directory.join(OUTPUT);
    emptied(&output)?;
    let before = snapshots(directory)?;
    // The log, pending until ngspice ends, so that the next run removes the
    // log of a run cut short whatever it holds.
    let mut written = vec![(LOG.to_string(), PENDING.to_string())];
    record(&output, &written)?;
    let log = File::create(output.join(LOG))?;
    let mut child = Command::new(&ngspice.program)
        .arg("-b")
        .arg(DECK)
        .current_dir(directory)
        .env_clear()
        .envs(ngspice.environment.iter().map(|(key, value)| (key, value)))
        .env("HOME", directory)
        .env(STATUS_VARIABLE, "1")
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        // A group of its own, which a deadline kills whole, a `shell`
        // command's processes with it.
        .process_group(0)
        .spawn()?;
    let ended = ended_with(&mut child, deadline);
    GROUP.store(0, Ordering::SeqCst);
    let status = ended?;
    let logged = fs::read(output.join(LOG))?;
    written[0].1 = sha256(&logged);
    record(&output, &written)?;
    let ngspice_wrote = String::from_utf8_lossy(&logged).into_owned();
    let statements: Vec<String> = ngspice_wrote
        .lines()
        .filter(|line| line.starts_with(STATUS))
        .map(str::to_string)
        .collect();
    let stated = stated_writes(directory, &statements);
    let errors = ngspice_wrote
        .lines()
        .filter(|line| is_error(line))
        .map(str::to_string)
        .collect();
    let mut converted = Vec::new();
    let mut unconverted = Vec::new();
    let mut untouched = Vec::new();
    let mut appended = Vec::new();
    let mut taken = HashSet::new();
    for name in raw_names(directory)? {
        let data = fs::read(directory.join(&name))?;
        let from = match change(&data, before.get(&name)) {
            Change::Untouched if stated.contains(&name) => 0,
            Change::Untouched => {
                untouched.push(name);
                continue;
            }
            Change::Appended(plots) => {
                appended.push((name.clone(), plots));
                plots
            }
            Change::Written => 0,
        };
        // Each Arrow file is recorded pending before it is created, and
        // with its hash once it is whole.
        let mut note = |arrow: &str, whole: bool| -> Result<(), String> {
            let hash = if whole {
                sha256(&fs::read(output.join(arrow)).map_err(|e| e.to_string())?)
            } else {
                PENDING.to_string()
            };
            match written.iter_mut().find(|(name, _)| name == arrow) {
                Some(entry) => entry.1 = hash,
                None => written.push((arrow.to_string(), hash)),
            }
            record(&output, &written).map_err(|error| error.to_string())
        };
        let (files, problem) = raw::convert(&name, &data, from, &output, &mut taken, &mut note);
        converted.extend(files);
        unconverted.extend(problem);
    }
    Ok(Ran {
        status,
        statements,
        errors,
        converted,
        unconverted,
        untouched,
        appended,
    })
}
