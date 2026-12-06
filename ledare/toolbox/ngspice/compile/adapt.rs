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
use std::sync::Arc;

use crate::process::Process;
use buffa::{EnumValue, MessageField};
use circuit::canonical;
use circuit::devices::Kind as DeviceKind;
use circuit_rust_proto::ledare::{Module, Package, SourceValue, device, module};
use compile_rust_proto::ledare::sim as compile;
use ledare_literals::quoted;
use quantity_rust_proto::ledare::Quantity;

use crate::extracted::{Extracted, extracted};
use crate::gradient::{Gradient, Place};
use crate::mismatch::{Estimated, Unit};

/// The typical passive corner at which a condition naming none
/// simulates.
pub const TYPICAL_PASSIVE_CORNER: &str = "tt";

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
    /// presence (`None` declined vs `Some(0.0)` active zero scale).
    pub fn from_proto(message: &compile::Condition) -> Result<Self, String> {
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
        let estimated = message
            .estimated
            .iter()
            .map(Estimated::from_proto)
            .collect();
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
    pub fn simulator_config(&self, pdk: &Process) -> Result<SimulatorConfig, String> {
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
/// Python `Block` trees, and the cards of its extracted modules.
#[derive(Clone, Debug, PartialEq)]
pub struct ExtractedFixture {
    pub testbench: Package,
    /// The cards of each reachable module whose block carries its
    /// extraction (`Annotated.extraction`), by module, of the message,
    /// which its text is the card writer's text of (`extracted`).
    pub extracted: HashMap<String, Arc<Extracted>>,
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
    validated_extracted: &mut HashMap<String, Arc<Extracted>>,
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
                validated_extracted,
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
        if let Some(extraction) = ann.extraction.as_option() {
            validated_extracted.insert(name.to_string(), Arc::new(extracted(module, extraction)?));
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
/// with the cards of each reachable module whose block carries its
/// extraction (`extracted`), then extracts `places`, `units`,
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
    let mut extracted = HashMap::new();
    validate_reachable(
        testbench.top.as_str(),
        true,
        &modules,
        &annotated,
        &mut visited,
        &mut closure_ok,
        &mut validated_places,
        &mut validated_units,
        &mut extracted,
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

    Ok(ExtractedFixture {
        testbench,
        extracted,
        places,
        units,
        stress_scales,
        schematics,
        schematics_below_top,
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

    // An extracted module is never the testbench's top, which alone is
    // renamed, so its cards keep its name.
    Ok(ExtractedFixture {
        testbench: package,
        extracted: fixture.extracted.clone(),
        places,
        units,
        stress_scales,
        schematics,
        schematics_below_top: None,
    })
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

    pub fn ngspice_option(self) -> &'static str {
        match self {
            Self::Trapezoidal => "trap",
            Self::Gear => "gear",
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
    pub drives: Vec<Drive>,
    /// Whether the deck saves every BSIM4 device's currents too
    /// (`Simulation.device_currents`, for the hot carrier check's channels).
    pub device_currents: bool,
}

fn is_source_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let Some((&first, rest)) = bytes.split_first() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == b'_')
        && rest.iter().all(|&b| b.is_ascii_alphanumeric() || b == b'_')
}

fn is_net_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let Some((&first, rest)) = bytes.split_first() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == b'_')
        && rest
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'[' | b']'))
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
        Some(compile::analysis::Kind::Dc(dc)) => Ok(Analysis::Dc {
            source: dc.source.clone(),
            start: required_quantity(dc.start.as_option(), "V", "a DC sweep's start")?,
            stop: required_quantity(dc.stop.as_option(), "V", "a DC sweep's stop")?,
            step: required_quantity(dc.step.as_option(), "V", "a DC sweep's step")?,
        }),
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
    Ok(Simulation {
        analyses,
        probes: message.probes.clone(),
        drives,
        device_currents: message.device_currents,
    })
}
