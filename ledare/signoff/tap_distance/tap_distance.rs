// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tap distance's check of a finished cell (docs/proposals/done/
//! signoff.md, "Latch-up: the tap distance by its context"): each
//! transistor's diffusion held to what the PDK's rules allow it at its
//! space to an n-well, as the crate `taps` measures it, in the sign-off
//! report's findings. The sign-off program runs it on a cell's fingers and
//! taps (signoff/cells, `Cells::tap_distance`); its tests of cells read this
//! package's fixtures (tap_distance_fixtures_test.rs; proposals/done/
//! layout_in_rust.md, step 15j).
//!
//! The cell is read flat, the cells that it places with it, so that every
//! tap counts: the rows' tap rows and resistors' taps, its own and its
//! children's. A transistor's diffusion is the run of each of its fingers,
//! which the fingers that share it share; its item is the device, by its
//! path, as the matching test names a placed block's group
//! (`signoff_items::flat_device`: "M3", "XC:M3"), a dummy that the cell
//! reports ("dummy1") among them, the worst of its runs; its `devices` the
//! device, so that the sign-off view can show it, but a dummy that a cell
//! reports and the circuit doesn't have, which no view of the circuit's
//! devices names (`findings_of`). A run is held to
//! the least that any of its devices' classes allows, and of classes that
//! allow as little, the first by name (`least`), as commit 064b0b25e broke the tie.
//! The descriptor's answer says what it holds a run to: its figures, each
//! class's rules by the run's space to an n-well; a hazard that a deck
//! answers is DRC's, and one that is unchecked the report lists without a
//! finding. The measure of a run is the caller's (`findings`' `measure`):
//! the crate `taps`' `measure` of the cell's taps.
//!
//! The devices' classes come from the circuit and the dummies that each
//! cell reports (`classes`), read from what each cell records (`Cells`),
//! with a stack of its own.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use circuit::modules::Modules;
use circuit_rust_proto::ledare::{Package, device, module};
use geometry::Rect;
use report_rust_proto::ledare::SignoffFinding;
use signoff_items::{Cycle, ROOT, Walk};

/// The hazard's field in the catalogue.
pub const HAZARD: &str = "tap_distance";

/// A finger as the check reads it: the path of the instances that place
/// its cell, as `Cell.flat` joins them, its device and its diffusion's run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finger {
    pub path: String,
    pub device: String,
    pub diffusion: Rect,
}

/// How far a run's furthest point is from its taps, and where, and what
/// the rules allow it (the old taps.py's `Measured`): the space to an n-well and
/// its reach, where a rule of its class steps by it.
#[derive(Clone, Debug, PartialEq)]
pub struct Measured {
    pub distance: f64,
    pub x: f64,
    pub y: f64,
    pub limit: i64,
    pub well_space: Option<f64>,
    pub within: Option<i64>,
}

/// What a cell records of the devices that the check reads: its name, its
/// module's, the dummies that it reports, each by its name with its class,
/// and the cells that it places, each by its instance's name and the
/// index of its cell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    pub name: String,
    pub dummies: Vec<(String, String)>,
    pub instances: Vec<(String, usize)>,
}

/// A layout's cells, the top's first, each placed cell once, by its index.
pub type Cells = [Cell];

/// Why the check can't measure a cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error<E> {
    /// A finger of a device that neither the circuit nor a cell's dummies
    /// name, by its path and its name, where the Python's
    /// `classes[path, device]` raised a `KeyError`.
    Missing(String, String),
    /// A limit of 0, where the Python's ratio raised a
    /// `ZeroDivisionError`.
    ZeroDivision,
    /// The measure's own error, as the caller's measure raised it.
    Measure(E),
}

/// The devices of the cells and the cells that they place that the check
/// reads (`devices`): each one's class (`classes`), and the dummies that
/// the cells report and the circuit doesn't have, by their items' names
/// (`signoff_items::flat_device`: "dummy1", "XC:dummy1").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Devices {
    pub classes: HashMap<(String, String), String>,
    pub drawn: HashSet<String>,
}

/// The device class of each MOSFET of the cells and the cells that they
/// place, and of each dummy that they report, by its path as `Cell.flat`
/// names it and its name: of a cell whose module the circuit has, its
/// MOSFETs', then its dummies', each name's last; a [`Cycle`] of a cell
/// placed within itself.
pub fn classes(
    cells: &Cells,
    package: &Package,
) -> Result<HashMap<(String, String), String>, Cycle> {
    devices(cells, package).map(|d| d.classes)
}

/// The classes of `classes`, and the dummies that the cells report whose
/// names no MOSFET of their cell's module in the circuit has: a dummy that
/// a cell draws, which no view of the circuit's devices names.
pub fn devices(cells: &Cells, package: &Package) -> Result<Devices, Cycle> {
    let modules = Modules::of(package);
    let mut found = Devices::default();
    if cells.is_empty() {
        return Ok(found);
    }
    let mut walk: Walk<'_, usize, (usize, usize)> = Walk::new((0, ROOT));
    while let Some((index, at)) = walk.visit() {
        walk.enter(index, at)?;
        let placed = &cells[index];
        let netlist = match modules.get(&placed.name).map(|m| &m.body) {
            Some(Some(module::Body::Netlist(netlist))) => Some(netlist),
            _ => None,
        };
        let mosfets: Vec<(&str, &str)> = netlist
            .into_iter()
            .flat_map(|n| &n.devices)
            .filter_map(|d| match &d.kind {
                Some(device::Kind::Mosfet(m)) => Some((d.name.as_str(), m.device_class.as_str())),
                _ => None,
            })
            .collect();
        if !mosfets.is_empty() || !placed.dummies.is_empty() {
            let path = walk.path(at).join("/");
            let circuits: HashSet<&str> = mosfets.iter().map(|(name, _)| *name).collect();
            for (name, _) in &placed.dummies {
                if !circuits.contains(name.as_str()) {
                    found.drawn.insert(signoff_items::flat_device(&path, name));
                }
            }
            let dummies = placed.dummies.iter().map(|(n, c)| (n.as_str(), c.as_str()));
            for (name, class) in mosfets.into_iter().chain(dummies) {
                found
                    .classes
                    .insert((path.clone(), name.to_owned()), class.to_owned());
            }
        }
        for (name, child) in placed.instances.iter().rev() {
            let inner = walk.place(at, name.as_str());
            walk.push((*child, inner));
        }
    }
    Ok(found)
}

/// What holds `run`, whose devices are of `classes` and share its oxide:
/// the least that any of their classes allows, and of classes that allow
/// as little, the first by name, so that the report doesn't hang on a
/// set's order. Each class is measured, in their names' order, as the
/// Python measured them before it took the least.
fn least<E>(
    run: &Rect,
    classes: &BTreeSet<&str>,
    measure: &mut impl FnMut(&Rect, &str) -> Result<Measured, E>,
) -> Result<Measured, E> {
    let mut least: Option<Measured> = None;
    for class in classes {
        let measured = measure(run, class)?;
        if least.as_ref().is_none_or(|l| measured.limit < l.limit) {
            least = Some(measured);
        }
    }
    Ok(least.expect("a run has a device"))
}

/// The tap distance's findings of the fingers `fingers` of a finished cell,
/// whose devices' classes are `classes` (`classes`): each device
/// whose diffusion is further from its taps than the PDK's rules allow,
/// worst first, or, where none is, the one that comes nearest; none where
/// the cell has no transistor. Each run is measured by `measure`, of its
/// diffusion and a device class, which the caller's error may refuse; the
/// findings take the hazard's `source` and `guideline`.
pub fn findings<E>(
    fingers: &[Finger],
    classes: &HashMap<(String, String), String>,
    measure: impl FnMut(&Rect, &str) -> Result<Measured, E>,
    source: &str,
    guideline: bool,
) -> Result<Vec<SignoffFinding>, Error<E>> {
    findings_of(
        fingers,
        classes,
        &HashSet::new(),
        measure,
        source,
        guideline,
    )
}

/// `findings`, where some of the fingers' devices are `drawn`
/// (`Devices.drawn`): dummies that a cell draws and the circuit doesn't
/// have. A finding is of its item's device (`devices`), so that the
/// sign-off view can show it, but for such a dummy, which its item names
/// and its `devices` doesn't, as they name the circuit's devices, which are
/// all that a view of the layout's devices knows; a finding of one has its
/// point alone.
pub fn findings_of<E>(
    fingers: &[Finger],
    classes: &HashMap<(String, String), String>,
    drawn: &HashSet<String>,
    mut measure: impl FnMut(&Rect, &str) -> Result<Measured, E>,
    source: &str,
    guideline: bool,
) -> Result<Vec<SignoffFinding>, Error<E>> {
    if fingers.is_empty() {
        return Ok(Vec::new());
    }
    let mut runs: BTreeMap<Rect, BTreeSet<(String, &str)>> = BTreeMap::new();
    for finger in fingers {
        let class = classes
            .get(&(finger.path.clone(), finger.device.clone()))
            .ok_or_else(|| Error::Missing(finger.path.clone(), finger.device.clone()))?;
        runs.entry(finger.diffusion).or_default().insert((
            signoff_items::flat_device(&finger.path, &finger.device),
            class.as_str(),
        ));
    }
    let mut worst: HashMap<String, (f64, Measured)> = HashMap::new();
    for (run, devices) in &runs {
        let held: BTreeSet<&str> = devices.iter().map(|(_, class)| *class).collect();
        let measured = least(run, &held, &mut measure).map_err(Error::Measure)?;
        if measured.limit == 0 {
            return Err(Error::ZeroDivision);
        }
        let ratio = measured.distance / measured.limit as f64;
        for (name, _) in devices {
            let worse = worst.get(name).is_none_or(|(held, _)| ratio > *held);
            if worse {
                worst.insert(name.clone(), (ratio, measured.clone()));
            }
        }
    }
    let mut ranked: Vec<(String, (f64, Measured))> = worst.into_iter().collect();
    // By ratio, the greatest first, as Python's -ratio sorts it, a NaN's
    // order its; then by name.
    ranked.sort_by(|(a, (ra, _)), (b, (rb, _))| {
        (-ra)
            .partial_cmp(&-rb)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.cmp(b))
    });
    let falling: Vec<_> = ranked
        .iter()
        .filter(|(_, (ratio, _))| *ratio > 1.0)
        .collect();
    let chosen: Vec<_> = if falling.is_empty() {
        ranked.iter().take(1).collect()
    } else {
        falling
    };
    Ok(chosen
        .into_iter()
        .map(|(name, (ratio, measured))| {
            let devices = if drawn.contains(name) {
                Vec::new()
            } else {
                vec![name.clone()]
            };
            SignoffFinding {
                devices,
                ..finding(name, *ratio, measured, source, guideline)
            }
        })
        .collect())
}

fn finding(
    item: &str,
    ratio: f64,
    measured: &Measured,
    source: &str,
    guideline: bool,
) -> SignoffFinding {
    let context = match (measured.well_space, measured.within) {
        (Some(space), Some(within)) => taps::describe_space(space, within),
        _ => String::new(),
    };
    SignoffFinding {
        hazard: HAZARD.to_owned(),
        item: item.to_owned(),
        x_um: Some(measured.x / 1000.0),
        y_um: Some(measured.y / 1000.0),
        value: measured.distance / 1000.0,
        limit: python_format::true_divide(measured.limit, 1000),
        ratio,
        unit: "um".to_owned(),
        source: source.to_owned(),
        guideline,
        context,
        well_space_um: measured.well_space.map(|space| space / 1000.0),
        ..Default::default()
    }
}

#[cfg(test)]
#[path = "tap_distance_tests.rs"]
mod tests;
