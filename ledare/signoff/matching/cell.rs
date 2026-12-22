// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matching check's reading of a cell, as its rules see it
//! (matching_measures.py's `Measured`), of the cells' message as a tree
//! (`cell_tree::Tree`), with no Python (proposals/done/layout_in_rust.md, step
//! 16g): its fingers (the crate `tree_fingers`), its resistors' strips and
//! capacitors' plates where the PDK's layout rules are given (the sign-off
//! cells' `passive_units_of`), its dummies, its shapes by kind, each
//! conductor's net as the cell names it (`cell_tree::Nets`) and its drawing,
//! and, where the PDK's rules are given for it, the cell read flat and where
//! each device's terminals enter its nets (the electromigration check's
//! `Flat` and `inlets_holding`), which the same wiring reads, crossed to its
//! crate (wiring.rs) when a group first asks for it (`Pending::crossed`).
//! What it reads, it reads in the Python's order, and refuses as the Python
//! refused: the fingers, then the units, then the cell flat and its inlets.
//! A cell's devices alone, read by themselves, are local.rs's.

use std::collections::{HashMap, HashSet};

use cell_tree::{Nets, Tree};
use circuit_rust_proto::ledare::{Module, Package, device, module};
use matching_measures::wiring::{Inlet, Wiring};
use matching_measures::{Axis, Edge, Finger, Kind, Measured, Shape, Side, Unit};
use pdk_rust_proto::ledare::{LayoutRules, Pdk};
use tech::Tech;

#[path = "frame.rs"]
pub mod frame;
#[path = "local.rs"]
pub mod local;

/// The layer of a transistor's diffusion, its source and drain with a net,
/// its channel without (cell.proto).
const DIFFUSION: &str = "diff";

/// The rules that read each part of the cell, which crosses to the crate
/// only for a cell whose groups ask for one of them (matching_measures.py's
/// `READS_OTHERS` and the rest).
const READS_OTHERS: &str = matching_measures::COMPACTNESS;
const READS_UNDER: &str = matching_measures::NO_UNRELATED;
const READS_CONTACTS: &str = matching_measures::SAME_CONTACTS;
const READS_WELLS: &str = matching_measures::SAME_WELL_EDGES;

/// A group that the cell's measures hold (matching_measures.py's `Asked`):
/// its path in the cell, its members' kind ("mosfet", "resistor" or
/// "capacitor"), its members and its rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub path: String,
    pub kind: String,
    pub members: Vec<String>,
    pub rules: Vec<String>,
}

/// Why the cell wasn't read, as the Python raised it: what the sign-off
/// cells' reading refuses, fingers that aren't the circuit's (fingers.py's
/// FingerError), passives that aren't (passive_units.py's UnitError) and a
/// coordinate past 64 bits among them, in their classes and words
/// (`signoff_cells::Failure::python`); and what reading the cell flat and
/// its inlets reported (network.py's ElectromigrationError, in its words)
/// or raised.
#[derive(Debug)]
pub enum Failure {
    Cells(signoff_cells::Failure),
    Electromigration(String),
    Raised(signoff_readings::Raised),
}

/// The electromigration check's failure as the Python raised it.
fn electromigration(failure: signoff_readings::Failure) -> Failure {
    match failure {
        signoff_readings::Failure::Reported(words) => Failure::Electromigration(words),
        signoff_readings::Failure::Raised(raised) => Failure::Raised(raised),
    }
}

/// The cell read flat and its inlets, which the same wiring reads, crossed
/// to its crate when a group first asks (matching_wiring.py's
/// `Wiring.crossed`): first the cell and the rules that its network reads
/// (`prepare`), then, given poly's resistance per square, the crate's cell
/// (`cross`), as the Python made the crossing's arguments in that order.
pub struct Pending {
    flat: signoff_electromigration::Flat,
    inlets: em_network::entering::Inlets,
    pdk: Pdk,
    prepared: Option<(em_network::Cell, em_network::Rules, Tech)>,
    crossed: Option<Wiring>,
}

impl Pending {
    /// Wraps a cell's flat shapes and inlets with `pdk` for deferred crossing.
    pub fn new(
        flat: signoff_electromigration::Flat,
        inlets: em_network::entering::Inlets,
        pdk: Pdk,
    ) -> Pending {
        Pending {
            flat,
            inlets,
            pdk,
            prepared: None,
            crossed: None,
        }
    }

    /// The cell as network.py's `crossed` gave it, poly meshed, once: its
    /// shapes, pins and faces, a capacitor's plates refused as network.py's
    /// ElectromigrationError refused them, and the PDK's rules that its
    /// network reads, a rule that the descriptor doesn't have tech.py's
    /// TechError, as network.py's `_rules` raised it.
    pub fn prepare(&mut self) -> Result<(), Failure> {
        if self.prepared.is_none() && self.crossed.is_none() {
            let cell = signoff_electromigration::cell_of(&self.flat, &self.pdk, &self.inlets.faces)
                .map_err(electromigration)?;
            let tech = Tech::new(self.pdk.clone()).map_err(|e| Failure::Cells(e.into()))?;
            let rules = (signoff_electromigration::rules(&tech, &self.flat.shapes, true)).map_err(
                |failure| match failure {
                    signoff_readings::Failure::Reported(words) => {
                        Failure::Cells(signoff_cells::Failure::Tech(tech::Error::Rules(words)))
                    }
                    signoff_readings::Failure::Raised(raised) => Failure::Raised(raised),
                },
            )?;
            self.prepared = Some((cell, rules, tech));
        }
        Ok(())
    }

    /// The crate's cell, of poly's typical resistance per square `poly`,
    /// once, after `prepare`.
    pub fn cross(&mut self, poly: f64) -> Result<(), Failure> {
        self.prepare()?;
        let Some((cell, rules, tech)) = self.prepared.take() else {
            return Ok(());
        };
        let kinds: HashMap<&str, Option<&str>> = (self.inlets.kinds.iter())
            .map(|(device, kind)| (device.as_str(), *kind))
            .collect();
        let inlets = (self.inlets.inlets.iter())
            .zip(&self.inlets.entries)
            .map(|(inlet, entry)| Inlet {
                device: inlet.device.clone(),
                terminal: inlet.terminal.clone(),
                region: inlet.region,
                entry: *entry,
                body: (kinds.get(inlet.device.as_str()).copied().flatten())
                    .and_then(body_of)
                    .is_some_and(|body| body == inlet.terminal),
            })
            .collect();
        let held: HashSet<i64> = self.inlets.held.iter().copied().collect();
        self.crossed = Some(Wiring::new(cell, rules, tech, poly, inlets, held));
        Ok(())
    }

    /// The crate's cell, where `cross` made it.
    pub fn wiring(&mut self) -> Option<&mut Wiring> {
        self.crossed.as_mut()
    }
}

/// The body of a device of the circuit's `kind` (devices.py's `Facts.body`),
/// which carries no current between its other terminals.
fn body_of(kind: &str) -> Option<&'static str> {
    match kind {
        "mosfet" => Some("b"),
        "pdk_resistor" => Some("body"),
        _ => None,
    }
}

/// A cell as the rules see it: what crosses to the measures' crate (None
/// for a cell without a group), the names of its placed cells' nets, and
/// its wiring, where the PDK's rules were given for it.
pub struct Read {
    pub measured: Option<Measured>,
    pub nets: Nets,
    pub wiring: Option<Pending>,
}

fn axis(direction: fingers::Direction) -> Axis {
    match direction {
        fingers::Direction::X => Axis::X,
        fingers::Direction::Y => Axis::Y,
    }
}

fn shape_axis(direction: passive_shapes::Direction) -> Axis {
    match direction {
        passive_shapes::Direction::X => Axis::X,
        passive_shapes::Direction::Y => Axis::Y,
    }
}

fn side(side: fingers::Side) -> Side {
    match side {
        fingers::Side::Left => Side::Left,
        fingers::Side::Right => Side::Right,
        fingers::Side::Bottom => Side::Bottom,
        fingers::Side::Top => Side::Top,
    }
}

fn side_word(word: &str) -> Option<Side> {
    match word {
        "left" => Some(Side::Left),
        "right" => Some(Side::Right),
        "bottom" => Some(Side::Bottom),
        "top" => Some(Side::Top),
        _ => None,
    }
}

/// The path in a cell of the drawing at `scope` of the cell placed at
/// `path` in it (matching_measures.py's `drawing`).
pub fn drawing(path: &str, scope: &str) -> String {
    match (path.is_empty(), scope.is_empty()) {
        (true, _) => scope.to_string(),
        (false, true) => path.to_string(),
        (false, false) => format!("{path}/{scope}"),
    }
}

/// The metal layers that `groups`' rules read (matching_measures.py's
/// `_metal`), of those that apply to each one's kind: every metal for the
/// no unrelated conductors; for the same metal, those over its units, every
/// metal over fingers or a strip and those over a top plate over a plate,
/// as the first of its members' `units` says; and MIM's top plates for the
/// no MIM above.
fn metal_of(
    groups: &[Asked],
    units: &[passive_units::Unit],
) -> Result<HashSet<&'static str>, Failure> {
    // Each device's first unit, by its path and name, as the Python's
    // `units_of` found it.
    let mut first: HashMap<(&str, &str), &passive_units::Unit> = HashMap::new();
    for u in units {
        first
            .entry((u.path.as_str(), u.device.as_str()))
            .or_insert(u);
    }
    let mut found: HashSet<&'static str> = HashSet::new();
    for group in groups {
        // The rules that don't apply to a passive's kind, a kind of no
        // member refused, as matching's extension refused it.
        let skipped: HashSet<&str> = match group.kind.as_str() {
            "mosfet" => HashSet::new(),
            "resistor" => matching_measures::inapplicable_rules(Kind::Resistor)
                .into_iter()
                .collect(),
            "capacitor" => matching_measures::inapplicable_rules(Kind::Capacitor)
                .into_iter()
                .collect(),
            other => {
                return Err(Failure::Raised(signoff_readings::Raised::new(
                    signoff_readings::Class::ValueError,
                    format!("no kind {other:?}"),
                )));
            }
        };
        let applying =
            |rule: &str| group.rules.iter().any(|r| r == rule) && !skipped.contains(rule);
        if applying(READS_UNDER) {
            return Ok(matching_measures::METALS.into_iter().collect());
        }
        if applying(matching_measures::SAME_METAL) {
            let over = (group.members.iter())
                .find_map(|m| first.get(&(group.path.as_str(), m.as_str())))
                .and_then(|u| u.over.clone());
            match over {
                None => found.extend(matching_measures::METALS),
                Some(over) => found.extend(
                    (matching_measures::METALS.into_iter()).filter(|m| over.iter().any(|o| o == m)),
                ),
            }
        }
        if applying(matching_measures::NO_MIM) {
            found.insert(matching_measures::MIM);
        }
    }
    Ok(found)
}

/// The fingers of `tree`'s top cell and the cells placed in it (the crate
/// `tree_fingers`), on the PDK's layout `rules`, refused as the cell's
/// reading refuses them.
fn fingers_of(
    tree: &Tree,
    modules: &HashMap<&str, &Module>,
    rules: &LayoutRules,
) -> Result<Vec<tree_fingers::Found>, Failure> {
    tree_fingers::of_tree_with_modules(tree, modules, rules).map_err(|refused| match refused {
        tree_fingers::Refused::Fingers(error) => {
            Failure::Cells(signoff_cells::Failure::Fingers(error))
        }
        tree_fingers::Refused::Overflow => Failure::Cells(signoff_cells::Failure::Overflow),
    })
}

/// The passives' units of `tree`'s top cell and the cells placed in it, by
/// the PDK's layout `rules`, none where no `passives` are asked for.
fn units_of(
    tree: &Tree,
    modules: &HashMap<&str, &Module>,
    rules: &LayoutRules,
    passives: bool,
) -> Result<Vec<passive_units::Unit>, Failure> {
    if !passives {
        return Ok(Vec::new());
    }
    signoff_cells::passive_units_with_modules(tree, modules, rules).map_err(Failure::Cells)
}

/// The devices of `fingers` that are dummies, by their paths and names:
/// the schematic's, of the modules whose fingers there are (source and
/// drain one net, gate and body another), and those that the cells report
/// (the rows' at their ends), which compactness lets into an array.
fn dummies_of<'f>(
    fingers: &'f [tree_fingers::Found],
    modules: &HashMap<&str, &Module>,
) -> HashSet<(&'f str, &'f str)> {
    let mut schematic: HashSet<(&str, &str)> = HashSet::new();
    let with_fingers: HashSet<&str> = fingers.iter().map(|f| f.module.as_str()).collect();
    for module in with_fingers {
        let Some(module::Body::Netlist(netlist)) =
            modules.get(module).and_then(|m| m.body.as_ref())
        else {
            continue;
        };
        for d in &netlist.devices {
            if let Some(device::Kind::Mosfet(m)) = &d.kind
                && m.s == m.d
                && m.g == m.b
            {
                schematic.insert((module, d.name.as_str()));
            }
        }
    }
    (fingers.iter())
        .filter(|f| f.dummy || schematic.contains(&(f.module.as_str(), f.device.as_str())))
        .map(|f| (f.path.as_str(), f.device.as_str()))
        .collect()
}

/// An n-well's edge as the measures' crate has it.
fn edge(e: &fingers::Edge) -> Edge {
    Edge {
        x0: e.x0,
        y0: e.y0,
        x1: e.x1,
        y1: e.y1,
    }
}

/// `fingers` as the measures' crate has them, `dummies` marked, each with
/// its n-wells' edges where `wells`.
fn crossed_fingers(
    fingers: &[tree_fingers::Found],
    dummies: &HashSet<(&str, &str)>,
    wells: bool,
) -> Vec<Finger> {
    (fingers.iter())
        .map(|f| Finger {
            path: f.path.clone(),
            device: f.device.clone(),
            channel: f.channel,
            direction: axis(f.direction),
            source: f.source.map(side),
            diffusion: f.diffusion,
            well: f.well,
            region: f.region.map(|r| r as i64),
            wells: if wells {
                f.wells.iter().map(edge).collect()
            } else {
                Vec::new()
            },
            dummy: dummies.contains(&(f.path.as_str(), f.device.as_str())),
        })
        .collect()
}

/// `units` as the measures' crate has them.
fn crossed_units(units: &[passive_units::Unit]) -> Vec<Unit> {
    (units.iter())
        .map(|u| Unit {
            path: u.path.clone(),
            device: u.device.clone(),
            kind: match u.kind {
                passive_units::Kind::Resistor => Kind::Resistor,
                passive_units::Kind::Capacitor => Kind::Capacitor,
            },
            body: u.body,
            direction: u.direction.map(shape_axis),
            a_side: u.a_side.and_then(side_word),
            contacts: u.contacts.iter().map(|&c| c as i64).collect(),
            well: u.well,
            region: u.region.map(|r| r as i64),
            over: u.over.clone(),
            dummy: u.dummy,
        })
        .collect()
}

/// `tree`'s top cell, the layout of `package`'s top module, as the rules
/// see it (matching_measures.py's `Measured`): its fingers, by `rules`, the
/// PDK's layout rules; its passives' units, where `passives`; its dummies, the
/// schematic's and those that the cells report; its nets; its wiring, the
/// cell flat and its inlets, of `wired`, the PDK's descriptor, where given; and what crosses to the
/// measures' crate of what `groups` read, everything without `groups`,
/// nothing for no group: the cut layers `contacts` among its shapes where a
/// group reads them.
pub fn read(
    tree: &Tree,
    package: &Package,
    rules: &LayoutRules,
    passives: bool,
    wired: Option<&Pdk>,
    contacts: &[String],
    groups: Option<&[Asked]>,
) -> Result<Read, Failure> {
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    read_with_modules(
        tree, package, &modules, rules, passives, wired, contacts, groups,
    )
}

/// As [`read`], reading the circuit's modules from `modules`, a map by name
/// holding the last module of each name in `package`.
#[allow(clippy::too_many_arguments)]
pub fn read_with_modules(
    tree: &Tree,
    package: &Package,
    modules: &HashMap<&str, &Module>,
    rules: &LayoutRules,
    passives: bool,
    wired: Option<&Pdk>,
    contacts: &[String],
    groups: Option<&[Asked]>,
) -> Result<Read, Failure> {
    let fingers = fingers_of(tree, modules, rules)?;
    let units = units_of(tree, modules, rules, passives)?;
    let dummies = dummies_of(&fingers, modules);
    let nets = Nets::with_modules(tree, 0, modules);
    let every = ["mosfet", "resistor", "capacitor"];
    let (kinds, asked, metal): (HashSet<&str>, HashSet<&str>, HashSet<&'static str>) = match groups
    {
        None => (
            every.into_iter().collect(),
            [READS_OTHERS, READS_UNDER, READS_CONTACTS, READS_WELLS]
                .into_iter()
                .collect(),
            matching_measures::METALS.into_iter().collect(),
        ),
        Some(groups) => (
            groups.iter().map(|g| g.kind.as_str()).collect(),
            groups
                .iter()
                .flat_map(|g| g.rules.iter().map(String::as_str))
                .collect(),
            metal_of(groups, &units)?,
        ),
    };
    let under = asked.contains(READS_UNDER);
    let cuts = asked.contains(READS_CONTACTS);
    let contacts: HashSet<&str> = contacts.iter().map(String::as_str).collect();
    let wiring = match wired {
        None => None,
        Some(pdk) => {
            let flat = signoff_electromigration::Flat::of_with_modules(tree, modules)
                .map_err(electromigration)?;
            // The fingers found above, so that the inlets don't find them
            // again.
            let inlets = signoff_electromigration::inlets_holding_with_fingers(
                tree, package, modules, pdk, &flat, true, true, &fingers,
            )
            .map_err(electromigration)?;
            Some(Pending {
                flat,
                inlets,
                pdk: pdk.clone(),
                prepared: None,
                crossed: None,
            })
        }
    };
    let measured = if kinds.is_empty() {
        None
    } else {
        let others = asked.contains(READS_OTHERS);
        let passives = kinds.contains("resistor") || kinds.contains("capacitor");
        let wells = asked.contains(READS_WELLS);
        let crossed_fingers: Vec<Finger> = if kinds.contains("mosfet") || others {
            crossed_fingers(&fingers, &dummies, wells)
        } else {
            Vec::new()
        };
        let crossed_units: Vec<Unit> = if passives || others {
            crossed_units(&units)
        } else {
            Vec::new()
        };
        let mut layers: [Vec<(String, Vec<Shape>)>; 2] = [Vec::new(), Vec::new()];
        let mut at: [HashMap<String, usize>; 2] = [HashMap::new(), HashMap::new()];
        let (mut diffusion, mut cut_rects) = (Vec::new(), Vec::new());
        let mut names: Vec<String> = Vec::new();
        let mut ids: HashMap<String, u32> = HashMap::new();
        let mut id = |name: String| -> u32 {
            if let Some(&found) = ids.get(&name) {
                return found;
            }
            let found = names.len() as u32;
            ids.insert(name.clone(), found);
            names.push(name);
            found
        };
        for shape in tree.flat(0) {
            let shape = shape.map_err(|_| Failure::Cells(signoff_cells::Failure::Overflow))?;
            let message = shape.message(tree);
            let layer = message.layer.as_str();
            let mut push = |kind: usize, id: &mut dyn FnMut(String) -> u32| {
                let net = id(nets.net(&shape.path, &message.net));
                let scope = id(drawing(&shape.path, &message.scope));
                let i = match at[kind].get(layer) {
                    Some(&i) => i,
                    None => {
                        at[kind].insert(layer.to_string(), layers[kind].len());
                        layers[kind].push((layer.to_string(), Vec::new()));
                        layers[kind].len() - 1
                    }
                };
                layers[kind][i].1.push(Shape {
                    rect: shape.rect,
                    net,
                    scope,
                });
            };
            if matching_measures::METALS.contains(&layer) {
                if metal.contains(layer) {
                    push(0, &mut id);
                }
            } else if matching_measures::UNDER_METALS.contains(&layer) && !message.net.is_empty() {
                if under {
                    push(1, &mut id);
                }
            } else if contacts.contains(layer) && cuts {
                cut_rects.push(shape.rect);
            }
            if layer == DIFFUSION && !message.net.is_empty() && cuts {
                let net = id(nets.net(&shape.path, &message.net));
                diffusion.push((shape.rect, net));
            }
        }
        let [metal_shapes, under_shapes] = layers;
        Some(Measured::new(
            crossed_fingers,
            crossed_units,
            metal_shapes,
            under_shapes,
            diffusion,
            cut_rects,
            names,
        ))
    };
    Ok(Read {
        measured,
        nets,
        wiring,
    })
}

#[cfg(test)]
#[path = "cell_tests.rs"]
mod tests;
