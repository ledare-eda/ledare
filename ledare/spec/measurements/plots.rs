// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The plots that a measurement type's program reads where an analysis's
//! result names its plot (protocol.proto, `AnalysisResult.plot`) rather
//! than holding its values: each found among the results' directories that
//! the program is given, as the runner finds a session (ledare/spec/runner/
//! results.rs, `Results`), opened when a value of it is first read, at most
//! once, and read a vector at a time with `waveforms_read`, whose values are
//! slices of the file's map, so that no value that a type doesn't ask for
//! is read (decisions/specs.md, "A measurement type is a program of its
//! own, ...").
//!
//! A plot is read through a map of its file, which is sound only where
//! nothing modifies or truncates the file while anything read of it lives.
//! That promise is made once, where the directories are given:
//! [`Directories::new`] is `unsafe`, and its caller says why it holds (the
//! program's extension, `_plots`, of the directories of the program's
//! command line). What a request names wrongly, or a file holds wrongly, is
//! the data's ([`Unread::Data`]), in words that name the session and the
//! file and no path; what the filesystem fails to give, or anything but a
//! file where a plot's is, is the machine's ([`Unread::Io`]), as
//! results.rs's `Unread` splits them.

use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use waveforms_read::{Series, Values, Waveforms};

/// Why a plot's values aren't given: of the data, what the request names
/// wrongly or the file holds wrongly, which is the call's error; or of the
/// machine, what the filesystem failed to give, which fails the program, so
/// that Bazel caches no fault of the machine's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unread {
    Data(String),
    Io(String),
}

/// Whether `name` is one entry's of a directory: not empty, `.` or `..`,
/// and without a separator, so that a name that a request gives, joined
/// onto a directory, names an entry of it; the rule of results.rs's
/// `component`, by which the runner joins names.
pub fn component(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\0'])
}

/// What an analysis's result names of its plot (protocol.proto's `Plot`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    /// Whether its session simulated with the models that deal mismatch.
    pub mismatch_models: bool,
    /// Its session's directory's name.
    pub session: String,
    /// Its Arrow file's name in the session's directory.
    pub file: String,
    /// Its points, which the file is held to.
    pub points: u64,
}

/// The results' directories that a program reads plots of: those of the
/// sessions with the PDK's models, and those of the sessions with the
/// models that deal mismatch, each holding sessions' directories by their
/// digests.
#[derive(Debug, PartialEq, Eq)]
pub struct Directories {
    results: Vec<PathBuf>,
    mismatch: Vec<PathBuf>,
}

impl Directories {
    /// The plots in `results` and `mismatch`.
    ///
    /// # Safety
    ///
    /// No file under `results` or `mismatch` may be modified or truncated
    /// while what this returns, or anything read of it (a [`Plot`], its
    /// [`Values`]), lives, as its plots are read through maps of their files
    /// (`Waveforms::open_file`).
    pub unsafe fn new(results: Vec<PathBuf>, mismatch: Vec<PathBuf>) -> Directories {
        Directories { results, mismatch }
    }

    /// The plot that `reference` names, unopened: refused where its
    /// session's or its file's name isn't one entry's.
    pub fn plot(self: &Arc<Self>, reference: Reference) -> Result<Plot, Unread> {
        for (what, name) in [
            ("a session's directory", &reference.session),
            ("a plot's file", &reference.file),
        ] {
            if !component(name) {
                return Err(Unread::Data(format!(
                    "{} isn't the name of {what}",
                    ledare_literals::quoted(name)
                )));
            }
        }
        Ok(Plot {
            directories: Arc::clone(self),
            reference,
            opened: OnceLock::new(),
        })
    }

    /// The path of `reference`'s file in the first directory of its
    /// session's models that has it: where none has it, the data's; and
    /// anything else that the filesystem says of it, as a file in its
    /// session's directory's place, the machine's.
    fn find(&self, reference: &Reference) -> Result<PathBuf, Unread> {
        let directories = if reference.mismatch_models {
            &self.mismatch
        } else {
            &self.results
        };
        for directory in directories {
            let path = directory.join(&reference.session).join(&reference.file);
            match std::fs::metadata(&path) {
                Ok(_) => return Ok(path),
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(Unread::Io(format!("{}: {error}", path.display()))),
            }
        }
        Err(Unread::Data(format!(
            "missing plot {} of {}{}",
            ledare_literals::quoted(&reference.file),
            ledare_literals::quoted(&reference.session),
            if reference.mismatch_models {
                " with the models that deal mismatch"
            } else {
                ""
            }
        )))
    }
}

/// An analysis's plot, as its result names it: opened when a vector of it
/// is first read, once, and held to its reference's points.
#[derive(Debug)]
pub struct Plot {
    directories: Arc<Directories>,
    reference: Reference,
    opened: OnceLock<Result<Waveforms, Unread>>,
}

impl Plot {
    /// The points that its reference states, each series' length, which
    /// its file is held to when it is opened.
    pub fn points(&self) -> u64 {
        self.reference.points
    }

    /// The values of its vector at `index`, its file opened where this is
    /// its first read, and what that gave kept for every later read: of the
    /// data, a missing file, an empty one, one that the reader refuses, one
    /// of other points than the reference's, or a vector past its vectors;
    /// of the machine, what the filesystem fails to give.
    pub fn vector(&self, index: usize) -> Result<Values, Unread> {
        let plot = self
            .opened
            .get_or_init(|| self.open())
            .as_ref()
            .map_err(Clone::clone)?;
        plot.vector(index).map_err(|error| self.refused(&error.0))
    }

    /// The data's error `why` of this plot, naming its file and session.
    fn refused(&self, why: &str) -> Unread {
        Unread::Data(format!(
            "{} of {} doesn't read as a plot: {why}",
            ledare_literals::quoted(&self.reference.file),
            ledare_literals::quoted(&self.reference.session)
        ))
    }

    /// Its file, found ([`Directories::find`]), mapped and checked whole
    /// but its values, and held to the reference's points.
    fn open(&self) -> Result<Waveforms, Unread> {
        let path = self.directories.find(&self.reference)?;
        let machine = |error: String| Unread::Io(format!("{}: {error}", path.display()));
        let file = std::fs::File::open(&path).map_err(|error| machine(error.to_string()))?;
        let metadata = file
            .metadata()
            .map_err(|error| machine(error.to_string()))?;
        if !metadata.is_file() {
            return Err(machine("not a file".to_string()));
        }
        if metadata.len() == 0 {
            return Err(self.refused("the file is empty"));
        }
        // SAFETY: whoever made `self.directories` promised that no file
        // under them is modified or truncated while they, or anything read
        // of them, live (`Directories::new`); `path` is under one of them,
        // as the names joined to it are each one entry's (`plot`); and what
        // this returns is kept in `self`, which holds `self.directories`, as
        // is everything read of it.
        let found = unsafe { Waveforms::open_file(&file) }.map_err(|error| {
            // A map that the system refuses, apart from what the reader
            // says of the file's contents (results.rs, `SessionFiles::plot`).
            if error.0.starts_with("mapping the file") {
                machine(error.0)
            } else {
                self.refused(&error.0)
            }
        })?;
        if found.points() as u64 != self.reference.points {
            return Err(self.refused(&format!(
                "it has {} points, where its result says {}",
                found.points(),
                self.reference.points
            )));
        }
        Ok(found)
    }
}

/// Writes `series`' values into `into`, each as its native-endian bytes, in
/// order, where `into` holds 8 bytes for each of them.
pub fn copy_values(series: &Series, into: &mut [u8]) -> Result<(), String> {
    if into.len() != series.len() * 8 {
        return Err(format!("{} bytes for {} values", into.len(), series.len()));
    }
    let mut chunks = into.chunks_exact_mut(8);
    for slice in series.slices() {
        for (value, chunk) in slice.iter().zip(&mut chunks) {
            chunk.copy_from_slice(&value.to_ne_bytes());
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "plots_tests.rs"]
mod tests;
