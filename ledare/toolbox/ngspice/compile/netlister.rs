// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Turns circuits (`circuit.proto`) into hierarchical SPICE netlists for
//! ngspice, with a Monte Carlo sample's dealt values and a gradient's shifts.
//!
//! Every module except the top one becomes a `.subckt`. The top module must be
//! a testbench; its devices are written at the top level, and the net of its
//! GROUND port becomes SPICE node `0`. Each module's lines come from
//! [`crate::spice_writer::module_lines`]; Monte Carlo mismatch dealing lives
//! here ([`Mismatch`] implementing [`Sample`]), along with per-instance
//! mismatch cloning ([`per_instance`]), gradient finger cloning ([`placed`]),
//! circuit-level emission ([`circuit`]), and flattened noise device collection
//! ([`lines_devices`], [`flattened`]).

use std::collections::{HashMap, HashSet};

use cell_devices_rust_proto::ledare::CellDevices;
use circuit_rust_proto::ledare::{Module, Package, device, module};
use ledare_literals::quoted;
use simulation_rust_proto::ledare::toolbox::ngspice::mismatch_cell;

use crate::body::{self, Body};
use crate::gradient::{Gradient, Place};
use crate::mask::MismatchMask;
use crate::mismatch::{self, Dealer, Estimated, Unit};
use crate::process::Process;
use crate::spice_writer::{self, ModuleLinesContext, Sample, SpiceCache};
use crate::stress::{Mosfets, Stressed};

/// What a netlist of a Monte Carlo sample deals: the random parameters of each
/// cell that varies, by cell, those of Ledare's estimates with their
/// coefficients, and the units of the extracted modules, by module; the
/// cells of the estimates that the block declines, which it deals nothing
/// of; and which devices draw (`mask`), every device where there is no mask.
pub struct Mismatch<'a> {
    dealer: &'a mut Dealer,
    parameters: HashMap<String, Vec<String>>,
    parallel: HashMap<String, String>,
    added: HashMap<String, String>,
    estimated: HashMap<String, Estimated>,
    declined: HashMap<String, Estimated>,
    units: &'a HashMap<String, Vec<Unit>>,
    origins: HashMap<String, String>,
    extracted: HashMap<String, String>,
    pdk_subcircuits: HashSet<String>,
    mask: Option<&'a MismatchMask>,
}

impl<'a> Mismatch<'a> {
    pub fn new(
        dealer: &'a mut Dealer,
        pdk: &Process,
        units: &'a HashMap<String, Vec<Unit>>,
        estimated: &[Estimated],
    ) -> Result<Self, String> {
        let mut parameters: HashMap<String, Vec<String>> = HashMap::new();
        let mut parallel: HashMap<String, String> = HashMap::new();
        let mut added: HashMap<String, String> = HashMap::new();
        let mut form_by_cell: HashMap<String, (String, String)> = HashMap::new();

        for c in &pdk.simulation.mismatch_cells {
            let cell = c.cell.to_ascii_lowercase();
            parameters.insert(cell.clone(), c.parameters.clone());
            match &c.form {
                Some(mismatch_cell::Form::Added(a)) => {
                    added.insert(cell.clone(), c.cell.clone());
                    form_by_cell.insert(cell, (a.parameter.clone(), a.parallel.clone()));
                }
                Some(mismatch_cell::Form::Restored(r)) => {
                    form_by_cell.insert(cell, (r.parameter.clone(), r.parallel.clone()));
                }
                None => {}
            }
        }
        for (cell, (param, par)) in form_by_cell {
            parameters.entry(cell.clone()).or_default().push(param);
            parallel.insert(cell, par);
        }

        let mut est_map: HashMap<String, Estimated> = HashMap::new();
        let mut declined_map: HashMap<String, Estimated> = HashMap::new();
        for estimate in estimated {
            let cell = estimate.cell.to_ascii_lowercase();
            if parameters.contains_key(&cell)
                || est_map.contains_key(&cell)
                || declined_map.contains_key(&cell)
            {
                return Err(format!(
                    "{} estimates the mismatch of {}, which another mismatch varies already",
                    estimate.name, estimate.cell,
                ));
            }
            if estimate.scale.is_none() {
                declined_map.insert(cell, estimate.clone());
                continue;
            }
            parameters.insert(cell.clone(), vec![estimate.parameter.clone()]);
            parallel.insert(cell.clone(), estimate.parallel.clone());
            est_map.insert(cell, estimate.clone());
        }

        let extracted: HashMap<String, String> = pdk
            .capacitor_classes
            .iter()
            .filter(|c| !c.extracted_cell.is_empty())
            .map(|c| {
                (
                    c.extracted_cell.to_ascii_lowercase(),
                    c.cell.to_ascii_lowercase(),
                )
            })
            .collect();

        let mut pdk_subcircuits: HashSet<String> = body::vocabulary(Some(pdk.written()))?
            .subcircuits
            .keys()
            .map(|c| c.to_ascii_lowercase())
            .collect();
        for c in &pdk.simulation.mismatch_cells {
            pdk_subcircuits.insert(c.cell.to_ascii_lowercase());
        }

        Ok(Self {
            dealer,
            parameters,
            parallel,
            added,
            estimated: est_map,
            declined: declined_map,
            units,
            origins: HashMap::new(),
            extracted,
            pdk_subcircuits,
            mask: None,
        })
    }

    /// Deals mismatch only to the devices that `mask` selects
    /// ([`MismatchMask::selects`]), every device where it is none. A device
    /// that it leaves out keeps every check of its cell and unit, its `par`
    /// and its module's copies; only its draws and its `mm_<param>` go.
    pub fn masked(mut self, mask: Option<&'a MismatchMask>) -> Self {
        self.mask = mask;
        self
    }

    /// Whether the device at `device`, its path from the testbench, draws.
    pub fn selects(&self, device: &str) -> bool {
        self.mask.is_none_or(|mask| mask.selects(device))
    }

    /// Whether a device of `cell` deals instance parameters where it draws:
    /// a cell that varies, or one whose units the netlist counts (`par`).
    fn deals(&self, cell: &str) -> bool {
        let cell = cell.to_ascii_lowercase();
        self.parameters
            .get(&cell)
            .is_some_and(|found| !found.is_empty())
            || self.parallel.get(&cell).is_some_and(|par| !par.is_empty())
    }

    /// Whether `name` matches any PDK subcircuit cell name (case-insensitively,
    /// as SPICE folds subcircuit names).
    pub fn is_pdk_subcircuit(&self, name: &str) -> bool {
        self.pdk_subcircuits.contains(&name.to_ascii_lowercase())
    }

    pub fn varies(&self, cell: &str) -> bool {
        self.parameters.contains_key(&cell.to_ascii_lowercase())
    }

    /// Whether a device that an extracted netlist names `cell` varies.
    pub fn varies_extracted(&self, cell: &str) -> bool {
        let lower = cell.to_ascii_lowercase();
        let mapped = self
            .extracted
            .get(&lower)
            .map(String::as_str)
            .unwrap_or(&lower);
        self.varies(mapped)
    }

    /// Keeps in the dealer each estimate that the block declines whose cell a
    /// schematic module that the top places has a device of (`note_declined`);
    /// under a mask, one that a device that the mask selects is of, by the
    /// devices' paths ([`Mismatch::note_declined_placed`]).
    pub fn note_declined(&mut self, package: &Package) -> Result<(), String> {
        if self.declined.is_empty() {
            return Ok(());
        }
        if self.mask.is_some() {
            return self.note_declined_placed(package);
        }
        let modules: HashMap<&str, &Module> = package
            .modules
            .iter()
            .map(|m| (m.name.as_str(), m))
            .collect();
        let mut stack: Vec<&str> = vec![package.top.as_str()];
        let mut seen: HashSet<&str> = HashSet::new();
        while let Some(name) = stack.pop() {
            if !seen.insert(name) {
                continue;
            }
            let module = modules.get(name).ok_or_else(|| {
                if name == package.top {
                    format!("package has no top module {}", quoted(&package.top))
                } else {
                    format!("unknown module {}", quoted(name))
                }
            })?;
            let Some(module::Body::Netlist(netlist)) = &module.body else {
                continue;
            };
            for inst in &netlist.instances {
                stack.push(inst.module.as_str());
            }
            for device in &netlist.devices {
                if let Some((cell, _)) = spice_writer::device_units(device)? {
                    self.declined_unit(&cell);
                }
            }
        }
        Ok(())
    }

    /// As [`Mismatch::note_declined`] under a mask: each device of a
    /// schematic module at each of its paths from the testbench, of which
    /// the dealer keeps the estimates that the block declines of the devices
    /// that the mask selects.
    fn note_declined_placed(&mut self, package: &Package) -> Result<(), String> {
        let modules: HashMap<&str, &Module> = package
            .modules
            .iter()
            .map(|m| (m.name.as_str(), m))
            .collect();
        let top = modules
            .get(package.top.as_str())
            .ok_or_else(|| format!("package has no top module {}", quoted(&package.top)))?;
        self.note_declined_under(top, "", &modules, &mut Vec::new())
    }

    /// [`Mismatch::note_declined_placed`] of `module` at the path `prefix`
    /// (`DUT/X1/`), below the modules `above`.
    fn note_declined_under<'m>(
        &mut self,
        module: &'m Module,
        prefix: &str,
        modules: &HashMap<&str, &'m Module>,
        above: &mut Vec<&'m str>,
    ) -> Result<(), String> {
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            return Ok(());
        };
        if above.contains(&module.name.as_str()) {
            return Err(format!("{} places itself", quoted(&module.name)));
        }
        for device in &netlist.devices {
            if let Some((cell, _)) = spice_writer::device_units(device)?
                && self.selects(&format!("{prefix}{}", device.name))
            {
                self.declined_unit(&cell);
            }
        }
        above.push(module.name.as_str());
        for inst in &netlist.instances {
            let child = modules
                .get(inst.module.as_str())
                .ok_or_else(|| format!("unknown module {}", quoted(&inst.module)))?;
            self.note_declined_under(child, &format!("{prefix}{}/", inst.name), modules, above)?;
        }
        above.pop();
        Ok(())
    }

    /// Whether `cell` is of an estimate that the block declines, which the
    /// dealer then keeps that the circuit has a unit of (`declined_unit`).
    pub fn declined_unit(&mut self, cell: &str) -> bool {
        if let Some(estimate) = self.declined.get(&cell.to_ascii_lowercase()) {
            self.dealer.estimates.insert(estimate.name.clone());
            true
        } else {
            false
        }
    }
}

impl Sample for Mismatch<'_> {
    /// A device that the mask leaves out takes no draw, and writes no
    /// `mm_<param>`, which the mismatch models take as 0, and still its
    /// `par`; its cell's estimate and added mismatch aren't the sample's.
    fn params(&mut self, cell: &str, device: &str, indices: &[i32]) -> Result<String, String> {
        let cell_lower = cell.to_ascii_lowercase();
        let estimate = self.estimated.get(&cell_lower);
        let scale = estimate.and_then(|e| e.scale);
        let mut dealt = String::new();
        let selected = self.selects(device);
        if selected && let Some(params) = self.parameters.get(&cell_lower) {
            for parameter in params {
                let unit_ids: Vec<String> = indices
                    .iter()
                    .map(|&index| mismatch::unit(device, index, parameter))
                    .collect();
                let expr = self.dealer.deal(unit_ids, scale)?;
                dealt.push_str(&format!(" mm_{parameter}={expr}"));
            }
        }
        if selected && let Some(est) = estimate {
            self.dealer.estimates.insert(est.name.clone());
        }
        if selected && let Some(orig_cell) = self.added.get(&cell_lower) {
            self.dealer.added.insert(orig_cell.clone());
        }
        if let Some(par) = self.parallel.get(&cell_lower)
            && !par.is_empty()
        {
            dealt.push_str(&format!(" {par}={}", indices.len()));
        }
        Ok(dealt)
    }

    fn deal(
        &mut self,
        module: &str,
        written: &Body,
        cards: &mut [Vec<String>],
        prefix: &str,
    ) -> Result<(), String> {
        let origin = self
            .origins
            .get(module)
            .map(String::as_str)
            .unwrap_or(module);
        let Some(units) = self.units.get(origin) else {
            let varying: Vec<&str> = written
                .cards()
                .filter_map(|card| {
                    let name = card.name()?;
                    let cell = card.cell()?;
                    if name.starts_with('X') && self.varies_extracted(cell) {
                        Some(name)
                    } else {
                        None
                    }
                })
                .collect();
            if !varying.is_empty() {
                let sample: Vec<&str> = varying.iter().take(3).copied().collect();
                return Err(format!(
                    "{module} is simulated with mismatch, but without the units of its devices ({}, ...), which a Monte Carlo sample deals its random values by: they come from the block's layout generator (ledare/spec/dut/places/places.rs)",
                    sample.join(", "),
                ));
            }
            return Ok(());
        };
        let mut by_instance: HashMap<&str, &Unit> =
            units.iter().map(|u| (u.instance.as_str(), u)).collect();
        for (index, card) in written.cards().enumerate() {
            let Some(card_name) = card.name() else {
                continue;
            };
            let Some(unit) = by_instance.remove(card_name) else {
                continue;
            };
            let card_cell = card.cell().unwrap_or("");
            let cell_lower = card_cell.to_ascii_lowercase();
            let mapped = self
                .extracted
                .get(&cell_lower)
                .map(String::as_str)
                .unwrap_or(&cell_lower);
            if !card_name.starts_with('X') || mapped != unit.cell.to_ascii_lowercase() {
                return Err(format!(
                    "{module}: {card_name} is {card_cell}, but its unit is of {}, {}",
                    unit.device, unit.cell,
                ));
            }
            let full_device = format!("{prefix}{}", unit.device);
            let params = self.params(&unit.cell, &full_device, &[unit.index])?;
            // Whatever the mask selects: a unit of a cell that deals nothing
            // is of an estimate that the block declines, which the dealer
            // keeps of a device that the mask selects.
            if !self.deals(&unit.cell) {
                let declined = self.declined.contains_key(&unit.cell.to_ascii_lowercase());
                if !declined {
                    return Err(format!(
                        "{module}: {card_name}, a unit of {}, is of {}, which the PDK doesn't list as varying",
                        unit.device, unit.cell,
                    ));
                }
                if self.selects(&full_device) {
                    self.declined_unit(&unit.cell);
                }
            }
            cards[index].extend(params.split_whitespace().map(str::to_string));
        }
        if !by_instance.is_empty() {
            let mut missing: Vec<&str> = by_instance.keys().copied().collect();
            missing.sort_unstable();
            return Err(format!(
                "{module} has no device {}, which have units",
                missing.join(", "),
            ));
        }
        Ok(())
    }
}

/// Whether `module`, or a module it places, has devices of a cell that varies;
/// a module of cards may.
pub fn varies(
    module: &Module,
    modules: &HashMap<&str, &Module>,
    mismatch: &Mismatch<'_>,
) -> Result<bool, String> {
    let Some(module::Body::Netlist(netlist)) = &module.body else {
        return Ok(true);
    };
    for device in &netlist.devices {
        if let Some((cell, _)) = spice_writer::device_units(device)?
            && mismatch.varies(&cell)
        {
            return Ok(true);
        }
    }
    for inst in &netlist.instances {
        let child = modules
            .get(inst.module.as_str())
            .ok_or_else(|| format!("unknown module {}", quoted(&inst.module)))?;
        if varies(child, modules, mismatch)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Result of [`per_instance`]: the cloned package, each written module's
/// instance path (`"DUT/X1"`, `""` for top), and its original module name.
#[derive(Clone, Debug)]
pub struct PerInstanceResult {
    pub package: Package,
    pub paths: HashMap<String, String>,
    pub origins: HashMap<String, String>,
}

/// Clones every varying module placed at more than one instance path,
/// preserving exact post-order DFS traversal and Python dict insertion order:
/// `<module>__<path>` for `Body::Netlist` modules, and
/// `ledare_cards__<module>__<path>` for `Body::Cards` modules (whose
/// `ledare_cards__` prefix is rejected on PDK model `.subckt` definitions by
/// `ledare/toolbox/ngspice/models/models.py` so generated Cards clones cannot
/// shadow or duplicate any subcircuit defined by the model files).
pub fn per_instance(
    package: &Package,
    mismatch: &Mismatch<'_>,
) -> Result<PerInstanceResult, String> {
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let top = modules
        .get(package.top.as_str())
        .copied()
        .ok_or_else(|| format!("package has no top module {}", quoted(&package.top)))?;

    let mut count: HashMap<&str, usize> = HashMap::new();
    fn counted<'a>(
        module: &'a Module,
        modules: &HashMap<&'a str, &'a Module>,
        count: &mut HashMap<&'a str, usize>,
    ) -> Result<(), String> {
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            return Ok(());
        };
        for inst in &netlist.instances {
            *count.entry(inst.module.as_str()).or_insert(0) += 1;
            let child = modules
                .get(inst.module.as_str())
                .ok_or_else(|| format!("unknown module {}", quoted(&inst.module)))?;
            counted(child, modules, count)?;
        }
        Ok(())
    }
    counted(top, &modules, &mut count)?;

    let mut written_order: Vec<String> = Vec::new();
    let mut written_map: HashMap<String, Module> = HashMap::new();
    let mut paths: HashMap<String, String> = HashMap::new();
    let mut origins: HashMap<String, String> = HashMap::new();

    #[allow(clippy::too_many_arguments)]
    fn own(
        module: &Module,
        path: &str,
        modules: &HashMap<&str, &Module>,
        count: &HashMap<&str, usize>,
        mismatch: &Mismatch<'_>,
        written_order: &mut Vec<String>,
        written_map: &mut HashMap<String, Module>,
        paths: &mut HashMap<String, String>,
        origins: &mut HashMap<String, String>,
    ) -> Result<String, String> {
        if !path.is_empty() && !varies(module, modules, mismatch)? {
            return Ok(module.name.clone());
        }
        let mut name = module.name.clone();
        let placed_count = count.get(module.name.as_str()).copied().unwrap_or(0);
        if placed_count > 1 {
            let suffix = path.replace('/', "_");
            name = if matches!(module.body, Some(module::Body::Cards(_))) {
                format!("ledare_cards__{}__{suffix}", module.name)
            } else {
                format!("{}__{suffix}", module.name)
            };
            if modules.contains_key(name.as_str()) {
                return Err(format!(
                    "{} at {path} would be {name}, a module of the circuit",
                    module.name,
                ));
            }
            if mismatch.is_pdk_subcircuit(&name) {
                return Err(format!(
                    "{} at {path} would be {name}, a subcircuit of the PDK",
                    module.name,
                ));
            }
        }
        let mut copy = module.clone();
        copy.name = name.clone();
        if let Some(module::Body::Netlist(netlist)) = &mut copy.body {
            for inst in &mut netlist.instances {
                let inner = if path.is_empty() {
                    inst.name.clone()
                } else {
                    format!("{path}/{}", inst.name)
                };
                let child = modules
                    .get(inst.module.as_str())
                    .copied()
                    .ok_or_else(|| format!("unknown module {}", quoted(&inst.module)))?;
                inst.module = own(
                    child,
                    &inner,
                    modules,
                    count,
                    mismatch,
                    written_order,
                    written_map,
                    paths,
                    origins,
                )?;
            }
        }
        if written_map.contains_key(&name) {
            return Err(format!("{name} is written twice under mismatch"));
        }
        written_order.push(name.clone());
        written_map.insert(name.clone(), copy);
        paths.insert(name.clone(), path.to_string());
        origins.insert(name.clone(), module.name.clone());
        Ok(name)
    }

    own(
        top,
        "",
        &modules,
        &count,
        mismatch,
        &mut written_order,
        &mut written_map,
        &mut paths,
        &mut origins,
    )?;

    let mut result_modules: Vec<Module> =
        Vec::with_capacity(package.modules.len() + written_order.len());
    for module in &package.modules {
        if let Some(m) = written_map.remove(&module.name) {
            result_modules.push(m);
        } else if count.get(module.name.as_str()).copied().unwrap_or(0) <= 1
            || !varies(module, &modules, mismatch)?
        {
            result_modules.push(module.clone());
        }
    }
    for name in written_order {
        if let Some(m) = written_map.remove(&name) {
            result_modules.push(m);
        }
    }

    Ok(PerInstanceResult {
        package: Package {
            top: package.top.clone(),
            modules: result_modules,
            ..Default::default()
        },
        paths,
        origins,
    })
}

/// Whether `module`, or a module it places, has MOSFETs as far as its netlist
/// says (a module of cards says nothing).
pub fn has_mosfets(module: &Module, modules: &HashMap<&str, &Module>) -> Result<bool, String> {
    let Some(module::Body::Netlist(netlist)) = &module.body else {
        return Ok(false);
    };
    if netlist
        .devices
        .iter()
        .any(|d| matches!(d.kind, Some(device::Kind::Mosfet(_))))
    {
        return Ok(true);
    }
    for inst in &netlist.instances {
        let child = modules
            .get(inst.module.as_str())
            .ok_or_else(|| format!("unknown module {}", quoted(&inst.module)))?;
        if has_mosfets(child, modules)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Clones the MOSFET-bearing blocks placed by each placed module once per
/// instance (`<module>__X1`, `<module>__X1_X3`), preserving exact post-order
/// DFS traversal and insertion order, and strips paths from each copy's finger
/// places.
///
/// `places` is an ordered slice of `(module_name, places)` pairs matching
/// Python's dict insertion order so both cloned subcircuit emission order and
/// collision diagnostics are deterministic.
pub fn placed(
    package: &Package,
    places: &[(String, Vec<Place>)],
) -> Result<(Package, HashMap<String, Vec<Place>>), String> {
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let mut fingers: HashMap<String, Vec<Place>> = HashMap::new();
    let mut written_order: Vec<String> = Vec::new();
    let mut written_map: HashMap<String, Module> = HashMap::new();
    let mut copied: HashMap<String, (String, String)> = HashMap::new();

    #[allow(clippy::too_many_arguments)]
    fn unshared(
        root_name: &str,
        module: &Module,
        path: &str,
        modules: &HashMap<&str, &Module>,
        by_path: &mut HashMap<String, Vec<Place>>,
        copied: &mut HashMap<String, (String, String)>,
        written_order: &mut Vec<String>,
        written_map: &mut HashMap<String, Module>,
        fingers: &mut HashMap<String, Vec<Place>>,
    ) -> Result<Module, String> {
        let mut copy = module.clone();
        if let Some(module::Body::Netlist(netlist)) = &mut copy.body {
            for inst in &mut netlist.instances {
                let inner = if path.is_empty() {
                    inst.name.clone()
                } else {
                    format!("{path}/{}", inst.name)
                };
                let block = modules
                    .get(inst.module.as_str())
                    .copied()
                    .ok_or_else(|| format!("unknown module {}", quoted(&inst.module)))?;
                if !has_mosfets(block, modules)? {
                    continue;
                }
                let mut own = unshared(
                    root_name,
                    block,
                    &inner,
                    modules,
                    by_path,
                    copied,
                    written_order,
                    written_map,
                    fingers,
                )?;
                own.name = format!("{}__{}", block.name, inner.replace('/', "_"));
                if let Some((other, other_path)) = copied.get(&own.name) {
                    return Err(format!(
                        "{root_name} places {} as {inner}, and {other} as {other_path}: under a gradient both would be {}",
                        block.name, own.name,
                    ));
                }
                if modules.contains_key(own.name.as_str()) {
                    return Err(format!(
                        "{root_name} places {} as {inner}, which under a gradient would be {}, a module of the circuit",
                        block.name, own.name,
                    ));
                }
                copied.insert(own.name.clone(), (root_name.to_string(), inner.clone()));
                if !written_map.contains_key(&own.name) {
                    written_order.push(own.name.clone());
                }
                let own_name = own.name.clone();
                written_map.insert(own_name.clone(), own);
                fingers.insert(own_name.clone(), by_path.remove(&inner).unwrap_or_default());
                inst.module = own_name;
            }
        }
        Ok(copy)
    }

    for (name, placed_list) in places {
        let Some(&module) = modules.get(name.as_str()) else {
            return Err(format!(
                "the circuit has no module {name}, which has places"
            ));
        };
        if !matches!(&module.body, Some(module::Body::Netlist(_))) {
            fingers.insert(name.clone(), placed_list.clone());
            continue;
        }
        let mut by_path: HashMap<String, Vec<Place>> = HashMap::new();
        for place in placed_list {
            let (path, device) = match place.device.rsplit_once('/') {
                Some((p, d)) => (p.to_string(), d.to_string()),
                None => (String::new(), place.device.clone()),
            };
            let mut stripped = place.clone();
            stripped.device = device;
            by_path.entry(path).or_default().push(stripped);
        }
        let root_copy = unshared(
            name,
            module,
            "",
            &modules,
            &mut by_path,
            &mut copied,
            &mut written_order,
            &mut written_map,
            &mut fingers,
        )?;
        if !written_map.contains_key(name) {
            written_order.push(name.clone());
        }
        written_map.insert(name.clone(), root_copy);
        fingers.insert(name.clone(), by_path.remove("").unwrap_or_default());
        if !by_path.is_empty() {
            let mut missing: Vec<&str> = by_path.keys().map(String::as_str).collect();
            missing.sort_unstable();
            return Err(format!(
                "{name} places no block {} with MOSFETs, whose fingers have places",
                missing.join(", "),
            ));
        }
    }

    let mut result_modules: Vec<Module> =
        Vec::with_capacity(package.modules.len() + written_order.len());
    for module in &package.modules {
        result_modules.push(
            written_map
                .remove(&module.name)
                .unwrap_or_else(|| module.clone()),
        );
    }
    for name in written_order {
        if let Some(m) = written_map.remove(&name) {
            result_modules.push(m);
        }
    }

    Ok((
        Package {
            top: package.top.clone(),
            modules: result_modules,
            ..Default::default()
        },
        fingers,
    ))
}

/// Converts a decoded `CellDevices` protobuf into the lowercased cell-to-devices
/// lookup.
pub fn load_cell_devices(proto: &CellDevices) -> HashMap<String, Vec<String>> {
    proto
        .cells
        .iter()
        .map(|entry| (entry.cell.to_ascii_lowercase(), entry.devices.clone()))
        .collect()
}

/// The SPICE name and cell of each element or instance written by `module`'s
/// `lines`, `""` for a primitive SPICE element; for a module of cards,
/// only its `X` and `D` cards, never its parasitic `R` and `C`
/// cards.
pub fn lines_devices(
    module: &Module,
    lines: &[String],
    pdk: Option<&Process>,
    cache: Option<&mut SpiceCache>,
) -> Result<Vec<(String, String)>, String> {
    if let Some(module::Body::Cards(_)) = &module.body {
        let written = spice_writer::body_of(module, pdk.map(Process::written), cache)?;
        let mut out = Vec::new();
        for card in written.cards() {
            let Some(kind) = card.kind().map(|c| c.to_ascii_uppercase()) else {
                continue;
            };
            if kind == 'X' || kind == 'D' {
                let name = card.name().unwrap_or("").to_string();
                let cell = if kind == 'X' {
                    card.cell().unwrap_or("").to_string()
                } else {
                    String::new()
                };
                out.push((name, cell));
            }
        }
        return Ok(out);
    }
    let mut found = Vec::new();
    for line in lines {
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some(&first) = words.first() else {
            continue;
        };
        if first.starts_with('.') || first.starts_with('*') {
            continue;
        }
        if first.starts_with('X') || first.starts_with('x') {
            let cell = words
                .iter()
                .rev()
                .find(|w| !w.contains('='))
                .copied()
                .unwrap_or("");
            found.push((first.to_string(), cell.to_string()));
        } else {
            found.push((first.to_string(), String::new()));
        }
    }
    Ok(found)
}

/// Flattens the devices of `package` from each module's `written` device lines
/// (`lines_devices`) into ngspice's lowercased flat device
/// names.
pub fn flattened(
    package: &Package,
    written: &HashMap<String, Vec<(String, String)>>,
    cell_devices: &HashMap<String, Vec<String>>,
) -> Result<Vec<String>, String> {
    let subckts = spice_writer::subckt_names(package)?;
    let placed: HashMap<String, String> = subckts
        .into_iter()
        .map(|(module, subckt)| (subckt.to_ascii_lowercase(), module))
        .collect();
    let mut found: Vec<String> = Vec::new();

    fn walk(
        name: &str,
        path: &mut Vec<String>,
        visiting: &mut HashSet<String>,
        written: &HashMap<String, Vec<(String, String)>>,
        placed: &HashMap<String, String>,
        cell_devices: &HashMap<String, Vec<String>>,
        found: &mut Vec<String>,
    ) -> Result<(), String> {
        if !visiting.insert(name.to_string()) {
            return Err(format!("subcircuit {name} instantiates itself recursively"));
        }
        if let Some(entries) = written.get(name) {
            for (spice, cell) in entries {
                let is_x = spice.starts_with('X') || spice.starts_with('x');
                if is_x && let Some(sub_mod) = placed.get(&cell.to_ascii_lowercase()) {
                    path.push(spice.to_ascii_lowercase());
                    walk(
                        sub_mod,
                        path,
                        visiting,
                        written,
                        placed,
                        cell_devices,
                        found,
                    )?;
                    path.pop();
                } else if is_x {
                    // The devices of a PDK's cell, inside the instances and the
                    // cell's own, by ngspice's flat names (`deck_words::flat`).
                    let mut within = path.clone();
                    within.push(spice.to_ascii_lowercase());
                    if let Some(devs) = cell_devices.get(&cell.to_ascii_lowercase()) {
                        for d in devs.iter().filter(|d| !d.is_empty()) {
                            found.push(deck_words::flat(d, &within));
                        }
                    }
                } else if path.is_empty() || !spice.is_empty() {
                    found.push(deck_words::flat(spice, path.as_slice()));
                }
            }
        }
        visiting.remove(name);
        Ok(())
    }

    let mut path = Vec::new();
    let mut visiting = HashSet::new();
    walk(
        &package.top,
        &mut path,
        &mut visiting,
        written,
        &placed,
        cell_devices,
        &mut found,
    )?;
    Ok(found)
}

/// How many times the circuit of `package` places each of its modules, its top
/// once.
pub fn placements(package: &Package) -> Result<HashMap<String, usize>, String> {
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let mut placed: HashMap<String, usize> = HashMap::new();

    fn place(
        name: &str,
        times: usize,
        modules: &HashMap<&str, &Module>,
        placed: &mut HashMap<String, usize>,
    ) -> Result<(), String> {
        *placed.entry(name.to_string()).or_insert(0) += times;
        let module = modules
            .get(name)
            .ok_or_else(|| format!("unknown module {}", quoted(name)))?;
        if let Some(module::Body::Netlist(netlist)) = &module.body {
            for inst in &netlist.instances {
                place(&inst.module, times, modules, placed)?;
            }
        }
        Ok(())
    }

    place(&package.top, 1, &modules, &mut placed)?;
    Ok(placed)
}

/// Optional inputs and output sinks for [`circuit`].
#[derive(Default)]
pub struct CircuitContext<'a> {
    pub gradient: Option<&'a Gradient>,
    pub places: Option<&'a [(String, Vec<Place>)]>,
    pub dealer: Option<&'a mut Dealer>,
    pub units: Option<&'a HashMap<String, Vec<Unit>>>,
    pub estimated: &'a [Estimated],
    /// Which devices a Monte Carlo sample deals mismatch to, every device
    /// of a cell that varies where it is none.
    pub mask: Option<&'a MismatchMask>,
    pub stress_scales: Option<&'a HashMap<String, f64>>,
    pub stressed: Option<&'a mut Vec<Stressed>>,
    pub counted: Option<&'a mut Vec<Mosfets>>,
    pub devices: Option<&'a mut Vec<String>>,
    pub cell_devices: Option<&'a HashMap<String, Vec<String>>>,
    pub cache: Option<&'a mut SpiceCache>,
}

/// The SPICE text of a package's circuit: subcircuits, then the top
/// module.
pub fn circuit(
    package: &Package,
    pdk: Option<&Process>,
    ctx: &mut CircuitContext<'_>,
) -> Result<String, String> {
    let mut package = package.clone();
    let mut fingers: HashMap<String, Vec<Place>> = HashMap::new();
    let mut scales: HashMap<String, f64> = ctx.stress_scales.cloned().unwrap_or_default();

    if ctx.gradient.is_some() {
        let (placed_pkg, placed_fingers) = placed(&package, ctx.places.unwrap_or(&[]))?;
        package = placed_pkg;
        fingers = placed_fingers;
    }

    let empty_units: HashMap<String, Vec<Unit>> = HashMap::new();
    let mut mismatch_state: Option<Mismatch<'_>> = None;
    let mut paths: HashMap<String, String> = HashMap::new();
    let mut orphan_scales: HashSet<String> = HashSet::new();
    if let Some(dealer) = ctx.dealer.as_deref_mut() {
        let Some(pdk) = pdk else {
            return Err("a Monte Carlo sample needs a PDK".to_string());
        };
        let input_modules: HashSet<String> =
            package.modules.iter().map(|m| m.name.clone()).collect();
        let cards_modules: HashSet<String> = package
            .modules
            .iter()
            .filter(|m| matches!(m.body, Some(module::Body::Cards(_))))
            .map(|m| m.name.clone())
            .collect();
        let mut mm = Mismatch::new(
            dealer,
            pdk,
            ctx.units.unwrap_or(&empty_units),
            ctx.estimated,
        )?
        .masked(ctx.mask);
        mm.note_declined(&package)?;
        let inst = per_instance(&package, &mm)?;
        package = inst.package;
        paths = inst.paths;
        let remaining: HashSet<&str> = package.modules.iter().map(|m| m.name.as_str()).collect();
        for key in scales.keys() {
            if !input_modules.contains(key) {
                orphan_scales.insert(key.clone());
            }
        }
        for key in &orphan_scales {
            scales.remove(key);
        }
        let mut moved_scales: HashMap<String, f64> = HashMap::new();
        let mut replaced_cards: Vec<String> = Vec::new();
        for (name, original) in &inst.origins {
            if !fingers.contains_key(name)
                && let Some(orig_f) = fingers.get(original).cloned()
            {
                fingers.insert(name.clone(), orig_f);
            }
            if name != original
                && let Some(&orig_s) = scales.get(original)
            {
                moved_scales.insert(name.clone(), orig_s);
                if cards_modules.contains(original) && !remaining.contains(original.as_str()) {
                    replaced_cards.push(original.clone());
                }
            }
        }
        for original in replaced_cards {
            scales.remove(&original);
        }
        scales.extend(moved_scales);
        mm.origins = inst.origins;
        mismatch_state = Some(mm);
    }

    let ports: HashMap<String, Vec<String>> = package
        .modules
        .iter()
        .map(|m| {
            (
                m.name.clone(),
                m.ports.iter().map(|p| p.name.clone()).collect(),
            )
        })
        .collect();
    let subckts = spice_writer::subckt_names(&package)?;
    let Some(top) = package.modules.iter().find(|m| m.name == package.top) else {
        return Err(format!(
            "package has no top module {}",
            quoted(&package.top)
        ));
    };
    if top.kind.as_known() != Some(module::Kind::TESTBENCH) {
        return Err(format!("top module {} is not a testbench", top.name));
    }

    let mut lines: Vec<String> = Vec::new();
    let mut each: HashMap<String, Mosfets> = HashMap::new();
    let mut written: HashMap<String, Vec<(String, String)>> = HashMap::new();

    for module in &package.modules {
        if module.name == package.top {
            continue;
        }
        let path = paths.get(&module.name).map(String::as_str).unwrap_or("");
        let mod_mm: Option<&mut dyn Sample> = if paths.contains_key(&module.name) {
            mismatch_state.as_mut().map(|m| m as &mut dyn Sample)
        } else {
            None
        };
        let mut mod_ctx = ModuleLinesContext {
            fingers: fingers.get(&module.name).map(Vec::as_slice),
            gradient: ctx.gradient,
            mismatch: mod_mm,
            path,
            stress_scale: scales.remove(&module.name),
            stressed: ctx.stressed.as_deref_mut(),
            counted: Some(&mut each),
            cache: ctx.cache.as_deref_mut(),
        };
        let own = spice_writer::module_lines(
            module,
            pdk.map(Process::written),
            &ports,
            &subckts,
            false,
            &mut mod_ctx,
        )?;
        lines.extend(own.iter().cloned());
        lines.push(String::new());
        if ctx.devices.is_some() {
            written.insert(
                module.name.clone(),
                lines_devices(module, &own, pdk, ctx.cache.as_deref_mut())?,
            );
        }
    }

    if !scales.is_empty() || !orphan_scales.is_empty() {
        let mut extra: Vec<&str> = scales
            .keys()
            .chain(orphan_scales.iter())
            .map(String::as_str)
            .collect();
        extra.sort_unstable();
        extra.dedup();
        return Err(format!(
            "the circuit has no module of cards {}, which has a scale of the estimate of the stress",
            extra.join(", "),
        ));
    }

    let mut top_ctx = ModuleLinesContext {
        fingers: fingers.get(&top.name).map(Vec::as_slice),
        gradient: ctx.gradient,
        mismatch: mismatch_state.as_mut().map(|m| m as &mut dyn Sample),
        path: "",
        stress_scale: None,
        stressed: None,
        counted: Some(&mut each),
        cache: ctx.cache.as_deref_mut(),
    };
    let own = spice_writer::module_lines(
        top,
        pdk.map(Process::written),
        &ports,
        &subckts,
        true,
        &mut top_ctx,
    )?;
    lines.extend(own.iter().cloned());

    // `only` that selects no device of a cell that varies would deal nothing,
    // as `none` does.
    if let Some(mm) = &mismatch_state
        && let Some(mask) = mm.mask
        && mask.is_only()
        && mm.dealer.draws.is_empty()
    {
        return Err(format!(
            "a mismatch mask's only, {}, selects no device of a cell that varies: a sample in \
             which no device draws is none",
            mask.paths().join(", ")
        ));
    }

    if let Some(out_devices) = ctx.devices.as_deref_mut() {
        written.insert(
            top.name.clone(),
            lines_devices(top, &own, pdk, ctx.cache.as_deref_mut())?,
        );
        let empty_cd: HashMap<String, Vec<String>> = HashMap::new();
        out_devices.extend(flattened(
            &package,
            &written,
            ctx.cell_devices.unwrap_or(&empty_cd),
        )?);
    }

    if let Some(out_counted) = ctx.counted.as_deref_mut() {
        let placed_counts = placements(&package)?;
        let instances: usize = each
            .iter()
            .map(|(name, found)| found.instances * placed_counts.get(name).copied().unwrap_or(0))
            .sum();
        let fingers_count: usize = each
            .iter()
            .map(|(name, found)| found.fingers * placed_counts.get(name).copied().unwrap_or(0))
            .sum();
        out_counted.push(Mosfets {
            instances,
            fingers: fingers_count,
        });
    }

    Ok(format!("{}\n", lines.join("\n")))
}
