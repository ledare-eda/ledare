// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a simulation's fixture and plan name of the vectors that ngspice saves
//! for it (`Lookup`), and the walk that finds a probed net inside a circuit's
//! instances or extracted SPICE text (`probed`, re-exported from
//! ledare/sim/compile/probed.rs): of a module whose block carries its
//! extraction, inside its nodes of the extraction's typed result
//! (`Annotated.extraction`, `extraction_nodes`), which the deck compiler
//! writes its cards of.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use circuit_rust_proto::ledare::{Package, device, module, port};
use external_spice::Vocabulary;
use pdk_rust_proto::ledare::Pdk;
pub use sim_compile_probed::{Probed, probed};
use sim_compile_probed::{extraction_nodes, probed_with, spice_nodes};
use simulation_rust_proto::ledare::Simulation;

use crate::compile;
use crate::protocol::{self, response::Outcome};

/// One resolved probe in a simulation's [`Lookup`]: its original probe path
/// (`"DUT.X1.mid"`) and the ngspice vector name (`"v(xDUT.XX1.mid)"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedProbe {
    pub path: String,
    pub inside: Vec<String>,
    pub net: String,
    pub vector: String,
}

/// What a simulation's fixture and plan name of the vectors that ngspice saves
/// for it, by which [`crate::results::simulation_result`] decodes each
/// analysis's raw plot: the fixture's own nets (excluding ground), its ground,
/// its voltage sources, and the simulation's resolved probes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lookup {
    pub nets: Vec<String>,
    pub ground: String,
    pub sources: Vec<String>,
    pub probes: Vec<ResolvedProbe>,
}

/// The testbench-level parts of a [`Lookup`] (independent of a simulation's
/// probes), cached per fixture.
#[derive(Clone, Debug, PartialEq, Eq)]
struct BaseLookup {
    nets: Vec<String>,
    ground: String,
    sources: Vec<String>,
}

/// The nodes of `module`, an external SPICE module of `fixture`'s testbench
/// `package`, whose text is `spice`: of its block's extraction's cards, where
/// the fixture carries it (`Annotated.extraction`), refused where its pins
/// aren't the module's ports or its cards aren't those that the grammar
/// parses of the text with `vocabulary` (`extraction_nodes`), else its
/// text's.
fn module_nodes(
    fixture: &compile::Fixture,
    package: &Package,
    module: &str,
    spice: &str,
    vocabulary: &Vocabulary,
) -> Result<HashSet<String>, String> {
    let extraction = (fixture.annotated.iter())
        .find(|found| found.module == module)
        .and_then(|found| found.extraction.as_option());
    match extraction {
        Some(extraction) => {
            let own = (package.modules.iter())
                .find(|found| found.name == module)
                .ok_or_else(|| format!("the testbench has no module {module:?}"))?;
            extraction_nodes(own, extraction, spice, vocabulary)
        }
        None => spice_nodes(module, spice, vocabulary),
    }
}

/// Extracts `package`'s top module's single GROUND port name and netlist body.
fn top_netlist(
    package: &Package,
) -> Result<(String, &circuit_rust_proto::ledare::Netlist), String> {
    if package.top.is_empty() {
        return Err("a fixture without its testbench".to_string());
    }
    let top = package
        .modules
        .iter()
        .find(|module| module.name == package.top)
        .ok_or_else(|| format!("the testbench has no top module {:?}", package.top))?;
    let grounds: Vec<&str> = top
        .ports
        .iter()
        .filter(|p| p.role.as_known() == Some(port::Role::GROUND))
        .map(|p| p.name.as_str())
        .collect();
    if grounds.len() != 1 {
        return Err(format!("testbench {} must have one GROUND port", top.name));
    }
    let ground = grounds[0].to_string();
    let Some(module::Body::Netlist(netlist)) = &top.body else {
        return Err(format!("testbench {} has no netlist", top.name));
    };
    Ok((ground, netlist))
}

/// Extracts the fixture's testbench view without probes: all top-module nets,
/// its single GROUND port name, and its voltage sources with their terminals
/// and values.
pub fn base_fixture_view(fixture: &compile::Fixture) -> Result<protocol::FixtureView, String> {
    let package = fixture
        .testbench
        .as_option()
        .ok_or_else(|| "a fixture without its testbench".to_string())?;
    let (ground, netlist) = top_netlist(package)?;
    let mut sources = Vec::new();
    for device in &netlist.devices {
        match &device.kind {
            Some(device::Kind::VoltageSource(source)) => {
                sources.push(protocol::Source {
                    name: device.name.clone(),
                    p: source.p.clone(),
                    n: source.n.clone(),
                    value: source.value.clone(),
                    ..Default::default()
                });
            }
            Some(
                device::Kind::Mosfet(_)
                | device::Kind::PdkResistor(_)
                | device::Kind::PdkCapacitor(_)
                | device::Kind::PdkDiode(_)
                | device::Kind::IdealResistor(_)
                | device::Kind::IdealCapacitor(_)
                | device::Kind::IdealInductor(_)
                | device::Kind::CurrentSource(_)
                | device::Kind::Vcvs(_)
                | device::Kind::Vccs(_)
                | device::Kind::Switch(_),
            )
            | None => {}
        }
    }
    Ok(protocol::FixtureView {
        nets: netlist.nets.clone(),
        ground,
        sources,
        probes: Vec::new(),
        ..Default::default()
    })
}

/// Inserts `probe` into `view.probes`, maintaining unique paths sorted by
/// `path`.
pub fn insert_view_probe(view: &mut protocol::FixtureView, probe: protocol::Probe) {
    match view
        .probes
        .binary_search_by(|existing| existing.path.cmp(&probe.path))
    {
        Ok(_) => {}
        Err(position) => view.probes.insert(position, probe),
    }
}

/// Builds a [`protocol::FixtureView`] for `fixture` on `pdk` with every probe
/// in `probes` resolved (deduplicated and sorted by `path`).
pub fn fixture_view(
    fixture: &compile::Fixture,
    pdk: Option<(&Pdk, &Simulation)>,
    probes: &[String],
) -> Result<protocol::FixtureView, String> {
    let mut view = base_fixture_view(fixture)?;
    if probes.is_empty() {
        return Ok(view);
    }
    let package = fixture
        .testbench
        .as_option()
        .ok_or_else(|| "a fixture without its testbench".to_string())?;
    let vocabulary = external_spice::vocabulary(pdk)?;
    let mut nodes_cache: HashMap<String, HashSet<String>> = HashMap::new();
    let unique: BTreeSet<&str> = probes.iter().map(String::as_str).collect();
    view.probes.reserve(unique.len());
    for probe in unique {
        let found = probed_with(package, probe, |module, spice| {
            if let Some(cached) = nodes_cache.get(module) {
                return Ok(cached.clone());
            }
            let parsed = module_nodes(fixture, package, module, spice, &vocabulary)?;
            nodes_cache.insert(module.to_string(), parsed.clone());
            Ok(parsed)
        })?;
        view.probes.push(protocol::Probe {
            path: probe.to_string(),
            inside: found.inside,
            net: found.net,
            ..Default::default()
        });
    }
    Ok(view)
}

/// Extracts the fixture's testbench nets (excluding ground), ground port name,
/// and voltage source names from `package`.
fn base_lookup(package: &Package) -> Result<BaseLookup, String> {
    let (ground, netlist) = top_netlist(package)?;
    let nets: Vec<String> = netlist
        .nets
        .iter()
        .filter(|net| **net != ground)
        .cloned()
        .collect();
    let mut sources = Vec::new();
    for device in &netlist.devices {
        match &device.kind {
            Some(device::Kind::VoltageSource(_)) => sources.push(device.name.clone()),
            Some(
                device::Kind::Mosfet(_)
                | device::Kind::PdkResistor(_)
                | device::Kind::PdkCapacitor(_)
                | device::Kind::PdkDiode(_)
                | device::Kind::IdealResistor(_)
                | device::Kind::IdealCapacitor(_)
                | device::Kind::IdealInductor(_)
                | device::Kind::CurrentSource(_)
                | device::Kind::Vcvs(_)
                | device::Kind::Vccs(_)
                | device::Kind::Switch(_),
            )
            | None => {}
        }
    }
    Ok(BaseLookup {
        nets,
        ground,
        sources,
    })
}

impl Lookup {
    /// Builds a [`Lookup`] for one simulation on `fixture` and `pdk` with
    /// `probes`.
    pub fn for_fixture(
        fixture: &compile::Fixture,
        pdk: Option<(&Pdk, &Simulation)>,
        probes: &[String],
    ) -> Result<Lookup, String> {
        let package = fixture
            .testbench
            .as_option()
            .ok_or_else(|| "a fixture without its testbench".to_string())?;
        let base = base_lookup(package)?;
        if probes.is_empty() {
            return Ok(Lookup {
                nets: base.nets,
                ground: base.ground,
                sources: base.sources,
                probes: Vec::new(),
            });
        }
        let vocabulary = external_spice::vocabulary(pdk)?;
        let mut nodes_cache: HashMap<String, HashSet<String>> = HashMap::new();
        let mut seen = BTreeSet::new();
        let mut resolved = Vec::with_capacity(probes.len());
        for probe in probes {
            if !seen.insert(probe.as_str()) {
                continue;
            }
            let found = probed_with(package, probe, |module, spice| {
                if let Some(cached) = nodes_cache.get(module) {
                    return Ok(cached.clone());
                }
                let parsed = module_nodes(fixture, package, module, spice, &vocabulary)?;
                nodes_cache.insert(module.to_string(), parsed.clone());
                Ok(parsed)
            })?;
            resolved.push(ResolvedProbe {
                path: probe.clone(),
                inside: found.inside,
                net: found.net,
                vector: found.vector,
            });
        }
        Ok(Lookup {
            nets: base.nets,
            ground: base.ground,
            sources: base.sources,
            probes: resolved,
        })
    }
}

/// Memoized lookup builder for a pool round (`advances` or `extractions`), so
/// that an extracted fixture's SPICE text is parsed at most once across all
/// calls that share that fixture.
#[derive(Default)]
pub struct LookupCache {
    vocabularies: HashMap<String, Vocabulary>,
    bases: HashMap<(String, String), BaseLookup>,
    spice_nodes: HashMap<(String, String, String), HashSet<String>>,
    probes: HashMap<(String, String, String), ResolvedProbe>,
}

impl LookupCache {
    pub fn new() -> LookupCache {
        LookupCache::default()
    }

    /// Resolves `probe` against `fixture` (named `fixture_name` within type
    /// `type_name`), on `pdk`, reusing cached vocabularies, external-SPICE node
    /// sets and resolved probes.
    pub fn resolve_probe(
        &mut self,
        type_name: &str,
        fixture_name: &str,
        fixture: &compile::Fixture,
        pdk: Option<(&Pdk, &Simulation)>,
        probe: &str,
    ) -> Result<ResolvedProbe, String> {
        let probe_key = (
            type_name.to_string(),
            fixture_name.to_string(),
            probe.to_string(),
        );
        if let Some(found) = self.probes.get(&probe_key) {
            return Ok(found.clone());
        }
        let package = fixture
            .testbench
            .as_option()
            .ok_or_else(|| "a fixture without its testbench".to_string())?;
        let vocabulary = match self.vocabularies.get(type_name) {
            Some(found) => found.clone(),
            None => {
                let built = external_spice::vocabulary(pdk)?;
                self.vocabularies
                    .insert(type_name.to_string(), built.clone());
                built
            }
        };
        let found = probed_with(package, probe, |module, spice| {
            let nodes_key = (
                type_name.to_string(),
                fixture_name.to_string(),
                module.to_string(),
            );
            if let Some(cached) = self.spice_nodes.get(&nodes_key) {
                return Ok(cached.clone());
            }
            let parsed = module_nodes(fixture, package, module, spice, &vocabulary)?;
            self.spice_nodes.insert(nodes_key, parsed.clone());
            Ok(parsed)
        })?;
        let entry = ResolvedProbe {
            path: probe.to_string(),
            inside: found.inside,
            net: found.net,
            vector: found.vector,
        };
        self.probes.insert(probe_key, entry.clone());
        Ok(entry)
    }

    /// Builds a [`Lookup`] for `fixture` (named `fixture_name` within type
    /// `type_name`), on `pdk`, with `probes`, reusing cached base lookups,
    /// external-SPICE node sets and resolved probes.
    pub fn lookup(
        &mut self,
        type_name: &str,
        fixture_name: &str,
        fixture: &compile::Fixture,
        pdk: Option<(&Pdk, &Simulation)>,
        probes: &[String],
    ) -> Result<Lookup, String> {
        let package = fixture
            .testbench
            .as_option()
            .ok_or_else(|| "a fixture without its testbench".to_string())?;
        let base_key = (type_name.to_string(), fixture_name.to_string());
        let base = match self.bases.get(&base_key) {
            Some(found) => found.clone(),
            None => {
                let built = base_lookup(package)?;
                self.bases.insert(base_key, built.clone());
                built
            }
        };
        if probes.is_empty() {
            return Ok(Lookup {
                nets: base.nets,
                ground: base.ground,
                sources: base.sources,
                probes: Vec::new(),
            });
        }
        let mut seen = BTreeSet::new();
        let mut resolved = Vec::with_capacity(probes.len());
        for probe in probes {
            if !seen.insert(probe.as_str()) {
                continue;
            }
            resolved.push(self.resolve_probe(type_name, fixture_name, fixture, pdk, probe)?);
        }
        Ok(Lookup {
            nets: base.nets,
            ground: base.ground,
            sources: base.sources,
            probes: resolved,
        })
    }
}

/// The probes planned for each call at each simulated stage (1-based, matching
/// `PreparedInvocation.stages`), collected from the types' plan responses
/// (`round_<stage-1>/<type>_plans.binpb`, or compiled `PlannedSimulation`s).
#[derive(Clone, Debug, Default)]
pub struct StagePlans {
    probes: BTreeMap<(String, u32), Vec<Vec<String>>>,
}

impl StagePlans {
    pub fn new() -> StagePlans {
        StagePlans::default()
    }

    /// Records the planned simulations' probes from `responses` for 1-based
    /// `stage`. `Done` and `Error` responses plan no simulations and are
    /// skipped.
    pub fn add(&mut self, stage: u32, responses: &protocol::Responses) -> Result<(), String> {
        if stage == 0 {
            return Err("a plan's stage is 1-based, not 0".to_string());
        }
        for response in &responses.responses {
            let Some(Outcome::Planned(planned)) = &response.outcome else {
                continue;
            };
            let sim_probes: Vec<Vec<String>> = if !planned.plans.is_empty() {
                planned.plans.iter().map(|sim| sim.probes.clone()).collect()
            } else {
                planned
                    .simulations
                    .iter()
                    .map(|sim| sim.probes.clone())
                    .collect()
            };
            if self
                .probes
                .insert((response.id.clone(), stage), sim_probes)
                .is_some()
            {
                return Err(format!("{} stage {stage} is planned twice", response.id));
            }
        }
        Ok(())
    }

    /// The per-simulation probes for call `id` at 1-based `stage`, checked
    /// against `sessions` (the number of sessions recorded on its invocation).
    pub fn probes_for(
        &self,
        id: &str,
        stage: u32,
        sessions: usize,
    ) -> Result<&[Vec<String>], String> {
        let Some(found) = self.probes.get(&(id.to_string(), stage)) else {
            return Err(format!("{id} stage {stage} has no plan"));
        };
        if found.len() != sessions {
            return Err(format!(
                "{id} stage {stage} planned {} simulations, but its invocation has {sessions}",
                found.len()
            ));
        }
        Ok(found)
    }
}
