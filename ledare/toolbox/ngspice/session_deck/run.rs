// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Runs ngspice on a directory's `deck.cir`, as the solver's kernel runs a
//! session's deck: in that directory, its environment cleared but for what
//! the launcher needs, HOME the directory, so that ngspice reads the
//! directory's `.spiceinit`, and the bundled ngspice's statements of each
//! analysis on (//third_party/ngspice:analysis_status.patch). It then
//! writes every raw file in the directory as Arrow files (`raw`). Nothing
//! here holds the deck to anything: the kernel's checks are the kernel's.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::raw::{self, Converted};

/// The deck that `run` runs, in its directory.
pub const DECK: &str = "deck.cir";

/// The file that holds what ngspice wrote, its output and its errors.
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
/// deadline and was killed; its statements of each analysis and its lines
/// of an error, in the order in which it wrote them; and each Arrow file
/// written, or why a raw file wasn't converted.
#[derive(Debug)]
pub struct Ran {
    pub status: Option<ExitStatus>,
    pub statements: Vec<String>,
    pub errors: Vec<String>,
    pub converted: Vec<Converted>,
    pub unconverted: Vec<String>,
}

/// The names of the files in `directory` that end with `suffix`, sorted.
fn named(directory: &Path, suffix: &str) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        if let Some(name) = entry.file_name().to_str()
            && name.ends_with(suffix)
            && name.len() > suffix.len()
        {
            names.push(name.to_string());
        }
    }
    names.sort();
    Ok(names)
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

/// Runs ngspice on `directory`'s deck ([`DECK`]) and converts the raw
/// files that it leaves there: first removing the raw and Arrow files of an
/// earlier run, so that those that are there after are this run's; ngspice
/// killed past `deadline`, and the raw files that it wrote by then
/// converted. What ngspice wrote is in the log ([`LOG`]).
pub fn run(ngspice: &Ngspice, directory: &Path, deadline: Option<Duration>) -> io::Result<Ran> {
    if !directory.join(DECK).is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("{} holds no {DECK}", directory.display()),
        ));
    }
    for name in named(directory, ".raw")?
        .into_iter()
        .chain(named(directory, ".arrow")?)
    {
        fs::remove_file(directory.join(name))?;
    }
    let log = File::create(directory.join(LOG))?;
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
        .spawn()?;
    let end = deadline.map(|deadline| Instant::now() + deadline);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        if let Some(end) = end
            && Instant::now() >= end
        {
            // The launcher execs ngspice, so the process is ngspice.
            child.kill()?;
            child.wait()?;
            break None;
        }
        thread::sleep(Duration::from_millis(10));
    };
    let written = String::from_utf8_lossy(&fs::read(directory.join(LOG))?).into_owned();
    let statements = written
        .lines()
        .filter(|line| line.starts_with(STATUS))
        .map(str::to_string)
        .collect();
    let errors = written
        .lines()
        .filter(|line| is_error(line))
        .map(str::to_string)
        .collect();
    let mut converted = Vec::new();
    let mut unconverted = Vec::new();
    let mut taken = HashSet::new();
    for name in named(directory, ".raw")? {
        match raw::convert(directory, &name, &mut taken) {
            Ok(files) => converted.extend(files),
            Err(error) => unconverted.push(error),
        }
    }
    Ok(Ran {
        status,
        statements,
        errors,
        converted,
        unconverted,
    })
}
