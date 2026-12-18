// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A pool's stages for the Rust tests of their readers, as a PDK's compile
//! and solve programs would write them of a test's simulations: each
//! stage's file of simulations, as a planner writes it; its index, each
//! simulation a member of its own in a session of its own, unless the test
//! says otherwise, bound by Ledare's names of what its readers bind, each
//! name its own path (`bindings`); and each session's directory, its result
//! and its plots' Arrow files, each plot of its role and its vectors by
//! label (`Plot`); and what a session records as failed (`Failing`), in its
//! result, as a solve program records it (proposals/done/looks.md, "The
//! record"), each plot of a failed analysis marked. Test-only.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use buffa::{Message, MessageField};
use circuit_rust_proto::ledare::{device, module, port};
use compile_rust_proto::ledare::sim as compile;
use index_rust_proto::ledare::sim::{
    Bindings, Bound, Compiled, Covered, Located, Member, Outputs, Vectors,
};
use result_rust_proto::ledare::sim::{Devices, Record};
use session_buffa_proto::ledare::sim::SessionResult;
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
use spec_decode::protocol;
use spec_decode::results::{Failed, Fate};
use spec_decode::stages::{Stages, role};
use vector_rust_proto::ledare::sim::Vector as Identity;
use waveforms_read::{Values, Waveforms};
use waveforms_write::{
    ABORTED, FAILED_AFTER, FAILED_KEY, Plot as Written, Vector, write_columns_with,
};

/// The file of a session's result in its directory.
pub const SESSION: &str = "session.binpb";

/// The set of the models of a simulation that deals no mismatch, as the
/// ngspice simulator names it.
pub const ORDINARY: &str = "ordinary";

/// A plot as a solve program writes it: its role, whether its values are
/// complex, and its vectors, each its label, its kind and its values, of a
/// complex plot each its real and imaginary parts.
/// A vector of a [`Plot`]: its label, its kind and its values, each its
/// real and imaginary parts.
pub type PlotVector = (String, String, Vec<(f64, f64)>);

#[derive(Clone, Debug, PartialEq)]
pub struct Plot {
    pub role: String,
    pub complex: bool,
    pub vectors: Vec<PlotVector>,
}

impl Plot {
    /// A real plot of `role` of `vectors`, each its label and its values,
    /// its kind its label's (`kind_of`).
    pub fn real(role: &str, vectors: &[(&str, &[f64])]) -> Plot {
        Plot {
            role: role.to_string(),
            complex: false,
            vectors: vectors
                .iter()
                .map(|(label, values)| {
                    (
                        label.to_string(),
                        kind_of(label).to_string(),
                        values.iter().map(|value| (*value, 0.0)).collect(),
                    )
                })
                .collect(),
        }
    }

    /// A complex plot of `role` of `vectors`, each its label and its values,
    /// its kind its label's (`kind_of`).
    pub fn complex(role: &str, vectors: &[(&str, &[(f64, f64)])]) -> Plot {
        Plot {
            role: role.to_string(),
            complex: true,
            vectors: vectors
                .iter()
                .map(|(label, values)| {
                    (
                        label.to_string(),
                        kind_of(label).to_string(),
                        values.to_vec(),
                    )
                })
                .collect(),
        }
    }

    /// Writes its Arrow file at `path`, as a solve program writes it.
    pub fn write(&self, path: &Path) {
        self.write_marked(path, None);
    }

    /// Writes its Arrow file at `path`, as a solve program writes it, of an
    /// analysis that failed marked `mark` (`waveforms_write::FAILED_KEY`).
    pub fn write_marked(&self, path: &Path, mark: Option<&str>) {
        let written = Written {
            name: self.role.clone(),
            complex: self.complex,
            vectors: self
                .vectors
                .iter()
                .map(|(label, kind, _)| Vector {
                    name: label.clone(),
                    kind: kind.clone(),
                    unit: unit_of(kind).to_string(),
                })
                .collect(),
        };
        let mut columns: Vec<Vec<f64>> = Vec::new();
        for (_, _, values) in &self.vectors {
            columns.push(values.iter().map(|(re, _)| *re).collect());
            if self.complex {
                columns.push(values.iter().map(|(_, im)| *im).collect());
            }
        }
        let given: Vec<&[f64]> = columns.iter().map(Vec::as_slice).collect();
        let keys: Vec<(&str, &str)> = mark.map(|mark| (FAILED_KEY, mark)).into_iter().collect();
        write_columns_with(
            &written,
            &keys,
            &given,
            std::fs::File::create(path).expect("a plot's file"),
        )
        .expect("a plot written");
    }
}

/// The kind of the vector labelled `label`, as Ledare's names give it: a
/// voltage's of `v(...)`, a current's of `i(...)` or a quantity of a
/// device's, `[...]`, time's, frequency's, and a noise analysis's spectra's;
/// `none` of any other.
pub fn kind_of(label: &str) -> &'static str {
    if label.starts_with("v(") {
        "voltage"
    } else if label.starts_with("i(") {
        "current"
    } else if label == "time" {
        "time"
    } else if label == "frequency" {
        "frequency"
    } else if label.ends_with("_noise_spectrum") {
        "voltage_density"
    } else if label.ends_with("noise_total") || label.ends_with("noise_total]") || label == "sweep"
    {
        "voltage"
    } else if label.ends_with(']') {
        "current"
    } else {
        "none"
    }
}

/// The unit of `kind`, of Ledare's registry.
pub fn unit_of(kind: &str) -> &'static str {
    match kind {
        "time" => "s",
        "frequency" => "Hz",
        "voltage" => "V",
        "current" => "A",
        "voltage_density" => "V/Hz^(1/2)",
        _ => "1",
    }
}

/// The bindings of `simulation` of `fixture`, each name that its readers
/// bind its own path: its testbench's own nets but its ground and its
/// voltage sources, by their names; its probes and a look's saves, each its
/// instances and its net, split at each `/`; each reading two nodes of weight
/// 1/2, its path's net's `<pin>.0` and the ground; and its kept devices, each
/// one vector of its channel current.
pub fn bindings(fixture: &compile::Fixture, simulation: &compile::Simulation) -> Bindings {
    let mut found = Bindings::default();
    let testbench = fixture.testbench.as_option().cloned().unwrap_or_default();
    if let Some(top) = testbench.modules.iter().find(|m| m.name == testbench.top) {
        let ground: Vec<&str> = top
            .ports
            .iter()
            .filter(|p| p.role.as_known() == Some(port::Role::GROUND))
            .map(|p| p.name.as_str())
            .collect();
        if let Some(module::Body::Netlist(netlist)) = &top.body {
            for net in &netlist.nets {
                if !ground.contains(&net.as_str()) && !simulation.unsaved_nets.contains(net) {
                    found.nets.push(bound(&[net], &[net]));
                }
            }
            for found_device in &netlist.devices {
                if matches!(found_device.kind, Some(device::Kind::VoltageSource(_))) {
                    found
                        .sources
                        .push(bound(&[&found_device.name], &[&found_device.name]));
                }
            }
        }
    }
    for probe in &simulation.probes {
        let path: Vec<&str> = probe.split('/').collect();
        found.probes.push(bound(&path, &path));
    }
    for save in &simulation.saves {
        let path: Vec<&str> = save.split('/').collect();
        found.saves.push(bound(&path, &path));
    }
    // Each reading two nodes, each of weight 1/2: its path's net's node
    // `<pin>.0`, and the testbench's ground.
    for reading in &simulation.readings {
        let mut path: Vec<String> = reading.split('/').map(str::to_string).collect();
        if let Some(last) = path.last_mut() {
            last.push_str(".0");
        }
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        found.readings.push(index_rust_proto::ledare::sim::Reading {
            terms: vec![
                index_rust_proto::ledare::sim::Weighted {
                    node: buffa::MessageField::some(bound(&path, &path)),
                    weight: 0.5,
                    ..Default::default()
                },
                index_rust_proto::ledare::sim::Weighted {
                    weight: 0.5,
                    ..Default::default()
                },
            ],
            mean: "mean of 2 fingers".to_string(),
            ..Default::default()
        });
    }
    // Each meter one source, named after its terminal in the testbench.
    for terminal in &simulation.meters {
        let source = format!("meter_{}", terminal.replace(['/', '.'], "_"));
        found.meters.push(index_rust_proto::ledare::sim::Meter {
            sources: vec![bound(&[&source], &[&source])],
            ..Default::default()
        });
    }
    for kept in &simulation.kept {
        found.kept.push(Vectors {
            vectors: vec![Identity {
                quantity: kept.quantity.clone(),
                path: kept.device.clone(),
                kind: "current".to_string(),
                unit: "A".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    found
}

/// A binding of `name` to `path`.
pub fn bound(name: &[&str], path: &[&str]) -> Bound {
    Bound {
        name: name.iter().map(|part| part.to_string()).collect(),
        path: path.iter().map(|part| part.to_string()).collect(),
        ..Default::default()
    }
}

/// An analysis of a test's session that failed: its place among its
/// simulation's analyses, or its capture of the operating point, the plot of
/// the abort that it followed, a file of its session's (`file`), none of one
/// that aborted, ngspice's words and the tail of the log.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Failing {
    pub analysis: usize,
    pub capture: bool,
    pub after: Option<String>,
    pub words: String,
    pub log: String,
}

impl Failing {
    /// The abort of the analysis at `analysis`, in `words`.
    pub fn aborted(analysis: usize, words: &str) -> Failing {
        Failing {
            analysis,
            words: words.to_string(),
            log: format!("ngspice: {words}"),
            ..Default::default()
        }
    }

    /// The analysis at `analysis`, which followed the abort whose plot is
    /// `abort`, in its words, `words`.
    pub fn after(analysis: usize, abort: &str, words: &str) -> Failing {
        Failing {
            after: Some(abort.to_string()),
            ..Failing::aborted(analysis, words)
        }
    }

    /// The capture of the operating point, which followed the abort whose
    /// plot is `abort`, in its words, `words`.
    pub fn capture_after(abort: &str, words: &str) -> Failing {
        Failing {
            capture: true,
            ..Failing::after(0, abort, words)
        }
    }

    /// Its mark, of its plots.
    fn mark(&self) -> &'static str {
        if self.after.is_some() {
            FAILED_AFTER
        } else {
            ABORTED
        }
    }
}

/// The file of the plot of the analysis at `index`, of `role`, of the
/// simulation at `position` in its stage, as a test's pool names it.
pub fn file(position: usize, index: usize, role: &str) -> String {
    format!("{position}_{index}_{role}.arrow")
}

/// A simulation's session as a test makes it: its member's key, set and
/// session's name, where the test names them, else its own; its seed; each
/// analysis's plot, in order, none where its file is missing, or the bytes
/// of a file that the reader refuses; its member's read-backs' records,
/// which its result holds, of its whole netlist and of its seed, and what
/// its netlist states; its listings' devices, which its result holds; its
/// captured operating point's plot, of the listing of its devices, the
/// first of `devices`, which its index names; each analysis's plot of
/// its noise totals, in order, none of an analysis of none; and its
/// analyses that failed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub key: Option<String>,
    pub set: Option<String>,
    pub name: Option<String>,
    pub seed: u32,
    pub plots: Vec<Option<Result<Plot, Vec<u8>>>>,
    pub whole: Option<Record>,
    pub seeded: Option<Record>,
    pub netlisted: Option<Record>,
    pub devices: Vec<Devices>,
    pub estimates: Vec<String>,
    pub added: Vec<String>,
    pub capture: Option<Plot>,
    pub noise_totals: Vec<Option<Plot>>,
    pub failed: Vec<Failing>,
}

impl Session {
    /// A session of `plots`, each analysis's.
    pub fn of(plots: Vec<Plot>) -> Session {
        Session {
            plots: plots.into_iter().map(|plot| Some(Ok(plot))).collect(),
            ..Default::default()
        }
    }
}

/// A pool's stages, as a test makes them, in its directory `root`.
#[derive(Debug)]
pub struct Pool {
    root: PathBuf,
    compiled: Vec<Compiled>,
    simulations: Vec<StageSimulations>,
    sets: Vec<String>,
    /// What each session records as failed, by its name, as each of its
    /// simulations gives it, which its result holds.
    failed: BTreeMap<String, Vec<Failed>>,
}

impl Pool {
    /// A pool of no stage in `root`, which is made, its sets the ngspice
    /// simulator's two.
    pub fn new(root: &Path) -> Pool {
        std::fs::create_dir_all(root).expect("the pool's directory");
        Pool {
            root: root.to_path_buf(),
            compiled: Vec::new(),
            simulations: Vec::new(),
            sets: vec![ORDINARY.to_string(), "mismatch".to_string()],
            failed: BTreeMap::new(),
        }
    }

    /// The directory of stage `stage`'s results of the set `set`.
    pub fn directory(&self, set: &str, stage: u32) -> PathBuf {
        self.root.join(format!("{set}_results_{stage}"))
    }

    /// Adds the next stage, of `simulations`, as a planner wrote them, each
    /// simulated in `sessions`' session at its position, and writes its
    /// sessions; gives the stage's number.
    pub fn stage(&mut self, simulations: StageSimulations, sessions: Vec<Session>) -> u32 {
        let stage = u32::try_from(self.compiled.len()).expect("a test's stages");
        assert_eq!(
            simulations.simulations.len(),
            sessions.len(),
            "a session a simulation"
        );
        for set in &self.sets {
            std::fs::create_dir_all(self.directory(set, stage)).expect("a results directory");
        }
        let mut compiled = Compiled {
            stage,
            ..Default::default()
        };
        for (position, (planned, session)) in
            simulations.simulations.iter().zip(&sessions).enumerate()
        {
            let fixture = &simulations.fixtures[planned.fixture as usize];
            let simulation = planned.simulation.as_option().cloned().unwrap_or_default();
            let set = session.set.clone().unwrap_or_else(|| ORDINARY.to_string());
            let name = session
                .name
                .clone()
                .unwrap_or_else(|| format!("s{stage}_{position}"));
            let key = session
                .key
                .clone()
                .unwrap_or_else(|| format!("k{stage}_{position}"));
            let files: Vec<String> = simulation
                .analyses
                .iter()
                .enumerate()
                .map(|(index, analysis)| file(position, index, role(analysis).unwrap_or("none")))
                .collect();
            let directory = self.directory(&set, stage).join(&name);
            std::fs::create_dir_all(&directory).expect("a session's directory");
            let mark = |analysis: usize| {
                session
                    .failed
                    .iter()
                    .find(|failing| !failing.capture && failing.analysis == analysis)
                    .map(Failing::mark)
            };
            for (index, (file, plot)) in files.iter().zip(&session.plots).enumerate() {
                match plot {
                    Some(Ok(plot)) => plot.write_marked(&directory.join(file), mark(index)),
                    Some(Err(bytes)) => {
                        std::fs::write(directory.join(file), bytes).expect("a plot's file")
                    }
                    None => {}
                }
            }
            let (capture, listing) = match &session.capture {
                Some(plot) => {
                    let file = format!("{position}_capture.arrow");
                    let marked = session
                        .failed
                        .iter()
                        .find(|failing| failing.capture)
                        .map(Failing::mark);
                    plot.write_marked(&directory.join(&file), marked);
                    let listing = session.devices.first().map(|found| found.name.clone());
                    (file, listing.unwrap_or_default())
                }
                None => (String::new(), String::new()),
            };
            let noise_totals: Vec<String> = session
                .noise_totals
                .iter()
                .enumerate()
                .map(|(index, plot)| match plot {
                    Some(plot) => {
                        let file = format!("{position}_{index}_noise_totals.arrow");
                        plot.write_marked(&directory.join(&file), mark(index));
                        file
                    }
                    None => String::new(),
                })
                .collect();
            for failing in &session.failed {
                let plots = if failing.capture {
                    vec![capture.clone()]
                } else {
                    let mut plots = vec![files[failing.analysis].clone()];
                    plots.extend(
                        noise_totals
                            .get(failing.analysis)
                            .filter(|totals| !totals.is_empty())
                            .cloned(),
                    );
                    plots
                };
                self.failed.entry(name.clone()).or_default().push(Failed {
                    plots,
                    fate: match &failing.after {
                        None => Fate::Aborted,
                        Some(abort) => Fate::After {
                            abort: vec![abort.clone()],
                        },
                    },
                    words: failing.words.clone(),
                    log: failing.log.clone(),
                });
            }
            let mut result = SessionResult {
                request_digest: name.clone(),
                devices: session.devices.clone(),
                failed: self
                    .failed
                    .get(&name)
                    .map(|failed| failed.iter().map(Failed::record).collect())
                    .unwrap_or_default(),
                ..Default::default()
            };
            let mut member = Member {
                key,
                set,
                stage,
                session: name,
                seeds: vec![session.seed],
                netlisted: MessageField::from(session.netlisted.clone()),
                ..Default::default()
            };
            if let Some(whole) = &session.whole {
                let mut whole = whole.clone();
                whole.name = "read_back".to_string();
                member.whole = MessageField::some(Covered {
                    record: whole.name.clone(),
                    ..Default::default()
                });
                result.records.push(whole);
                let mut seeded = session.seeded.clone().unwrap_or_default();
                seeded.name = format!("read_back_{}", session.seed);
                member.records.push(Covered {
                    record: seeded.name.clone(),
                    seed: session.seed,
                    ..Default::default()
                });
                result.records.push(seeded);
            }
            std::fs::write(directory.join(SESSION), result.encode_to_vec())
                .expect("a session's result");
            let at = u32::try_from(position).expect("a test's simulations");
            compiled.members.push(member);
            compiled.bindings.push(bindings(fixture, &simulation));
            compiled.simulations.push(Located {
                member: at,
                seed: session.seed,
                outputs: MessageField::some(Outputs {
                    analyses: files,
                    noise_totals,
                    capture,
                    devices: listing,
                    ..Default::default()
                }),
                estimates: session.estimates.clone(),
                added: session.added.clone(),
                bindings: at,
                ..Default::default()
            });
        }
        self.compiled.push(compiled);
        self.simulations.push(simulations);
        stage
    }

    /// Each stage's index, in order.
    pub fn compiled(&self) -> &[Compiled] {
        &self.compiled
    }

    /// Each stage's index, in order, to change as a test needs.
    pub fn compiled_mut(&mut self) -> &mut Vec<Compiled> {
        &mut self.compiled
    }

    /// Each set's results directories, each set's in the stages' order.
    pub fn results(&self) -> Vec<(String, PathBuf)> {
        let mut found = Vec::new();
        for set in &self.sets {
            for stage in 0..self.compiled.len() {
                let stage = u32::try_from(stage).expect("a test's stages");
                found.push((set.clone(), self.directory(set, stage)));
            }
        }
        found
    }

    /// The values of `series`, which `analysis` names of its plot, read as
    /// a type's program reads them (ledare/spec/measurements/plots.rs): of
    /// the first of the directories of the plot's set that holds its
    /// session, each value's real part, and of a complex plot its imaginary
    /// part, of none of a real one.
    pub fn values(
        &self,
        analysis: &protocol::AnalysisResult,
        series: &protocol::Series,
    ) -> (Vec<f64>, Vec<f64>) {
        let place = analysis.plot.as_option().expect("a named plot");
        let directory = self
            .results()
            .into_iter()
            .filter(|(set, _)| *set == place.set)
            .map(|(_, directory)| directory.join(&place.session))
            .find(|directory| directory.join(SESSION).exists())
            .expect("a directory of the plot's set that holds its session");
        // SAFETY: the test's own directories, which nothing else writes
        // while it reads them.
        let plot = unsafe { Waveforms::open(&directory.join(&place.file)) }.expect("its plot");
        assert_eq!(plot.points() as u64, place.points, "the plot's points");
        let index = series.vector.expect("a named vector") as usize;
        match plot.vector(index).expect("its values") {
            Values::Real(real) => (real.to_vec(), Vec::new()),
            Values::Complex { real, imaginary } => (real.to_vec(), imaginary.to_vec()),
        }
    }

    /// The values of `series` of a real plot, as [`Pool::values`] reads
    /// them.
    pub fn real(&self, analysis: &protocol::AnalysisResult, series: &protocol::Series) -> Vec<f64> {
        let (real, imaginary) = self.values(analysis, series);
        assert!(imaginary.is_empty(), "a real plot's vector");
        real
    }

    /// Records `failed` in the result of the session `session` of stage
    /// `stage`'s results of the set `set`, beside what it records, as a
    /// solve program records it, for a test that writes a session's plots
    /// itself.
    pub fn record(&mut self, set: &str, stage: u32, session: &str, failed: &[Failed]) {
        let path = self.directory(set, stage).join(session).join(SESSION);
        let mut result = SessionResult::decode_from_slice(
            std::fs::read(&path).expect("a session's result").as_slice(),
        )
        .expect("a session's result");
        result.failed.extend(failed.iter().map(Failed::record));
        std::fs::write(&path, result.encode_to_vec()).expect("a session's result");
        self.failed
            .entry(session.to_string())
            .or_default()
            .extend(failed.iter().cloned());
    }

    /// The pool's stages, as its readers read them, each session's result
    /// recording what failed of it.
    pub fn stages(&self) -> Stages {
        // SAFETY: the test's own directories, which nothing else writes
        // while it reads them.
        unsafe {
            Stages::new(
                self.compiled.clone(),
                self.simulations.clone(),
                self.results(),
            )
        }
        .expect("the pool's stages")
    }

    /// Writes each stage's index and simulations in the pool's directory,
    /// and gives their files, each stage's in order, and each set's
    /// results directories, as a program's command line names them.
    pub fn files(&self) -> (Vec<PathBuf>, Vec<PathBuf>, Vec<(String, PathBuf)>) {
        let mut compiled = Vec::new();
        let mut simulations = Vec::new();
        for (stage, (index, file)) in self.compiled.iter().zip(&self.simulations).enumerate() {
            let at = self.root.join(format!("compiled_{stage}.binpb"));
            std::fs::write(&at, index.encode_to_vec()).expect("an index");
            compiled.push(at);
            let at = self.root.join(format!("simulations_{stage}.binpb"));
            std::fs::write(&at, file.encode_to_vec()).expect("a file of simulations");
            simulations.push(at);
        }
        (compiled, simulations, self.results())
    }
}

/// A stage's file of simulations of `planned`, each its invocation, its
/// fixture and what it simulates, at its position among its invocation's,
/// each fixture once.
pub fn simulations(planned: &[(&str, compile::Fixture, compile::Simulation)]) -> StageSimulations {
    let mut file = StageSimulations::default();
    let mut positions: Vec<(String, u32)> = Vec::new();
    for (invocation, fixture, simulation) in planned {
        let at = match file.fixtures.iter().position(|found| found == fixture) {
            Some(found) => found,
            None => {
                file.fixtures.push(fixture.clone());
                file.fixtures.len() - 1
            }
        };
        let position = match positions.iter_mut().find(|(found, _)| found == invocation) {
            Some((_, next)) => {
                *next += 1;
                *next
            }
            None => {
                positions.push((invocation.to_string(), 0));
                0
            }
        };
        file.simulations.push(StageSimulation {
            invocation: invocation.to_string(),
            position,
            fixture: u32::try_from(at).expect("a test's fixtures"),
            condition: MessageField::some(compile::Condition::default()),
            simulation: MessageField::some(simulation.clone()),
            ..Default::default()
        });
    }
    file
}

/// A simulation of `analyses`, each its kind, with `probes`.
pub fn simulation(analyses: &[compile::analysis::Kind], probes: &[&str]) -> compile::Simulation {
    compile::Simulation {
        analyses: analyses
            .iter()
            .map(|kind| compile::Analysis {
                kind: Some(kind.clone()),
                ..Default::default()
            })
            .collect(),
        probes: probes.iter().map(|probe| probe.to_string()).collect(),
        ..Default::default()
    }
}

/// An operating point's analysis.
pub fn op() -> compile::analysis::Kind {
    compile::analysis::Kind::Op(Box::default())
}

/// A transient's analysis, of no figures.
pub fn tran() -> compile::analysis::Kind {
    compile::analysis::Kind::Tran(Box::default())
}

/// An AC analysis, of no figures.
pub fn ac() -> compile::analysis::Kind {
    compile::analysis::Kind::Ac(Box::default())
}

/// A noise analysis, of no figures.
pub fn noise() -> compile::analysis::Kind {
    compile::analysis::Kind::Noise(Box::default())
}

/// A DC sweep, of no figures.
pub fn dc() -> compile::analysis::Kind {
    compile::analysis::Kind::Dc(Box::default())
}

/// A record of `problems` alone.
pub fn problems(problems: &[&str]) -> Record {
    Record {
        problems: problems.iter().map(|problem| problem.to_string()).collect(),
        ..Default::default()
    }
}
