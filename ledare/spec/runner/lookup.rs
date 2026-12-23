// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a simulation's fixture and plan name of the vectors that ngspice saves
//! for it (`Lookup`), and the walk that finds a probed net inside a circuit's
//! instances or a module of cards (`probed`, re-exported from
//! ledare/sim/compile/probed.rs), inside a module of cards among its ports and
//! its cards' nets, which reads no PDK's vocabulary: the deck compiler checks
//! the cards against it where it writes them, so that a body that it refuses
//! fails the compile, not the runner's planning.
//!
//! A connection that an author probes, a device's terminal or an instance's port,
//! `DUT/M1.g` or `DUT/X1.out`, is read where it is named (`reading_probe`;
//! proposals/done/names_and_terminals.md, "Only what an author writes is read
//! so"). A view that is built of paths alone tells one from a net where the
//! schematic does (`sim_compile_reading::connection_at`): its fixture's view marks it a reading, which a
//! type's program carries among its simulation's readings, and the reading's
//! walk refuses what it doesn't read before any type runs.

use std::collections::{BTreeSet, HashMap, HashSet};

use circuit_references::{ConnectionForm, Reference};
use circuit_rust_proto::ledare::{Module, Package, device, module, port};
use reference_kinds::Kind;
use sim_compile_probed::probed_with;
pub use sim_compile_probed::{Probed, probed};
use sim_compile_reading::{DiodeSide, Records, connection_at, reading_with};

use crate::compile;
use crate::protocol;

/// One resolved probe in a simulation's [`Lookup`]: its original probe path
/// (`"DUT/X1/mid"`) and the ngspice vector name (`"v(xDUT.XX1.mid)"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedProbe {
    pub path: String,
    pub inside: Vec<String>,
    pub net: String,
    pub vector: String,
}

/// What a simulation's fixture and plan name of the vectors that it saves,
/// by which [`crate::stages::decoded`] decodes each analysis's plot through
/// its bindings' labels: the fixture's own nets (excluding ground), its
/// ground, its voltage sources, and the simulation's resolved probes.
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

/// The nodes of `module`, a module of cards: its ports and its cards' nets
/// (ledare/circuit/cards.rs's `nodes`).
fn module_nodes(module: &Module) -> HashSet<String> {
    circuit_cards::body(module)
        .map(|cards| circuit_cards::nodes(module, cards))
        .unwrap_or_default()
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

/// The probe of the net `path`, `DUT/X1/mid`, that an author writes as
/// `net("DUT/X1/mid")`, refused where the schematic names a device's terminal
/// or an instance's port so, whose voltage is read where it is named: a net of
/// such a name has the reading there, which only `term(...)` or `port(...)`
/// asks for
/// (proposals/done/explicit_references.md, "Measuring the same object in different
/// ways").
pub fn net_refusal(fixture: &compile::Fixture, path: &str) -> Option<String> {
    let package = fixture.testbench.as_option()?;
    let kind = connection_at(package, |module| records(fixture, module), path)?;
    Some(format!(
        "`{}` names a device's terminal or an instance's port, whose voltage is read where it is: \
         write `{}`",
        Kind::Net.written(path),
        kind.written(path)
    ))
}

/// Why `path`, a connection of `kind` as an author writes it, isn't what the
/// schematic of `fixture`'s testbench has there, and what to write.
pub fn mistaken(fixture: &compile::Fixture, kind: Kind, path: &str) -> Option<String> {
    let package = fixture.testbench.as_option()?;
    let had = connection_at(package, |module| records(fixture, module), path)?;
    let ConnectionForm { part, .. } = ConnectionForm::split(Reference::split(path).leaf)?;
    kind.mistaken(path, part, had == Kind::PartPort)
}

/// The probe of `path`, a device's terminal or an instance's port inside an
/// instance of `fixture`'s testbench, whose voltage the
/// simulations of a type that probes it read (`Simulation.readings`): its
/// instances and its leaf whole, `["DUT", "X1"]` and `M1.g`, marked a
/// reading; or why the reading's walk refuses it, through each module of
/// cards that it enters by the fixture's annotations, of the side of a
/// diode's cell that `side` gives (`sim_compile_reading::reading_with`).
pub fn reading_probe<S>(
    fixture: &compile::Fixture,
    path: &str,
    side: S,
) -> Result<protocol::Probe, String>
where
    S: Fn(&str) -> Result<Option<DiodeSide>, String>,
{
    let package = fixture
        .testbench
        .as_option()
        .ok_or_else(|| "a fixture without its testbench".to_string())?;
    reading_with(package, |module| records(fixture, module), path, side)?;
    let reference = Reference::split(path);
    Ok(protocol::Probe {
        path: path.to_string(),
        inside: reference
            .path
            .iter()
            .map(|part| (*part).to_string())
            .collect(),
        net: reference.leaf.to_string(),
        reading: true,
        ..Default::default()
    })
}

/// What `fixture` carries of its module of cards `module` that a reading
/// after layout reads, of its annotations (`sim_compile_reading::Records`).
pub fn records<'f>(fixture: &'f compile::Fixture, module: &str) -> Option<Records<'f>> {
    fixture
        .annotated
        .iter()
        .find(|annotated| annotated.module == module)
        .and_then(Records::of)
}

/// Builds a [`protocol::FixtureView`] for `fixture` with every probe in
/// `probes` resolved (deduplicated and sorted by `path`), a device's
/// terminal's or an instance's port's as a reading ([`reading_probe`]), of a
/// diode's either side, as no PDK says which is its diffusion's.
pub fn fixture_view(
    fixture: &compile::Fixture,
    probes: &[String],
) -> Result<protocol::FixtureView, String> {
    fixture_view_sided(fixture, probes, |_| Ok(None))
}

/// [`fixture_view`], of `pdk`'s diode classes, where it is given one: a
/// reading of a diode's terminal is of its diffusion's side alone, as the
/// runner's planning and the compile program refuse its other side
/// (`sim_compile_reading::diode_side`).
pub fn fixture_view_of(
    fixture: &compile::Fixture,
    probes: &[String],
    pdk: Option<&pdk_rust_proto::ledare::Pdk>,
) -> Result<protocol::FixtureView, String> {
    match pdk {
        Some(pdk) => fixture_view_sided(fixture, probes, |cell| {
            sim_compile_reading::diode_side(pdk, cell)
        }),
        None => fixture_view(fixture, probes),
    }
}

/// [`fixture_view`], a reading's diode's side that is read given by `side`.
fn fixture_view_sided<S>(
    fixture: &compile::Fixture,
    probes: &[String],
    side: S,
) -> Result<protocol::FixtureView, String>
where
    S: Fn(&str) -> Result<Option<DiodeSide>, String> + Copy,
{
    let mut view = base_fixture_view(fixture)?;
    if probes.is_empty() {
        return Ok(view);
    }
    let package = fixture
        .testbench
        .as_option()
        .ok_or_else(|| "a fixture without its testbench".to_string())?;
    let mut nodes_cache: HashMap<String, HashSet<String>> = HashMap::new();
    let unique: BTreeSet<&str> = probes.iter().map(String::as_str).collect();
    view.probes.reserve(unique.len());
    for probe in unique {
        // A device's terminal or an instance's port, of a diode's side that
        // `side` gives.
        if connection_at(package, |module| records(fixture, module), probe).is_some() {
            view.probes.push(reading_probe(fixture, probe, side)?);
            continue;
        }
        let found = probed_with(package, probe, |module| {
            Ok(nodes_cache
                .entry(module.name.clone())
                .or_insert_with(|| module_nodes(module))
                .clone())
        });
        let found = match found {
            Ok(found) => found,
            // Of a connection's form inside an instance that names neither, what the
            // reading's walk says, which knows the part.
            Err(_)
                if !Reference::split(probe).path.is_empty()
                    && ConnectionForm::split(Reference::split(probe).leaf).is_some() =>
            {
                view.probes.push(reading_probe(fixture, probe, side)?);
                continue;
            }
            Err(error) => return Err(error),
        };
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
    /// Builds a [`Lookup`] for one simulation on `fixture` with `probes`.
    pub fn for_fixture(fixture: &compile::Fixture, probes: &[String]) -> Result<Lookup, String> {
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
        let mut nodes_cache: HashMap<String, HashSet<String>> = HashMap::new();
        let mut seen = BTreeSet::new();
        let mut resolved = Vec::with_capacity(probes.len());
        for probe in probes {
            if !seen.insert(probe.as_str()) {
                continue;
            }
            let found = probed_with(package, probe, |module| {
                Ok(nodes_cache
                    .entry(module.name.clone())
                    .or_insert_with(|| module_nodes(module))
                    .clone())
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
/// that a module of cards' nodes are read at most once across all calls that
/// share its fixture.
#[derive(Default)]
pub struct LookupCache {
    bases: HashMap<(String, String), BaseLookup>,
    card_nodes: HashMap<(String, String, String), HashSet<String>>,
    probes: HashMap<(String, String, String), ResolvedProbe>,
    readings: HashMap<(String, String, String), protocol::Probe>,
}

impl LookupCache {
    pub fn new() -> LookupCache {
        LookupCache::default()
    }

    /// Resolves `probe` against `fixture` (named `fixture_name` within type
    /// `type_name`), reusing cached node sets of modules of cards and resolved
    /// probes.
    pub fn resolve_probe(
        &mut self,
        type_name: &str,
        fixture_name: &str,
        fixture: &compile::Fixture,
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
        let found = probed_with(package, probe, |module| {
            let nodes_key = (
                type_name.to_string(),
                fixture_name.to_string(),
                module.name.clone(),
            );
            Ok(self
                .card_nodes
                .entry(nodes_key)
                .or_insert_with(|| module_nodes(module))
                .clone())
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

    /// Resolves `path`, a device's terminal or an instance's port, against
    /// `fixture` (named `fixture_name` within type `type_name`) as
    /// [`reading_probe`] does, of the side of a diode's cell that `side`
    /// gives, reusing the readings that it resolved.
    pub fn resolve_reading<S>(
        &mut self,
        type_name: &str,
        fixture_name: &str,
        fixture: &compile::Fixture,
        path: &str,
        side: S,
    ) -> Result<protocol::Probe, String>
    where
        S: Fn(&str) -> Result<Option<DiodeSide>, String>,
    {
        let key = (
            type_name.to_string(),
            fixture_name.to_string(),
            path.to_string(),
        );
        if let Some(found) = self.readings.get(&key) {
            return Ok(found.clone());
        }
        let found = reading_probe(fixture, path, side)?;
        self.readings.insert(key, found.clone());
        Ok(found)
    }

    /// Builds a [`Lookup`] for `fixture` (named `fixture_name` within type
    /// `type_name`) with `probes`, reusing cached base lookups, node sets of
    /// modules of cards and resolved probes.
    pub fn lookup(
        &mut self,
        type_name: &str,
        fixture_name: &str,
        fixture: &compile::Fixture,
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
            resolved.push(self.resolve_probe(type_name, fixture_name, fixture, probe)?);
        }
        Ok(Lookup {
            nets: base.nets,
            ground: base.ground,
            sources: base.sources,
            probes: resolved,
        })
    }
}
