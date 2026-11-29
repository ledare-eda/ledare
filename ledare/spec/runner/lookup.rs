// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a simulation's fixture and plan name of the vectors that ngspice saves
//! for it (`Lookup`), and the walk that finds a probed net inside a circuit's
//! instances or extracted SPICE text (`probed`, held to
//! `ledare.sim.simulator.probed`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use circuit_rust_proto::ledare::{Module, Package, device, module, port};
use external_spice::Vocabulary;
use pdk_rust_proto::ledare::Pdk;

use crate::protocol::{self, response::Outcome};

/// The net that a probe's path names inside an instance of a testbench
/// (`probed`): the instances that hold it, outermost first, its name inside
/// the innermost, and the vector name that ngspice saves for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Probed {
    pub inside: Vec<String>,
    pub net: String,
    pub vector: String,
}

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

/// Parses `module`'s external SPICE text under `vocabulary` and returns its
/// subcircuit pins and every card's nodes (`_spice_nodes` in
/// `ledare/sim/simulator.py`).
fn spice_nodes(
    module: &str,
    spice: &str,
    vocabulary: &Vocabulary,
) -> Result<HashSet<String>, String> {
    let parsed = external_spice::parse(module, spice, vocabulary, false)
        .map_err(|error| error.to_string())?;
    let mut nodes: HashSet<String> = parsed.pins.into_iter().collect();
    for item in &parsed.body {
        if let external_spice::Item::Card(card) = item {
            for node in card.nodes() {
                nodes.insert(node.to_string());
            }
        }
    }
    Ok(nodes)
}

/// Walks `package` to resolve `probe`, calling `nodes_of(module_name, spice)`
/// to obtain the node set of any external SPICE module encountered.
///
/// Matches `ledare.sim.simulator.probed` step for step: a module's net of the
/// name comes before an instance of the name, a port inside an instance is
/// refused, and in an external SPICE module (such as an extracted layout) a
/// nested path tries `rest[k..]` prefixed by `X<p>` for `p` in `rest[..k]` in
/// order `k = 0..rest.len()`.
fn probed_with<F>(package: &Package, probe: &str, mut nodes_of: F) -> Result<Probed, String>
where
    F: FnMut(&str, &str) -> Result<HashSet<String>, String>,
{
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|module| (module.name.as_str(), module))
        .collect();
    let mut module = *modules
        .get(package.top.as_str())
        .ok_or_else(|| format!("the testbench has no top module {:?}", package.top))?;
    let parts: Vec<&str> = probe.split('.').collect();
    let mut path: Vec<String> = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let rest = &parts[index..];
        let joined = rest.join(".");
        if !path.is_empty() && module.ports.iter().any(|p| p.name == joined) {
            // ngspice names a port's node as the module's parent does.
            return Err(format!(
                "probe {}: {} is a port of {}; probe the net that it is connected to",
                python_format::repr(probe),
                python_format::repr(&joined),
                module.name
            ));
        }
        match &module.body {
            Some(module::Body::ExternalSpice(external)) => {
                let nodes = nodes_of(&module.name, &external.spice)?;
                for k in 0..rest.len() {
                    let net = rest[k..].join(".");
                    let mut node_parts: Vec<String> =
                        rest[..k].iter().map(|p| format!("X{p}")).collect();
                    node_parts.push(net.clone());
                    let node = node_parts.join(".");
                    if nodes.contains(&node) {
                        let mut vector_parts = path;
                        vector_parts.push(node);
                        return Ok(Probed {
                            inside: parts[..index + k]
                                .iter()
                                .map(|s| (*s).to_string())
                                .collect(),
                            net,
                            vector: format!("v({})", vector_parts.join(".")),
                        });
                    }
                }
                return Err(format!(
                    "probe {}: {} has no net {}",
                    python_format::repr(probe),
                    module.name,
                    python_format::repr(&joined)
                ));
            }
            Some(module::Body::Netlist(netlist)) => {
                if netlist.nets.iter().any(|net| net == &joined) {
                    if path.is_empty() {
                        return Err(format!(
                            "probe {} is not inside an instance; the testbench's own nets are always saved",
                            python_format::repr(probe)
                        ));
                    }
                    let mut vector_parts = path;
                    vector_parts.push(joined.clone());
                    return Ok(Probed {
                        inside: parts[..index].iter().map(|s| (*s).to_string()).collect(),
                        net: joined,
                        vector: format!("v({})", vector_parts.join(".")),
                    });
                }
                let Some(instance) = netlist.instances.iter().find(|i| i.name == *part) else {
                    return Err(format!(
                        "probe {}: {} has no instance {} or net {}",
                        python_format::repr(probe),
                        module.name,
                        python_format::repr(part),
                        python_format::repr(&joined)
                    ));
                };
                path.push(format!("x{part}"));
                module = *modules.get(instance.module.as_str()).ok_or_else(|| {
                    format!(
                        "probe {}: the testbench has no module {:?}",
                        python_format::repr(probe),
                        instance.module
                    )
                })?;
            }
            None => {
                return Err(format!(
                    "probe {}: {} has no instance {} or net {}",
                    python_format::repr(probe),
                    module.name,
                    python_format::repr(part),
                    python_format::repr(&joined)
                ));
            }
        }
    }
    Err(format!(
        "probe {} is an instance, not a net",
        python_format::repr(probe)
    ))
}

/// The net inside an instance of `package` that `probe` names by its path of
/// instances, on `pdk` (for parsing external SPICE modules). Held to
/// `ledare.sim.simulator.probed`.
pub fn probed(package: &Package, probe: &str, pdk: Option<&Pdk>) -> Result<Probed, String> {
    let vocabulary = external_spice::vocabulary(pdk)?;
    probed_with(package, probe, |module, spice| {
        spice_nodes(module, spice, &vocabulary)
    })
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
pub fn base_fixture_view(fixture: &protocol::Fixture) -> Result<protocol::FixtureView, String> {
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
                | device::Kind::Vccs(_),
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
    fixture: &protocol::Fixture,
    pdk: Option<&Pdk>,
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
            let parsed = spice_nodes(module, spice, &vocabulary)?;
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
                | device::Kind::Vccs(_),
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
        fixture: &protocol::Fixture,
        pdk: Option<&Pdk>,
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
                let parsed = spice_nodes(module, spice, &vocabulary)?;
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
        fixture: &protocol::Fixture,
        pdk: Option<&Pdk>,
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
            let parsed = spice_nodes(module, spice, &vocabulary)?;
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
        fixture: &protocol::Fixture,
        pdk: Option<&Pdk>,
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
