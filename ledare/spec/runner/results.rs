// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The results of a pool's sessions, as a check reads them (as the retired
//! preparation.py's `Results` did): each request's by its digest and its
//! models, from the directories that the solver's actions wrote, and of a
//! request that a session of several simulated, its own of its session's
//! (`member_result`); and a planned simulation's
//! results decoded with `raw_plot` into `protocol::SimulationResult`
//! (`simulation_result`), given the simulation's [`Lookup`]. A result that the
//! data doesn't give is apart from one that the filesystem failed to read
//! (`Unread`).

use std::collections::BTreeMap;
use std::fmt;
use std::io::ErrorKind;
use std::path::PathBuf;

use buffa::{Message, MessageField};
use preparation_rust_proto::ledare::spec::{CombinedSession, PreparedSession};
use session_buffa_proto::ledare::sim::{SessionResult, Waveform};

use crate::lookup::Lookup;
use crate::protocol;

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

/// A pool's results: in `directories` those simulated with the PDK's
/// models, in `mismatch` those with the copy that deals mismatch by device,
/// each named by its session's digest. `result` keeps each session's result
/// that it read, for the rounds that read one again; `result_uncached`, for
/// a reader of many long transients, keeps none but the last session of
/// several whose member it read.
pub struct Results {
    directories: Vec<PathBuf>,
    mismatch: Vec<PathBuf>,
    members: BTreeMap<(String, bool), Member>,
    read: BTreeMap<(String, bool), SessionResult>,
    last_combined: Option<((String, bool), SessionResult)>,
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
            last_combined: None,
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

    /// The result of the request `digest` with the models that
    /// `mismatch_models` says, as `result` gives it, but kept by none of
    /// `result`'s reads: a request's own session's result is read and given
    /// whole, and of a request that a session of several simulated, its
    /// session's result is read once for its members in turn, the last such
    /// session alone kept, which reading any other session's result drops
    /// first. So a reader that reads a session of several's members together
    /// decodes it once, and holds at most it between reads.
    pub fn result_uncached(
        &mut self,
        digest: &str,
        mismatch_models: bool,
    ) -> Result<SessionResult, Unread> {
        let key = (digest.to_string(), mismatch_models);
        let Some((session, position, shared)) = self.members.get(&key).cloned() else {
            self.last_combined = None;
            return self.unkept(digest, mismatch_models);
        };
        let parent = (session, mismatch_models);
        if self
            .last_combined
            .as_ref()
            .is_none_or(|(kept, _)| *kept != parent)
        {
            self.last_combined = None;
            let whole = self.unkept(&parent.0, mismatch_models)?;
            self.last_combined = Some((parent, whole));
        }
        let (_, whole) = self
            .last_combined
            .as_ref()
            .expect("the session's result kept above");
        Ok(member_result(whole, position, digest, &shared))
    }

    /// The raw plot of each analysis that `session` plans, as
    /// `raw_analyses` gives it, of its result read by `result_uncached`,
    /// which this keeps no more than that does.
    pub fn raw_analyses_uncached(
        &mut self,
        session: &PreparedSession,
    ) -> Result<Vec<RawAnalysis>, Unread> {
        let result = self.result_uncached(&session.digest, session.mismatch_models)?;
        raw_analyses(session, &result).map_err(Unread::Data)
    }

    /// Whether `result` keeps no session's result, and how many sessions of
    /// several `result_uncached` keeps: none or one.
    #[cfg(test)]
    pub(crate) fn kept(&self) -> (bool, usize) {
        (
            self.read.is_empty(),
            usize::from(self.last_combined.is_some()),
        )
    }

    /// The result named `digest` in the directories of its models, which
    /// `result`'s reads keep.
    fn file(&mut self, digest: &str, mismatch_models: bool) -> Result<SessionResult, Unread> {
        let key = (digest.to_string(), mismatch_models);
        if let Some(found) = self.read.get(&key) {
            return Ok(found.clone());
        }
        let result = self.unkept(digest, mismatch_models)?;
        self.read.insert(key, result.clone());
        Ok(result)
    }

    /// The result named `digest` in the directories of its models, kept
    /// nowhere: in the first that has it, where each that lacks it says so,
    /// and anything else that the filesystem says of it, as a directory in
    /// its place, is the machine's.
    fn unkept(&self, digest: &str, mismatch_models: bool) -> Result<SessionResult, Unread> {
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

/// One analysis's raw binary plot extracted from a solver [`SessionResult`],
/// used apart from the decoded measurement protocol by tools that render every
/// saved vector directly (such as the spec view's saved-vectors tab in
/// `ledare/view/spec/curves.rs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawAnalysis {
    pub command: String,
    pub plot_prefix: String,
    pub raw: Vec<u8>,
}

/// The raw plot bytes of each analysis that `session` plans, from `result`:
/// the output named `<seed>_<index>.raw` for the session's seed and each
/// analysis's index.
pub fn raw_analyses(
    session: &PreparedSession,
    result: &SessionResult,
) -> Result<Vec<RawAnalysis>, String> {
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
    let mut found = Vec::with_capacity(session.commands.len());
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
        found.push(RawAnalysis {
            command: command.clone(),
            plot_prefix: prefix.clone(),
            raw: bytes.clone(),
        });
    }
    Ok(found)
}

/// The variable at `index` in `plot` as a [`protocol::Series`]: real only for
/// real plots, real and imaginary for complex plots.
fn series(plot: &raw_plot::Plot, index: usize) -> protocol::Series {
    match plot.vector(index) {
        raw_plot::Vector::Real(real) => protocol::Series {
            real,
            imaginary: Vec::new(),
            ..Default::default()
        },
        raw_plot::Vector::Complex(values) => {
            let mut real = Vec::with_capacity(values.len());
            let mut imaginary = Vec::with_capacity(values.len());
            for (re, im) in values {
                real.push(re);
                imaginary.push(im);
            }
            protocol::Series {
                real,
                imaginary,
                ..Default::default()
            }
        }
    }
}

/// The last variable index in `plot` matching `name` (case-insensitively),
/// the later of two of a name, as a plot's vectors by name hold it,
/// without altering `raw_plot::Plot::index` for its other callers.
fn last_index(plot: &raw_plot::Plot, name: &str) -> Option<usize> {
    let lower = name.to_ascii_lowercase();
    plot.variables.iter().rposition(|v| v.name == lower)
}

fn missing_vector_error(plot: &raw_plot::Plot, vector: &str, command: &str) -> String {
    let known: Vec<&str> = plot.variables.iter().map(|v| v.name.as_str()).collect();
    format!(
        "the result of {} has no vector {} (it has: {})",
        ledare_literals::quoted(command),
        ledare_literals::quoted(vector),
        known.join(", ")
    )
}

fn required_series(
    plot: &raw_plot::Plot,
    vector: &str,
    command: &str,
) -> Result<protocol::Series, String> {
    let Some(index) = last_index(plot, vector) else {
        return Err(missing_vector_error(plot, vector, command));
    };
    Ok(series(plot, index))
}

/// Decodes one analysis's raw plot `raw` (of `command` and expected
/// `plot_prefix`) using `lookup`:
///
/// - Checks that `raw` parses as a single plot whose lowercased name starts
///   with `plot_prefix` and has at least one variable.
/// - Takes `sweep` from the last variable sharing `plot.variables[0].name`,
///   as a result's sweep has been read, and preserves both real and
///   imaginary components on complex plots.
/// - For a `Noise` analysis (`plot_prefix == NOISE_PLOT_PREFIX`), decodes
///   `sweep`, `output_noise` (`onoise_spectrum`) and `input_noise`
///   (`inoise_spectrum`) and sets `ground = lookup.ground`, leaving
///   `voltages`, `currents` and `probes` empty.
/// - For `Op`, `Dc`, `Ac` and `Tran`, decodes `sweep`, every net in
///   `lookup.nets`, every voltage source in `lookup.sources`, and every probe
///   in `lookup.probes`, setting `ground = lookup.ground`. The deck compiler
///   (ledare/sim/compile/deck.rs) writes `saved` onto the analyses' `save`
///   lines (`analysis_saves`, one line, or lines of 40 past ngspice's 1,000
///   arguments) with no 500-character filter (`saves` filters only the extra
///   noise-total and operating-point capture vectors, which are not decoded
///   here), so every vector in `lookup` is required regardless of length and
///   refused if missing, while any extra vectors in the plot are omitted.
pub fn decode_analysis(
    command: &str,
    plot_prefix: &str,
    raw: &[u8],
    lookup: &Lookup,
) -> Result<protocol::AnalysisResult, String> {
    let plots = raw_plot::read(raw).map_err(|error| {
        format!(
            "the result of {} doesn't decode as a raw plot: {error}",
            ledare_literals::quoted(command)
        )
    })?;
    if plots.len() != 1 || !plots[0].name.to_ascii_lowercase().starts_with(plot_prefix) {
        return Err(format!(
            "the result of {} isn't one plot of {}",
            ledare_literals::quoted(command),
            ledare_literals::quoted(plot_prefix)
        ));
    }
    let plot = &plots[0];
    if plot.variables.is_empty() {
        return Err(format!(
            "the result of {} has no variables",
            ledare_literals::quoted(command)
        ));
    }
    let sweep_index = last_index(plot, &plot.variables[0].name).unwrap_or(0);
    let sweep = series(plot, sweep_index);
    if plot_prefix == NOISE_PLOT_PREFIX {
        let output_noise = required_series(plot, "onoise_spectrum", command)?;
        let input_noise = required_series(plot, "inoise_spectrum", command)?;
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
        let values = required_series(plot, &vector_name, command)?;
        voltages.push(protocol::Named {
            name: net.clone(),
            values: MessageField::some(values),
            ..Default::default()
        });
    }
    let mut currents = Vec::with_capacity(lookup.sources.len());
    for source in &lookup.sources {
        let vector_name = format!("i(v{source})");
        let values = required_series(plot, &vector_name, command)?;
        currents.push(protocol::Named {
            name: source.clone(),
            values: MessageField::some(values),
            ..Default::default()
        });
    }
    let mut probes = Vec::with_capacity(lookup.probes.len());
    for probe in &lookup.probes {
        let values = required_series(plot, &probe.vector, command)?;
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

/// The decoded results of the simulation that `session` plans, from `result`,
/// its request's, decoded with `raw_plot` using `lookup`.
pub fn simulation_result(
    session: &PreparedSession,
    result: &SessionResult,
    lookup: &Lookup,
) -> Result<protocol::SimulationResult, String> {
    let analyses = raw_analyses(session, result)?;
    let mut found = protocol::SimulationResult::default();
    for analysis in &analyses {
        found.analyses.push(decode_analysis(
            &analysis.command,
            &analysis.plot_prefix,
            &analysis.raw,
            lookup,
        )?);
    }
    Ok(found)
}
