//! The results of a pool's sessions, as a check reads them (`Results` of
//! ledare/spec/preparation.py): each request's by its digest and its
//! models, from the directories that the solver's actions wrote, and of a
//! request that a session of several simulated, its own of its session's
//! (`member_result` of ledare/sim/simulator.py); and a planned simulation's
//! results as a type's call takes them (`simulation_result` of
//! ledare/spec/measurements/protocol.py). A result that the data doesn't
//! give is apart from one that the filesystem failed to read (`Unread`).

use std::collections::BTreeMap;
use std::fmt;
use std::io::ErrorKind;
use std::path::PathBuf;

use buffa::Message;
use preparation_rust_proto::ledare::spec::{CombinedSession, PreparedSession};
use session_rust_proto::ledare::sim::{SessionResult, Waveform};

use crate::protocol;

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

/// A pool's results: in `directories` those simulated with the PDK's
/// models, in `mismatch` those with the copy that deals mismatch by device,
/// each named by its session's digest.
pub struct Results {
    directories: Vec<PathBuf>,
    mismatch: Vec<PathBuf>,
    members: BTreeMap<(String, bool), Member>,
    read: BTreeMap<(String, bool), SessionResult>,
}

impl Results {
    /// The results in `directories` and `mismatch`, of a pool whose plans
    /// name its sessions of several `combined` (`Preparation.combined`).
    pub fn new(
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
            read: BTreeMap::new(),
        }
    }

    /// The result of the request `digest` with the models that
    /// `mismatch_models` says, its own where a session of several
    /// simulated it; or why there is none, in `Results.read`'s words.
    pub fn result(&mut self, digest: &str, mismatch_models: bool) -> Result<SessionResult, Unread> {
        let key = (digest.to_string(), mismatch_models);
        match self.members.get(&key).cloned() {
            Some((session, position, shared)) => {
                let whole = self.file(&session, mismatch_models)?;
                Ok(member_result(&whole, position, digest, &shared))
            }
            None => self.file(digest, mismatch_models),
        }
    }

    /// The result named `digest` in the directories of its models: in the
    /// first that has it, where each that lacks it says so, and anything
    /// else that the filesystem says of it, as a directory in its place, is
    /// the machine's.
    fn file(&mut self, digest: &str, mismatch_models: bool) -> Result<SessionResult, Unread> {
        let key = (digest.to_string(), mismatch_models);
        if let Some(found) = self.read.get(&key) {
            return Ok(found.clone());
        }
        let directories = if mismatch_models {
            &self.mismatch
        } else {
            &self.directories
        };
        for directory in directories {
            let path = directory.join(format!("{digest}.binpb"));
            let machine =
                |error: std::io::Error| Unread::Io(format!("{}: {error}", path.display()));
            match std::fs::metadata(&path) {
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => return Err(machine(error)),
                Ok(_) => {}
            }
            let bytes = std::fs::read(&path).map_err(machine)?;
            let result = SessionResult::decode_from_slice(&bytes)
                .map_err(|error| Unread::Data(format!("{}: {error}", path.display())))?;
            if result.request_digest != digest {
                return Err(Unread::Data(format!(
                    "result identity mismatch for {digest}"
                )));
            }
            self.read.insert(key, result.clone());
            return Ok(result);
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

/// The prefix of the names of the outputs of the request at `position` of
/// a session of several, as the merge tool writes them.
fn member(position: usize) -> String {
    format!("m{position}_")
}

/// The result of `digest`, the request at `position` of a session of
/// several, from `result`, the session's: its outputs under their own
/// names, and those that the members' shared lines wrote for them all,
/// `shared`, as `member_result` gives it.
pub fn member_result(
    result: &SessionResult,
    position: usize,
    digest: &str,
    shared: &[String],
) -> SessionResult {
    let prefix = member(position);
    SessionResult {
        request_digest: digest.to_string(),
        waveforms: result
            .waveforms
            .iter()
            .filter_map(|wave| match wave.name.strip_prefix(&prefix) {
                Some(own) => Some(Waveform {
                    name: own.to_string(),
                    raw: wave.raw.clone(),
                    ..Default::default()
                }),
                None if shared.contains(&wave.name) => Some(wave.clone()),
                None => None,
            })
            .collect(),
        ..Default::default()
    }
}

/// `result`'s outputs by their names.
pub fn outputs(result: &SessionResult) -> BTreeMap<String, Vec<u8>> {
    result
        .waveforms
        .iter()
        .map(|wave| (wave.name.clone(), wave.raw.clone()))
        .collect()
}

/// The results of the simulation that `session` plans, from `result`, its
/// request's: of each of its analyses, the output that its request names
/// for its seed and the analysis's index, as `simulation_result` takes it;
/// or why they aren't there, in its words.
pub fn simulation_result(
    session: &PreparedSession,
    result: &SessionResult,
) -> Result<protocol::SimulationResult, String> {
    if result.request_digest != session.digest {
        return Err(format!(
            "the result of {}, where {}'s is expected",
            result.request_digest, session.digest
        ));
    }
    if session.commands.len() != session.plot_prefixes.len() {
        return Err("a session whose commands and plots don't pair".to_string());
    }
    let raw = outputs(result);
    let mut found = protocol::SimulationResult::default();
    for (index, (command, prefix)) in session
        .commands
        .iter()
        .zip(&session.plot_prefixes)
        .enumerate()
    {
        let name = format!("{}_{index}.raw", session.seed);
        let Some(bytes) = raw.get(&name) else {
            return Err(format!("{} has no output {name}", session.digest));
        };
        found.analyses.push(protocol::AnalysisResult {
            command: command.clone(),
            plot_prefix: prefix.clone(),
            raw: bytes.clone(),
            ..Default::default()
        });
    }
    Ok(found)
}
