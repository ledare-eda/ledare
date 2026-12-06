// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The results of a pool's sessions, as a check reads them (as the retired
//! preparation.py's `Results` did): each request's by its digest and its
//! models, from the directories that the solver's actions wrote, each a
//! session's directory of files ([`SessionFiles`]), and of a request that a
//! session of several simulated, its own of its session's (`member`); and a
//! planned simulation's results, each analysis's plot read from its Arrow
//! file with `waveforms_read`, decoded into `protocol::SimulationResult`
//! (`simulation_result`, `simulation_result_in`), given the simulation's
//! [`Lookup`], in the [`Form`] that its caller chooses: each series' values,
//! or each analysis's plot by its names and each series' vector by its
//! position there, which a type's program reads in place. A result that the
//! data doesn't give is apart from one that the filesystem failed to read
//! (`Unread`).
//!
//! A session's directory, as the kernel writes it (toolbox/ngspice/solver), is
//! its protobuf, `session.binpb`, of the request's digest and its text
//! outputs, and each plot's Arrow file, its output's name with `.raw`
//! replaced by `.arrow`. A plot is read through a map of its file
//! (`waveforms_read`), which is sound only where nothing modifies or
//! truncates the file while anything read of it lives. That promise is made
//! once, where the directories are given: [`SessionFiles::open`] and
//! [`SessionFiles::read`] of a session's directory, and [`Results::new`] of
//! a pool's, are `unsafe`, and each caller says why it holds. A solver
//! action's outputs, which no build modifies while an action that reads
//! them runs, meet it, and so does a directory that its caller created and
//! that nothing else writes, as the framework's own temporary directories;
//! a directory of anyone else's is read from a private copy
//! (ledare/spec/measurements/framework/decode.py).

use std::collections::BTreeMap;
use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use buffa::MessageField;
use preparation_rust_proto::ledare::spec::{CombinedSession, PreparedSession};
use session_buffa_proto::ledare::sim::{SessionResult, Waveform};
use waveforms_read::{Values, Waveforms};

use crate::lookup::Lookup;
use crate::protocol;

/// The file of a session's protobuf in its directory (the kernel's
/// `SESSION`).
pub const SESSION: &str = "session.binpb";

/// The name of the file of the plot output `name` in its session's
/// directory: `name` with `.raw` replaced by `.arrow`, as the kernel names
/// it (its `plot_file`); none of a name that doesn't end with `.raw`, which
/// no plot's does.
pub fn plot_file(name: &str) -> Option<String> {
    name.strip_suffix(".raw")
        .map(|stem| format!("{stem}.arrow"))
}

/// The `plot_prefix` of a `Noise` analysis (the deck compiler's
/// `Analysis::plot_prefix`), whose plot holds `onoise_spectrum` and
/// `inoise_spectrum` rather than fixture voltages, currents or probes.
pub const NOISE_PLOT_PREFIX: &str = "noise spectral density curves";

/// Why a result isn't given: of the data, a result missing, of another
/// request or that doesn't decode, or what it read back, which a call's
/// extraction records as its refusal, as a Python check's test records a
/// reader's error; or of the machine, what the filesystem failed to give, as
/// too many open files or an I/O error, which fails the action, as
/// block.py's `raise_transient` fails dut's, so that Bazel caches no fault
/// of the machine's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unread {
    Data(String),
    Io(String),
}

impl fmt::Display for Unread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unread::Data(why) | Unread::Io(why) => f.write_str(why),
        }
    }
}

/// Where a request that a session of several simulated is: its session's
/// digest, its position there, and the outputs that its members share.
type Member = (String, usize, Vec<String>);

/// A session's files, as the kernel wrote them in its directory: its
/// protobuf, of the request's digest and its text outputs, and each plot's
/// Arrow file; or the files of a request that a session of several
/// simulated, its own outputs of its session's under their own names, and
/// those that its session's members share under theirs, as `member` makes
/// it, which copies nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionFiles {
    directory: PathBuf,
    /// The request's digest: of a member, its own.
    digest: String,
    /// The session's text outputs, by their names in the session.
    texts: Vec<Waveform>,
    /// Of a member, the prefix of its outputs' names in the session,
    /// `m<position>_`, and the outputs that its session's members share.
    member: Option<(String, Vec<String>)>,
    /// Whether it maps each plot of a private copy of its file
    /// ([`SessionFiles::copying`]) rather than of the file in place.
    copying: bool,
    /// Of a session that [`Results`] found, the position of the directory
    /// that holds it among those that `Results` was given (`found_in`).
    found_in: Option<usize>,
}

impl SessionFiles {
    /// The session's files in `directory`, which holds its protobuf
    /// ([`SESSION`]) and its plots' files: of the data, a protobuf that
    /// doesn't decode, or of another request than `digest`; of the machine,
    /// what the filesystem fails to give.
    ///
    /// # Safety
    ///
    /// No file of `directory` may be modified or truncated while what this
    /// returns, or anything read of it (a plot, [`Waveforms`]), lives, as
    /// its plots are read through maps of their files (the module's
    /// account).
    pub unsafe fn open(directory: &Path, digest: &str) -> Result<SessionFiles, Unread> {
        // SAFETY: this function's own contract.
        let found = unsafe { SessionFiles::read(directory) }?;
        if found.digest != digest {
            return Err(Unread::Data(format!(
                "result identity mismatch for {digest}"
            )));
        }
        Ok(found)
    }

    /// The session's files in `directory`, of whichever request its
    /// protobuf says, as `open` reads them.
    ///
    /// # Safety
    ///
    /// As [`SessionFiles::open`]'s: no file of `directory` may be modified or
    /// truncated while what this returns, or anything read of it, lives.
    pub unsafe fn read(directory: &Path) -> Result<SessionFiles, Unread> {
        SessionFiles::loaded(directory, false)
    }

    /// The session's files in `directory`, of whichever request its
    /// protobuf says, as `read` gives them, but each plot read of a private
    /// copy of its file (`waveforms_read::private_copy`), as `waveforms_dump`
    /// reads a file, so that what it maps no writer of `directory`, a
    /// directory that anyone may write, changes. That rests on what the copy is: a file
    /// created with a mode that excludes other users' processes, and
    /// unlinked before the plot is copied into it. A process of this user
    /// that opened the copy while it was empty, before the unlink, could
    /// still write through what it opened, which no file's permissions
    /// prevent: the framework trusts the processes of its own user. Its
    /// protobuf, which it reads whole into memory and maps not, as `read`
    /// does, and each plot's file, which it copies as it opens it, it reads
    /// in place, in the order that `read` would, and holds each plot to the
    /// same checks of an Arrow file, so that a plot that `read` refuses for
    /// what it holds it refuses in the same words. What the filesystem
    /// fails to give it may fail of in other words, as it copies a file
    /// where `read` maps it; and, besides, it fails, as the machine's,
    /// where it can't make a plot's private copy, as where the system's
    /// temporary directory can't be written, of a plot that `read` would
    /// read.
    pub fn copying(directory: &Path) -> Result<SessionFiles, Unread> {
        SessionFiles::loaded(directory, true)
    }

    /// The session's protobuf in `directory` ([`SESSION`]), read whole into
    /// memory and decoded, which maps nothing and so needs no promise of
    /// the directory's: of the data, a protobuf that doesn't decode; of the
    /// machine, what the filesystem fails to give. Each plot of what it
    /// gives is read of a private copy of its file where `copying`.
    fn loaded(directory: &Path, copying: bool) -> Result<SessionFiles, Unread> {
        let path = directory.join(SESSION);
        let bytes = std::fs::read(&path)
            .map_err(|error| Unread::Io(format!("{}: {error}", path.display())))?;
        let result = build_decode::decode::<SessionResult>(&bytes)
            .map_err(|error| Unread::Data(format!("{}: {error}", path.display())))?;
        Ok(SessionFiles {
            directory: directory.to_path_buf(),
            digest: result.request_digest,
            texts: result.waveforms,
            member: None,
            copying,
            found_in: None,
        })
    }

    /// The files of `digest`, the request at `position` of this session of
    /// several, its own outputs under their own names, and the outputs that
    /// the members' shared lines wrote for them all, `shared`, under theirs:
    /// the session's, which it takes, copying none of its outputs.
    pub fn member(self, position: usize, digest: &str, shared: &[String]) -> SessionFiles {
        SessionFiles {
            directory: self.directory,
            digest: digest.to_string(),
            texts: self.texts,
            member: Some((format!("m{position}_"), shared.to_vec())),
            copying: self.copying,
            found_in: self.found_in,
        }
    }

    /// The request's digest.
    pub fn digest(&self) -> &str {
        &self.digest
    }

    /// The session's directory.
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// The name of the session's directory, by which a result that names
    /// its plot names its session (protocol.proto's `Plot.session`): of a
    /// session that [`Results`] found, its digest, and of a member of a
    /// session of several, its session's; refused, as the data's, in words
    /// that name no path, where it isn't one directory entry's name in
    /// UTF-8, as every digest's is.
    pub fn session(&self) -> Result<&str, Unread> {
        self.directory
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| component(name))
            .ok_or_else(|| {
                Unread::Data(format!(
                    "the directory of {}'s result has no name that a result can name it by",
                    self.digest
                ))
            })
    }

    /// Of a session that [`Results`] found, the position of the results
    /// directory that holds it in the list of those that `Results` was
    /// given: its directories of the sessions with the PDK's models, in
    /// their order, then those of the sessions with the models that deal
    /// mismatch, in theirs; none of one opened apart.
    pub fn found_in(&self) -> Option<usize> {
        self.found_in
    }

    /// The name in the session of the output that is this request's `name`,
    /// where it can be: of a member, its own, prefixed, or a shared one.
    fn in_session(&self, name: &str) -> Vec<String> {
        match &self.member {
            None => vec![name.to_string()],
            Some((prefix, shared)) => {
                let mut names = vec![format!("{prefix}{name}")];
                if shared.iter().any(|found| found == name) {
                    names.push(name.to_string());
                }
                names
            }
        }
    }

    /// The bytes of the text output `name`, where the request has it.
    pub fn text(&self, name: &str) -> Option<&[u8]> {
        let names = self.in_session(name);
        self.texts
            .iter()
            .rev()
            .find(|text| names.contains(&text.name))
            .map(|text| text.raw.as_slice())
    }

    /// The request's text outputs, each by its own name.
    pub fn texts(&self) -> BTreeMap<String, Vec<u8>> {
        self.texts
            .iter()
            .filter_map(|text| Some((self.own(&text.name)?, text.raw.clone())))
            .collect()
    }

    /// This request's name of the session's output `name`, where it is its
    /// own or a shared one.
    fn own(&self, name: &str) -> Option<String> {
        match &self.member {
            None => Some(name.to_string()),
            Some((prefix, shared)) => match name.strip_prefix(prefix.as_str()) {
                Some(own) => Some(own.to_string()),
                None if shared.iter().any(|found| found == name) => Some(name.to_string()),
                None => None,
            },
        }
    }

    /// The names of the request's outputs, its text outputs' and its plots',
    /// each by its own name, `<seed>_<index>.raw` of a plot, sorted; or what
    /// the filesystem fails to give of the session's directory.
    pub fn names(&self) -> Result<Vec<String>, Unread> {
        let machine =
            |error: std::io::Error| Unread::Io(format!("{}: {error}", self.directory.display()));
        let mut names: Vec<String> = self.texts().into_keys().collect();
        for entry in std::fs::read_dir(&self.directory).map_err(machine)? {
            let entry = entry.map_err(machine)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(own) = name
                .strip_suffix(".arrow")
                .and_then(|stem| self.own(&format!("{stem}.raw")))
            {
                names.push(own);
            }
        }
        names.sort();
        names.dedup();
        Ok(names)
    }

    /// The path of the Arrow file of the plot output `name`, where the
    /// request has it; or what the filesystem fails to say of it. A name
    /// that isn't one entry's of a directory is the data's: no name leads out
    /// of the session's directory.
    pub fn plot_path(&self, name: &str) -> Result<Option<PathBuf>, Unread> {
        Ok(self.plot_file(name)?.map(|file| self.directory.join(file)))
    }

    /// The name of the Arrow file of the plot output `name` in the session's
    /// directory, where the request has it, as [`SessionFiles::plot_path`]
    /// finds it: of a member of a session of several, its own output's,
    /// `m<position>_` before it, or the one that the members share, the
    /// later of the two that is there.
    pub fn plot_file(&self, name: &str) -> Result<Option<String>, Unread> {
        let mut found = None;
        for file in self
            .in_session(name)
            .iter()
            .filter_map(|own| plot_file(own))
        {
            if !component(&file) {
                return Err(Unread::Data(format!(
                    "{} isn't the name of a plot's file",
                    ledare_literals::quoted(&file)
                )));
            }
            let path = self.directory.join(&file);
            match std::fs::metadata(&path) {
                Ok(_) => found = Some(file),
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(Unread::Io(format!("{}: {error}", path.display()))),
            }
        }
        Ok(found)
    }

    /// The plot output `name`, its Arrow file mapped and checked whole but
    /// its values (`Waveforms::open_file`), where the request has it, or
    /// none of a file of no bytes ([`Opened::Empty`]): of the data, a file
    /// that isn't one that the kernel writes, in words that name the plot
    /// and the request and no path, so that a report or a reading that
    /// records them is the same wherever it is made; of the machine, what
    /// the filesystem fails to give.
    pub fn plot(&self, name: &str) -> Result<Option<Opened>, Unread> {
        let Some(path) = self.plot_path(name)? else {
            return Ok(None);
        };
        let machine = |error: String| Unread::Io(format!("{}: {error}", path.display()));
        let file = std::fs::File::open(&path).map_err(|error| machine(error.to_string()))?;
        let metadata = file
            .metadata()
            .map_err(|error| machine(error.to_string()))?;
        if metadata.len() == 0 {
            return Ok(Some(Opened::Empty));
        }
        let file = if self.copying {
            waveforms_read::private_copy(file, |path| std::fs::remove_file(path))
                .map_err(machine)?
        } else {
            file
        };
        // SAFETY: whoever made `self` promised that no file of its directory
        // is modified or truncated while it, or anything read of it, lives
        // (`SessionFiles::open`, `SessionFiles::read`), what this returns
        // being read of it; or `file` is a private copy that no other
        // process can name, as it was unlinked, and its directory removed,
        // before anything was copied into it, and that no other user's
        // process could open, by its mode (`SessionFiles::copying`,
        // `waveforms_read::private_copy`); a process of this user that
        // opened it while it was empty could write through that, which the
        // framework, trusting its own user's processes, doesn't guard
        // against.
        let found = unsafe { Waveforms::open_file(&file) }.map_err(|error| {
            // What the filesystem fails to give apart from what the reader
            // says of the file's contents: its metadata or a map that the
            // system refuses.
            if error.is_machine() {
                machine(error.0)
            } else {
                Unread::Data(format!(
                    "{name} of {} doesn't read as a plot: {}",
                    self.digest, error.0
                ))
            }
        })?;
        Ok(Some(Opened::Plot(found)))
    }
}

/// A plot output's Arrow file as [`SessionFiles::plot`] opens it: its plot,
/// or, of a file of no bytes, none, as a raw file of no bytes held no plot
/// for the readers of ngspice's raw plots, each of which says so as it did.
#[derive(Debug)]
pub enum Opened {
    Plot(Waveforms),
    Empty,
}

/// Whether `name` is one entry's of a directory: not empty, `.` or `..`,
/// and without a separator, so that a name that a plan, a request or a
/// caller gives, joined onto a directory, names an entry of it.
pub fn component(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\0'])
}

/// A pool's results: in `directories` those simulated with the PDK's
/// models, in `mismatch` those with the copy that deals mismatch by device,
/// each a session's directory named by its session's digest. It keeps none
/// of what it reads: a session's protobuf is small, and a plot mapped twice
/// is read from the page cache.
pub struct Results {
    directories: Vec<PathBuf>,
    mismatch: Vec<PathBuf>,
    members: BTreeMap<(String, bool), Member>,
}

impl Results {
    /// The results in `directories` and `mismatch`, of a pool whose plans
    /// name its sessions of several `combined` (`Preparation.combined`).
    ///
    /// # Safety
    ///
    /// No file under `directories` or `mismatch` may be modified or
    /// truncated while what this returns, or anything read of it (a
    /// session's files, a plot), lives, as [`SessionFiles::open`] requires.
    pub unsafe fn new(
        directories: Vec<PathBuf>,
        mismatch: Vec<PathBuf>,
        combined: &[CombinedSession],
    ) -> Results {
        let mut members = BTreeMap::new();
        for session in combined {
            for (position, member) in session.members.iter().enumerate() {
                members.insert(
                    (member.clone(), session.mismatch_models),
                    (
                        session.digest.clone(),
                        position,
                        session.shared_outputs.clone(),
                    ),
                );
            }
        }
        Results {
            directories,
            mismatch,
            members,
        }
    }

    /// The files of the request `digest` with the models that
    /// `mismatch_models` says, its own where a session of several
    /// simulated it; or why there are none, in `Results.read`'s words.
    pub fn result(&self, digest: &str, mismatch_models: bool) -> Result<SessionFiles, Unread> {
        let key = (digest.to_string(), mismatch_models);
        match self.members.get(&key) {
            Some((session, position, shared)) => Ok(self
                .session(session, mismatch_models)?
                .member(*position, digest, shared)),
            None => self.session(digest, mismatch_models),
        }
    }

    /// The files of the session `digest` in the directories of its models:
    /// in the first that has its directory, where each that lacks it says
    /// so, and anything else that the filesystem says of it, as a file in
    /// its place, is the machine's.
    fn session(&self, digest: &str, mismatch_models: bool) -> Result<SessionFiles, Unread> {
        let (directories, before) = if mismatch_models {
            (&self.mismatch, self.directories.len())
        } else {
            (&self.directories, 0)
        };
        if !component(digest) {
            return Err(Unread::Data(format!(
                "{} isn't a session's digest",
                ledare_literals::quoted(digest)
            )));
        }
        for (position, directory) in directories.iter().enumerate() {
            let session = directory.join(digest);
            let path = session.join(SESSION);
            match std::fs::metadata(&path) {
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => return Err(Unread::Io(format!("{}: {error}", path.display()))),
                Ok(_) => {}
            }
            // SAFETY: `Results::new`'s contract, of the directories that
            // hold `session`; what this returns is read of `self`.
            let mut found = unsafe { SessionFiles::open(&session, digest) }?;
            found.found_in = Some(before + position);
            return Ok(found);
        }
        Err(Unread::Data(format!(
            "missing simulation result {digest}{}",
            if mismatch_models {
                " with the models that deal mismatch"
            } else {
                ""
            }
        )))
    }
}

/// One analysis's plot output of a planned session: its command, the
/// prefix of its plot's name, and its output's name, `<seed>_<index>.raw`,
/// which a reader opens where it reaches the analysis
/// ([`SessionFiles::plot`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnalysisOutput {
    pub command: String,
    pub plot_prefix: String,
    pub name: String,
}

/// The plot output of each analysis that `session` plans, of `files`, its
/// request's, in the analyses' order, each there: refused where `files`
/// are another request's, the session's commands and plots don't pair, or
/// an output isn't there, as the decoder refused a result before it
/// decoded any of its plots; each plot is opened where its analysis is
/// reached, so that the first fault found of them is the first analysis's.
pub fn analysis_outputs(
    session: &PreparedSession,
    files: &SessionFiles,
) -> Result<Vec<AnalysisOutput>, Unread> {
    if files.digest() != session.digest {
        return Err(Unread::Data(format!(
            "the result of {}, where {}'s is expected",
            files.digest(),
            session.digest
        )));
    }
    if session.commands.len() != session.plot_prefixes.len() {
        return Err(Unread::Data(
            "a session whose commands and plots don't pair".to_string(),
        ));
    }
    let mut found = Vec::with_capacity(session.commands.len());
    for (index, (command, prefix)) in session
        .commands
        .iter()
        .zip(&session.plot_prefixes)
        .enumerate()
    {
        let name = format!("{}_{index}.raw", session.seed);
        if files.plot_path(&name)?.is_none() {
            return Err(Unread::Data(format!(
                "{} has no output {name}",
                session.digest
            )));
        }
        found.push(AnalysisOutput {
            command: command.clone(),
            plot_prefix: prefix.clone(),
            name,
        });
    }
    Ok(found)
}

/// The values of the vector at `index` of `plot` as a [`protocol::Series`]:
/// real only of a real plot, real and imaginary of a complex one.
fn series(plot: &Waveforms, index: usize) -> Result<protocol::Series, String> {
    Ok(match plot.vector(index).map_err(|error| error.0)? {
        Values::Real(real) => protocol::Series {
            real: real.to_vec(),
            imaginary: Vec::new(),
            ..Default::default()
        },
        Values::Complex { real, imaginary } => protocol::Series {
            real: real.to_vec(),
            imaginary: imaginary.to_vec(),
            ..Default::default()
        },
    })
}

/// The position of the last vector of `plot` named `name` in lower case, as
/// ngspice writes its vectors' names and the kernel keeps them: the later of
/// two of a name, as a plot's vectors by name hold it.
fn last_index(plot: &Waveforms, name: &str) -> Option<usize> {
    plot.last(&name.to_ascii_lowercase())
}

fn missing_vector_error(plot: &Waveforms, vector: &str, command: &str) -> String {
    let known: Vec<&str> = plot.vectors().iter().map(|v| v.name.as_str()).collect();
    format!(
        "the result of {} has no vector {} (it has: {})",
        ledare_literals::quoted(command),
        ledare_literals::quoted(vector),
        known.join(", ")
    )
}

/// How a decoded analysis's result gives its series (protocol.proto's
/// `AnalysisResult`), which its caller chooses: a spec check's extractions,
/// advances and a spec view's show calls name them, so that a type's request
/// copies no value and its program reads the vectors that the type asks for
/// alone, of the plot in place (the action's results' directories); only the
/// in-process callers, through the framework's decode extension, still take
/// their values (decisions/specs.md, "A measurement type is a program of its
/// own, ...").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Each series holds its values, read of the plot.
    Values,
    /// Each analysis names its plot (`AnalysisResult.plot`) and each series
    /// its vector's position there (`Series.vector`), holding no value.
    Named,
}

/// The series of the vector at `index` of `plot`, as `give` gives it: its
/// values ([`series`]), or its position, which a request names.
type Give<'a> = &'a dyn Fn(usize) -> Result<protocol::Series, String>;

/// The series of the vector at `index`, named by its position in its
/// analysis's plot (`Series.vector`), holding no value.
fn named(index: usize) -> Result<protocol::Series, String> {
    let vector = u32::try_from(index)
        .map_err(|_| format!("vector {index} is past the vectors that a request can name"))?;
    Ok(protocol::Series {
        vector: Some(vector),
        ..Default::default()
    })
}

fn required_series(
    plot: &Waveforms,
    vector: &str,
    command: &str,
    give: Give<'_>,
) -> Result<protocol::Series, String> {
    let Some(index) = last_index(plot, vector) else {
        return Err(missing_vector_error(plot, vector, command));
    };
    give(index)
}

/// Decodes one analysis's plot `plot` (of `command` and expected
/// `plot_prefix`) using `lookup`, each series its values ([`decoded`]).
pub fn decode_analysis(
    command: &str,
    plot_prefix: &str,
    plot: &Waveforms,
    lookup: &Lookup,
) -> Result<protocol::AnalysisResult, String> {
    decoded(command, plot_prefix, plot, lookup, &|index| {
        series(plot, index)
    })
}

/// Decodes one analysis's plot `plot` (of `command` and expected
/// `plot_prefix`) using `lookup` as [`decode_analysis`] does, but naming
/// `place`, the plot's, and each series its vector's position there, the
/// very vector whose values `decode_analysis` gives, holding no value
/// ([`Form::Named`]): so that it refuses what `decode_analysis` refuses, in
/// its words, as the plot's file was checked whole when it was opened, and
/// a read of a vector of it fails on nothing of the file's.
pub fn name_analysis(
    command: &str,
    plot_prefix: &str,
    plot: &Waveforms,
    lookup: &Lookup,
    place: protocol::Plot,
) -> Result<protocol::AnalysisResult, String> {
    let mut found = decoded(command, plot_prefix, plot, lookup, &named)?;
    found.plot = MessageField::some(place);
    Ok(found)
}

/// Decodes one analysis's plot `plot` (of `command` and expected
/// `plot_prefix`) using `lookup`, each series as `give` gives the vector at
/// its position:
///
/// - Checks that the plot's lowercased name starts with `plot_prefix`.
/// - Takes `sweep` from the last vector sharing the first vector's name, as
///   a result's sweep has been read, and preserves both real and imaginary
///   components on complex plots.
/// - For a `Noise` analysis (`plot_prefix == NOISE_PLOT_PREFIX`), decodes
///   `sweep`, `output_noise` (`onoise_spectrum`) and `input_noise`
///   (`inoise_spectrum`) and sets `ground = lookup.ground`, leaving
///   `voltages`, `currents` and `probes` empty.
/// - For `Op`, `Dc`, `Ac` and `Tran`, decodes `sweep`, every net in
///   `lookup.nets`, every voltage source in `lookup.sources`, and every probe
///   in `lookup.probes`, setting `ground = lookup.ground`. The deck compiler
///   (ledare/toolbox/ngspice/compile/deck.rs) writes `saved` onto the
///   analyses' `save` lines (`analysis_saves`, one line, or lines of 40 past
///   ngspice's 1,000 arguments) with no 500-character filter (`saves`
///   filters only the extra noise-total and operating-point capture vectors,
///   which are not decoded here), so every vector in `lookup` is required regardless of length and
///   refused if missing, while any extra vectors in the plot are omitted.
///
/// It gives the vectors that it decodes alone, and of a `give` that names
/// them reads no value: their positions are of the plot's metadata.
fn decoded(
    command: &str,
    plot_prefix: &str,
    plot: &Waveforms,
    lookup: &Lookup,
    give: Give<'_>,
) -> Result<protocol::AnalysisResult, String> {
    if !plot.plot().to_ascii_lowercase().starts_with(plot_prefix) {
        return Err(not_one_plot(command, plot_prefix));
    }
    let Some(first) = plot.vectors().first() else {
        return Err(format!(
            "the result of {} has no variables",
            ledare_literals::quoted(command)
        ));
    };
    let sweep_index = last_index(plot, &first.name).unwrap_or(0);
    let sweep = give(sweep_index)?;
    if plot_prefix == NOISE_PLOT_PREFIX {
        let output_noise = required_series(plot, "onoise_spectrum", command, give)?;
        let input_noise = required_series(plot, "inoise_spectrum", command, give)?;
        return Ok(protocol::AnalysisResult {
            sweep: MessageField::some(sweep),
            output_noise: MessageField::some(output_noise),
            input_noise: MessageField::some(input_noise),
            ground: lookup.ground.clone(),
            ..Default::default()
        });
    }
    let mut voltages = Vec::with_capacity(lookup.nets.len());
    for net in &lookup.nets {
        let vector_name = format!("v({net})");
        let values = required_series(plot, &vector_name, command, give)?;
        voltages.push(protocol::Named {
            name: net.clone(),
            values: MessageField::some(values),
            ..Default::default()
        });
    }
    let mut currents = Vec::with_capacity(lookup.sources.len());
    for source in &lookup.sources {
        let vector_name = format!("i(v{source})");
        let values = required_series(plot, &vector_name, command, give)?;
        currents.push(protocol::Named {
            name: source.clone(),
            values: MessageField::some(values),
            ..Default::default()
        });
    }
    let mut probes = Vec::with_capacity(lookup.probes.len());
    for probe in &lookup.probes {
        let values = required_series(plot, &probe.vector, command, give)?;
        probes.push(protocol::ProbedResult {
            inside: probe.inside.clone(),
            net: probe.net.clone(),
            values: MessageField::some(values),
            ..Default::default()
        });
    }
    Ok(protocol::AnalysisResult {
        sweep: MessageField::some(sweep),
        voltages,
        currents,
        probes,
        ground: lookup.ground.clone(),
        ..Default::default()
    })
}

/// Why the result of `command` doesn't decode as its analysis's, whose plot
/// begins with `plot_prefix`: a plot of another analysis, or none, of a file
/// of no bytes ([`Opened::Empty`]), as a raw file of none was.
fn not_one_plot(command: &str, plot_prefix: &str) -> String {
    format!(
        "the result of {} isn't one plot of {}",
        ledare_literals::quoted(command),
        ledare_literals::quoted(plot_prefix)
    )
}

/// The decoded results of the simulation that `session` plans, from
/// `files`, its request's, each analysis's plot read with `waveforms_read`
/// and decoded using `lookup`, each series its values
/// ([`simulation_result_in`] of [`Form::Values`]).
pub fn simulation_result(
    session: &PreparedSession,
    files: &SessionFiles,
    lookup: &Lookup,
) -> Result<protocol::SimulationResult, Unread> {
    simulation_result_in(session, files, lookup, Form::Values)
}

/// The decoded results of the simulation that `session` plans, from
/// `files`, its request's, in `form`: each analysis's plot opened, its file
/// mapped and checked whole but its values (`Waveforms::open_file`), and
/// decoded using `lookup`, each series its values ([`decode_analysis`]) or
/// its vector's position in the plot, which the result names
/// ([`name_analysis`]): whether the session simulated with the models that
/// deal mismatch, its session's directory's name ([`SessionFiles::session`],
/// of a member of a session of several its session's), the plot's file's
/// name there ([`SessionFiles::plot_file`]) and its points. A type's
/// program finds the plot as [`Results`] found the session, in the first
/// of its models' results' directories that holds the session, so that its
/// caller gives it the directories that the runner read, in their order.
/// Either form refuses what the other refuses, in the same words, before
/// any type runs, and the named form reads no value.
pub fn simulation_result_in(
    session: &PreparedSession,
    files: &SessionFiles,
    lookup: &Lookup,
    form: Form,
) -> Result<protocol::SimulationResult, Unread> {
    let mut found = protocol::SimulationResult::default();
    for analysis in analysis_outputs(session, files)? {
        let plot = match files.plot(&analysis.name)? {
            Some(Opened::Plot(plot)) => plot,
            Some(Opened::Empty) => {
                return Err(Unread::Data(not_one_plot(
                    &analysis.command,
                    &analysis.plot_prefix,
                )));
            }
            None => {
                return Err(Unread::Data(format!(
                    "{} has no output {}",
                    session.digest, analysis.name
                )));
            }
        };
        let decoded = match form {
            Form::Values => {
                decode_analysis(&analysis.command, &analysis.plot_prefix, &plot, lookup)
            }
            Form::Named => {
                let place = protocol::Plot {
                    mismatch_models: session.mismatch_models,
                    session: files.session()?.to_string(),
                    file: files.plot_file(&analysis.name)?.ok_or_else(|| {
                        Unread::Data(format!(
                            "{} has no output {}",
                            session.digest, analysis.name
                        ))
                    })?,
                    points: plot.points() as u64,
                    ..Default::default()
                };
                name_analysis(
                    &analysis.command,
                    &analysis.plot_prefix,
                    &plot,
                    lookup,
                    place,
                )
            }
        };
        found.analyses.push(decoded.map_err(Unread::Data)?);
    }
    Ok(found)
}

/// The plot `plot` in memory, as `raw_plot` holds a raw file's plot: its
/// name, whether it is complex, its vectors' names and kinds, and every
/// value of every vector at every point, for the readers that read a plot
/// whole (sign-off's measurements, ledare/signoff/measure/extract.rs).
pub fn raw_plot_of(plot: &Waveforms) -> Result<raw_plot::Plot, String> {
    let columns = plot.columns().len();
    let points = plot.points();
    let mut values = vec![0.0; points * columns];
    for column in 0..columns {
        let series = plot.column(column).map_err(|error| error.0)?;
        let mut point = 0;
        for slice in series.slices() {
            for value in slice {
                values[point * columns + column] = *value;
                point += 1;
            }
        }
    }
    let variables = plot
        .vectors()
        .iter()
        .map(|vector| raw_plot::Variable {
            name: vector.name.clone(),
            kind: vector.kind.clone(),
        })
        .collect();
    Ok(raw_plot::Plot::new(
        plot.plot().to_string(),
        plot.complex(),
        variables,
        points,
        values,
    ))
}
