// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A layout's MOSFET fingers, as fingers.py's `fingers` gives them, of the
//! cells' message read as a tree (`cell_tree::Tree`): the shapes that the
//! crate `fingers` recognises them by, read of the cell flat as `Cell.flat`
//! gives them, its placed cells as `Cell.walk` gives them, each with the
//! dummies that its cell reports and the fingers that it records drawing,
//! where it stands (placed_passives.rs's `Walk`), the circuit's MOSFETs by
//! module, and the MOSFET classes of the PDK's layout rules, as
//! core_extension.rs's `fingers_reading` hands them to the crate from the
//! Python's objects. The sign-off checks' cells (cells.rs) and the
//! electromigration check (electromigration/check.rs) read them so.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use cell_rust_proto::ledare::Shape;
use cell_tree::{Overflow, Tree};
use circuit_rust_proto::ledare::{Device, Module, Mosfet, Package, device, module};
use fingers::Classes;
pub use fingers::Found;
use geometry::Rect;
use pdk_rust_proto::ledare::LayoutRules;
use placed_passives::Walk;

/// Channels of a cell that aren't fingers of one device, or devices with
/// other than their fingers in the cell, as fingers.py's FingerError gives
/// them: the top's name and every problem (`fingers::recognised`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FingerError {
    pub cell: String,
    pub problems: Vec<String>,
}

impl fmt::Display for FingerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: its fingers aren't the schematic's MOSFETs':\n  {}",
            self.cell,
            self.problems.join("\n  ")
        )
    }
}

/// Why a tree's fingers weren't found: a shape moved past 64 bits as the
/// cell was read flat, or fingers that aren't the circuit's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Overflow,
    Fingers(FingerError),
}

/// A shape of the cell flat that the recognition reads, of its layers
/// alone (`fingers_reading::FlatShape`): its place among the cell's every
/// shape flat, as `Cell.flat` gives them, by which a finger names its
/// source's and its drain's diffusion; its path; its layer; its rectangle;
/// and the net of diffusion and poly and the scope of diffusion, else "".
pub struct FlatShape {
    pub index: usize,
    pub path: Arc<str>,
    pub layer: Cow<'static, str>,
    pub rect: Rect,
    pub net: String,
    pub scope: String,
}

impl FlatShape {
    /// The shape at `index` among the cell's flat ones, of `path`, on a
    /// layer that the recognition reads (`reads_layer`), at `rect`, as
    /// `message` draws it.
    pub fn of(index: usize, path: Arc<str>, rect: Rect, message: &Shape) -> Self {
        let layer = message.layer.as_str();
        FlatShape {
            index,
            path,
            rect,
            // The nets of diffusion and poly, and the scopes of diffusion,
            // are read; no other.
            net: if matches!(layer, "diff" | "poly") {
                message.net.clone()
            } else {
                String::new()
            },
            scope: if layer == "diff" {
                message.scope.clone()
            } else {
                String::new()
            },
            layer: (LAYERS.iter().find(|l| **l == layer))
                .map_or_else(|| Cow::Owned(layer.to_owned()), |l| Cow::Borrowed(*l)),
        }
    }
}

/// The layers that the recognition reads, of every PDK: diffusion, poly, the
/// n-wells and the implants.
const LAYERS: [&str; 5] = ["diff", "poly", "nwell", "nplus", "pplus"];

/// Whether the recognition reads a shape on `layer`: diffusion, poly, an
/// n-well, an implant or a marker of `classes`.
pub fn reads_layer(layer: &str, classes: &Classes<'_>) -> bool {
    LAYERS.contains(&layer) || classes.marks(layer)
}

/// The fingers of `tree`'s top cell, whose circuit is `package`, on the
/// PDK's layout `rules`, as fingers.py's `fingers` gives them: its shapes
/// read flat, each path held once for the shapes that follow it in a row.
pub fn of_tree(tree: &Tree, package: &Package, rules: &LayoutRules) -> Result<Vec<Found>, Refused> {
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    of_tree_with_modules(tree, &modules, rules)
}

/// As [`of_tree`], reading the circuit's modules from `modules`, a map by
/// name holding the last module of each name in the package, and cloning
/// only the MOSFETs of modules placed in `tree`.
pub fn of_tree_with_modules(
    tree: &Tree,
    modules: &HashMap<&str, &Module>,
    rules: &LayoutRules,
) -> Result<Vec<Found>, Refused> {
    let classes = Classes::of(rules);
    let mut held = Vec::new();
    let mut last: Option<(std::rc::Rc<str>, Arc<str>)> = None;
    for (index, shape) in tree.flat(0).enumerate() {
        let shape = shape.map_err(|Overflow| Refused::Overflow)?;
        let message = shape.message(tree);
        if !reads_layer(&message.layer, &classes) {
            continue;
        }
        let path = match &last {
            Some((of, path)) if **of == *shape.path => path.clone(),
            _ => {
                let path: Arc<str> = Arc::from(&*shape.path);
                last = Some((shape.path.clone(), path.clone()));
                path
            }
        };
        held.push(FlatShape::of(index, path, shape.rect, message));
    }
    recognised_with_modules(tree, modules, &held, &classes)
}

/// The fingers of `tree`'s top cell, whose circuit is `package`, of
/// `held`, the shapes that the recognition reads, and the PDK's MOSFET
/// `classes` (`fingers::recognised`): each finger's diffusions by their
/// places among the cell's every shape.
pub fn recognised(
    tree: &Tree,
    package: &Package,
    held: &[FlatShape],
    classes: &Classes<'_>,
) -> Result<Vec<Found>, Refused> {
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    recognised_with_modules(tree, &modules, held, classes)
}

/// As [`recognised`], reading the circuit's modules from `modules`, a map
/// by name holding the last module of each name in the package, and cloning
/// only the MOSFETs of modules placed in `tree`.
pub fn recognised_with_modules(
    tree: &Tree,
    modules: &HashMap<&str, &Module>,
    held: &[FlatShape],
    classes: &Classes<'_>,
) -> Result<Vec<Found>, Refused> {
    let flat: Vec<fingers::Flat<'_>> = held
        .iter()
        .map(|s| fingers::Flat {
            path: &s.path,
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
            scope: &s.scope,
        })
        .collect();
    // Those drawn elsewhere, whose fingers aren't known, are left out.
    let walked = Walk::of(tree);
    let walk = (walked.placements().iter())
        .map(|placement| {
            // Where it stands is looked up for a cell that records some alone.
            let fingers = if tree.geometry(placement.cell).fingers.is_empty() {
                Vec::new()
            } else {
                walked.fingers(placement, &walked.transform(placement)?)?
            };
            Ok(fingers::Placed {
                path: &placement.path,
                name: tree.name(placement.cell),
                external: false,
                dummies: dummies(tree, placement.cell),
                fingers,
            })
        })
        .collect::<Result<Vec<_>, Overflow>>()
        .map_err(|Overflow| Refused::Overflow)?;
    let mut seen: HashSet<&str> = HashSet::new();
    let mut placed_modules: Vec<(&str, Vec<(String, Mosfet)>)> = Vec::new();
    for placed in &walk {
        if !seen.insert(placed.name) {
            continue;
        }
        if let Some(module) = modules.get(placed.name) {
            placed_modules.push((module.name.as_str(), mosfets_of(module)));
        }
    }
    let mut found =
        fingers::recognised(&flat, &walk, &placed_modules, classes).map_err(|problems| {
            Refused::Fingers(FingerError {
                cell: tree.name(0).to_string(),
                problems,
            })
        })?;
    for finger in &mut found {
        finger.source_diffusion = held[finger.source_diffusion].index;
        finger.drain_diffusion = held[finger.drain_diffusion].index;
    }
    Ok(found)
}

/// The dummies that the cell made at `at` reports, each its name and its
/// MOSFET, in its order (`Cell.dummies`); the tree refused a dummy that
/// isn't a MOSFET.
pub fn dummies(tree: &Tree, at: usize) -> Vec<(String, Mosfet)> {
    tree.geometry(at)
        .dummies
        .iter()
        .map(|d| {
            let mosfet = match &d.kind {
                Some(device::Kind::Mosfet(m)) => (**m).clone(),
                _ => Mosfet::default(),
            };
            (d.name.clone(), mosfet)
        })
        .collect()
}

/// The dummies that `tree` and the cells placed in it report ([`dummies`]),
/// by module name, as dummies.py's `by_module` gives them.
pub fn dummies_by_module(tree: &Tree) -> HashMap<String, Vec<Device>> {
    let mut found = HashMap::new();
    for at in 0..tree.cells().len() {
        let devices: Vec<Device> = (dummies(tree, at).into_iter())
            .map(|(name, mosfet)| Device {
                name,
                kind: Some(device::Kind::Mosfet(Box::new(mosfet))),
                ..Default::default()
            })
            .collect();
        if !devices.is_empty() {
            found.insert(tree.name(at).to_string(), devices);
        }
    }
    found
}

#[cfg(test)]
thread_local! {
    /// How many modules' MOSFET lists `mosfets_of` has cloned on this
    /// thread, which a test counts.
    pub(crate) static CLONED_MODULES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `module`'s MOSFETs, by name, in its devices' order.
fn mosfets_of(module: &Module) -> Vec<(String, Mosfet)> {
    #[cfg(test)]
    CLONED_MODULES.with(|c| c.set(c.get() + 1));
    match &module.body {
        Some(module::Body::Netlist(netlist)) => netlist
            .devices
            .iter()
            .filter_map(|d| match &d.kind {
                Some(device::Kind::Mosfet(mosfet)) => Some((d.name.clone(), (**mosfet).clone())),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Each module of `package`, its name and its MOSFETs, by name, in its
/// devices' order, as fingers.py hands them to the crate.
pub fn modules(package: &Package) -> Vec<(&str, Vec<(String, Mosfet)>)> {
    package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), mosfets_of(m)))
        .collect()
}

#[cfg(test)]
#[path = "tree_fingers_tests.rs"]
mod tests;
