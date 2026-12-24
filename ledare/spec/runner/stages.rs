// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A pool's stages, as its readers are given them
//! (proposals/done/pdk_packages.md, "The index"): each stage's simulations
//! (`StageSimulations`), the index that the PDK's compile program wrote of it
//! (`Compiled`), and each model set's directories of results, one a stage, each
//! holding a session's directory named by its session ([`Stages`]). A
//! simulation is found by its stage and its position in that stage's file of
//! simulations, as a plan's history names it ([`Simulated`]); its member's
//! session's directory and result are read once ([`Session`]); its analyses'
//! plots are named, and each series its vector's position there, by the labels
//! of its bindings, Ledare's names of its vectors, holding no value
//! ([`decoded`]), but the loop gain at a break, which it computes of the
//! values of the break's two runs ([`decode_broken`]); and its read-backs'
//! records give what they found of what its netlist states ([`read_back`]).
//! An analysis that its session's result records as failed ([`Failed`])
//! fails each call that reads it ([`failure`]): its plot is cut short and
//! marked, which [`Session::plot`] refuses and [`Session::plot_as_stored`]
//! gives, and a walk of a simulation's analyses ([`walk`]) says what became
//! of each.
//!
//! A plot is read through a map of its file (`waveforms_read`), which is
//! sound only where nothing modifies or truncates the file while anything
//! read of it lives: [`Stages::new`] and [`Session::read`] are `unsafe`, as
//! the results module's readers are, and each caller says why the promise
//! holds.

use std::collections::{BTreeMap, HashMap};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use buffa::{Message, MessageField};
use index_rust_proto::ledare::sim::{Bindings, Compiled, Located, Member};
use result_rust_proto::ledare::sim::{Devices, Record};
use session_buffa_proto::ledare::sim::SessionResult;
use sim_compile_broken::{Parts, loop_gains};
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations, TakenEstimate};
use waveforms_read::{Values, Waveforms, private_copy};

use crate::compile;
use crate::lookup::Lookup;
use crate::protocol;
use crate::results::{Failed, Opened, SESSION, Unread, component};

/// A pool's stages and results, as a reader is given them.
#[derive(Debug)]
pub struct Stages {
    compiled: Vec<Compiled>,
    simulations: Vec<StageSimulations>,
    /// Each set's directories, in the stages' order, the sets in the order
    /// in which they were first given.
    sets: Vec<(String, Vec<PathBuf>)>,
}

/// A simulation of a stage, as its stage's index places it: its stage and
/// its position in the stage's file of simulations, what was planned of it,
/// the name that its type gave it, what it simulates (its analyses, probes
/// and kept devices) and its fixture, and its member, its place in its
/// member's session and its bindings, the compile program's.
#[derive(Clone, Copy, Debug)]
pub struct Simulated<'a> {
    pub stage: u32,
    pub position: u32,
    pub planned: &'a StageSimulation,
    /// What its type named it (`StageSimulation.name`), such as "code
    /// 7"; none where its type named it not, as it is then known by its
    /// place alone.
    pub name: Option<&'a str>,
    pub simulation: &'a compile::Simulation,
    pub fixture: &'a compile::Fixture,
    pub member: &'a Member,
    pub located: &'a Located,
    pub bindings: &'a Bindings,
}

impl Stages {
    /// The stages of `compiled`, each stage's index in order, and
    /// `simulations`, each stage's simulations in order, and their results
    /// in `results`, each a set's directory of a stage, each set's together
    /// in the stages' order (`result_directories` in
    /// ledare/spec/simulation.bzl); or why they aren't a pool's stages, a
    /// set's directories given apart among them.
    ///
    /// # Safety
    ///
    /// No file under the directories of `results` may be modified or
    /// truncated while what this returns, or anything read of it (a
    /// session, a plot), lives, as its plots are read through maps of their
    /// files.
    pub unsafe fn new(
        compiled: Vec<Compiled>,
        simulations: Vec<StageSimulations>,
        results: Vec<(String, PathBuf)>,
    ) -> Result<Stages, String> {
        if compiled.len() != simulations.len() {
            return Err(format!(
                "{} stages' indexes, and {} stages' simulations",
                compiled.len(),
                simulations.len()
            ));
        }
        for (stage, index) in compiled.iter().enumerate() {
            if index.stage as usize != stage {
                return Err(format!(
                    "the index given as stage {stage}'s is of stage {}",
                    index.stage
                ));
            }
        }
        // Each set's directories together, as `result_directories` gives
        // them: a set given again after another began is refused, as the
        // positions that a reading's stored entry names would then differ
        // from those that its readings action gave them.
        let mut sets: Vec<(String, Vec<PathBuf>)> = Vec::new();
        for (set, directory) in results {
            match sets.iter_mut().position(|(found, _)| *found == set) {
                Some(at) if at + 1 == sets.len() => sets[at].1.push(directory),
                Some(_) => {
                    return Err(format!(
                        "the set {set}'s results directories aren't together: one is given \
                         after another set's began"
                    ));
                }
                None => sets.push((set, vec![directory])),
            }
        }
        Ok(Stages {
            compiled,
            simulations,
            sets,
        })
    }

    /// The stages of the files `compiled` and `simulations`, each stage's in
    /// order, and their results in `results`, as [`Stages::new`] takes them:
    /// of the data, a file that doesn't decode or stages that don't agree;
    /// of the machine, a file that doesn't read.
    ///
    /// # Safety
    ///
    /// As [`Stages::new`]'s, of the directories of `results`.
    pub unsafe fn read(
        compiled: &[PathBuf],
        simulations: &[PathBuf],
        results: Vec<(String, PathBuf)>,
    ) -> Result<Stages, Unread> {
        fn decoded<M: buffa::Message>(path: &Path) -> Result<M, Unread> {
            let bytes = std::fs::read(path)
                .map_err(|error| Unread::Io(format!("{}: {error}", path.display())))?;
            build_decode::decode::<M>(&bytes)
                .map_err(|error| Unread::Data(format!("{}: {error}", path.display())))
        }
        let compiled = compiled
            .iter()
            .map(|path| decoded::<Compiled>(path))
            .collect::<Result<Vec<_>, _>>()?;
        let simulations = simulations
            .iter()
            .map(|path| decoded::<StageSimulations>(path))
            .collect::<Result<Vec<_>, _>>()?;
        // SAFETY: this function's own contract, of `results`.
        unsafe { Stages::new(compiled, simulations, results) }.map_err(Unread::Data)
    }

    /// Each stage's index, in order.
    pub fn compiled(&self) -> &[Compiled] {
        &self.compiled
    }

    /// Each stage's simulations, in order.
    pub fn simulations(&self) -> &[StageSimulations] {
        &self.simulations
    }

    /// The simulation at `position` in stage `stage`'s file of simulations,
    /// as its index places it; or why the stages don't place it.
    pub fn simulated(&self, stage: u32, position: u32) -> Result<Simulated<'_>, Unread> {
        let missing = |what: String| Unread::Data(format!("stage {stage}: {what}"));
        let compiled = self
            .compiled
            .get(stage as usize)
            .ok_or_else(|| Unread::Data(format!("no index of stage {stage}")))?;
        let simulations = &self.simulations[stage as usize];
        let planned = simulations
            .simulations
            .get(position as usize)
            .ok_or_else(|| missing(format!("no simulation {position}")))?;
        let located = compiled
            .simulations
            .get(position as usize)
            .ok_or_else(|| missing(format!("its index places no simulation {position}")))?;
        let member = compiled
            .members
            .get(located.member as usize)
            .ok_or_else(|| {
                missing(format!(
                    "simulation {position}'s member {} isn't in its index",
                    located.member
                ))
            })?;
        let bindings = compiled
            .bindings
            .get(located.bindings as usize)
            .ok_or_else(|| {
                missing(format!(
                    "simulation {position}'s bindings {} aren't in its index",
                    located.bindings
                ))
            })?;
        let simulation = planned
            .simulation
            .as_option()
            .ok_or_else(|| missing(format!("simulation {position} plans nothing")))?;
        let fixture = simulations
            .fixtures
            .get(planned.fixture as usize)
            .ok_or_else(|| {
                missing(format!(
                    "simulation {position}'s fixture {} isn't among its stage's",
                    planned.fixture
                ))
            })?;
        Ok(Simulated {
            stage,
            position,
            planned,
            name: Some(planned.name.as_str()).filter(|name| !name.is_empty()),
            simulation,
            fixture,
            member,
            located,
            bindings,
        })
    }

    /// Each of the simulations at `positions` of stage `stage`, in order.
    pub fn each(&self, stage: u32, positions: &[u32]) -> Result<Vec<Simulated<'_>>, Unread> {
        positions
            .iter()
            .map(|&position| self.simulated(stage, position))
            .collect()
    }

    /// The directory of stage `stage`'s results of the set `set`, and its
    /// position among those given, the sets' in their order and each set's
    /// in its stages' (`result_directories`), which a reading's stored
    /// entry names.
    fn directory(&self, set: &str, stage: u32) -> Result<(&Path, usize), Unread> {
        let mut before = 0;
        for (found, directories) in &self.sets {
            if found == set {
                let directory = directories.get(stage as usize).ok_or_else(|| {
                    Unread::Data(format!("no results of stage {stage} of the set {set}"))
                })?;
                return Ok((directory, before + stage as usize));
            }
            before += directories.len();
        }
        Err(Unread::Data(format!("no results of the set {set}")))
    }

    /// Whether the session that simulated `member` is missing: its set's
    /// results of its stage hold no result of it, which [`Stages::session`]
    /// refuses as a missing simulation result.
    pub fn missing(&self, member: &Member) -> bool {
        component(&member.session)
            && self
                .directory(&member.set, member.stage)
                .is_ok_and(|(results, _)| {
                    matches!(
                        std::fs::metadata(results.join(&member.session).join(SESSION)),
                        Err(error) if error.kind() == ErrorKind::NotFound
                    )
                })
    }

    /// The session that simulated `member`, its directory in its set's
    /// results of its stage, its result read: of the data, a session
    /// missing, of another request or whose result doesn't decode; of the
    /// machine, what the filesystem fails to give. Each plot of it is read
    /// of a private copy of its file where `copying` ([`Session::read`]).
    pub fn session(&self, member: &Member, copying: bool) -> Result<Session, Unread> {
        if !component(&member.session) {
            return Err(Unread::Data(format!(
                "{} isn't a session's name",
                ledare_literals::quoted(&member.session)
            )));
        }
        let (results, found_in) = self.directory(&member.set, member.stage)?;
        let directory = results.join(&member.session);
        let path = directory.join(SESSION);
        match std::fs::metadata(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => {
                // In the words of a session of the simulator's first set,
                // the first given (the ngspice simulator's `ordinary`), as
                // they were before a simulator had sets; of another set,
                // naming it.
                let first = self.sets.first().map(|(set, _)| set);
                let set = if first == Some(&member.set) {
                    String::new()
                } else {
                    format!(" of the set {}", member.set)
                };
                return Err(Unread::Data(format!(
                    "missing simulation result {}{set}",
                    member.key
                )));
            }
            Err(error) => return Err(Unread::Io(format!("{}: {error}", path.display()))),
            Ok(_) => {}
        }
        // SAFETY: `Stages::new`'s contract, of the directories that hold
        // `directory`; what this returns is read of `self`.
        let mut session = unsafe { Session::read(&directory, copying) }?;
        if session.result.request_digest != member.session {
            return Err(Unread::Data(format!(
                "result identity mismatch for {}",
                member.key
            )));
        }
        session.found_in = Some(found_in);
        Ok(session)
    }
}

/// A session's directory, as a PDK's solve program writes it: its result,
/// `session.binpb`, of its request's digest, its captured operating points'
/// devices and its read-backs' records, and each plot's Arrow file beside
/// it.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    directory: PathBuf,
    result: SessionResult,
    /// Whether it maps each plot of a private copy of its file rather than
    /// of the file in place (`SessionFiles::copying`'s).
    copying: bool,
    /// The position of the results directory that holds it among those
    /// that [`Stages`] were given; none of one read apart.
    found_in: Option<usize>,
    /// Its analyses that failed, as its result records them
    /// (`SessionResult.failed`).
    failed: Vec<Failed>,
}

impl Session {
    /// The session in `directory`, its result read whole into memory and
    /// decoded: of the data, a result that doesn't decode; of the machine,
    /// what the filesystem fails to give. Each plot is read of a private
    /// copy of its file where `copying`.
    ///
    /// # Safety
    ///
    /// Unless `copying`, no file of `directory` may be modified or
    /// truncated while what this returns, or anything read of it (a plot,
    /// [`Waveforms`]), lives.
    pub unsafe fn read(directory: &Path, copying: bool) -> Result<Session, Unread> {
        let path = directory.join(SESSION);
        let bytes = std::fs::read(&path)
            .map_err(|error| Unread::Io(format!("{}: {error}", path.display())))?;
        let result = build_decode::decode::<SessionResult>(&bytes)
            .map_err(|error| Unread::Data(format!("{}: {error}", path.display())))?;
        let failed = result
            .failed
            .iter()
            .map(Failed::of)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| Unread::Data(format!("{}: {error}", path.display())))?;
        Ok(Session {
            directory: directory.to_path_buf(),
            result,
            copying,
            found_in: None,
            failed,
        })
    }

    /// Its directory.
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// Its name, its directory's, its request's digest.
    pub fn name(&self) -> &str {
        &self.result.request_digest
    }

    /// The position of the results directory that holds it among those
    /// that [`Stages`] were given: each set's directories in the stages'
    /// order, the sets in theirs; none of one read apart.
    pub fn found_in(&self) -> Option<usize> {
        self.found_in
    }

    /// The devices of its captured operating point `name`, the last of the
    /// name.
    pub fn devices(&self, name: &str) -> Option<&Devices> {
        self.result
            .devices
            .iter()
            .rev()
            .find(|found| found.name == name)
    }

    /// Its record `name`, the last of the name.
    pub fn record(&self, name: &str) -> Option<&Record> {
        self.result
            .records
            .iter()
            .rev()
            .find(|found| found.name == name)
    }

    /// Its analyses that failed.
    pub fn failed(&self) -> &[Failed] {
        &self.failed
    }

    /// The failed analysis whose plot is `file`, of which the plot is cut
    /// short; none of a plot of an analysis that completed.
    pub fn cut_short(&self, file: &str) -> Option<&Failed> {
        self.failed.iter().find(|failed| failed.holds(file))
    }

    /// The plot in its file `file`, as [`Session::plot_as_stored`] opens
    /// it, refused where it is cut short ([`Session::cut_short`]), as of
    /// the simulation, in the failure's words, so that a reader that never
    /// asked what became of its analysis can't measure what ngspice wrote
    /// of one that failed; and a plot marked as cut short that the result
    /// doesn't record, as the plots' reader refuses it, of the data.
    pub fn plot(&self, file: &str) -> Result<Option<Opened>, Unread> {
        if let Some(failed) = self.cut_short(file) {
            return Err(Unread::Failed(format!(
                "{file} of {} is cut short, as its analysis failed: {}",
                self.name(),
                failed.error()
            )));
        }
        self.opened(file, false)
    }

    /// The plot in its file `file`, mapped and checked whole but its values
    /// (`Waveforms::open_file`), or none of a file of no bytes
    /// ([`Opened::Empty`]); none where the session has no such file; a plot
    /// that is cut short too, as ngspice stored it, which its caller asks
    /// for knowing it ([`Session::cut_short`]). Of the data, a name that
    /// isn't one of a directory's entries or a file that isn't one that a
    /// solve program writes, in words that name the file and the session
    /// and no path; of the machine, what the filesystem fails to give.
    pub fn plot_as_stored(&self, file: &str) -> Result<Option<Opened>, Unread> {
        self.opened(file, true)
    }

    /// The plot in its file `file`, as [`Session::plot_as_stored`] gives
    /// it, a plot marked as cut short (`waveforms_write::FAILED_KEY`) too
    /// where `as_stored`, and refused, of the data, where not.
    fn opened(&self, file: &str, as_stored: bool) -> Result<Option<Opened>, Unread> {
        if !component(file) {
            return Err(Unread::Data(format!(
                "{} isn't the name of a plot's file",
                ledare_literals::quoted(file)
            )));
        }
        let path = self.directory.join(file);
        let machine = |error: String| Unread::Io(format!("{}: {error}", path.display()));
        let opened = match std::fs::File::open(&path) {
            Ok(opened) => opened,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(machine(error.to_string())),
        };
        let metadata = opened
            .metadata()
            .map_err(|error| machine(error.to_string()))?;
        if metadata.len() == 0 {
            return Ok(Some(Opened::Empty));
        }
        let opened = if self.copying {
            private_copy(opened, |path| std::fs::remove_file(path)).map_err(machine)?
        } else {
            opened
        };
        // SAFETY: whoever read `self` promised that no file of its directory
        // is modified or truncated while it, or anything read of it, lives
        // (`Session::read`, `Stages::new`), what this returns being read of
        // it; or `opened` is a private copy that no other process can name
        // (`private_copy`).
        let found = unsafe {
            if as_stored {
                Waveforms::open_file_as_stored(&opened)
            } else {
                Waveforms::open_file(&opened)
            }
        }
        .map_err(|error| {
            if error.0.starts_with("mapping the file") {
                machine(error.0)
            } else {
                Unread::Data(format!(
                    "{file} of {} doesn't read as a plot: {}",
                    self.name(),
                    error.0
                ))
            }
        })?;
        Ok(Some(Opened::Plot(found)))
    }
}

/// The role of `analysis`, the plot's name that its file holds
/// (proposals/done/pdk_packages.md, "Ledare's names").
pub fn role(analysis: &compile::Analysis) -> Result<&'static str, String> {
    use compile::analysis::Kind;
    Ok(match &analysis.kind {
        Some(Kind::Op(_)) => "op",
        Some(Kind::Dc(_)) => "dc",
        Some(Kind::Ac(_)) => "ac",
        Some(Kind::Tran(_)) => "tran",
        Some(Kind::Noise(_)) => "noise",
        None => return Err("an analysis of no kind".to_string()),
    })
}

/// The label of the vector of `quantity` of `path`, Ledare's name of it
/// (`sim_label::label`).
fn label(quantity: &str, path: &[String]) -> Result<String, String> {
    sim_label::label(quantity, path).map_err(|error| error.to_string())
}

/// The labels of what a simulation's readers bind, of its bindings: its
/// testbench's own nets' voltages and voltage sources' currents, by their
/// names, its probes' voltages, by each probe as its plan spells it, of its
/// first binding, a look's saves' voltages, by each save as the look spells
/// it, apart from the probes, which a type is given alone
/// (proposals/done/looks.md, step 9), of each terminal that a look meters,
/// by its path, its meters' currents, whose sum is the current into it
/// (step 15), and of each of its readings of a voltage at a device's
/// terminal or an instance's port, in their order, by its path, its nodes'
/// voltages, none of the ground, each with its weight
/// (proposals/done/names_and_terminals.md, step 5).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Labels {
    nets: BTreeMap<String, String>,
    sources: BTreeMap<String, String>,
    probes: BTreeMap<String, String>,
    saves: BTreeMap<String, String>,
    meters: BTreeMap<String, Vec<String>>,
    readings: Vec<(String, Reading)>,
}

/// A reading's nodes, each its voltage's label, none of the testbench's
/// ground, and its weight, in their order, whose weighted sum is the
/// reading's voltage; and the mean that it is, in words (index.proto's
/// `Reading`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub terms: Vec<(Option<String>, f64)>,
    pub mean: String,
}

impl Labels {
    /// The labels of `simulated`'s bindings; or why they aren't its
    /// simulation's: probes or saves other than its plan's.
    pub fn of(simulated: &Simulated) -> Result<Labels, String> {
        let bindings = simulated.bindings;
        let probes = &simulated.simulation.probes;
        if bindings.probes.len() != probes.len() {
            return Err(format!(
                "a simulation of {} probes, bound as {}",
                probes.len(),
                bindings.probes.len()
            ));
        }
        let saves = &simulated.simulation.saves;
        if bindings.saves.len() != saves.len() {
            return Err(format!(
                "a simulation of {} saves of a look's, bound as {}",
                saves.len(),
                bindings.saves.len()
            ));
        }
        let meters = &simulated.simulation.meters;
        if bindings.meters.len() != meters.len() {
            return Err(format!(
                "a simulation of {} meters of a look's, bound as {}",
                meters.len(),
                bindings.meters.len()
            ));
        }
        let readings = &simulated.simulation.readings;
        if bindings.readings.len() != readings.len() {
            return Err(format!(
                "a simulation of {} readings, bound as {}",
                readings.len(),
                bindings.readings.len()
            ));
        }
        let mut found = Labels::default();
        let named = |bound: &index_rust_proto::ledare::sim::Bound| -> Result<String, String> {
            match bound.name.as_slice() {
                [one] => Ok(one.clone()),
                _ => Err(format!(
                    "a binding of the testbench's own named {:?}",
                    bound.name
                )),
            }
        };
        for bound in &bindings.nets {
            found
                .nets
                .insert(named(bound)?, label("voltage", &bound.path)?);
        }
        for bound in &bindings.sources {
            found
                .sources
                .insert(named(bound)?, label("current", &bound.path)?);
        }
        for (probe, bound) in probes.iter().zip(&bindings.probes) {
            if !found.probes.contains_key(probe) {
                found
                    .probes
                    .insert(probe.clone(), label("voltage", &bound.path)?);
            }
        }
        for (save, bound) in saves.iter().zip(&bindings.saves) {
            found
                .saves
                .insert(save.clone(), label("voltage", &bound.path)?);
        }
        for (terminal, bound) in meters.iter().zip(&bindings.meters) {
            if bound.sources.is_empty() {
                return Err(format!(
                    "a simulation's meter of {} binds no source",
                    ledare_literals::quoted(terminal)
                ));
            }
            let labels = bound
                .sources
                .iter()
                .map(|source| label("current", &source.path))
                .collect::<Result<Vec<_>, _>>()?;
            found.meters.insert(terminal.clone(), labels);
        }
        for (path, bound) in readings.iter().zip(&bindings.readings) {
            if bound.terms.is_empty() {
                return Err(format!(
                    "a simulation's reading of {} binds no node",
                    ledare_literals::quoted(path)
                ));
            }
            let terms = bound
                .terms
                .iter()
                .map(|term| {
                    let node = match term.node.as_option() {
                        Some(node) => Some(label("voltage", &node.path)?),
                        None => None,
                    };
                    Ok((node, term.weight))
                })
                .collect::<Result<Vec<_>, String>>()?;
            found.readings.push((
                path.clone(),
                Reading {
                    terms,
                    mean: bound.mean.clone(),
                },
            ));
        }
        Ok(found)
    }

    /// Each of the simulation's readings, by its path, in their order.
    pub fn readings(&self) -> &[(String, Reading)] {
        &self.readings
    }

    /// The reading of `path`, a device's terminal or an instance's port
    /// whose voltage the simulation reads; or why it reads none.
    pub fn reading(&self, path: &str) -> Result<&Reading, String> {
        self.readings
            .iter()
            .find(|(found, _)| found == path)
            .map(|(_, reading)| reading)
            .ok_or_else(|| {
                format!(
                    "the simulation reads no voltage at {}",
                    ledare_literals::quoted(path)
                )
            })
    }

    /// The labels of the currents of the meters of `terminal`, a device's
    /// terminal that a look meters, as the look spells it, whose sum is the
    /// current into it; or why the simulation meters none.
    pub fn meter(&self, terminal: &str) -> Result<&[String], String> {
        self.meters.get(terminal).map(Vec::as_slice).ok_or_else(|| {
            format!(
                "the simulation meters no terminal {} of a look's",
                ledare_literals::quoted(terminal)
            )
        })
    }

    /// The label of the voltage of the testbench's own net `net`.
    pub fn net(&self, net: &str) -> Result<&str, String> {
        self.nets.get(net).map(String::as_str).ok_or_else(|| {
            format!(
                "the simulation binds no net {}",
                ledare_literals::quoted(net)
            )
        })
    }

    /// The label of the current of the testbench's own voltage source
    /// `source`.
    pub fn source(&self, source: &str) -> Result<&str, String> {
        self.sources.get(source).map(String::as_str).ok_or_else(|| {
            format!(
                "the simulation binds no voltage source {}",
                ledare_literals::quoted(source)
            )
        })
    }

    /// The label of the voltage of the probe `probe`, as its plan spells it.
    pub fn probe(&self, probe: &str) -> Result<&str, String> {
        self.probes.get(probe).map(String::as_str).ok_or_else(|| {
            format!(
                "the simulation binds no probe {}",
                ledare_literals::quoted(probe)
            )
        })
    }

    /// The label of the voltage of `path`, a net inside the block as a look
    /// reads it: of the probe that spells it so, or else of the look's save
    /// of it; or why the simulation saves neither. A type's decoding reads
    /// its probes alone ([`Labels::probe`]).
    pub fn inside(&self, path: &str) -> Result<&str, String> {
        self.probes
            .get(path)
            .or_else(|| self.saves.get(path))
            .map(String::as_str)
            .ok_or_else(|| {
                format!(
                    "the simulation binds no probe or save of a look's {}",
                    ledare_literals::quoted(path)
                )
            })
    }
}

/// The quantities of a noise analysis's spectra
/// (proposals/done/pdk_packages.md, "Ledare's names").
const OUTPUT_NOISE: &str = "output_noise_spectrum";
const INPUT_NOISE: &str = "input_noise_spectrum";

/// The series of the vector at `index` of a plot, named by its position
/// there (`Series.vector`), holding no value.
fn named(index: usize) -> Result<protocol::Series, String> {
    let vector = u32::try_from(index)
        .map_err(|_| format!("vector {index} is past the vectors that a request can name"))?;
    Ok(protocol::Series {
        vector: Some(vector),
        ..Default::default()
    })
}

/// The series of the last vector of `plot` labelled `label`, of the
/// analysis `analysis`, named by its position there; or why the plot hasn't
/// one, naming the labels that it has.
fn required(plot: &Waveforms, label: &str, analysis: &str) -> Result<protocol::Series, String> {
    let Some(index) = plot.last(label) else {
        let known: Vec<&str> = plot.vectors().iter().map(|v| v.name.as_str()).collect();
        return Err(format!(
            "the result of {analysis} has no vector {} (it has: {})",
            ledare_literals::quoted(label),
            known.join(", ")
        ));
    };
    named(index)
}

/// Decodes `plot`, of the analysis `index` whose role is `role`, as the
/// protocol gives it to a type's program, naming `place`, the plot's, and
/// each series its vector's position there, holding no value: its sweep,
/// the last vector of its first vector's label; of a noise analysis its
/// spectra; of any other, the voltage of each of `lookup`'s nets, the
/// current of each of its voltage sources and the voltage of each of its
/// probes, each by its label (`labels`), required, and its ground. It reads
/// no value, as the vectors' positions are of the plot's metadata, and its
/// file was checked whole when it was opened; and it refuses a plot of
/// another role.
pub fn decode_analysis(
    index: usize,
    role: &str,
    plot: &Waveforms,
    lookup: &Lookup,
    labels: &Labels,
    place: protocol::Plot,
) -> Result<protocol::AnalysisResult, String> {
    let analysis = format!("analysis {index} ({role})");
    if plot.plot() != role {
        return Err(format!(
            "the result of {analysis} is a plot of {}",
            ledare_literals::quoted(plot.plot())
        ));
    }
    let Some(first) = plot.vectors().first() else {
        return Err(format!("the result of {analysis} has no vectors"));
    };
    let sweep = named(plot.last(&first.name).unwrap_or(0))?;
    if role == "noise" {
        return Ok(protocol::AnalysisResult {
            sweep: MessageField::some(sweep),
            output_noise: MessageField::some(required(plot, OUTPUT_NOISE, &analysis)?),
            input_noise: MessageField::some(required(plot, INPUT_NOISE, &analysis)?),
            ground: lookup.ground.clone(),
            plot: MessageField::some(place),
            ..Default::default()
        });
    }
    let mut voltages = Vec::with_capacity(lookup.nets.len());
    for net in &lookup.nets {
        voltages.push(protocol::Named {
            name: net.clone(),
            values: MessageField::some(required(plot, labels.net(net)?, &analysis)?),
            ..Default::default()
        });
    }
    let mut currents = Vec::with_capacity(lookup.sources.len());
    for source in &lookup.sources {
        currents.push(protocol::Named {
            name: source.clone(),
            values: MessageField::some(required(plot, labels.source(source)?, &analysis)?),
            ..Default::default()
        });
    }
    let mut probes = Vec::with_capacity(lookup.probes.len() + labels.readings().len());
    for probe in &lookup.probes {
        probes.push(protocol::ProbedResult {
            inside: probe.inside.clone(),
            net: probe.net.clone(),
            values: MessageField::some(required(plot, labels.probe(&probe.path)?, &analysis)?),
            ..Default::default()
        });
    }
    // Each reading, of the instances and the part's connection that its path names,
    // `inside` and `net` as a probe's, its terms each its node's vector,
    // none of the ground, and its weight.
    for (path, reading) in labels.readings() {
        let reference = circuit_references::Reference::split(path);
        let mut terms = Vec::with_capacity(reading.terms.len());
        for (label, weight) in &reading.terms {
            terms.push(protocol::WeightedSeries {
                values: match label {
                    Some(label) => MessageField::some(required(plot, label, &analysis)?),
                    None => MessageField::none(),
                },
                weight: *weight,
                ..Default::default()
            });
        }
        probes.push(protocol::ProbedResult {
            inside: reference
                .path
                .iter()
                .map(|part| (*part).to_string())
                .collect(),
            net: reference.leaf.to_string(),
            terms,
            ..Default::default()
        });
    }
    Ok(protocol::AnalysisResult {
        sweep: MessageField::some(sweep),
        voltages,
        currents,
        probes,
        ground: lookup.ground.clone(),
        plot: MessageField::some(place),
        ..Default::default()
    })
}

/// The values of the vector labelled `label` of `plot`, a complex plot's,
/// its real and imaginary parts, of the run `run`; or why the plot hasn't
/// one.
fn complex_values(plot: &Waveforms, label: &str, run: &str) -> Result<Parts, Unread> {
    let Some(index) = plot.last(label) else {
        let known: Vec<&str> = plot.vectors().iter().map(|v| v.name.as_str()).collect();
        return Err(Unread::Data(format!(
            "the {run} run's plot has no vector {} (it has: {})",
            ledare_literals::quoted(label),
            known.join(", ")
        )));
    };
    let read = |error: waveforms_read::ReadError| {
        if error.is_machine() {
            Unread::Io(error.0)
        } else {
            Unread::Data(format!("the {run} run's plot: {}", error.0))
        }
    };
    match plot.vector(index).map_err(read)? {
        Values::Complex { real, imaginary } => Ok(Parts {
            real: real.to_vec(),
            imaginary: imaginary.to_vec(),
        }),
        Values::Real(_) => Err(Unread::Data(format!(
            "the {run} run's plot holds {} as a real vector, where an AC analysis's is complex",
            ledare_literals::quoted(label)
        ))),
    }
}

/// Decodes the AC analysis of `simulated`, a simulation that breaks a loop
/// (`Simulation.broken`), of its two runs' plots, `series`, its first's, and
/// `shunt`, its second's: the loop gain at its break, T, by Tian's
/// combination (ledare/sim/compile/broken.rs) of each run's voltage of the
/// break's node and current of its series source, as its bindings name them
/// (`Bindings.broken`), carried by its values, its sweep the series run's,
/// named of `place`, its plot, and no other series. Of the data, a plot of
/// another role, of other points than the other's or without one of the
/// vectors; of the machine, a read that fails.
pub fn decode_broken(
    simulated: &Simulated,
    series: &Waveforms,
    shunt: &Waveforms,
    lookup: &Lookup,
    place: protocol::Plot,
) -> Result<protocol::AnalysisResult, Unread> {
    let data = |why: String| Unread::Data(why);
    for (run, plot) in [("series", series), ("shunt", shunt)] {
        if plot.plot() != "ac" {
            return Err(data(format!(
                "the {run} run's plot of a break is a plot of {}",
                ledare_literals::quoted(plot.plot())
            )));
        }
    }
    if shunt.points() != series.points() {
        return Err(data(format!(
            "the shunt run's plot of a break has {} points, and the series run's {}",
            shunt.points(),
            series.points()
        )));
    }
    let probe = simulated.bindings.broken.as_option().ok_or_else(|| {
        data("a simulation that breaks a loop, whose break its bindings don't name".to_string())
    })?;
    let node = probe
        .node
        .as_option()
        .ok_or_else(|| data("a break's bindings without its node".to_string()))?;
    let source = probe
        .source
        .as_option()
        .ok_or_else(|| data("a break's bindings without its series source".to_string()))?;
    let voltage = label("voltage", &node.path).map_err(data)?;
    let current = label("current", &source.path).map_err(data)?;
    let found = loop_gains(
        &complex_values(series, &voltage, "series")?,
        &complex_values(series, &current, "series")?,
        &complex_values(shunt, &voltage, "shunt")?,
        &complex_values(shunt, &current, "shunt")?,
    )
    .map_err(data)?;
    let Some(first) = series.vectors().first() else {
        return Err(data(
            "the series run's plot of a break has no vectors".to_string(),
        ));
    };
    let sweep = named(series.last(&first.name).unwrap_or(0)).map_err(data)?;
    Ok(protocol::AnalysisResult {
        sweep: MessageField::some(sweep),
        ground: lookup.ground.clone(),
        plot: MessageField::some(place),
        broken: MessageField::some(protocol::Computed {
            real: found.real,
            imaginary: found.imaginary,
            ..Default::default()
        }),
        ..Default::default()
    })
}

/// Each analysis's plot of `simulated`, of its session `session`, its file
/// as its index names it, in its analyses' order: refused where its
/// analyses and its plots don't pair, or a plot is missing or of no bytes;
/// each plot opened as its analysis is reached, so that the first fault
/// found is the first analysis's. `found` is given each plot, its index and
/// its role.
pub fn plots<T>(
    simulated: &Simulated,
    session: &Session,
    mut found: impl FnMut(usize, &'static str, &str, Waveforms) -> Result<T, Unread>,
) -> Result<Vec<T>, Unread> {
    let analyses = &simulated.simulation.analyses;
    let files: &[String] = simulated
        .located
        .outputs
        .as_option()
        .map(|outputs| outputs.analyses.as_slice())
        .unwrap_or_default();
    if analyses.len() != files.len() {
        return Err(Unread::Data(format!(
            "a simulation of {} analyses, of which its index names {} plots",
            analyses.len(),
            files.len()
        )));
    }
    let mut each = Vec::with_capacity(analyses.len());
    for (index, (analysis, file)) in analyses.iter().zip(files.iter()).enumerate() {
        let role = role(analysis).map_err(Unread::Data)?;
        let plot = match session.plot(file)? {
            Some(Opened::Plot(plot)) => plot,
            Some(Opened::Empty) => {
                return Err(Unread::Data(format!(
                    "the result of analysis {index} ({role}) isn't one plot"
                )));
            }
            None => {
                return Err(Unread::Data(format!(
                    "{} has no output {file}",
                    session.name()
                )));
            }
        };
        each.push(found(index, role, file, plot)?);
    }
    Ok(each)
}

/// The plots of `simulated`'s analyses, as its index names them, in its
/// analyses' order: each analysis's, then a noise analysis's totals', and
/// last a simulation's that breaks a loop, its shunt run's.
fn analyses_plots<'a>(simulated: &Simulated<'a>) -> Vec<&'a str> {
    let Some(outputs) = simulated.located.outputs.as_option() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for (index, file) in outputs.analyses.iter().enumerate() {
        found.push(file.as_str());
        if let Some(totals) = outputs.noise_totals.get(index).filter(|t| !t.is_empty()) {
            found.push(totals.as_str());
        }
    }
    if !outputs.shunt.is_empty() {
        found.push(outputs.shunt.as_str());
    }
    found
}

/// The analysis of `simulated` that its session `session` records as
/// failed, of any of its analyses' plots, an analysis's, a noise
/// analysis's totals' or a break's shunt run's: the first in their order;
/// none where each completed. A call that reads the simulation is failed
/// (proposals/done/looks.md, "What reads it"). The capture's own failure is set
/// aside, as no call's measurement reads it.
pub fn failure<'s>(simulated: &Simulated, session: &'s Session) -> Option<&'s Failed> {
    analyses_plots(simulated)
        .into_iter()
        .find_map(|file| session.cut_short(file))
}

/// Of the failed analyses of a call's simulations, `found` and `failed`,
/// the one whose words its call gives: an abort before an analysis that
/// followed one, as a call of several simulations is aborted where any of
/// them is, and else the first.
pub fn worse(failed: Option<Failed>, found: &Failed) -> Option<Failed> {
    use crate::results::Fate;
    match failed {
        Some(kept) if kept.fate == Fate::Aborted || found.fate != Fate::Aborted => Some(kept),
        _ => Some(found.clone()),
    }
}

/// The call's error of `failed`, an analysis of `simulated`'s that failed:
/// its session's member's key and the failure's words (`Failed::error`).
pub fn failed_error(simulated: &Simulated, failed: &Failed) -> String {
    format!("session {}: {}", simulated.member.key, failed.error())
}

/// What became of an analysis, as its session records it: it completed,
/// or it failed, as the record says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome<'s> {
    Completed,
    Failed(&'s Failed),
}

/// The role that a walk gives the plot of a simulation that breaks a loop's
/// second run, its shunt current injection's (`Outputs.shunt`), an AC
/// analysis's plot apart from its first run's ([`walk`]).
pub const SHUNT: &str = "shunt";

/// An analysis's plot of a simulation as a walk of its plots reaches it
/// ([`walk`]): its analysis's place among the simulation's analyses, its
/// role, of a break's second run [`SHUNT`], its file as the index names it,
/// what became of it, and its plot as stored, cut short too
/// ([`Session::plot_as_stored`]), none where its file is missing.
#[derive(Debug)]
pub struct Walked<'s> {
    pub index: usize,
    pub role: &'static str,
    pub file: String,
    pub outcome: Outcome<'s>,
    pub plot: Option<Opened>,
}

/// Each analysis's plot of `simulated`, of its session `session`, in its
/// analyses' order, and then, of a simulation that breaks a loop, its AC
/// analysis's second run's (`Outputs.shunt`, of role [`SHUNT`]), each with
/// what became of it and its plot as stored: a walk that records each
/// one's outcome and goes on past one that failed, or whose plot is missing
/// or of no bytes, which its caller judges, where [`plots`] stops at the
/// first. A noise analysis's totals are its caller's to read beside its
/// spectrum (`Outputs.noise_totals`), and the capture, of no analysis, a
/// query of the bias point's. Refused, of the data, where its analyses and
/// its plots don't pair or an analysis is of no kind; of the machine, what
/// the filesystem fails to give.
pub fn walk<'s>(simulated: &Simulated, session: &'s Session) -> Result<Vec<Walked<'s>>, Unread> {
    let analyses = &simulated.simulation.analyses;
    let files: &[String] = simulated
        .located
        .outputs
        .as_option()
        .map(|outputs| outputs.analyses.as_slice())
        .unwrap_or_default();
    if analyses.len() != files.len() {
        return Err(Unread::Data(format!(
            "a simulation of {} analyses, of which its index names {} plots",
            analyses.len(),
            files.len()
        )));
    }
    let mut each = Vec::with_capacity(analyses.len());
    for (index, (analysis, file)) in analyses.iter().zip(files).enumerate() {
        let role = role(analysis).map_err(Unread::Data)?;
        let outcome = match session.cut_short(file) {
            Some(failed) => Outcome::Failed(failed),
            None => Outcome::Completed,
        };
        each.push(Walked {
            index,
            role,
            file: file.clone(),
            outcome,
            plot: session.plot_as_stored(file)?,
        });
    }
    let shunt = simulated
        .located
        .outputs
        .as_option()
        .map(|outputs| outputs.shunt.as_str())
        .filter(|file| !file.is_empty());
    if let Some(file) = shunt {
        // The second run of the analysis that the break's runs share, its
        // AC analysis.
        let index = analyses
            .iter()
            .position(|analysis| role(analysis) == Ok("ac"))
            .ok_or_else(|| {
                Unread::Data(
                    "a simulation that breaks a loop, of which no analysis is an AC analysis"
                        .to_string(),
                )
            })?;
        each.push(Walked {
            index,
            role: SHUNT,
            file: file.to_string(),
            outcome: match session.cut_short(file) {
                Some(failed) => Outcome::Failed(failed),
                None => Outcome::Completed,
            },
            plot: session.plot_as_stored(file)?,
        });
    }
    Ok(each)
}

/// The decoded results of `simulated`, of its session `session`, each
/// analysis's plot opened, its file mapped and checked whole but its values
/// (`Waveforms::open_file`), and named by its bindings' labels of `lookup`'s
/// names ([`decode_analysis`]): naming its plot, the set of its member's
/// models, its session's directory's name, the plot's file's name there, as
/// its index names it, and its points, and each series its vector's
/// position there, reading no value but, of a simulation that breaks a
/// loop, its two runs' node voltage and series current, of which it carries
/// the loop gain ([`decode_broken`]). A type's program finds the plot in the
/// first of its set's results' directories that holds the session, so that
/// its caller gives it the directories that the runner read, in their
/// order (ledare/spec/simulation.bzl, `answered_calls`). What it refuses it
/// refuses before any type runs: a simulation whose session records an
/// analysis of it as failed first ([`failure`]), as of the simulation.
pub fn decoded(
    simulated: &Simulated,
    session: &Session,
    lookup: &Lookup,
) -> Result<protocol::SimulationResult, Unread> {
    decoded_reading(simulated, session, lookup, |_, _| Ok(()))
}

/// The decoded results of `simulated`, as [`decoded`] names them, giving
/// `read` each analysis's result and the plot that it was named of, opened
/// once, before the next analysis's plot is opened: so that a caller that
/// holds the vectors that a result names, as one in a type's own process
/// holds them in memory before it removes the session's files (the
/// framework's decode extension), reads them of the very plot that their
/// positions were found in, never of its file opened again. What `read`
/// refuses refuses the result.
pub fn decoded_reading(
    simulated: &Simulated,
    session: &Session,
    lookup: &Lookup,
    mut read: impl FnMut(&protocol::AnalysisResult, &Waveforms) -> Result<(), Unread>,
) -> Result<protocol::SimulationResult, Unread> {
    if let Some(failed) = failure(simulated, session) {
        return Err(Unread::Failed(failed_error(simulated, failed)));
    }
    let labels = Labels::of(simulated).map_err(Unread::Data)?;
    // A simulation that breaks a loop runs its one AC analysis twice, the
    // second run's plot its index's `shunt`.
    let shunt: Option<&str> = match simulated.simulation.broken.as_slice() {
        [] => None,
        [_] => Some(
            simulated
                .located
                .outputs
                .as_option()
                .map(|outputs| outputs.shunt.as_str())
                .filter(|file| !file.is_empty())
                .ok_or_else(|| {
                    Unread::Data(
                        "a simulation that breaks a loop, of which its index names no shunt \
                         run's plot"
                            .to_string(),
                    )
                })?,
        ),
        several => {
            return Err(Unread::Data(format!(
                "a simulation that breaks a loop at {} terminals, where one breaks at one",
                several.len()
            )));
        }
    };
    let analyses = plots(simulated, session, |index, role, file, plot| {
        let place = protocol::Plot {
            set: simulated.member.set.clone(),
            session: session.name().to_string(),
            file: file.to_string(),
            points: plot.points() as u64,
            ..Default::default()
        };
        let named = match shunt {
            None => {
                decode_analysis(index, role, &plot, lookup, &labels, place).map_err(Unread::Data)?
            }
            Some(shunt) => {
                let second = match session.plot(shunt)? {
                    Some(Opened::Plot(found)) => found,
                    Some(Opened::Empty) => {
                        return Err(Unread::Data(format!(
                            "the shunt run of analysis {index} ({role}) isn't one plot"
                        )));
                    }
                    None => {
                        return Err(Unread::Data(format!(
                            "{} has no output {shunt}",
                            session.name()
                        )));
                    }
                };
                decode_broken(simulated, &plot, &second, lookup, place)?
            }
        };
        read(&named, &plot)?;
        Ok(named)
    })?;
    Ok(protocol::SimulationResult {
        analyses,
        ..Default::default()
    })
}

/// What `simulated`'s read-backs found wrong of what its netlist states, of
/// its session `session`: the problems of its member's record of the whole
/// netlist, then of its own seed's, in order; none of a member that reads
/// nothing back. Of the data, a record missing, or one that the solve
/// program couldn't read, in its words.
pub fn read_back(simulated: &Simulated, session: &Session) -> Result<Vec<String>, Unread> {
    let member = simulated.member;
    let Some(whole) = member.whole.as_option() else {
        return Ok(Vec::new());
    };
    let seed = simulated.located.seed;
    let own = member
        .records
        .iter()
        .find(|covered| covered.seed == seed)
        .ok_or_else(|| {
            Unread::Data(format!(
                "{} reads back no record of seed {seed}",
                member.key
            ))
        })?;
    let mut problems = Vec::new();
    for covered in [whole, own] {
        let record = session.record(&covered.record).ok_or_else(|| {
            Unread::Data(format!(
                "the result of {} has no record {}",
                member.key,
                ledare_literals::quoted(&covered.record)
            ))
        })?;
        if !record.unread.is_empty() {
            return Err(Unread::Data(record.unread.clone()));
        }
        problems.extend(record.problems.iter().cloned());
    }
    Ok(problems)
}

/// What all of `member`'s read-backs found wrong of what its netlist states,
/// of its session `session`: of every seed that the session simulated for
/// it, not only one simulation's, as an in-process caller holds a session
/// (ledare/spec/measurements/framework/sessions.py). A record that couldn't
/// be read first, in the solve program's words, then the problems of the
/// whole netlist's record and of each seed's, in order; none of a member
/// that reads nothing back. Of the data, a record missing.
pub fn read_backs(member: &Member, session: &Session) -> Result<Vec<String>, Unread> {
    let Some(whole) = member.whole.as_option() else {
        return Ok(Vec::new());
    };
    let records = std::iter::once(whole)
        .chain(member.records.iter())
        .map(|covered| {
            session.record(&covered.record).ok_or_else(|| {
                Unread::Data(format!(
                    "the result of {} has no record {}",
                    member.key,
                    ledare_literals::quoted(&covered.record)
                ))
            })
        })
        .collect::<Result<Vec<&Record>, Unread>>()?;
    if let Some(unread) = records.iter().find(|record| !record.unread.is_empty()) {
        return Err(Unread::Data(unread.unread.clone()));
    }
    Ok(records
        .iter()
        .flat_map(|record| record.problems.iter().cloned())
        .collect())
}

/// The error of `problems`, what a session's read-backs found wrong of what
/// its netlist states (its records'), of `session`, where there are any: the
/// first, the rest counted.
pub fn refusal(problems: &[String], session: &str) -> Option<String> {
    let first = problems.first()?;
    let more = problems.len() - 1;
    Some(format!(
        "{session}: ngspice didn't simulate Ledare's estimate of each finger's stress as its netlist states it: {first}{}",
        if more > 0 {
            format!(" (and {more} more)")
        } else {
            String::new()
        }
    ))
}

/// Each name of `names`, a call's of its stage's `plans` simulations as its
/// type's program wrote them (`Planned.names`), by its simulation's
/// position, empty where its type named it not: none where `names` is
/// empty; or why they aren't one each, or two are one name, which a
/// reader of a name couldn't tell apart.
pub fn names(plans: usize, names: &[String]) -> Result<Vec<&str>, String> {
    if names.is_empty() {
        return Ok(vec![""; plans]);
    }
    if names.len() != plans {
        return Err(format!(
            "expected either no names or one entry per simulation, got {} for {plans} simulations",
            names.len()
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for name in names.iter().filter(|name| !name.is_empty()) {
        if !seen.insert(name.as_str()) {
            return Err(format!(
                "two simulations of a stage are named {}",
                ledare_literals::quoted(name)
            ));
        }
    }
    Ok(names.iter().map(String::as_str).collect())
}

/// The simulation `simulation` that the call `invocation` planned at
/// `position` among its simulations of a stage, named `name` by its type
/// (empty where it named it not), of the fixture at `fixture` in its stage's
/// file of simulations, at `condition`, as a planner writes it into the file
/// (`StageSimulation`): a Monte Carlo sample deals every one of the block's
/// `estimates` choices of the simulator's estimates, as each condition
/// carried them before; a nominal simulation deals none, as the deck
/// compiler dropped a nominal condition's.
pub fn planned(
    invocation: &str,
    position: u32,
    name: &str,
    fixture: u32,
    condition: &compile::Condition,
    simulation: &compile::Simulation,
    estimates: usize,
) -> StageSimulation {
    let dealt: Vec<u32> = if condition.sample > 0 {
        (0..u32::try_from(estimates).expect("a block's estimates fit in u32")).collect()
    } else {
        Vec::new()
    };
    StageSimulation {
        invocation: invocation.to_string(),
        position,
        fixture,
        condition: MessageField::some(condition.clone()),
        simulation: MessageField::some(simulation.clone()),
        estimates: dealt,
        name: name.to_string(),
        ..Default::default()
    }
}

/// Each of `plans`, the simulations that the call `id` planned, with its
/// name of `names` (`Planned.names`), of its fixture and condition in
/// `inputs`, the first round's compile inputs of its type, as a file of
/// simulations of it alone, with the block's choices of the simulator's
/// estimates (`planned`), in order, which the testing facade keeps of each
/// (`PlannedSimulation.simulation`); or why the compile inputs don't give
/// the call, or the names aren't the plans' ([`names`]).
pub fn alone(
    inputs: &protocol::CompileInputs,
    id: &str,
    plans: &[compile::Simulation],
    names: &[String],
) -> Result<Vec<StageSimulations>, String> {
    let named = self::names(plans.len(), names).map_err(|why| format!("{id}: {why}"))?;
    let call = inputs
        .calls
        .iter()
        .find(|call| call.id == id)
        .ok_or_else(|| format!("the compile inputs have no call {id}"))?;
    let fixture = inputs.fixtures.get(&call.fixture).ok_or_else(|| {
        format!(
            "the compile inputs have no fixture {}",
            ledare_literals::quoted(&call.fixture)
        )
    })?;
    let condition = call
        .condition
        .as_option()
        .ok_or_else(|| format!("call {id} has no condition"))?;
    Ok(plans
        .iter()
        .zip(named)
        .enumerate()
        .map(|(position, (simulation, name))| StageSimulations {
            fixtures: vec![fixture.clone()],
            simulations: vec![planned(
                id,
                u32::try_from(position).expect("a call's simulations fit in u32"),
                name,
                0,
                condition,
                simulation,
                inputs.estimates.len(),
            )],
            estimates: inputs.estimates.clone(),
            ..Default::default()
        })
        .collect())
}

/// `files`, each a file of simulations, as one, which the in-process adapter
/// compiles and solves as a stage (ledare/sim/kernel.py): each fixture and
/// each choice of an estimate once, equal by their bytes, in the order of
/// their first simulation, and each simulation's positions renumbered into
/// them, its place among the file's its position, so that two calls' places
/// stay apart; or why a file's simulation names a fixture or an estimate
/// that it doesn't hold.
pub fn batch(files: &[StageSimulations]) -> Result<StageSimulations, String> {
    let mut batch = StageSimulations::default();
    let mut fixtures: HashMap<Vec<u8>, u32> = HashMap::new();
    let mut estimates: HashMap<Vec<u8>, u32> = HashMap::new();
    fn placed<M: Message + Clone>(
        found: &M,
        into: &mut Vec<M>,
        seen: &mut HashMap<Vec<u8>, u32>,
    ) -> u32 {
        *seen.entry(found.encode_to_vec()).or_insert_with(|| {
            into.push(found.clone());
            u32::try_from(into.len() - 1).expect("a stage's entries fit in u32")
        })
    }
    for (index, file) in files.iter().enumerate() {
        for simulation in &file.simulations {
            let fixture = file
                .fixtures
                .get(simulation.fixture as usize)
                .ok_or_else(|| {
                    format!(
                        "simulations file {index}: its simulation names fixture {}, of {}",
                        simulation.fixture,
                        file.fixtures.len()
                    )
                })?;
            let mut given = simulation.clone();
            given.fixture = placed(fixture, &mut batch.fixtures, &mut fixtures);
            given.estimates = simulation
                .estimates
                .iter()
                .map(|&at| {
                    let taken: &TakenEstimate =
                        file.estimates.get(at as usize).ok_or_else(|| {
                            format!(
                                "simulations file {index}: its simulation names estimate {at}, of {}",
                                file.estimates.len()
                            )
                        })?;
                    Ok(placed(taken, &mut batch.estimates, &mut estimates))
                })
                .collect::<Result<Vec<u32>, String>>()?;
            given.position =
                u32::try_from(batch.simulations.len()).expect("a stage's simulations fit in u32");
            batch.simulations.push(given);
        }
    }
    Ok(batch)
}
