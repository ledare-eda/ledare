// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The plots that a measurement type's program reads, which its analyses'
//! results name (protocol.proto, `AnalysisResult.plot`), each series its
//! vector there: each found in the first of the results'
//! directories of its session's set of models that holds the session, of
//! those given in their order (protocol.proto's `Plot`), opened
//! when a value of it is first read, once for each analysis's result that
//! names it, and read a vector at a time with `waveforms_read`, whose values
//! are slices of the file's map, so that a type is given the values of the
//! vectors that it asks for alone (decisions/specs.md, "A measurement type
//! is a program of its own, ..."); or, for a caller in the type's own
//! process, held in memory ([`Memory`]), the vectors that its results name
//! alone, which it refuses in the same words.
//!
//! A plot is read through a map of its file, which is sound only where
//! nothing modifies or truncates the file while anything read of it lives.
//! So [`Directories::copying`] maps each plot of a private copy of its file,
//! which no other process can name (`waveforms_read::private_copy`); and
//! [`Directories::new`], which maps each in place, is `unsafe`: its caller
//! promises that no file reached through the directories is modified or
//! truncated, which a Bazel action's inputs meet, and says why (the
//! program's extension, `_plots`, of the directories of the program's
//! command line alone). What a request names wrongly, or a file holds
//! wrongly, is the data's ([`Unread::Data`]), in words that name the session
//! and the file as the request gives them and no path of the machine's; what the filesystem fails to give, or anything
//! but a regular file where a plot's is, is the machine's ([`Unread::Io`]),
//! as results.rs's `Unread` splits them, and the directories keep the first
//! such failure ([`Directories::failure`]), so that the program fails
//! whatever a type does with the error that it was given.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::ErrorKind;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use waveforms_read::{Series, Values, Waveforms};

/// The file of a session's protobuf in its directory (the kernel's
/// `SESSION`, results.rs's), whose presence marks the session's directory.
pub const SESSION: &str = "session.binpb";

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

/// The data's error of `name`, which a request gives as the name of `what`
/// and which isn't one: not one entry's (`component`), or longer than the
/// filesystem lets an entry's name be, which the filesystem says where the
/// name is looked up, and which is the request's fault as the other is, not
/// the machine's.
fn not_a_name(name: &str, what: &str) -> Unread {
    Unread::Data(format!(
        "{} isn't the name of {what}",
        ledare_literals::quoted(name)
    ))
}

/// What an analysis's result names of its plot (protocol.proto's `Plot`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    /// The set of models that its session simulated with.
    pub set: String,
    /// Its session's directory's name.
    pub session: String,
    /// Its Arrow file's name in the session's directory.
    pub file: String,
    /// Its points, which the file is held to.
    pub points: u64,
}

impl Reference {
    /// Refused, as the data's, where its session's or its file's name isn't
    /// one entry's (`component`), before anything is read of it.
    pub fn checked(&self) -> Result<(), Unread> {
        for (what, name) in [
            ("a session's directory", &self.session),
            ("a plot's file", &self.file),
        ] {
            if !component(name) {
                return Err(not_a_name(name, what));
            }
        }
        Ok(())
    }

    /// The data's error of a session that nothing given holds of its set,
    /// in the words of a session of the simulator's first set, `first`, the
    /// first set that the reader was given (the ngspice simulator's
    /// `ordinary`), as they were before a simulator had sets; of another
    /// set, naming it.
    fn missing(&self, first: Option<&str>) -> Unread {
        let set = if first == Some(self.set.as_str()) {
            String::new()
        } else {
            format!(" of the set {}", ledare_literals::quoted(&self.set))
        };
        Unread::Data(format!(
            "missing simulation result {}{set}",
            ledare_literals::quoted(&self.session)
        ))
    }

    /// The data's error of a session held without its plot.
    fn no_plot(&self) -> Unread {
        Unread::Data(format!(
            "the session {} has no plot {}",
            ledare_literals::quoted(&self.session),
            ledare_literals::quoted(&self.file)
        ))
    }

    /// The data's error `why` of its plot, naming its file and session.
    fn refused(&self, why: &str) -> Unread {
        Unread::Data(format!(
            "{} of {} doesn't read as a plot: {why}",
            ledare_literals::quoted(&self.file),
            ledare_literals::quoted(&self.session)
        ))
    }

    /// The data's error of its plot found of `points` points, where it
    /// states others.
    fn other_points(&self, points: u64) -> Unread {
        self.refused(&format!(
            "it has {points} points, where its result says {}",
            self.points
        ))
    }
}

/// The results' directories that a program reads plots of, each of a set
/// of models, each holding sessions' directories by their names; whether it
/// maps each plot in place or of a private copy; and the first failure of
/// the machine's that a read of them met.
#[derive(Debug)]
pub struct Directories {
    /// Each set's directories, in the order given, the sets in the order in
    /// which they were first given.
    sets: Vec<(String, Vec<PathBuf>)>,
    in_place: bool,
    failure: OnceLock<String>,
}

/// Two are equal where their directories are, in their orders, however
/// they map and whatever their reads met.
impl PartialEq for Directories {
    fn eq(&self, other: &Self) -> bool {
        self.sets == other.sets
    }
}

/// `results`, each a set's directory, as each set's directories in the
/// order given, the sets in the order in which they were first given.
fn by_set(results: Vec<(String, PathBuf)>) -> Vec<(String, Vec<PathBuf>)> {
    let mut sets: Vec<(String, Vec<PathBuf>)> = Vec::new();
    for (set, directory) in results {
        match sets.iter_mut().find(|(found, _)| *found == set) {
            Some((_, directories)) => directories.push(directory),
            None => sets.push((set, vec![directory])),
        }
    }
    sets
}

impl Eq for Directories {}

impl Directories {
    /// The plots in `results`, each a set's directory, each mapped in place.
    ///
    /// # Safety
    ///
    /// No file reached through `results`, whatever links lead
    /// to it, may be modified or truncated while what this returns, or
    /// anything read of it (a [`Plot`], its [`Values`]), lives, as its plots
    /// are read through maps of their files (`Waveforms::open_file`): a
    /// name in a directory may be a link to a file elsewhere, as every
    /// input of a Bazel action is in its sandbox.
    pub unsafe fn new(results: Vec<(String, PathBuf)>) -> Directories {
        Directories {
            sets: by_set(results),
            in_place: true,
            failure: OnceLock::new(),
        }
    }

    /// The plots in `results`, each a set's directory, each read of a private copy
    /// of its file, made as the plot is opened, which no other process can
    /// name (`waveforms_read::private_copy`), so that a directory that
    /// anyone may write changes nothing that it maps. It needs no promise,
    /// but trusts the processes of its own user, as the private copy does;
    /// and it fails, as the machine's, where it can't make a copy.
    pub fn copying(results: Vec<(String, PathBuf)>) -> Directories {
        Directories {
            sets: by_set(results),
            in_place: false,
            failure: OnceLock::new(),
        }
    }

    /// Whether its plots are mapped in place, of files that its maker
    /// promised to keep as they are ([`Directories::new`]), rather than each
    /// read of a private copy made as it is opened: where so, two plots of
    /// one reference hold the same values, which two copies, made at
    /// different times of a file that anyone may write, needn't.
    pub fn in_place(&self) -> bool {
        self.in_place
    }

    /// The first failure of the machine's that a read of a plot of these
    /// directories met, which the program fails of, whether or not the
    /// type that was given it raised it on.
    pub fn failure(&self) -> Option<&str> {
        self.failure.get().map(String::as_str)
    }

    /// The plot that `reference` names, unopened: refused where its
    /// session's or its file's name isn't one entry's.
    pub fn plot(self: &Arc<Self>, reference: Reference) -> Result<Plot, Unread> {
        reference.checked()?;
        Ok(Plot {
            directories: Arc::clone(self),
            reference,
            opened: OnceLock::new(),
        })
    }

    /// The path of `reference`'s file in its session's directory, in the
    /// first directory of the session's set that holds the session, its
    /// protobuf ([`SESSION`]), which it doesn't read: a directory that
    /// holds no session of the name, or that isn't there, is passed over, so
    /// that a plot without its session, as a stale result leaves, is never
    /// read. Of the data, a session that no directory of its set holds, or
    /// whose directory holds no file of the name; of the
    /// machine, anything else that the filesystem says of either, as a file
    /// where the session's directory is, or an entry of the file's name that
    /// isn't a regular file, which it doesn't open.
    fn find(&self, reference: &Reference) -> Result<PathBuf, Unread> {
        let directories: &[PathBuf] = self
            .sets
            .iter()
            .find(|(set, _)| *set == reference.set)
            .map(|(_, directories)| directories.as_slice())
            .unwrap_or_default();
        let machine =
            |path: &Path, error: std::io::Error| Unread::Io(format!("{}: {error}", path.display()));
        for directory in directories {
            let session = directory.join(&reference.session);
            let marked = session.join(SESSION);
            match std::fs::metadata(&marked) {
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) if error.kind() == ErrorKind::InvalidFilename => {
                    return Err(not_a_name(&reference.session, "a session's directory"));
                }
                Err(error) => return Err(machine(&marked, error)),
                Ok(_) => {}
            }
            let path = session.join(&reference.file);
            return match std::fs::metadata(&path) {
                Ok(found) if found.is_file() => Ok(path),
                Err(error) if error.kind() == ErrorKind::InvalidFilename => {
                    Err(not_a_name(&reference.file, "a plot's file"))
                }
                Ok(_) => Err(Unread::Io(format!(
                    "{}: not a regular file",
                    path.display()
                ))),
                Err(error) if error.kind() == ErrorKind::NotFound => Err(reference.no_plot()),
                Err(error) => Err(machine(&path, error)),
            };
        }
        Err(reference.missing(self.sets.first().map(|(set, _)| set.as_str())))
    }
}

/// An analysis's plot, as its result names it: opened when a vector of it
/// is first read, once for this result, and held to its reference's points.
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
    /// data, a missing session or file, an empty one, one that the reader
    /// refuses, one of other points than the reference's, or a vector past
    /// its vectors; of the machine, what the filesystem fails to give,
    /// which its directories keep ([`Directories::failure`]).
    pub fn vector(&self, index: usize) -> Result<Values, Unread> {
        let found = match self.opened.get_or_init(|| self.open()) {
            Ok(plot) => plot.vector(index).map_err(|error| self.refused(&error.0)),
            Err(why) => Err(why.clone()),
        };
        if let Err(Unread::Io(why)) = &found {
            let _ = self.directories.failure.set(why.clone());
        }
        found
    }

    /// The data's error `why` of this plot, naming its file and session.
    fn refused(&self, why: &str) -> Unread {
        self.reference.refused(why)
    }

    /// Its file, found ([`Directories::find`]), opened without waiting on
    /// what may have taken its name since (`O_NONBLOCK`), held again to be
    /// a regular file, mapped in place or of a private copy, checked whole
    /// but its values, and held to the reference's points.
    fn open(&self) -> Result<Waveforms, Unread> {
        let path = self.directories.find(&self.reference)?;
        let machine = |error: String| Unread::Io(format!("{}: {error}", path.display()));
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&path)
            .map_err(|error| machine(error.to_string()))?;
        let metadata = file
            .metadata()
            .map_err(|error| machine(error.to_string()))?;
        if !metadata.is_file() {
            return Err(machine("not a regular file".to_string()));
        }
        if metadata.len() == 0 {
            return Err(self.refused("the file is empty"));
        }
        let file: File = if self.directories.in_place {
            file
        } else {
            waveforms_read::private_copy(file, |path| std::fs::remove_file(path))
                .map_err(machine)?
        };
        // SAFETY: of directories mapped in place, whoever made
        // `self.directories` promised that no file reached through them is
        // modified or truncated while they, or anything read of them, live
        // (`Directories::new`); `path` is reached through one of them, as
        // the names joined to it are each one entry's (`plot`), and what this
        // returns is kept in `self`, which holds `self.directories`, as is
        // everything read of it. Of directories read of copies, `file` is a
        // private copy that no other process can name, as it was unlinked,
        // and its directory removed, before anything was copied into it, and
        // that no other user's process could open, by its mode
        // (`waveforms_read::private_copy`); a process of this user that
        // opened it while it was empty could write through that, which the
        // framework, trusting its own user's processes, doesn't guard
        // against.
        let found = unsafe { Waveforms::open_file(&file) }.map_err(|error| {
            if error.is_machine() {
                machine(error.0)
            } else {
                self.refused(&error.0)
            }
        })?;
        if found.points() as u64 != self.reference.points {
            return Err(self.reference.other_points(found.points() as u64));
        }
        Ok(found)
    }
}

/// Plots held in memory rather than read of files, for a caller in the
/// process of the type that reads them, which reads a session's files
/// before it removes them (the framework's in-process callers): of each plot
/// that its results name, by its session's set, its session's and its
/// file's names, its points and the vectors that they name, each a `V`, its
/// values as the caller keeps them. What it holds is never replaced, so that
/// two results that name one plot of it hold the same values, and no read of
/// it fails of the machine. What it doesn't hold it refuses in the words of
/// [`Directories`]: a session that it holds nothing of, one that it holds
/// without the plot, and a plot of other points; and a vector of a plot that
/// it holds but not that vector as one that the plot doesn't read.
pub struct Memory<V> {
    plots: BTreeMap<(String, String, String), Held<V>>,
    /// The set of the first plot that it held, as [`Directories`]' first
    /// set is the first that it was given.
    first: Option<String>,
}

/// A plot as [`Memory`] holds it: its points, and its vectors by position.
struct Held<V> {
    points: u64,
    vectors: BTreeMap<usize, V>,
}

impl<V> Default for Memory<V> {
    fn default() -> Self {
        Memory {
            plots: BTreeMap::new(),
            first: None,
        }
    }
}

impl<V> Memory<V> {
    /// Holds `vector` as the vector at `index` of the plot that `reference`
    /// names, of its points: refused where it holds the plot of other
    /// points, or that vector of other values, as `same` compares two, so
    /// that nothing that it holds is replaced; one of the same values is
    /// held once.
    pub fn hold(
        &mut self,
        reference: &Reference,
        index: usize,
        vector: V,
        same: impl Fn(&V, &V) -> bool,
    ) -> Result<(), String> {
        let key = (
            reference.set.clone(),
            reference.session.clone(),
            reference.file.clone(),
        );
        self.first.get_or_insert_with(|| reference.set.clone());
        let held = self.plots.entry(key).or_insert_with(|| Held {
            points: reference.points,
            vectors: BTreeMap::new(),
        });
        let plot = || {
            format!(
                "{} of {}",
                ledare_literals::quoted(&reference.file),
                ledare_literals::quoted(&reference.session)
            )
        };
        if held.points != reference.points {
            return Err(format!(
                "{} is held of {} points, and given of {}",
                plot(),
                held.points,
                reference.points
            ));
        }
        match held.vectors.get(&index) {
            Some(kept) if !same(kept, &vector) => Err(format!(
                "vector {index} of {} is held of other values than given",
                plot()
            )),
            Some(_) => Ok(()),
            None => {
                held.vectors.insert(index, vector);
                Ok(())
            }
        }
    }

    /// Every vector that it holds, each the reference of its plot and its
    /// position there, in order.
    pub fn vectors(&self) -> impl Iterator<Item = (Reference, usize, &V)> {
        self.plots.iter().flat_map(|((set, session, file), held)| {
            held.vectors.iter().map(move |(index, vector)| {
                (
                    Reference {
                        set: set.clone(),
                        session: session.clone(),
                        file: file.clone(),
                        points: held.points,
                    },
                    *index,
                    vector,
                )
            })
        })
    }

    /// The vector at `index` of the plot that `reference` names: refused
    /// where a name isn't one entry's, as [`Directories::plot`] refuses it,
    /// or where it isn't held, of its points, in [`Directories`]' words.
    pub fn vector(&self, reference: &Reference, index: usize) -> Result<&V, Unread> {
        reference.checked()?;
        let key = (
            reference.set.clone(),
            reference.session.clone(),
            reference.file.clone(),
        );
        let Some(held) = self.plots.get(&key) else {
            let session_held = self
                .plots
                .keys()
                .any(|(set, session, _)| *set == reference.set && *session == reference.session);
            return Err(if session_held {
                reference.no_plot()
            } else {
                reference.missing(self.first.as_deref())
            });
        };
        if held.points != reference.points {
            return Err(reference.other_points(held.points));
        }
        held.vectors
            .get(&index)
            .ok_or_else(|| reference.refused(&format!("its vector {index} isn't held")))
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
