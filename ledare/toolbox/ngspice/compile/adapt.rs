// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Input adaptation for the deck compiler (port of
//! `ledare/spec/measurements/framework/protocol.py`'s `condition_of`,
//! `fixture_of`, `driven`, and `simulation_of`, and `ledare/spec/conditions.py`'s
//! `Condition._simulator` mapping, proposals/done/measurement_api.md Step 4f-1a).
//!
//! Operates directly on `compile.proto`, `circuit.proto`, `pdk.proto`, and
//! `quantity.proto` with no dependency on `//ledare/spec`.

use std::collections::{HashMap, HashSet};

use crate::process::Process;
use buffa::{EnumValue, MessageField};
use circuit::canonical;
use circuit::devices::Kind as DeviceKind;
use circuit_rust_proto::ledare::{
    Connection, CurrentSource, Device, Module, Netlist, Package, Port, SourceValue, VoltageSource,
    device, module, port,
};
use compile_rust_proto::ledare::sim as compile;
use ledare_literals::quoted;
use quantity_rust_proto::ledare::Quantity;

use crate::ablation::WiringAblation;
use crate::gradient::{Gradient, Place};
use crate::mask::{self, MismatchMask};
use crate::mismatch::{Estimated, Unit};
use crate::spice_writer;

/// The typical passive corner at which a condition naming none
/// simulates.
pub use simulator_facts::TYPICAL_PASSIVE_CORNER;

/// Minimum frequency accepted for a Noise analysis.
pub const NOISE_MIN_HZ: f64 = 1e-100;
/// Maximum frequency accepted for a Noise analysis.
pub const NOISE_MAX_HZ: f64 = 1e100;
/// Minimum relative span `(stop - start) / start` for a Noise
/// analysis.
pub const NOISE_MIN_RELATIVE_SPAN: f64 = 1e-12;
/// Maximum 32-bit signed integer accepted by ngspice.
pub const MAX_NGSPICE_INT: u32 = (1u32 << 31) - 1;

/// One point in the space of conditions (`ledare/spec/conditions.py`'s
/// `Condition`), decoded from `ledare.sim.Condition`.
#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    pub corner: String,
    pub passive_corner: String,
    pub temperature_c: f64,
    pub supply_scale: f64,
    pub supply_class: String,
    pub sample: u32,
    pub mismatch: bool,
    pub process: bool,
    pub values: Vec<(String, f64, String)>,
    pub gradient: Option<Gradient>,
    pub estimated: Vec<Estimated>,
    /// The seeds of the session that simulates a Monte Carlo sample, as
    /// whoever plans resolves them (`Condition.session_seeds`); empty for
    /// the session of the PDK's size that holds the sample.
    pub session_seeds: Vec<u32>,
    /// Which devices of a Monte Carlo sample draw mismatch
    /// (`Condition.mismatch_mask`); none where every device of a cell that
    /// varies draws.
    pub mismatch_mask: Option<MismatchMask>,
    /// What the simulation leaves out of an extracted block's wiring
    /// (`Condition.wiring_ablation`), which its caller takes out of the
    /// fixture ([`crate::ablation::ablated`]).
    pub wiring_ablation: Option<WiringAblation>,
}

/// Simulator parameters derived from a [`Condition`] and PDK descriptor:
/// its corners, temperature, models' parameters and Monte Carlo
/// session.
#[derive(Clone, Debug, PartialEq)]
pub struct SimulatorConfig {
    pub corner: String,
    pub passive_corner: String,
    pub temperature_c: f64,
    pub params: Vec<(String, String)>,
    pub seed: u32,
    pub session_seeds: Vec<u32>,
    pub gradient: Option<Gradient>,
    pub mismatch: bool,
    pub estimated: Vec<Estimated>,
    pub mismatch_models: bool,
    /// Which devices a Monte Carlo sample's netlist deals mismatch to
    /// (`Condition.mismatch_mask`); none where it deals every device of a
    /// cell that varies.
    pub mismatch_mask: Option<MismatchMask>,
}

impl SimulatorConfig {
    /// The ordered seeds simulated in this session.
    pub fn seeds(&self) -> Result<Vec<u32>, String> {
        if self.seed == 0 {
            return Ok(vec![0]);
        }
        if !self.session_seeds.is_empty() {
            if !self.session_seeds.contains(&self.seed) {
                return Err(format!("seed {} is not in its session", self.seed));
            }
            return Ok(self.session_seeds.clone());
        }
        Ok(vec![self.seed])
    }
}

impl Condition {
    /// Converts a `ledare.sim.Condition` proto message into a [`Condition`]
    /// (`framework/protocol.py`'s `condition_of`).
    ///
    /// Performs explicit quantity conversions (`temperature` in `"degC"`,
    /// `supply_scale` in `"1"`, `gradient.threshold` in `"V/m"`,
    /// `gradient.current_factor` in `"1/m"`), validates gradient polarity and
    /// size presence, preserves `swept`, and preserves `Estimate.scale`
    /// presence (`None` declined vs `Some(0.0)` active zero scale). Refuses
    /// a mismatch mask of a condition that is no Monte Carlo sample of
    /// mismatch, and one whose paths are of no form or out of order
    /// ([`MismatchMask::from_proto`]), and a wiring ablation whose own lists
    /// are malformed ([`WiringAblation::from_proto`]).
    pub fn from_proto(message: &compile::Condition) -> Result<Self, String> {
        let mismatch_mask = match message.mismatch_mask.as_option() {
            Some(_) if !message.mismatch || message.sample == 0 => {
                return Err(mask::NO_SAMPLE.to_string());
            }
            Some(found) => Some(MismatchMask::from_proto(found)?),
            None => None,
        };
        let wiring_ablation = (message.wiring_ablation.as_option())
            .map(WiringAblation::from_proto)
            .transpose()?;
        let gradient = match message.gradient.as_option() {
            Some(found) => Some(Gradient::from_proto(found)?),
            None => None,
        };
        let temperature_c =
            quantity::value_in(&message.temperature, "degC").map_err(|e| e.to_string())?;
        let supply_scale =
            quantity::value_in(&message.supply_scale, "1").map_err(|e| e.to_string())?;
        let values = message
            .swept
            .iter()
            .map(|swept| {
                (
                    swept.name.clone(),
                    swept.quantity.value.unwrap_or(0.0),
                    swept.quantity.unit.clone().unwrap_or_default(),
                )
            })
            .collect();
        // A sample's estimates are the batch's to deal (`StageSimulations.
        // estimates`), which it sets on the condition it lowers.
        let estimated = Vec::new();
        Ok(Self {
            corner: message.corner.clone(),
            passive_corner: message.passive_corner.clone(),
            temperature_c,
            supply_scale,
            supply_class: message.supply_class.clone(),
            sample: message.sample,
            mismatch: message.mismatch,
            process: message.process,
            values,
            gradient,
            estimated,
            session_seeds: message.session_seeds.clone(),
            mismatch_mask,
            wiring_ablation,
        })
    }

    /// The Monte Carlo session size for `pdk` (`conditions.py`'s `_session_size`).
    fn session_size(pdk: &Process) -> Result<u32, String> {
        let raw = pdk.simulation.monte_carlo_session;
        if raw < 0 {
            return Err(format!(
                "monte_carlo_session must be non-negative, got {raw}"
            ));
        }
        Ok(if raw == 0 { 1 } else { raw as u32 })
    }

    /// For a Monte Carlo sample: `(session_index, position_in_session)`; `(0, 0)`
    /// when `sample == 0` (`conditions.py`'s `Condition.monte_carlo_session`).
    pub fn monte_carlo_session(&self, pdk: &Process) -> Result<(u32, u32), String> {
        if self.sample == 0 {
            return Ok((0, 0));
        }
        let size = Self::session_size(pdk)?;
        let zero_based = self.sample - 1;
        Ok((zero_based / size, zero_based % size))
    }

    /// Maps this condition on `pdk` to its [`SimulatorConfig`], as
    /// conditions.py's `Condition._simulator` did: a Monte Carlo sample's
    /// session is its `session_seeds` where the condition gives them, as
    /// the symmetry calibration's planner gives its own (symmetry_plan.rs's
    /// `session_seeds`), and otherwise the PDK's chunk that holds the sample.
    /// It refuses a mismatch mask of a condition that is no Monte Carlo
    /// sample of mismatch, as [`Condition::from_proto`] does.
    pub fn simulator_config(&self, pdk: &Process) -> Result<SimulatorConfig, String> {
        // A condition that its caller made, not read, is held to the mask's
        // precondition here.
        if self.mismatch_mask.is_some() && (!self.mismatch || self.sample == 0) {
            return Err(mask::NO_SAMPLE.to_string());
        }
        let simulation = &pdk.simulation;
        let mut params = Vec::new();
        if self.mismatch {
            params.extend(
                simulation
                    .mismatch_params
                    .iter()
                    .map(|p| (p.name.clone(), p.value.clone())),
            );
        }
        if self.process {
            params.extend(
                simulation
                    .process_params
                    .iter()
                    .map(|p| (p.name.clone(), p.value.clone())),
            );
        }
        if self.sample == 0 {
            if !self.session_seeds.is_empty() {
                return Err(
                    "a condition's session seeds are a Monte Carlo sample's, and it has no sample"
                        .to_string(),
                );
            }
            return Ok(SimulatorConfig {
                corner: self.corner.clone(),
                passive_corner: self.passive_corner.clone(),
                temperature_c: self.temperature_c,
                params,
                seed: 0,
                session_seeds: Vec::new(),
                gradient: self.gradient,
                mismatch: false,
                estimated: Vec::new(),
                mismatch_models: false,
                mismatch_mask: None,
            });
        }
        let session_seeds = if self.session_seeds.is_empty() {
            self.pdk_session_seeds(pdk)?
        } else {
            self.given_session_seeds()?
        };
        Ok(SimulatorConfig {
            corner: self.corner.clone(),
            passive_corner: self.passive_corner.clone(),
            temperature_c: self.temperature_c,
            params,
            seed: self.sample,
            session_seeds,
            gradient: self.gradient,
            mismatch: self.mismatch,
            estimated: self.estimated.clone(),
            mismatch_models: self.mismatch && self.sample > 0,
            mismatch_mask: self.mismatch_mask.clone(),
        })
    }

    /// The seeds that the condition gives its sample's session, which hold
    /// the sample, each once and none 0, as no seed's lines or outputs may
    /// be another's.
    fn given_session_seeds(&self) -> Result<Vec<u32>, String> {
        let mut seen = HashSet::new();
        for &seed in &self.session_seeds {
            if seed == 0 {
                return Err("a session's seed 0 is no Monte Carlo sample's".to_string());
            }
            if !seen.insert(seed) {
                return Err(format!("seed {seed} is in its session twice"));
            }
        }
        if !seen.contains(&self.sample) {
            return Err(format!("seed {} is not in its session", self.sample));
        }
        Ok(self.session_seeds.clone())
    }

    /// The seeds of the session of the PDK's size that holds the sample
    /// (as conditions.py's `Condition._simulator` gave them).
    fn pdk_session_seeds(&self, pdk: &Process) -> Result<Vec<u32>, String> {
        let size = u64::from(Self::session_size(pdk)?);
        let (session, _) = self.monte_carlo_session(pdk)?;
        let session = u64::from(session);
        let start = session
            .checked_mul(size)
            .and_then(|v| v.checked_add(1))
            .ok_or_else(|| {
                format!(
                    "monte carlo session seed overflow for sample {}",
                    self.sample
                )
            })?;
        let end = (session + 1).checked_mul(size).ok_or_else(|| {
            format!(
                "monte carlo session seed overflow for sample {}",
                self.sample
            )
        })?;
        if end > u64::from(u32::MAX) {
            return Err(format!(
                "monte carlo session seed {end} exceeds u32 range for sample {}",
                self.sample
            ));
        }
        Ok((start..=end).map(|seed| seed as u32).collect())
    }
}

/// Converts a `ledare.sim.Condition` proto message into a [`Condition`]
/// (`framework/protocol.py`'s `condition_of`).
pub fn condition_of(message: &compile::Condition) -> Result<Condition, String> {
    Condition::from_proto(message)
}

/// A validated fixture adapted from `ledare.sim.Fixture`: the testbench
/// package, the four independently pruned annotation maps
/// (`places`, `units`, `stress_scales`, `schematics`), without constructing
/// Python `Block` trees.
#[derive(Clone, Debug, PartialEq)]
pub struct ExtractedFixture {
    pub testbench: Package,
    /// Finger places by module, in DFS first-seen order.
    pub places: Vec<(String, Vec<Place>)>,
    /// Extracted mismatch units by module.
    pub units: HashMap<String, Vec<Unit>>,
    /// Stress scales by module.
    pub stress_scales: HashMap<String, f64>,
    /// Source schematics by module, whose nets the capture saves by their names.
    pub schematics: HashMap<String, Package>,
    /// Child schematics uncovered only if `driven` drops a `schematic` annotation
    /// carried on the top module itself (matching `protocol.py:379-386`).
    schematics_below_top: Option<HashMap<String, Package>>,
    /// Of each module of cards that carries any, its PDK passives' and
    /// diodes' pools (`Annotated.pools`) and its placed blocks' pins'
    /// points (`Annotated.pins`), by module, which a reading after layout
    /// reads (readings.rs).
    pub pools: HashMap<String, Vec<compile::Pool>>,
    pub pins: HashMap<String, Vec<compile::PlacedPin>>,
}

impl ExtractedFixture {
    /// Returns finger places for a simulation under a gradient, refusing a
    /// fixture with no places.
    pub fn places_for_gradient(&self) -> Result<&[(String, Vec<Place>)], String> {
        if self.places.is_empty() {
            return Err(format!(
                "{} is simulated under a gradient, but no block in it has the places of \
                 its fingers: they come from a block's layout generator, before and after layout",
                self.testbench.top,
            ));
        }
        Ok(&self.places)
    }

    /// What the module of cards `module` carries that a reading after layout
    /// reads, where the fixture carries its source schematic: its schematic,
    /// its fingers' places, its pools and its pins' points.
    pub fn records(&self, module: &str) -> Option<sim_compile_reading::Records<'_>> {
        Some(sim_compile_reading::Records {
            schematic: self.schematics.get(module)?,
            places: (self.places.iter())
                .find(|(name, _)| name == module)
                .map(|(_, own)| {
                    own.iter()
                        .map(|place| (place.instance.as_str(), place.device.as_str()))
                        .collect()
                }),
            pools: self.pools.get(module).map_or(&[], Vec::as_slice),
            pins: self.pins.get(module).map_or(&[], Vec::as_slice),
        })
    }
}

/// Validates that an annotated source schematic package has a non-empty `top`
/// present in its `modules`. Checking child modules inside the schematic is
/// deferred to where the schematic is read (`_inner_nets`), matching
/// `protocol.py:292`.
fn validate_schematic_package(owner: &str, schematic: &Package) -> Result<(), String> {
    if schematic.top.is_empty() {
        return Err(format!(
            "annotated schematic for module {} has no top module",
            quoted(owner),
        ));
    }
    if !schematic.modules.iter().any(|m| m.name == schematic.top) {
        return Err(format!(
            "annotated schematic for module {} has no module {}",
            quoted(owner),
            quoted(&schematic.top),
        ));
    }
    Ok(())
}

/// Validates that `root` and every module reachable from it exists in `modules`
/// (`protocol.py`'s `_package` closure check), memoizing validated roots in
/// `closure_ok` so repeated checks across shared subgraphs stay linear.
fn validate_closure<'a>(
    root: &'a str,
    modules: &HashMap<&'a str, &'a Module>,
    closure_ok: &mut HashSet<&'a str>,
) -> Result<(), String> {
    if closure_ok.contains(root) {
        return Ok(());
    }
    fn reach<'a>(
        name: &'a str,
        modules: &HashMap<&'a str, &'a Module>,
        closure_ok: &HashSet<&'a str>,
        reached: &mut HashSet<&'a str>,
    ) -> Result<(), String> {
        if closure_ok.contains(name) || !reached.insert(name) {
            return Ok(());
        }
        let Some(&module) = modules.get(name) else {
            return Err(format!("the testbench has no module {}", quoted(name)));
        };
        if let Some(module::Body::Netlist(netlist)) = &module.body {
            for instance in &netlist.instances {
                reach(instance.module.as_str(), modules, closure_ok, reached)?;
            }
        }
        Ok(())
    }
    let mut reached = HashSet::new();
    reach(root, modules, closure_ok, &mut reached)?;
    closure_ok.extend(reached);
    Ok(())
}

/// Phase 1 eager reachability walk: validates every module reachable from
/// `testbench.top` through `netlist.instances` and every reachable
/// `Annotated` entry without stopping early at annotated parents, matching
/// `protocol.py:257`'s order (a child module's package closure is checked before
/// recursing into its instances or decoding any annotation beneath it).
#[allow(clippy::too_many_arguments)]
fn validate_reachable<'a>(
    name: &'a str,
    is_top: bool,
    modules: &HashMap<&'a str, &'a Module>,
    annotated: &HashMap<&'a str, &'a compile::Annotated>,
    visited: &mut HashSet<&'a str>,
    closure_ok: &mut HashSet<&'a str>,
    validated_places: &mut HashMap<&'a str, Vec<Place>>,
    validated_units: &mut HashMap<&'a str, Vec<Unit>>,
) -> Result<(), String> {
    if !visited.insert(name) {
        return Ok(());
    }
    if !is_top {
        validate_closure(name, modules, closure_ok)?;
    }
    let Some(&module) = modules.get(name) else {
        return Err(format!("the testbench has no module {}", quoted(name)));
    };
    if let Some(module::Body::Netlist(netlist)) = &module.body {
        for instance in &netlist.instances {
            validate_reachable(
                instance.module.as_str(),
                false,
                modules,
                annotated,
                visited,
                closure_ok,
                validated_places,
                validated_units,
            )?;
        }
    }
    if let Some(&ann) = annotated.get(name) {
        if let Some(places_msg) = ann.places.as_option() {
            let mut places = Vec::with_capacity(places_msg.places.len());
            for place in &places_msg.places {
                places.push(Place::from_proto(place)?);
            }
            validated_places.insert(name, places);
        }
        if let Some(units_msg) = ann.units.as_option() {
            let units = units_msg.units.iter().map(Unit::from_proto).collect();
            validated_units.insert(name, units);
        }
        if let Some(schematic) = ann.schematic.as_option() {
            validate_schematic_package(name, schematic)?;
        }
    }
    Ok(())
}

fn walk_places<'a>(
    name: &'a str,
    modules: &HashMap<&'a str, &'a Module>,
    validated_places: &HashMap<&'a str, Vec<Place>>,
    visited: &mut HashSet<&'a str>,
    out: &mut Vec<(String, Vec<Place>)>,
) {
    if !visited.insert(name) {
        return;
    }
    if let Some(own) = validated_places.get(name) {
        out.push((name.to_string(), own.clone()));
        return;
    }
    if let Some(module) = modules.get(name)
        && let Some(module::Body::Netlist(netlist)) = &module.body
    {
        for instance in &netlist.instances {
            walk_places(
                instance.module.as_str(),
                modules,
                validated_places,
                visited,
                out,
            );
        }
    }
}

fn walk_units<'a>(
    name: &'a str,
    modules: &HashMap<&'a str, &'a Module>,
    validated_units: &HashMap<&'a str, Vec<Unit>>,
    visited: &mut HashSet<&'a str>,
    out: &mut HashMap<String, Vec<Unit>>,
) {
    if !visited.insert(name) {
        return;
    }
    if let Some(own) = validated_units.get(name) {
        out.insert(name.to_string(), own.clone());
        return;
    }
    if let Some(module) = modules.get(name)
        && let Some(module::Body::Netlist(netlist)) = &module.body
    {
        for instance in &netlist.instances {
            walk_units(
                instance.module.as_str(),
                modules,
                validated_units,
                visited,
                out,
            );
        }
    }
}

fn walk_stress_scales<'a>(
    name: &'a str,
    modules: &HashMap<&'a str, &'a Module>,
    annotated: &HashMap<&'a str, &'a compile::Annotated>,
    visited: &mut HashSet<&'a str>,
    out: &mut HashMap<String, f64>,
) {
    if !visited.insert(name) {
        return;
    }
    if let Some(scale) = annotated.get(name).and_then(|a| a.stress_scale) {
        out.insert(name.to_string(), scale);
        return;
    }
    if let Some(module) = modules.get(name)
        && let Some(module::Body::Netlist(netlist)) = &module.body
    {
        for instance in &netlist.instances {
            walk_stress_scales(instance.module.as_str(), modules, annotated, visited, out);
        }
    }
}

fn walk_schematics<'a>(
    name: &'a str,
    modules: &HashMap<&'a str, &'a Module>,
    annotated: &HashMap<&'a str, &'a compile::Annotated>,
    visited: &mut HashSet<&'a str>,
    out: &mut HashMap<String, Package>,
) {
    if !visited.insert(name) {
        return;
    }
    if let Some(schematic) = annotated.get(name).and_then(|a| a.schematic.as_option()) {
        out.insert(name.to_string(), schematic.clone());
        return;
    }
    if let Some(module) = modules.get(name)
        && let Some(module::Body::Netlist(netlist)) = &module.body
    {
        for instance in &netlist.instances {
            walk_schematics(instance.module.as_str(), modules, annotated, visited, out);
        }
    }
}

/// Validates `fixture` eagerly across all reachable modules and annotations,
/// then extracts `places`, `units`,
/// `stress_scales`, and `schematics` with four independent per-field pruning
/// walks, each stopping at the first module down a path that carries its
/// field, so that a parent's field never masks a child's.
pub fn extract_fixture(fixture: &compile::Fixture) -> Result<ExtractedFixture, String> {
    let testbench = fixture.testbench.as_option().cloned().unwrap_or_default();
    if testbench.top.is_empty() {
        return Err("a fixture without its testbench".to_string());
    }
    let modules: HashMap<&str, &Module> = testbench
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let annotated: HashMap<&str, &compile::Annotated> = fixture
        .annotated
        .iter()
        .map(|a| (a.module.as_str(), a))
        .collect();

    // 1. Eager validation of all reachable modules and annotations (no early pruning).
    let mut visited = HashSet::new();
    let mut closure_ok = HashSet::new();
    let mut validated_places = HashMap::new();
    let mut validated_units = HashMap::new();
    validate_reachable(
        testbench.top.as_str(),
        true,
        &modules,
        &annotated,
        &mut visited,
        &mut closure_ok,
        &mut validated_places,
        &mut validated_units,
    )?;

    // 2. Four independent per-field pruning walks.
    let mut places = Vec::new();
    walk_places(
        testbench.top.as_str(),
        &modules,
        &validated_places,
        &mut HashSet::new(),
        &mut places,
    );

    let mut units = HashMap::new();
    walk_units(
        testbench.top.as_str(),
        &modules,
        &validated_units,
        &mut HashSet::new(),
        &mut units,
    );

    let mut stress_scales = HashMap::new();
    walk_stress_scales(
        testbench.top.as_str(),
        &modules,
        &annotated,
        &mut HashSet::new(),
        &mut stress_scales,
    );

    let mut schematics = HashMap::new();
    walk_schematics(
        testbench.top.as_str(),
        &modules,
        &annotated,
        &mut HashSet::new(),
        &mut schematics,
    );
    let schematics_below_top = if schematics.contains_key(testbench.top.as_str()) {
        let mut below = HashMap::new();
        let mut below_visited = HashSet::new();
        below_visited.insert(testbench.top.as_str());
        if let Some(module) = modules.get(testbench.top.as_str())
            && let Some(module::Body::Netlist(netlist)) = &module.body
        {
            for instance in &netlist.instances {
                walk_schematics(
                    instance.module.as_str(),
                    &modules,
                    &annotated,
                    &mut below_visited,
                    &mut below,
                );
            }
        }
        Some(below)
    } else {
        None
    };

    // 3. Each module's pools and pins' points, as it carries them.
    let pools = (fixture.annotated.iter())
        .filter(|own| !own.pools.is_empty())
        .map(|own| (own.module.clone(), own.pools.clone()))
        .collect();
    let pins = (fixture.annotated.iter())
        .filter(|own| !own.pins.is_empty())
        .map(|own| (own.module.clone(), own.pins.clone()))
        .collect();

    Ok(ExtractedFixture {
        testbench,
        places,
        units,
        stress_scales,
        schematics,
        schematics_below_top,
        pools,
        pins,
    })
}

/// Returns the Python `device.WhichOneof("kind")` spelling for a device
/// (`None` for an unset kind), matching every variant of `device::Kind`
/// exhaustively (decisions/schematics.md).
pub(crate) fn device_kind_label(kind: Option<&device::Kind>) -> &'static str {
    match kind {
        Some(device::Kind::Mosfet(_)) => DeviceKind::Mosfet.name(),
        Some(device::Kind::PdkResistor(_)) => DeviceKind::PdkResistor.name(),
        Some(device::Kind::PdkCapacitor(_)) => DeviceKind::PdkCapacitor.name(),
        Some(device::Kind::PdkDiode(_)) => DeviceKind::PdkDiode.name(),
        Some(device::Kind::IdealResistor(_)) => DeviceKind::IdealResistor.name(),
        Some(device::Kind::IdealCapacitor(_)) => DeviceKind::IdealCapacitor.name(),
        Some(device::Kind::IdealInductor(_)) => DeviceKind::IdealInductor.name(),
        Some(device::Kind::VoltageSource(_)) => DeviceKind::VoltageSource.name(),
        Some(device::Kind::CurrentSource(_)) => DeviceKind::CurrentSource.name(),
        Some(device::Kind::Vcvs(_)) => DeviceKind::Vcvs.name(),
        Some(device::Kind::Vccs(_)) => DeviceKind::Vccs.name(),
        Some(device::Kind::Switch(_)) => DeviceKind::Switch.name(),
        None => "None",
    }
}

/// A source of the fixture driven with a replacement `SourceValue`
/// (`ledare.sim.Drive`).
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub source: String,
    pub value: SourceValue,
}

/// Returns `fixture` with each source named in `drives` set to its replacement
/// `SourceValue`, its top module renamed `<base>_<module_hash[:12]>` before
/// canonicalization, and its package canonicalized (`framework/protocol.py`'s
/// `driven`). Returns `fixture` unchanged when `drives` is empty.
pub fn driven(fixture: &ExtractedFixture, drives: &[Drive]) -> Result<ExtractedFixture, String> {
    if drives.is_empty() {
        return Ok(fixture.clone());
    }
    let mut package = fixture.testbench.clone();
    let old_top = package.top.clone();
    let Some(top_idx) = package.modules.iter().position(|m| m.name == old_top) else {
        return Err(format!("the testbench has no module {}", quoted(&old_top)));
    };

    let mut device_indices: HashMap<String, usize> = HashMap::new();
    if let Some(module::Body::Netlist(netlist)) = &package.modules[top_idx].body {
        for (idx, device) in netlist.devices.iter().enumerate() {
            device_indices.insert(device.name.clone(), idx);
        }
    }

    let mut seen: HashSet<&str> = HashSet::new();
    for drive in drives {
        if !seen.insert(drive.source.as_str()) {
            return Err(format!("a simulation drives {} twice", drive.source));
        }
        let Some(&dev_idx) = device_indices.get(drive.source.as_str()) else {
            return Err(format!(
                "a simulation drives {}, which the fixture lacks",
                drive.source
            ));
        };
        let Some(module::Body::Netlist(netlist)) = &mut package.modules[top_idx].body else {
            return Err(format!(
                "a simulation drives {}, which the fixture lacks",
                drive.source
            ));
        };
        let device = &mut netlist.devices[dev_idx];
        match &mut device.kind {
            Some(device::Kind::VoltageSource(source)) => {
                source.value = MessageField::some(drive.value.clone());
            }
            Some(device::Kind::CurrentSource(source)) => {
                source.value = MessageField::some(drive.value.clone());
            }
            other @ (Some(
                device::Kind::Mosfet(_)
                | device::Kind::PdkResistor(_)
                | device::Kind::PdkCapacitor(_)
                | device::Kind::PdkDiode(_)
                | device::Kind::IdealResistor(_)
                | device::Kind::IdealCapacitor(_)
                | device::Kind::IdealInductor(_)
                | device::Kind::Vcvs(_)
                | device::Kind::Vccs(_)
                | device::Kind::Switch(_),
            )
            | None) => {
                let label = device_kind_label(other.as_ref());
                return Err(format!(
                    "a simulation drives the fixture's {}, a {label}, which is no independent source",
                    drive.source
                ));
            }
        }
    }

    let base = old_top
        .rsplit_once('_')
        .map_or(old_top.as_str(), |(prefix, _)| prefix);
    let hash = canonical::module_hash(&package, &old_top).map_err(|e| e.to_string())?;
    let new_top = format!("{base}_{}", &hash[..12]);
    package.modules[top_idx].name = new_top.clone();
    package.top = new_top.clone();
    let package = canonical::canonicalize(&package).map_err(|e| e.to_string())?;

    let mut places = fixture.places.clone();
    for (name, _) in &mut places {
        if *name == old_top {
            *name = new_top.clone();
        }
    }
    let mut units = fixture.units.clone();
    if let Some(top_units) = units.remove(&old_top) {
        units.insert(new_top.clone(), top_units);
    }
    let mut stress_scales = fixture.stress_scales.clone();
    if let Some(top_scale) = stress_scales.remove(&old_top) {
        stress_scales.insert(new_top.clone(), top_scale);
    }
    // `protocol.py`'s `driven` constructs the new top `Block` carrying
    // `places`, `units`, and `stress_scale`, dropping any `schematic` on top
    // (which uncovers child blocks' schematics if top carried one).
    let schematics = match &fixture.schematics_below_top {
        Some(below) => below.clone(),
        None => {
            let mut s = fixture.schematics.clone();
            s.remove(&old_top);
            s
        }
    };

    Ok(ExtractedFixture {
        testbench: package,
        places,
        units,
        stress_scales,
        schematics,
        schematics_below_top: None,
        pools: fixture.pools.clone(),
        pins: fixture.pins.clone(),
    })
}

/// The probe that a break adds to its testbench ([`broken`]), by the names
/// that it gives them there: the node of the device's side and the net of
/// the net's side, nets of the testbench's own module; the series voltage
/// source from the node to the net, whose current is ngspice's `i(V)` from
/// the node through it to the net; and the shunt current source from ground
/// into the node; and the testbench's own nets that the break adds, the
/// node and, where the terminal's net reaches the testbench through no port
/// of the block's, the net.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Probe {
    pub node: String,
    pub net: String,
    pub series: String,
    pub shunt: String,
    pub added: Vec<String>,
}

/// The AC magnitude of the probe's series source in the netlist, of its
/// first run, the series voltage injection's, which the deck alters for
/// each run (deck.rs).
pub const SERIES_VOLTS: f64 = 1.0;

/// A port of a module that a break adds, which carries the node or the net
/// up the path, joined at its parent as a signal.
pub(crate) fn break_port(name: &str) -> Port {
    Port {
        name: name.to_string(),
        direction: EnumValue::from(port::Direction::INOUT),
        role: EnumValue::from(port::Role::SIGNAL),
        ..Default::default()
    }
}

/// The netlist of `module`, of the path of the terminal `path`.
pub(crate) fn path_netlist<'a>(
    module: &'a mut Module,
    path: &str,
) -> Result<&'a mut Netlist, String> {
    match &mut module.body {
        Some(module::Body::Netlist(netlist)) => Ok(netlist),
        Some(module::Body::Cards(_)) | None => Err(format!(
            "terminal {}: {} has no netlist",
            quoted(path),
            module.name
        )),
    }
}

/// The independent source's value of `device`, if it is one and has one,
/// matching every kind.
fn source_value_mut(device: &mut Device) -> Option<&mut SourceValue> {
    match &mut device.kind {
        Some(device::Kind::VoltageSource(source)) => source.value.as_option_mut(),
        Some(device::Kind::CurrentSource(source)) => source.value.as_option_mut(),
        Some(
            device::Kind::Mosfet(_)
            | device::Kind::PdkResistor(_)
            | device::Kind::PdkCapacitor(_)
            | device::Kind::PdkDiode(_)
            | device::Kind::IdealResistor(_)
            | device::Kind::IdealCapacitor(_)
            | device::Kind::IdealInductor(_)
            | device::Kind::Vcvs(_)
            | device::Kind::Vccs(_)
            | device::Kind::Switch(_),
        )
        | None => None,
    }
}

/// Sets the AC magnitude and phase of every independent source of every
/// module of netlists that `package`'s top reaches to 0 where either isn't,
/// keeping its DC value, its waveform and its nets, and names each module
/// so edited, and each that instantiates one, up to the top, by its content
/// anew, `<base>_<module_hash[:12]>` of `base`, every instance following
/// it; the top keeps its name, which its caller gives it. Gives the
/// renames, each old name with its new one. An edited module is renamed in
/// place rather than copied, as every instance of it is quieted alike.
fn quieted(
    package: &mut Package,
    base: &dyn Fn(&str) -> String,
) -> Result<Vec<(String, String)>, String> {
    let top = package.top.clone();
    // The reached modules, each after every module that it instantiates.
    let mut order: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    fn visit(package: &Package, name: &str, seen: &mut HashSet<String>, order: &mut Vec<String>) {
        if !seen.insert(name.to_string()) {
            return;
        }
        if let Some(module) = package.modules.iter().find(|module| module.name == name)
            && let Some(module::Body::Netlist(netlist)) = &module.body
        {
            for instance in &netlist.instances {
                visit(package, &instance.module, seen, order);
            }
        }
        order.push(name.to_string());
    }
    visit(package, &top, &mut seen, &mut order);
    let mut renames: HashMap<String, String> = HashMap::new();
    let mut renamed: Vec<(String, String)> = Vec::new();
    for name in order {
        let Some(at) = package
            .modules
            .iter()
            .position(|module| module.name == name)
        else {
            return Err(format!("the testbench has no module {}", quoted(&name)));
        };
        let mut changed = false;
        if let Some(module::Body::Netlist(netlist)) = &mut package.modules[at].body {
            for device in &mut netlist.devices {
                if let Some(value) = source_value_mut(device)
                    && (value.ac_magnitude != 0.0 || value.ac_phase_degrees != 0.0)
                {
                    value.ac_magnitude = 0.0;
                    value.ac_phase_degrees = 0.0;
                    changed = true;
                }
            }
            for instance in &mut netlist.instances {
                if let Some(new) = renames.get(&instance.module) {
                    instance.module = new.clone();
                    changed = true;
                }
            }
        }
        if !changed || name == top {
            continue;
        }
        let hash = canonical::module_hash(package, &name).map_err(|e| e.to_string())?;
        let new = format!("{}_{}", base(&name), &hash[..12]);
        if new == name {
            continue;
        }
        if package.modules.iter().any(|module| module.name == new) {
            return Err(format!(
                "{}, its sources' AC values zeroed, would be {}, a module of the testbench",
                quoted(&name),
                quoted(&new)
            ));
        }
        package.modules[at].name = new.clone();
        renames.insert(name.clone(), new.clone());
        renamed.push((name, new));
    }
    Ok(renamed)
}

/// The base of a module's name that its copies are named by, its name
/// without its last `_` and what follows it, `<base>_<module_hash[:12]>`.
fn base_of(name: &str) -> String {
    name.rsplit_once('_')
        .map_or(name, |(prefix, _)| prefix)
        .to_string()
}

/// Pushes `module`, the copy of `old`, a module on the path of the terminal
/// `path`, edited for its break, into `package`, with ports of its own of
/// the break's node `node` and of its net `net`, where the net isn't one
/// already, named by its content, `<base>_<module_hash[:12]>`; and gives its
/// name ([`copied_with`]).
fn copied(
    package: &mut Package,
    mut module: Module,
    old: &str,
    node: &str,
    net: &str,
    path: &str,
) -> Result<String, String> {
    module.ports.push(break_port(node));
    if !module.ports.iter().any(|port| port.name == net) {
        module.ports.push(break_port(net));
    }
    copied_with(package, module, old, &format!("terminal {}", quoted(path)))
}

/// Pushes `module`, the copy of `old`, edited for `what`, the terminals of a
/// break or a meter or a wiring ablation as a refusal names them, its ports as
/// its edit gives them, into `package`, named by its content,
/// `<base>_<module_hash[:12]>`; and gives its name. A module of that name of
/// the same content is the copy already, which instances whose edits are the
/// same share, as a look's meters of the same terminal in two instances of one
/// module edit it alike; one of other content is refused.
pub(crate) fn copied_with(
    package: &mut Package,
    mut module: Module,
    old: &str,
    what: &str,
) -> Result<String, String> {
    let pending = format!("{old}_broken_pending");
    module.name = pending.clone();
    package.modules.push(module);
    let hash = canonical::module_hash(package, &pending).map_err(|e| e.to_string())?;
    let copy = format!("{}_{}", base_of(old), &hash[..12]);
    if let Some(existing) = package.modules.iter().find(|module| module.name == copy) {
        let mut pushed = package
            .modules
            .last()
            .expect("the copy just pushed")
            .clone();
        pushed.name = copy.clone();
        if *existing != pushed {
            return Err(format!(
                "{what}: the copy of {} would be {}, a module of the testbench",
                quoted(old),
                quoted(&copy)
            ));
        }
        package.modules.pop();
        return Ok(copy);
    }
    package
        .modules
        .last_mut()
        .expect("the copy just pushed")
        .name = copy.clone();
    Ok(copy)
}

/// `fixture` of `package`, its testbench edited, whose modules `renamed`
/// renamed and copied, each old name with a new one: its top module named by
/// its content, `<base>_<module_hash[:12]>`, what no instance reaches any more
/// gone, and what the fixture carries of a module moved ([`moved`]).
pub(crate) fn edited(
    fixture: &ExtractedFixture,
    mut package: Package,
    mut renamed: Vec<(String, String)>,
) -> Result<ExtractedFixture, String> {
    let top = package.top.clone();
    let hash = canonical::module_hash(&package, &top).map_err(|e| e.to_string())?;
    let new_top = format!("{}_{}", base_of(&top), &hash[..12]);
    for module in &mut package.modules {
        if module.name == top {
            module.name = new_top.clone();
        }
    }
    package.top = new_top.clone();
    renamed.push((top, new_top.clone()));
    let package = canonical::closure(&package, &new_top).map_err(|e| e.to_string())?;
    let package = canonical::canonicalize(&package).map_err(|e| e.to_string())?;
    Ok(moved(fixture, package, &renamed))
}

/// `fixture`'s annotations of `package`, its testbench edited and named by
/// its content, whose modules `renamed` renamed and copied, each old name
/// with a new one: what the fixture carries of a module, its places among
/// them, moves to each module that it became, through every rename, that an
/// instance of `package` reaches.
fn moved(
    fixture: &ExtractedFixture,
    package: Package,
    renamed: &[(String, String)],
) -> ExtractedFixture {
    let kept: HashSet<&str> = package.modules.iter().map(|m| m.name.as_str()).collect();
    let became = |name: &str| -> Vec<String> {
        let mut found: Vec<String> = vec![name.to_string()];
        let mut at = 0;
        while at < found.len() {
            for (old, new) in renamed {
                if *old == found[at] && !found.contains(new) {
                    found.push(new.clone());
                }
            }
            at += 1;
        }
        found
            .into_iter()
            .filter(|module| kept.contains(module.as_str()))
            .collect()
    };
    let mut places: Vec<(String, Vec<Place>)> = Vec::with_capacity(fixture.places.len());
    for (name, own) in &fixture.places {
        for module in became(name) {
            places.push((module, own.clone()));
        }
    }
    fn moved_map<T: Clone>(
        found: &HashMap<String, T>,
        became: &dyn Fn(&str) -> Vec<String>,
    ) -> HashMap<String, T> {
        found
            .iter()
            .flat_map(|(name, value)| {
                became(name)
                    .into_iter()
                    .map(move |module| (module, value.clone()))
            })
            .collect()
    }
    let units = moved_map(&fixture.units, &became);
    let stress_scales = moved_map(&fixture.stress_scales, &became);
    let schematics = moved_map(&fixture.schematics, &became);
    let pools = moved_map(&fixture.pools, &became);
    let pins = moved_map(&fixture.pins, &became);
    ExtractedFixture {
        places,
        units,
        stress_scales,
        schematics,
        testbench: package,
        schematics_below_top: None,
        pools,
        pins,
    }
}

/// The cut at which the break of `pin` of the device of `extracted`, the
/// terminal `path` inside a block extracted from its layout, splits its net
/// in the block's cards, of the fingers that the block's places name
/// (`sim_compile_cut::cut`); or its refusal.
fn cut_of(
    fixture: &ExtractedFixture,
    path: &str,
    extracted: &sim_compile_terminal::Extracted,
    pin: sim_compile_terminal::Pin,
) -> Result<sim_compile_cut::Cut, String> {
    let module = fixture
        .testbench
        .modules
        .iter()
        .find(|module| module.name == extracted.module)
        .ok_or_else(|| format!("the testbench has no module {}", quoted(&extracted.module)))?;
    let schematic = fixture.schematics.get(&extracted.module).ok_or_else(|| {
        format!(
            "terminal {}: {} has no schematic",
            quoted(path),
            extracted.module
        )
    })?;
    let places: Option<Vec<(&str, &str)>> = fixture
        .places
        .iter()
        .find(|(name, _)| *name == extracted.module)
        .map(|(_, own)| {
            own.iter()
                .map(|place| (place.instance.as_str(), place.device.as_str()))
                .collect()
        });
    sim_compile_cut::cut(module, schematic, places.as_deref(), &extracted.device, pin)
        .map_err(|refusal| format!("terminal {}: {refusal}", quoted(path)))
}

/// Returns `fixture` broken at the terminal `path`, a MOSFET's drain, gate
/// or source inside an instance of its testbench, as a `ledare.Terminal`
/// names one (`DUT/M11.g`), and the probe at the break
/// (decisions/netlists_and_simulation.md, "A break moves a device's terminal
/// onto a node of its own, ..."):
///
/// - the terminal moves onto a node of its own, named apart from every net
///   of its module, ignoring case;
/// - inside a block extracted from its layout, a module of cards, the
///   terminal is every finger's that the block's places name, and its net
///   splits at the cut nearest it ([`sim_compile_cut::cut`]): the fingers'
///   side of the cut's node moves onto the node of its own, every other
///   node and card of the block keeping its name, and the cut's node is the
///   net's side, so that the circuit rejoined at 0 V and 0 A is the
///   extracted circuit exactly;
/// - each module on the path, the device's and each instance's that holds
///   it, gains two ports, the node and the net, where the net isn't one
///   already, the instance's own connection serving then; each is a copy,
///   named `<base>_<module_hash[:12]>`, so that no other instance of it
///   shares the edit, and a module that no instance reaches any more goes,
///   with what the fixture carries of it, its places moving to its copy;
/// - the testbench gains the probe between the two ([`Probe`]), each source
///   0 at DC, the series one of [`SERIES_VOLTS`] AC and the shunt one of
///   none, a net that it adds named apart from the words that ngspice's
///   `save` reads as its own;
/// - every other independent source that the testbench reaches, its own
///   and those of the modules below it, keeps its DC value, its waveform
///   and its nets, its AC magnitude and phase 0, so that only the probe
///   excites the circuit ([`quieted`]);
/// - its top module is named by its content, as [`driven`] names it.
///
/// Refuses a path that the terminal walk refuses, and a terminal inside a
/// block extracted from its layout where no cut is, as the cut refuses it.
pub fn broken(fixture: &ExtractedFixture, path: &str) -> Result<(ExtractedFixture, Probe), String> {
    let found = sim_compile_terminal::terminal(&fixture.testbench, path, &fixture.schematics)?;
    // Inside a block extracted from its layout, the cut that splits the
    // terminal's net there, and how many of the path's instances reach the
    // block; of a schematic's device, every one of them.
    let (cut, reached) = match &found.extracted {
        None => (None, found.inside.len()),
        Some(extracted) => (
            Some(cut_of(fixture, path, extracted, found.pin)?),
            extracted.reached,
        ),
    };
    let mut package = fixture.testbench.clone();
    let top = package.top.clone();
    let position = |package: &Package, name: &str| {
        package
            .modules
            .iter()
            .position(|module| module.name == name)
            .ok_or_else(|| format!("the testbench has no module {}", quoted(name)))
    };
    // Only the probe excites the circuit: every source that the testbench
    // reaches has its AC value 0 in the copy.
    let mut renamed = quieted(&mut package, &base_of)?;
    // The modules of the path, the testbench's and each instance's, outermost
    // first, to the extracted block where the path enters one.
    let mut chain: Vec<String> = vec![top.clone()];
    for name in &found.inside[..reached] {
        let at = position(&package, chain.last().expect("the path starts at the top"))?;
        let netlist = path_netlist(&mut package.modules[at], path)?;
        let instance = netlist
            .instances
            .iter()
            .find(|instance| instance.name == *name)
            .ok_or_else(|| format!("terminal {}: no instance {}", quoted(path), quoted(name)))?;
        chain.push(instance.module.clone());
    }
    let node_name = format!("{}_{}", found.device, found.pin.name());
    let depth = reached;
    // From the device's module up, each module's copy, and the ports of the
    // module below that carry the node and the net.
    let mut below: Option<(String, String, String)> = None;
    let mut probe: Option<(String, String, Vec<String>)> = None;
    for level in (0..=depth).rev() {
        let at = position(&package, &chain[level])?;
        let mut module = package.modules[at].clone();
        // An extracted block's net splits at its cut: the device's side
        // moves onto the node, a port of its own, and the cut's node, the
        // net's side, is the net that the probe joins it to.
        if let (Some(cut), Some(module::Body::Cards(cards))) = (&cut, &mut module.body) {
            let node = {
                let mut names = spice_writer::Names::new(
                    circuit_cards::nodes(&package.modules[at], cards)
                        .iter()
                        .map(String::as_str)
                        .chain(cards.cards.iter().map(|card| card.name.as_str())),
                );
                names.alloc(&node_name)
            };
            sim_compile_cut::apply(cards, cut, &node);
            let old = chain[level].clone();
            let copy = copied(&mut package, module, &old, &node, &cut.node, path)?;
            renamed.push((old, copy.clone()));
            below = Some((copy, node, cut.node.clone()));
            continue;
        }
        let netlist = path_netlist(&mut module, path)?;
        // A net that the break adds to the testbench is one that every deck
        // saves, so it is named apart from the words that ngspice's `save`
        // reads as its own, `all` among them (`spice_writer::saved_nets`).
        let unsaved: &[(&str, &str)] = if level == 0 {
            &spice_writer::UNSAVED_NETS
        } else {
            &[]
        };
        let mut nets = spice_writer::Names::new(
            netlist
                .nets
                .iter()
                .map(String::as_str)
                .chain(unsaved.iter().map(|(word, _)| *word)),
        );
        let node = nets.alloc(&node_name);
        netlist.nets.push(node.clone());
        let mut added = vec![node.clone()];
        let net = match &below {
            None => {
                let device = netlist
                    .devices
                    .iter_mut()
                    .find(|device| device.name == found.device)
                    .ok_or_else(|| format!("terminal {}: no device", quoted(path)))?;
                let Some(device::Kind::Mosfet(mosfet)) = &mut device.kind else {
                    return Err(format!("terminal {}: no MOSFET", quoted(path)));
                };
                found.pin.set(mosfet, &node);
                found.net.clone()
            }
            Some((child, node_port, net_port)) => {
                let name = &found.inside[level];
                let instance = netlist
                    .instances
                    .iter_mut()
                    .find(|instance| instance.name == *name)
                    .ok_or_else(|| format!("terminal {}: no instance", quoted(path)))?;
                instance.module = child.clone();
                instance.connections.push(Connection {
                    port: node_port.clone(),
                    net: node.clone(),
                    ..Default::default()
                });
                match instance
                    .connections
                    .iter()
                    .find(|connection| connection.port == *net_port)
                {
                    Some(connection) => connection.net.clone(),
                    None => {
                        let net = nets.alloc(net_port);
                        instance.connections.push(Connection {
                            port: net_port.clone(),
                            net: net.clone(),
                            ..Default::default()
                        });
                        netlist.nets.push(net.clone());
                        added.push(net.clone());
                        net
                    }
                }
            }
        };
        if level == 0 {
            package.modules[at] = module;
            probe = Some((node, net, added));
            break;
        }
        let old = chain[level].clone();
        let copy = copied(&mut package, module, &old, &node, &net, path)?;
        renamed.push((old, copy.clone()));
        below = Some((copy, node, net));
    }
    let (node, net, added) = probe.expect("the walk reaches the testbench");

    // The probe in the testbench, every other source's AC value zeroed.
    let at = position(&package, &top)?;
    let ground = package.modules[at]
        .ports
        .iter()
        .find(|port| port.role.as_known() == Some(port::Role::GROUND))
        .map(|port| port.name.clone())
        .ok_or_else(|| format!("testbench {top} has no GROUND port"))?;
    let netlist = path_netlist(&mut package.modules[at], path)?;
    let mut names = spice_writer::Names::new(
        netlist
            .instances
            .iter()
            .map(|instance| instance.name.as_str())
            .chain(netlist.devices.iter().map(|device| device.name.as_str())),
    );
    let series = names.alloc("broken_series");
    let shunt = names.alloc("broken_shunt");
    netlist.devices.push(Device {
        name: series.clone(),
        kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
            p: node.clone(),
            n: net.clone(),
            value: MessageField::some(SourceValue {
                ac_magnitude: SERIES_VOLTS,
                ..Default::default()
            }),
            ..Default::default()
        }))),
        ..Default::default()
    });
    netlist.devices.push(Device {
        name: shunt.clone(),
        kind: Some(device::Kind::CurrentSource(Box::new(CurrentSource {
            p: ground,
            n: node.clone(),
            value: MessageField::some(SourceValue::default()),
            ..Default::default()
        }))),
        ..Default::default()
    });

    let probe = Probe {
        node,
        net,
        series,
        shunt,
        added,
    };
    Ok((edited(fixture, package, renamed)?, probe))
}

/// Transient integration method (`ledare.sim.Tran.Method`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntegrationMethod {
    Trapezoidal,
    Gear,
}

impl IntegrationMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Trapezoidal => "trapezoidal",
            Self::Gear => "gear",
        }
    }

    /// The deck's option of this method (`deck_words`).
    pub fn option(self) -> &'static str {
        match self {
            Self::Trapezoidal => deck_words::TRAPEZOIDAL_OPTION,
            Self::Gear => deck_words::GEAR_OPTION,
        }
    }
}

/// The matrix solver that a transient solves on (`ledare.sim.Tran.Solver`):
/// the deck's, KLU, or SPARSE, which the deck compiler selects before the
/// transient and restores KLU after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatrixSolver {
    Klu,
    Sparse,
}

/// A validated analysis (`framework/protocol.py`'s `_analysis_of` and
/// `measurement_type.py`'s `Op`, `Dc`, `Ac`, `Tran`, `Noise`).
#[derive(Clone, Debug, PartialEq)]
pub enum Analysis {
    Op,
    Dc {
        source: String,
        start: f64,
        stop: f64,
        step: f64,
    },
    Ac {
        start_hz: f64,
        stop_hz: f64,
        points_per_decade: u32,
    },
    Tran {
        step_s: f64,
        stop_s: f64,
        max_step_s: Option<f64>,
        /// The time from which the transient's readers read it
        /// (`Tran.read_from`); `None` where they read it whole.
        read_from_s: Option<f64>,
        method: IntegrationMethod,
        /// The matrix solver that it solves on (`Tran.solver`).
        solver: MatrixSolver,
    },
    Noise {
        output: String,
        source: String,
        start_hz: f64,
        stop_hz: f64,
        points_per_decade: u32,
    },
}

/// A validated planned simulation (`framework/protocol.py`'s `simulation_of`).
#[derive(Clone, Debug, PartialEq)]
pub struct Simulation {
    pub analyses: Vec<Analysis>,
    pub probes: Vec<String>,
    /// The paths inside instances that a look saves beside the probes
    /// (`Simulation.saves`), each once and none of `probes`: the deck saves
    /// each after the probes, and the index binds each apart.
    pub saves: Vec<String>,
    /// The terminals that a look meters (`Simulation.meters`), each once:
    /// the deck meters each with 0 V sources in its testbench (meters.rs),
    /// and its transients solve on SPARSE.
    pub meters: Vec<String>,
    /// The voltages that it reads at a device's terminal or an instance's
    /// port (`Simulation.readings`), each once and none of `probes` or
    /// `saves`: the deck saves each one's nodes among a look's saves, and
    /// the index binds each to its nodes and their weights (readings.rs).
    pub readings: Vec<String>,
    /// Top-level non-ground nets of the testbench whose voltages this
    /// simulation omits from its analysis saves and `Bindings.nets`
    /// (`Simulation.unsaved_nets`), each once.
    pub unsaved_nets: Vec<String>,
    pub drives: Vec<Drive>,
    /// Whether the deck saves every BSIM4 device's currents too
    /// (`Simulation.device_currents`, for the hot carrier check's channels).
    pub device_currents: bool,
    /// The terminal at which it breaks a loop (`Simulation.broken`), as a
    /// `ledare.Terminal` names one; none where it breaks none.
    pub broken: Option<String>,
}

/// Whether `name` is a source of the top module's that a deck measures
/// noise from: a device's name, its card's of the deck's words
/// (`deck_words::source`).
fn is_source_name(name: &str) -> bool {
    deck_words::is_source(&deck_words::source(deck_words::VOLTAGE, name))
}

/// Whether `name` is a net that a deck measures: a node of the deck's words
/// (`deck_words::is_node`).
fn is_net_name(name: &str) -> bool {
    deck_words::is_node(name)
}

fn required_quantity(field: Option<&Quantity>, unit: &str, what: &str) -> Result<f64, String> {
    let Some(q) = field else {
        return Err(format!("{what} is unset"));
    };
    quantity::value_in(q, unit).map_err(|e| e.to_string())
}

fn validate_noise(
    output: &str,
    source: &str,
    start_hz: f64,
    stop_hz: f64,
    points_per_decade: u32,
) -> Result<(), String> {
    if !is_net_name(output) {
        return Err(format!("invalid noise output net name {}", quoted(output)));
    }
    if !is_source_name(source) {
        return Err(format!("invalid noise source name {}", quoted(source)));
    }
    for (label, number) in [("start_hz", start_hz), ("stop_hz", stop_hz)] {
        if !number.is_finite() || !(NOISE_MIN_HZ..=NOISE_MAX_HZ).contains(&number) {
            return Err(format!(
                "noise {label} must be a positive finite real number between 1e-100 and 1e+100 Hz"
            ));
        }
    }
    if stop_hz < start_hz * (1.0 + NOISE_MIN_RELATIVE_SPAN) {
        return Err(format!(
            "noise stop_hz ({}) must exceed start_hz ({}) by at least a relative span of 1e-12",
            ledare_literals::float(stop_hz),
            ledare_literals::float(start_hz),
        ));
    }
    if !(1..=MAX_NGSPICE_INT).contains(&points_per_decade) {
        return Err(format!(
            "noise points_per_decade must be between 1 and {MAX_NGSPICE_INT}"
        ));
    }
    Ok(())
}

/// Converts a `ledare.sim.Analysis` proto message into an [`Analysis`]
/// (`framework/protocol.py`'s `_analysis_of` plus `Noise` validation).
pub fn analysis_of(message: &compile::Analysis) -> Result<Analysis, String> {
    match &message.kind {
        Some(compile::analysis::Kind::Op(_)) => Ok(Analysis::Op),
        Some(compile::analysis::Kind::Dc(dc)) => {
            // The source that the deck sweeps, as it names it
            // (`deck_words::swept`): a device of the top module's, or the
            // flat name of one inside instances without its letter.
            if !deck_words::is_swept(&deck_words::swept(&dc.source)) {
                return Err(format!(
                    "invalid DC sweep source name {}: a sweep's source is a voltage source of \
                     the top module by its device's name, of the circuit's names (VIN), or one \
                     inside instances by ngspice's flat name of it without its letter \
                     (.xdut.vvin)",
                    quoted(&dc.source)
                ));
            }
            Ok(Analysis::Dc {
                source: dc.source.clone(),
                start: required_quantity(dc.start.as_option(), "V", "a DC sweep's start")?,
                stop: required_quantity(dc.stop.as_option(), "V", "a DC sweep's stop")?,
                step: required_quantity(dc.step.as_option(), "V", "a DC sweep's step")?,
            })
        }
        Some(compile::analysis::Kind::Ac(ac)) => Ok(Analysis::Ac {
            start_hz: required_quantity(ac.start.as_option(), "Hz", "an AC analysis's start")?,
            stop_hz: required_quantity(ac.stop.as_option(), "Hz", "an AC analysis's stop")?,
            points_per_decade: ac.points_per_decade,
        }),
        Some(compile::analysis::Kind::Tran(tran)) => {
            let method = match tran.method {
                EnumValue::Known(compile::tran::Method::TRAPEZOIDAL) => {
                    IntegrationMethod::Trapezoidal
                }
                EnumValue::Known(compile::tran::Method::GEAR) => IntegrationMethod::Gear,
                other => {
                    return Err(format!(
                        "a transient's method {} is unspecified or unknown",
                        other.to_i32(),
                    ));
                }
            };
            let solver = match tran.solver {
                EnumValue::Known(compile::tran::Solver::SOLVER_UNSPECIFIED) => MatrixSolver::Klu,
                EnumValue::Known(compile::tran::Solver::SPARSE) => MatrixSolver::Sparse,
                other => {
                    return Err(format!(
                        "a transient's solver {} is unknown",
                        other.to_i32(),
                    ));
                }
            };
            let max_step_s = tran
                .max_step
                .as_option()
                .map(|q| quantity::value_in(q, "s").map_err(|e| e.to_string()))
                .transpose()?;
            let step_s = required_quantity(tran.step.as_option(), "s", "a transient's step")?;
            let stop_s = required_quantity(tran.stop.as_option(), "s", "a transient's stop")?;
            let read_from_s = tran
                .read_from
                .as_option()
                .map(|q| quantity::value_in(q, "s").map_err(|e| e.to_string()))
                .transpose()?;
            if let Some(from) = read_from_s
                && !(from.is_finite() && 0.0 <= from && from < stop_s)
            {
                return Err(format!(
                    "a transient is read from a time at or above 0 and below its stop, {} s, \
                     not {} s",
                    ledare_literals::float(stop_s),
                    ledare_literals::float(from),
                ));
            }
            Ok(Analysis::Tran {
                step_s,
                stop_s,
                max_step_s,
                read_from_s,
                method,
                solver,
            })
        }
        Some(compile::analysis::Kind::Noise(noise)) => {
            let start_hz =
                required_quantity(noise.start.as_option(), "Hz", "a noise analysis's start")?;
            let stop_hz =
                required_quantity(noise.stop.as_option(), "Hz", "a noise analysis's stop")?;
            validate_noise(
                &noise.output,
                &noise.source,
                start_hz,
                stop_hz,
                noise.points_per_decade,
            )?;
            Ok(Analysis::Noise {
                output: noise.output.clone(),
                source: noise.source.clone(),
                start_hz,
                stop_hz,
                points_per_decade: noise.points_per_decade,
            })
        }
        None => Err("an analysis with no kind".to_string()),
    }
}

/// Converts a `ledare.sim.Simulation` proto message into a [`Simulation`]
/// (`framework/protocol.py`'s `simulation_of`).
pub fn simulation_of(message: &compile::Simulation) -> Result<Simulation, String> {
    if message.analyses.is_empty() {
        return Err("a simulation needs at least one analysis".to_string());
    }
    let mut analyses = Vec::with_capacity(message.analyses.len());
    for analysis in &message.analyses {
        analyses.push(analysis_of(analysis)?);
    }
    let drives = message
        .drives
        .iter()
        .map(|found| Drive {
            source: found.source.clone(),
            value: found.value.as_option().cloned().unwrap_or_default(),
        })
        .collect();
    let broken = match message.broken.as_slice() {
        [] => None,
        [terminal] => {
            // Its one analysis runs twice at the break, an AC one, whose
            // result is the loop gain there, and no other vector.
            if !matches!(analyses.as_slice(), [Analysis::Ac { .. }]) {
                return Err(format!(
                    "a simulation that breaks a loop at {} runs one AC analysis, which it runs \
                     twice at the break, and this one plans {} analyses of other kinds",
                    quoted(terminal),
                    analyses.len()
                ));
            }
            if !message.probes.is_empty() {
                return Err(format!(
                    "a simulation that breaks a loop at {} saves no probe, as its result is the \
                     loop gain at the break alone, and this one saves {}",
                    quoted(terminal),
                    message
                        .probes
                        .iter()
                        .map(|probe| quoted(probe))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            if !message.kept.is_empty() {
                return Err(format!(
                    "a simulation that breaks a loop at {} keeps no device's quantity",
                    quoted(terminal)
                ));
            }
            if !message.saves.is_empty() {
                return Err(format!(
                    "a simulation that breaks a loop at {} saves no net of a look's, as its result \
                     is the loop gain at the break alone",
                    quoted(terminal)
                ));
            }
            if !message.readings.is_empty() {
                return Err(format!(
                    "a simulation that breaks a loop at {} reads no voltage at a terminal or a \
                     pin, as its result is the loop gain at the break alone",
                    quoted(terminal)
                ));
            }
            if !message.meters.is_empty() {
                return Err(format!(
                    "a simulation that breaks a loop at {} meters no terminal of a look's, as its \
                     two runs quiet every other source and its result is the loop gain at the \
                     break alone",
                    quoted(terminal)
                ));
            }
            if !message.unsaved_nets.is_empty() {
                return Err(format!(
                    "a simulation that breaks a loop at {} omits no net from its saves",
                    quoted(terminal)
                ));
            }
            Some(terminal.clone())
        }
        several => {
            return Err(format!(
                "a simulation breaks a loop at one terminal at most, as T of several breaks at \
                 once isn't defined, and this one breaks {}",
                several
                    .iter()
                    .map(|terminal| quoted(terminal))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    };
    // A look's saves stand beside the probes, each once, so that each binds
    // one vector apart from what the type is given.
    let mut seen = HashSet::new();
    for save in &message.saves {
        if message.probes.contains(save) {
            return Err(format!(
                "a simulation saves {} of a look's, which its type probes: a look saves only what \
                 the type doesn't probe",
                quoted(save)
            ));
        }
        if !seen.insert(save.as_str()) {
            return Err(format!(
                "a simulation saves {} of a look's twice",
                quoted(save)
            ));
        }
    }
    // A look's meters, each once, in their order, which the runner sorts.
    let mut metered = HashSet::new();
    for terminal in &message.meters {
        if !metered.insert(terminal.as_str()) {
            return Err(format!(
                "a simulation meters {} of a look's twice",
                quoted(terminal)
            ));
        }
    }
    // Its readings, each once, of a terminal or a port, which no probe or
    // look's save names, as one text names one place.
    let mut read = HashSet::new();
    for reading in &message.readings {
        if message.probes.contains(reading) || message.saves.contains(reading) {
            return Err(format!(
                "a simulation reads the voltage at {} and saves a net of that path too: one path \
                 names one place",
                quoted(reading)
            ));
        }
        if !read.insert(reading.as_str()) {
            return Err(format!(
                "a simulation reads the voltage at {} twice",
                quoted(reading)
            ));
        }
    }
    let mut unsaved = HashSet::new();
    for net in &message.unsaved_nets {
        if net.is_empty() {
            return Err("a simulation's unsaved_nets names an empty net".to_string());
        }
        if !unsaved.insert(net.as_str()) {
            return Err(format!(
                "a simulation omits net {} from its saves twice",
                quoted(net)
            ));
        }
    }
    // A metered transient solves on SPARSE, as an activity's metered
    // transient does: a net that joins meters alone is the sum of their
    // currents, which KLU's pivoting doesn't hold to its tolerance
    // (ledare/toolbox/ngspice/docs/decisions.md, "An activity's metered
    // transient solves on SPARSE, ..."). The operating point kept after it
    // follows its rule (deck.rs, `captured`); every other analysis keeps its
    // solver.
    if !message.meters.is_empty() {
        for analysis in &mut analyses {
            if let Analysis::Tran { solver, .. } = analysis {
                *solver = MatrixSolver::Sparse;
            }
        }
    }
    Ok(Simulation {
        analyses,
        probes: message.probes.clone(),
        saves: message.saves.clone(),
        meters: message.meters.clone(),
        readings: message.readings.clone(),
        unsaved_nets: message.unsaved_nets.clone(),
        drives,
        // The ngspice simulator saves what a simulation keeps by
        // `savecurrents_bsim4` (deck.rs, `DEVICE_CURRENTS_OPTION`), which the
        // batch compile program resolves into each simulation's bindings.
        device_currents: !message.kept.is_empty(),
        broken,
    })
}
