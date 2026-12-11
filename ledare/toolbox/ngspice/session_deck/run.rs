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
//! ngspice's log and the Arrow files, each named in the directory's record
//! of what it wrote ([`RECORD`]). A run removes the files that the record
//! names and no other, and refuses to run where the directory holds one
//! that it doesn't name, so that the program deletes no file that it didn't
//! write. A raw file that the run didn't create or change, an earlier run's
//! or one that the deck reads, is never converted as this run's.

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::raw::{self, Converted};

/// The deck that `run` runs, in its directory.
pub const DECK: &str = "deck.cir";

/// The directory, in the run's, of what the program writes.
pub const OUTPUT: &str = "out";

/// The file, in [`OUTPUT`], that names each other file of it that the
/// program wrote, one a line.
pub const RECORD: &str = ".written";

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
/// of one, wasn't converted; and the raw files that the run didn't write.
#[derive(Debug)]
pub struct Ran {
    pub status: Option<ExitStatus>,
    pub statements: Vec<String>,
    pub errors: Vec<String>,
    pub converted: Vec<Converted>,
    pub unconverted: Vec<String>,
    pub untouched: Vec<String>,
}

/// What tells a raw file's version apart: its inode, its length and the
/// time of its last change.
type Version = (u64, u64, i64, i64);

/// Each raw file in `directory`, by its name, with its version.
fn raw_files(directory: &Path) -> io::Result<BTreeMap<String, Version>> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if !name.ends_with(".raw") || name == ".raw" {
            continue;
        }
        let metadata = entry.metadata()?;
        if metadata.is_file() {
            found.insert(
                name,
                (
                    metadata.ino(),
                    metadata.len(),
                    metadata.mtime(),
                    metadata.mtime_nsec(),
                ),
            );
        }
    }
    Ok(found)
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

/// Empties `output` of what the program wrote there, as its record names,
/// creating it where it is absent; refused where it holds anything that
/// the record doesn't name.
fn emptied(output: &Path) -> io::Result<()> {
    if !output.exists() {
        return fs::create_dir(output);
    }
    let record = output.join(RECORD);
    let named: HashSet<String> = match fs::read_to_string(&record) {
        Ok(text) => text.lines().map(str::to_string).collect(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => HashSet::new(),
        Err(error) => return Err(error),
    };
    let mut foreign = Vec::new();
    for entry in fs::read_dir(output)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if name != RECORD && !named.contains(&name) {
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
    for name in &named {
        match fs::remove_file(output.join(name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    match fs::remove_file(&record) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Records that the program wrote `names` in `output`.
fn record(output: &Path, names: &[String]) -> io::Result<()> {
    let text: String = names.iter().map(|name| format!("{name}\n")).collect();
    fs::write(output.join(RECORD), text)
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
    let mut written = vec![LOG.to_string()];
    record(&output, &written)?;
    let before = raw_files(directory)?;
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
    let end = deadline.map(|deadline| Instant::now() + deadline);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        if let Some(end) = end
            && Instant::now() >= end
        {
            killed(&mut child)?;
            break None;
        }
        thread::sleep(Duration::from_millis(10));
    };
    let ngspice_wrote = String::from_utf8_lossy(&fs::read(output.join(LOG))?).into_owned();
    let statements = ngspice_wrote
        .lines()
        .filter(|line| line.starts_with(STATUS))
        .map(str::to_string)
        .collect();
    let errors = ngspice_wrote
        .lines()
        .filter(|line| is_error(line))
        .map(str::to_string)
        .collect();
    let mut converted = Vec::new();
    let mut unconverted = Vec::new();
    let mut untouched = Vec::new();
    let mut taken = HashSet::new();
    for (name, version) in raw_files(directory)? {
        if before.get(&name) == Some(&version) {
            untouched.push(name);
            continue;
        }
        let (files, problem) = raw::convert(directory, &name, &output, &mut taken);
        written.extend(files.iter().map(|file| file.arrow.clone()));
        record(&output, &written)?;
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
    })
}
