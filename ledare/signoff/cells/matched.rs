// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of a layout's passives and matched devices' cuts read of the
//! cells (proposals/done/layout_in_rust.md, step 15g4): the matched cuts, of the
//! matched transistors' fingers and resistors' strips, their cuts' enclosures
//! held to the PDK's figures, the judgements that the package's deck compares
//! and the cells' statements that keep their least enclosures (the crate
//! `matched_cuts`, as the Python, matched_cuts.py, did until step 15j); and the
//! routing over resistors, of the resistors' strips that the passives' units
//! find (passive_units.py's `placed` and `units`, the crate
//! `resistor_routing`). Each reads as its module did, in its order, and refuses
//! as it refused.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

use cell_tree::Tree;
use circuit_rust_proto::ledare::{Module, Package, PdkResistor, device, module};
use geometry::Rect;
use pdk_rust_proto::ledare::{LayoutRules, MatchedCuts, ResistorLayout, marker::Part};
use report_rust_proto::ledare::{MatchedCutJudgement, SignoffFinding, StatedMatchedCuts};
use signoff_items::natural;
use signoff_rust_proto::ledare::RoutingOverResistors;

use super::{Cells, Failure, Reading};

#[cfg(test)]
#[path = "matched_tests.rs"]
mod tests;

/// The conductor that a matched device's straps over its contacts reach,
/// as the cuts' climb stops below it (the Python's `STRAPS_TOP`).
const STRAPS_TOP: &str = "m1";

/// The conductors under the metals whose shapes the routing over resistors
/// holds a strip to (the routing over resistors' Python's `UNDER_METALS`).
const UNDER_METALS: [&str; 3] = ["diff", "tap", "poly"];

/// A cut of a matched device (the Python's `Cut`): the device as an
/// item names it, the cut's layer and place, its net as the cell names it,
/// and every matched device whose metal it serves, `device` the first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchedCut {
    pub device: String,
    pub layer: String,
    pub rect: Rect,
    pub net: String,
    pub owners: Vec<String>,
}

/// Matched resistors of a class that the PDK's layout draws whose strip
/// the check doesn't find in their cell (the Python's StripError): the
/// top's name and every problem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StripError {
    pub cell: String,
    pub problems: Vec<String>,
}

impl fmt::Display for StripError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: its matched resistors' strips aren't found:\n  {}",
            self.cell,
            self.problems.join("\n  ")
        )
    }
}

/// A statement of a cell that its matched devices' cuts keep their layers'
/// own least enclosures (the Python's `Declined`): its cell's path,
/// its devices as items name them, and its reason.
struct Declined {
    path: String,
    devices: Vec<String>,
    why: String,
}

/// `items`, sorted by the natural order of `key` of each, stable.
fn sorted_by_natural<T>(items: Vec<T>, key: impl Fn(&T) -> String) -> Vec<T> {
    let mut keyed: Vec<(Vec<signoff_items::NamePart>, T)> = items
        .into_iter()
        .map(|item| (natural(&key(&item)), item))
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    keyed.into_iter().map(|(_, item)| item).collect()
}

/// The modules of `package` by name, the last of a name, as a dict holds
/// them.
fn modules(package: &Package) -> HashMap<&str, &Module> {
    package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect()
}

fn netlist_of(module: &Module) -> Option<&circuit_rust_proto::ledare::Netlist> {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => Some(netlist),
        _ => None,
    }
}

/// A device of the cell at `path` as an item names it, as the tap distance
/// names it (`items.device`).
fn item_of(path: &str, device: &str) -> String {
    let instances: Vec<&str> = if path.is_empty() {
        Vec::new()
    } else {
        path.split('/').collect()
    };
    signoff_items::device(&instances, device)
}

impl Reading<'_> {
    /// The cell's shapes, flat, by layer, each with its net as the cell
    /// names it, "" for none (the Python's `_flat`).
    fn matched_layers(&self) -> matched_cuts::Layers {
        let mut by_layer: HashMap<String, Vec<(Rect, String)>> = HashMap::new();
        for shape in &self.shapes.flat {
            let message = shape.message(self.tree);
            let net = if message.net.is_empty() {
                String::new()
            } else {
                self.nets.net(&shape.path, &message.net)
            };
            by_layer
                .entry(message.layer.clone())
                .or_default()
                .push((shape.rect, net));
        }
        matched_cuts::Layers { by_layer }
    }
}

/// A matched resistor's heads: its item, and each head's layer, place and
/// net as the cell names it.
type Heads = (String, Vec<(String, Rect, String)>);

/// A cut, a conductor that the answer names for its layer, the figure and
/// the value, in nm.
type Measured = (MatchedCut, String, i64, i64);

/// An item's worst so far: the ratio, the value, the figure, the conductor
/// and the cut.
type Worst = (f64, i64, i64, String, MatchedCut);

/// The marker layers of `layout` drawn over a resistor's body (`BODY` or
/// `STRIP`, not `HEADS`).
fn body_markers(layout: &ResistorLayout) -> BTreeSet<&str> {
    layout
        .markers
        .iter()
        .filter(|m| matches!(m.part.as_known(), Some(Part::BODY | Part::STRIP)))
        .map(|m| m.layer.as_str())
        .collect()
}

/// The unordered pair of a resistor's two end nets, canonicalized.
fn either_way<'a>(a: &'a str, b: &'a str) -> (&'a str, &'a str) {
    if a <= b { (a, b) } else { (b, a) }
}

/// `names` joined with commas and a final "and".
fn join_names(names: &[String]) -> String {
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((only, _)) => only.clone(),
        None => String::new(),
    }
}

/// A matched resistor's strip lookup queued by `resistor_heads`: either
/// refused up front because an indistinguishable parallel resistor shares its
/// cell's layers, local nets, size and body markers, or queried by index in
/// `matched_cuts::strips`.
enum Asked<'a> {
    Indistinguishable {
        item: String,
        rule: &'a ResistorLayout,
        device: &'a PdkResistor,
        peers: Vec<String>,
    },
    Query {
        path: &'a str,
        item: String,
        rule: &'a ResistorLayout,
        device: &'a PdkResistor,
        query: usize,
    },
}

/// Observable identity of a drawable resistor's strips inside its cell: its
/// `(body, head)` layers, unordered local end nets, `(width_nm, length_nm)`,
/// and `BODY`/`STRIP` marker layers.
type StripIdentity<'a> = (
    &'a str,
    &'a str,
    (&'a str, &'a str),
    (i64, i64),
    BTreeSet<&'a str>,
);

impl Cells {
    /// The layers that the matched cuts read of the cell: diffusion and
    /// poly, which a finger's and a resistor's cuts land on; each cut layer
    /// and the conductors that it joins, up which the climb goes; the
    /// resistors' bodies, heads and body/strip markers; and the conductors
    /// whose enclosures `hazard` holds, where given.
    fn matched_layers_read<'c>(&'c self, hazard: Option<&'c MatchedCuts>) -> HashSet<&'c str> {
        use pdk_rust_proto::ledare::matched_cuts::Answer;
        let rules = &self.tech.pdk().layout;
        let mut read: HashSet<&str> = HashSet::from(["diff", "poly", STRAPS_TOP]);
        for cut in &rules.cuts {
            read.insert(&cut.name);
            read.insert(&cut.above);
            read.extend(cut.below.iter().map(String::as_str));
        }
        for resistor in &rules.resistors {
            read.insert(&resistor.body);
            read.insert(&resistor.head);
            read.extend(body_markers(resistor));
        }
        if let Some(Answer::Limits(limits)) = hazard.and_then(|h| h.answer.as_ref()) {
            for rule in &limits.enclosures {
                read.insert(&rule.cut);
                read.insert(&rule.layer);
            }
        }
        read
    }

    /// The cuts of the matched transistors and resistors (the Python's
    /// `cuts`), found when first asked, once, of the fingers here: each cut
    /// once, by the first of the matched devices that it serves in the
    /// order of their names, transistors first, with every one of them; a
    /// matched resistor whose strip isn't found the StripError. Every check
    /// that reads them reads these, as each of the Python's found them
    /// alike.
    pub fn matched_cuts(&self) -> Result<&[MatchedCut], Failure> {
        if let Some(found) = self.matched.get() {
            return found.as_deref().map_err(Clone::clone);
        }
        let found = self.find_matched_cuts();
        self.matched
            .get_or_init(|| found)
            .as_deref()
            .map_err(Clone::clone)
    }

    fn find_matched_cuts(&self) -> Result<Vec<MatchedCut>, Failure> {
        let read = self.matched_layers_read(None);
        let reading = self.reading(Some(&read))?;
        let layers = reading.matched_layers();
        let fingers = self.fingers()?;
        let package = self.package()?;
        let modules = modules(package);
        let matched: HashMap<&str, BTreeSet<&str>> = modules
            .iter()
            .filter(|(_, m)| netlist_of(m).is_some())
            .map(|(name, m)| (*name, circuit::intents::enclosed_as_matched(m)))
            .collect();
        let held: Vec<&fingers::Found> = fingers
            .iter()
            .filter(|f| {
                !f.dummy
                    && matched
                        .get(f.module.as_str())
                        .is_some_and(|devices| devices.contains(f.device.as_str()))
            })
            .collect();
        let held = sorted_by_natural(held, |f| item_of(&f.path, &f.device));
        let heads = self.resistor_heads(&reading, &modules, &matched)?;
        // Each cut layer's name, by its first definition's place, its last
        // definition's layers below, as the Python's dict held them.
        let rules = &self.tech.pdk().layout;
        let mut below: Vec<(&str, &[String])> = Vec::new();
        let mut places: HashMap<&str, usize> = HashMap::new();
        for cut in &rules.cuts {
            match places.get(cut.name.as_str()) {
                Some(&at) => below[at].1 = &cut.below,
                None => {
                    places.insert(&cut.name, below.len());
                    below.push((&cut.name, &cut.below));
                }
            }
        }
        let cut_layers = below
            .iter()
            .map(|(name, layers)| {
                Ok(matched_cuts::CutLayer {
                    name: (*name).to_owned(),
                    below: layers.to_vec(),
                    above: self.tech.cut(name)?.above.clone(),
                })
            })
            .collect::<Result<Vec<_>, Failure>>()?;
        let conductors = self.tech.conductors();
        let Some(top) = conductors.iter().position(|c| *c == STRAPS_TOP) else {
            return Err(Failure::Unread(
                "tuple.index(x): x not in tuple".to_string(),
            ));
        };
        let straps: Vec<String> = conductors[..top].iter().map(|&c| c.to_owned()).collect();
        let mut items: Vec<String> = held.iter().map(|f| item_of(&f.path, &f.device)).collect();
        items.extend(heads.iter().map(|(item, _)| item.clone()));
        let mut devices: Vec<String> = Vec::new();
        let mut place: HashMap<String, usize> = HashMap::new();
        for item in &items {
            if !place.contains_key(item) {
                place.insert(item.clone(), devices.len());
                devices.push(item.clone());
            }
        }
        let owners: Vec<usize> = items.iter().map(|item| place[item]).collect();
        let channels: Vec<Rect> = held.iter().map(|f| f.channel).collect();
        let lands: Vec<Vec<matched_cuts::Land>> =
            heads.iter().map(|(_, lands)| lands.clone()).collect();
        let found = matched_cuts::cuts(
            &channels,
            &lands,
            &owners,
            &layers,
            &cut_layers,
            &straps,
            STRAPS_TOP,
        );
        Ok(found
            .into_iter()
            .map(|cut| MatchedCut {
                device: devices[cut.owners[0]].clone(),
                layer: cut.layer,
                rect: cut.rect,
                net: cut.net,
                owners: cut.owners.iter().map(|&o| devices[o].clone()).collect(),
            })
            .collect())
    }

    /// The heads of the matched resistors (the Python's
    /// `_resistor_heads`), each device by its item with its heads, their
    /// layer, place and net as the cell names them, in the order of the
    /// items; a StripError naming each matched resistor of a class that the
    /// PDK's layout draws whose strips cannot be told apart from a parallel
    /// resistor in its module, whose matching strips overlap another body
    /// rectangle on the same layer, or whose opposite-end strips of its size
    /// and distinguishing body/strip markers don't match its multiplier.
    fn resistor_heads(
        &self,
        reading: &Reading<'_>,
        modules: &HashMap<&str, &Module>,
        matched: &HashMap<&str, BTreeSet<&str>>,
    ) -> Result<Vec<Heads>, Failure> {
        let rules: HashMap<&str, &ResistorLayout> = self
            .tech
            .pdk()
            .layout
            .resistors
            .iter()
            .map(|r| (r.cell.as_str(), r))
            .collect();
        let layers: HashSet<&str> = rules
            .values()
            .flat_map(|r| {
                [r.body.as_str(), r.head.as_str()]
                    .into_iter()
                    .chain(body_markers(r))
            })
            .collect();
        // Each placed cell's module, by its path, in the order of its
        // first, the last of a path kept, as the Python's dict held them.
        let mut placed: Vec<(String, &str)> = Vec::new();
        let mut at_path: HashMap<String, usize> = HashMap::new();
        for (path, at) in self.tree.walk(0, "") {
            if self.tree.external(at).is_some() {
                continue;
            }
            let name = self.tree.name(at);
            match at_path.get(&*path) {
                Some(&k) => placed[k].1 = name,
                None => {
                    at_path.insert(path.to_string(), placed.len());
                    placed.push((path.to_string(), name));
                }
            }
        }
        let mut shapes: HashMap<&str, Vec<(&str, Rect, &str)>> = HashMap::new();
        for shape in &reading.shapes.flat {
            let message = shape.message(&self.tree);
            if layers.contains(message.layer.as_str()) {
                shapes.entry(&shape.path).or_default().push((
                    &message.layer,
                    shape.rect,
                    &message.net,
                ));
            }
        }
        let mut asked: Vec<Asked<'_>> = Vec::new();
        let mut queries: Vec<matched_cuts::StripQuery> = Vec::new();
        for (at, (path, cell_name)) in placed.iter().enumerate() {
            let Some(module) = modules.get(cell_name) else {
                continue;
            };
            let Some(netlist) = netlist_of(module) else {
                continue;
            };
            let Some(held) = matched.get(module.name.as_str()) else {
                continue;
            };
            let all_resistors: Vec<(&str, &PdkResistor, &ResistorLayout)> = sorted_by_natural(
                netlist
                    .devices
                    .iter()
                    .filter_map(|d| match &d.kind {
                        Some(device::Kind::PdkResistor(r)) => rules
                            .get(r.cell.as_str())
                            .map(|&rule| (d.name.as_str(), &**r, rule)),
                        _ => None,
                    })
                    .collect(),
                |d| d.0.to_string(),
            );
            if !all_resistors
                .iter()
                .any(|(name, _, _)| held.contains(*name))
            {
                continue;
            }
            let mut markers_by_cell: HashMap<&str, BTreeSet<&str>> = HashMap::new();
            let mut classes_by_layers: HashMap<(&str, &str), BTreeMap<&str, BTreeSet<&str>>> =
                HashMap::new();
            for &(_, device, rule) in &all_resistors {
                let markers = markers_by_cell
                    .entry(device.cell.as_str())
                    .or_insert_with(|| body_markers(rule))
                    .clone();
                classes_by_layers
                    .entry((rule.body.as_str(), rule.head.as_str()))
                    .or_default()
                    .entry(device.cell.as_str())
                    .or_insert(markers);
            }
            let mut distinguishing_by_layers: HashMap<(&str, &str), Vec<&str>> = HashMap::new();
            for (layer_pair, classes) in &classes_by_layers {
                if classes.len() <= 1 {
                    continue;
                }
                let mut union: BTreeSet<&str> = BTreeSet::new();
                let mut intersection: Option<BTreeSet<&str>> = None;
                for markers in classes.values() {
                    union.extend(markers.iter().copied());
                    intersection = Some(match intersection {
                        None => markers.clone(),
                        Some(current) => current.intersection(markers).copied().collect(),
                    });
                }
                let shared = intersection.unwrap_or_default();
                let distinguishing: Vec<&str> = union.difference(&shared).copied().collect();
                if !distinguishing.is_empty() {
                    distinguishing_by_layers.insert(*layer_pair, distinguishing);
                }
            }
            let mut by_identity: HashMap<StripIdentity<'_>, Vec<(usize, &str)>> = HashMap::new();
            for (idx, &(name, device, rule)) in all_resistors.iter().enumerate() {
                let identity = (
                    rule.body.as_str(),
                    rule.head.as_str(),
                    either_way(device.a.as_str(), device.b.as_str()),
                    (device.width_nm, device.length_nm),
                    markers_by_cell[device.cell.as_str()].clone(),
                );
                by_identity.entry(identity).or_default().push((idx, name));
            }
            for (idx, &(name, device, rule)) in all_resistors.iter().enumerate() {
                if !held.contains(name) {
                    continue;
                }
                let item = item_of(path, name);
                let identity = (
                    rule.body.as_str(),
                    rule.head.as_str(),
                    either_way(device.a.as_str(), device.b.as_str()),
                    (device.width_nm, device.length_nm),
                    markers_by_cell[device.cell.as_str()].clone(),
                );
                let peers: Vec<String> = by_identity[&identity]
                    .iter()
                    .filter(|&&(other_idx, _)| other_idx != idx)
                    .map(|&(_, other)| item_of(path, other))
                    .collect();
                if !peers.is_empty() {
                    asked.push(Asked::Indistinguishable {
                        item,
                        rule,
                        device,
                        peers,
                    });
                    continue;
                }
                let own_markers = &markers_by_cell[device.cell.as_str()];
                let markers: Vec<(String, bool)> = distinguishing_by_layers
                    .get(&(rule.body.as_str(), rule.head.as_str()))
                    .map_or(&[][..], Vec::as_slice)
                    .iter()
                    .map(|&layer| (layer.to_owned(), own_markers.contains(layer)))
                    .collect();
                let query = queries.len();
                queries.push(matched_cuts::StripQuery {
                    cell: at,
                    body: rule.body.clone(),
                    head: rule.head.clone(),
                    nets: [device.a.clone(), device.b.clone()],
                    size: (i128::from(device.width_nm), i128::from(device.length_nm)),
                    markers,
                });
                asked.push(Asked::Query {
                    path,
                    item,
                    rule,
                    device,
                    query,
                });
            }
        }
        let drawn: Vec<Vec<matched_cuts::Land>> = placed
            .iter()
            .map(|(path, _)| {
                shapes
                    .get(path.as_str())
                    .map(|found| {
                        found
                            .iter()
                            .map(|(l, r, n)| ((*l).to_owned(), *r, (*n).to_owned()))
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .collect();
        let found_strips = matched_cuts::strips(&drawn, &queries);
        // By item, in the order of its first, as the Python's dict kept
        // them, each item's place among them by its name.
        let mut found: Vec<Heads> = Vec::new();
        let mut places: HashMap<String, usize> = HashMap::new();
        let mut missing: Vec<String> = Vec::new();
        for entry in asked {
            match entry {
                Asked::Indistinguishable {
                    item,
                    rule,
                    device,
                    peers,
                } => {
                    let noun = if peers.len() == 1 {
                        "resistor"
                    } else {
                        "resistors"
                    };
                    missing.push(format!(
                        "{item}: cannot tell {} strips of {} ({} x {} nm) on {} and {} apart \
                         from parallel {noun} {}",
                        rule.body,
                        device.cell,
                        device.width_nm,
                        device.length_nm,
                        device.a,
                        device.b,
                        join_names(&peers),
                    ));
                }
                Asked::Query {
                    path,
                    item,
                    rule,
                    device,
                    query,
                } => {
                    let matched_strips = &found_strips[query];
                    if matched_strips.overlapping > 0 {
                        missing.push(format!(
                            "{item}: overlapping {} bodies of {} ({} x {} nm) whose heads are on \
                             {} and {} can't be counted",
                            rule.body,
                            device.cell,
                            device.width_nm,
                            device.length_nm,
                            device.a,
                            device.b,
                        ));
                        continue;
                    }
                    if matched_strips.count == 0 {
                        missing.push(format!(
                            "{item}: no {} strip of {} whose heads are on {} and {}",
                            rule.body, device.cell, device.a, device.b
                        ));
                        continue;
                    }
                    if usize::try_from(device.multiplier).ok() != Some(matched_strips.count) {
                        let noun = if matched_strips.count == 1 {
                            "strip"
                        } else {
                            "strips"
                        };
                        missing.push(format!(
                            "{item}: {} {} {noun} of {} ({} x {} nm) whose heads are on {} \
                             and {}, where the device has {}",
                            matched_strips.count,
                            rule.body,
                            device.cell,
                            device.width_nm,
                            device.length_nm,
                            device.a,
                            device.b,
                            device.multiplier,
                        ));
                        continue;
                    }
                    let own = shapes.get(path).map_or(&[][..], Vec::as_slice);
                    let lands: Vec<(String, Rect, String)> = matched_strips
                        .heads
                        .iter()
                        .map(|&k| {
                            (
                                own[k].0.to_string(),
                                own[k].1,
                                reading.nets.net(path, own[k].2),
                            )
                        })
                        .collect();
                    match places.get(&item) {
                        Some(&at) => found[at].1.extend(lands),
                        None => {
                            places.insert(item.clone(), found.len());
                            found.push((item, lands));
                        }
                    }
                }
            }
        }
        if !missing.is_empty() {
            return Err(Failure::Strips(StripError {
                cell: self.tree.name(0).to_string(),
                problems: missing,
            }));
        }
        Ok(sorted_by_natural(found, |(item, _)| item.clone()))
    }

    /// The statements of the cells that their matched devices' cuts keep
    /// their layers' own least enclosures (the Python's `declined`), in
    /// the order of the cells and of their statements, each cell's matched
    /// transistors and resistors sorted by name, as the Python sorted them
    /// of every cell.
    fn declined(&self) -> Result<Vec<Declined>, Failure> {
        let modules = modules(self.package()?);
        let mut found = Vec::new();
        for (path, at) in self.tree.walk(0, "") {
            let name = self.tree.name(at);
            let mut devices: Vec<&str> = Vec::new();
            if let Some(module) = modules.get(name)
                && let Some(netlist) = netlist_of(module)
            {
                let members = circuit::intents::matched_members(module);
                let named: Vec<&str> = netlist
                    .devices
                    .iter()
                    .filter(|d| {
                        let drawn = match &d.kind {
                            Some(device::Kind::Mosfet(_) | device::Kind::PdkResistor(_)) => true,
                            Some(
                                device::Kind::PdkCapacitor(_)
                                | device::Kind::PdkDiode(_)
                                | device::Kind::IdealResistor(_)
                                | device::Kind::IdealCapacitor(_)
                                | device::Kind::IdealInductor(_)
                                | device::Kind::VoltageSource(_)
                                | device::Kind::CurrentSource(_)
                                | device::Kind::Vcvs(_)
                                | device::Kind::Vccs(_)
                                | device::Kind::Switch(_),
                            )
                            | None => false,
                        };
                        drawn && members.contains(d.name.as_str())
                    })
                    .map(|d| d.name.as_str())
                    .collect();
                devices = sorted_by_natural(named, |d| d.to_string());
            }
            for statement in &self.tree.geometry(at).no_matched_enclosures {
                let names: Vec<&str> = if statement.devices.is_empty() {
                    devices.clone()
                } else {
                    statement.devices.iter().map(String::as_str).collect()
                };
                found.push(Declined {
                    path: path.to_string(),
                    devices: names.iter().map(|n| item_of(&path, n)).collect(),
                    why: statement.why.clone().unwrap_or_default(),
                });
            }
        }
        Ok(found)
    }

    /// Each matched cut's enclosures by each conductor that the answer names
    /// for its layer (the Python's `_measured`): the cut, the
    /// conductor, the figure and the value, in nm, up to `REACH_NM`, -1
    /// where it doesn't cover the cut.
    fn measured(&self, hazard: &MatchedCuts) -> Result<Vec<Measured>, Failure> {
        use pdk_rust_proto::ledare::matched_cuts::Answer;
        let read = self.matched_layers_read(Some(hazard));
        let reading = self.reading(Some(&read))?;
        let layers = reading.matched_layers();
        let held = self.matched_cuts()?.to_vec();
        let mut rules: HashMap<&str, Vec<(&str, i64)>> = HashMap::new();
        if let Some(Answer::Limits(limits)) = &hazard.answer {
            for rule in &limits.enclosures {
                rules
                    .entry(&rule.cut)
                    .or_default()
                    .push((&rule.layer, rule.enclosure_nm));
            }
        }
        let mut asked = matched_cuts::Enclosures::new(layers);
        let mut found = Vec::new();
        for cut in held {
            for (layer, figure) in rules.get(cut.layer.as_str()).map_or(&[][..], Vec::as_slice) {
                let value = asked
                    .enclosure(&cut.rect, &cut.net, layer, true)
                    .ok_or(Failure::Overflow)?;
                found.push((
                    cut.clone(),
                    layer.to_string(),
                    *figure,
                    value.min(matched_cuts::REACH_NM),
                ));
            }
        }
        Ok(found)
    }

    /// Every matched cut's measured enclosure for the deck's comparison,
    /// under the guideline of the package's deck that holds its cut's layer
    /// and conductor, `guidelines`, the last of a pair (the Python's
    /// `judgements`).
    pub fn matched_judgements(
        &self,
        hazard: &MatchedCuts,
        guidelines: &[(String, String, String)],
    ) -> Result<Vec<MatchedCutJudgement>, Failure> {
        use pdk_rust_proto::ledare::matched_cuts::Answer;
        let read = self.matched_layers_read(Some(hazard));
        let reading = self.reading(Some(&read))?;
        let layers = reading.matched_layers();
        // The figures by the cut's layer and the conductor's, each pair at
        // its first's place with its last's figure.
        let mut limits: Vec<((&str, &str), i64)> = Vec::new();
        let mut places: HashMap<(&str, &str), usize> = HashMap::new();
        if let Some(Answer::Limits(rules)) = &hazard.answer {
            for e in &rules.enclosures {
                let key = (e.cut.as_str(), e.layer.as_str());
                match places.get(&key) {
                    Some(&at) => limits[at].1 = e.enclosure_nm,
                    None => {
                        places.insert(key, limits.len());
                        limits.push((key, e.enclosure_nm));
                    }
                }
            }
        }
        let named: HashMap<(&str, &str), &str> = guidelines
            .iter()
            .map(|(cut, layer, output)| ((cut.as_str(), layer.as_str()), output.as_str()))
            .collect();
        let held = self.matched_cuts()?;
        let mut asked = matched_cuts::Enclosures::new(layers);
        let mut judged = Vec::new();
        for cut in held {
            for ((cut_layer, conductor), required) in &limits {
                if cut.layer != *cut_layer {
                    continue;
                }
                let Some(output) = named.get(&(*cut_layer, *conductor)) else {
                    continue;
                };
                let value = asked
                    .enclosure(&cut.rect, &cut.net, conductor, false)
                    .ok_or(Failure::Overflow)?;
                judged.push(MatchedCutJudgement {
                    device: cut.device.clone(),
                    output: output.to_string(),
                    cut: buffa::MessageField::some(super::proto_rect(&cut.rect)),
                    enclosure_nm: value,
                    required_nm: *required,
                    ..Default::default()
                });
            }
        }
        Ok(judged)
    }

    /// The matched cuts' findings (the Python's `findings`): each
    /// matched device's cut layer whose cuts the conductors that the PDK
    /// names enclose by less than its figure on some side, worst first, or,
    /// where none does, the one that comes nearest; none where the PDK
    /// doesn't answer the hazard by its figures, nor of the devices whose
    /// cuts the cells state keep their least enclosures. Each is of the
    /// device that its item names (`devices`), the matched device that
    /// holds its worst cut, a device of the circuit, as no dummy's finger
    /// is matched, so that the sign-off view can show it.
    pub fn matched_findings(&self, hazard: &MatchedCuts) -> Result<Vec<SignoffFinding>, Failure> {
        use pdk_rust_proto::ledare::matched_cuts::Answer;
        if !matches!(hazard.answer, Some(Answer::Limits(_))) {
            return Ok(Vec::new());
        }
        let excluded: HashSet<String> = self
            .declined()?
            .into_iter()
            .flat_map(|d| d.devices)
            .collect();
        // By item, in the order of its first, with its device: the worst
        // ratio, the value, the figure, the conductor and the cut; each
        // item's place among them by its name, as the Python's dict kept
        // them.
        let mut worst: Vec<(String, String, Worst)> = Vec::new();
        let mut places: HashMap<String, usize> = HashMap::new();
        for (cut, layer, figure, value) in self.measured(hazard)? {
            if waived(&cut, &excluded) {
                continue;
            }
            let ratio = if value > 0 {
                python_format::true_divide(figure, value)
            } else {
                f64::INFINITY
            };
            let device = held_by(&cut, &excluded).to_string();
            let item = format!("{device}: {}", cut.layer);
            let entry = (ratio, value, figure, layer, cut);
            match places.get(&item) {
                None => {
                    places.insert(item.clone(), worst.len());
                    worst.push((item, device, entry));
                }
                Some(&at) => {
                    let before = &mut worst[at].2;
                    // The worst, the first from the bottom left among the
                    // equally bad.
                    let lower =
                        (entry.4.rect.y0, entry.4.rect.x0) < (before.4.rect.y0, before.4.rect.x0);
                    if ratio > before.0 || (ratio == before.0 && lower) {
                        *before = entry;
                    }
                }
            }
        }
        let mut keyed: Vec<(Vec<signoff_items::NamePart>, SignoffFinding)> = worst
            .into_iter()
            .map(|(item, device, (ratio, value, figure, layer, cut))| {
                let found = SignoffFinding {
                    devices: vec![device],
                    ..finding(item, ratio, value, figure, &layer, &cut, hazard)
                };
                (natural(&found.item), found)
            })
            .collect();
        keyed.sort_by(|(ka, a), (kb, b)| {
            (-a.ratio)
                .partial_cmp(&-b.ratio)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| ka.cmp(kb))
        });
        let mut measured: Vec<SignoffFinding> = keyed.into_iter().map(|(_, f)| f).collect();
        let falling: Vec<SignoffFinding> =
            measured.iter().filter(|f| f.ratio > 1.0).cloned().collect();
        if falling.is_empty() {
            measured.truncate(1);
            Ok(measured)
        } else {
            Ok(falling)
        }
    }

    /// The block's stated answers (the Python's `stated`): each
    /// statement of its cells that their matched devices' cuts keep their
    /// layers' own least enclosures, with how many cuts it waives that fall
    /// short of the PDK's figure, each cut once.
    pub fn matched_stated(&self, hazard: &MatchedCuts) -> Result<Vec<StatedMatchedCuts>, Failure> {
        use pdk_rust_proto::ledare::matched_cuts::Answer;
        if !matches!(hazard.answer, Some(Answer::Limits(_))) {
            return Ok(Vec::new());
        }
        let statements = self.declined()?;
        if statements.is_empty() {
            return Ok(Vec::new());
        }
        let measured = self.measured(hazard)?;
        let waived_cuts = stated_counts(&statements, &measured);
        statements
            .into_iter()
            .zip(waived_cuts)
            .map(|(statement, cuts)| {
                let count = i32::try_from(cuts)
                    .map_err(|_| Failure::Unread(format!("Value out of range: {cuts}")))?;
                Ok(StatedMatchedCuts {
                    path: statement.path,
                    devices: statement.devices,
                    cuts: count,
                    why: statement.why,
                    ..Default::default()
                })
            })
            .collect()
    }

    /// What the passives' units read of the cells (passive_units.py's
    /// `placed`): each cell placed but those drawn elsewhere, its path, its
    /// name, whether its placement turns it a quarter, the plates whose turn
    /// it records, each where it is in the top with its device, and its
    /// shapes, flat; of a cell whose module the circuit hasn't, no plates
    /// nor shapes; and the n-wells of them all. The placements composed as
    /// `_placements` composed them, the last of a path kept, a composition
    /// or a plate past 64 bits refused there.
    fn placed(
        &self,
        reading: &Reading<'_>,
        modules: &HashMap<&str, &Module>,
    ) -> Result<(Vec<passive_units::Placed>, Vec<Rect>), Failure> {
        let wells: Vec<Rect> = reading
            .on("nwell")
            .iter()
            .map(|&k| reading.shape(k).rect)
            .collect();
        let mut by_path: HashMap<&str, Vec<passive_units::Shape>> = HashMap::new();
        for shape in &reading.shapes.flat {
            let message = shape.message(&self.tree);
            by_path
                .entry(&shape.path)
                .or_default()
                .push(passive_units::Shape {
                    layer: message.layer.clone(),
                    rect: shape.rect,
                    net: message.net.clone(),
                });
        }
        Ok((placed_of(&self.tree, &by_path, modules)?, wells))
    }

    /// The routing over resistors' findings (the routing over resistors' Python's
    /// `findings`): each resistor of a class that the answer names over or
    /// under whose strips another net's conductor lies, worst first; none
    /// where the PDK doesn't answer the hazard by its classes; the passives'
    /// UnitError where the cell's strips aren't its resistors'. Each is of
    /// its resistor (`devices`), its item, a device of the circuit, so that
    /// the sign-off view can show it; of no net, as the nets that cross it
    /// are what its words say of it.
    pub fn resistor_routing(
        &self,
        hazard: &RoutingOverResistors,
    ) -> Result<Vec<SignoffFinding>, Failure> {
        use signoff_rust_proto::ledare::routing_over_resistors::Answer;
        let Some(Answer::Limits(limits)) = &hazard.answer else {
            return Ok(Vec::new());
        };
        let classes: HashSet<&str> = limits.classes.iter().map(String::as_str).collect();
        let package = self.package()?;
        let mut resistors: HashMap<(&str, &str), &PdkResistor> = HashMap::new();
        for module in &package.modules {
            let Some(netlist) = netlist_of(module) else {
                continue;
            };
            for d in &netlist.devices {
                if let Some(device::Kind::PdkResistor(r)) = &d.kind
                    && classes.contains(r.device_class.as_str())
                {
                    resistors.insert((&module.name, &d.name), r);
                }
            }
        }
        if resistors.is_empty() {
            return Ok(Vec::new());
        }
        // Every layer, as the passives' units read each cell's shapes whole.
        let reading = self.reading(None)?;
        let mut layers: Vec<String> = UNDER_METALS.iter().map(|l| l.to_string()).collect();
        layers.extend(self.tech.wires().into_iter().map(str::to_string));
        let held_layers: HashSet<&str> = layers.iter().map(String::as_str).collect();
        let conductors: Vec<resistor_routing::Conductor> = reading
            .shapes
            .flat
            .iter()
            .filter_map(|shape| {
                let message = shape.message(&self.tree);
                (held_layers.contains(message.layer.as_str()) && !message.net.is_empty()).then(
                    || resistor_routing::Conductor {
                        layer: message.layer.clone(),
                        rect: shape.rect,
                        net: reading.nets.net(&shape.path, &message.net),
                    },
                )
            })
            .collect();
        let modules: HashMap<&str, &Module> = package
            .modules
            .iter()
            .map(|m| (m.name.as_str(), m))
            .collect();
        let (placed, wells) = self.placed(&reading, &modules)?;
        let rules = self.rules_read.then(|| &*self.tech.pdk().layout);
        let units = passive_units::units_of_with_modules(
            self.tree.name(0),
            &placed,
            &wells,
            &modules,
            rules,
        )
        .map_err(|refused| match refused {
            passive_units::Refused::Units(error) => Failure::Units(error),
            passive_units::Refused::Rules => Failure::Unread(
                "rules's bytes don't decode and encode back to themselves, as protobuf's \
                 serializer writes them"
                    .to_string(),
            ),
        })?;
        let mut strips = Vec::new();
        for unit in units {
            let Some(resistor) = resistors.get(&(unit.module.as_str(), unit.device.as_str()))
            else {
                continue;
            };
            if unit.kind != passive_units::Kind::Resistor {
                continue;
            }
            let own: BTreeSet<String> = [&resistor.a, &resistor.b, &resistor.body]
                .into_iter()
                .map(|n| reading.nets.net(&unit.path, n))
                .collect();
            strips.push(resistor_routing::Strip {
                item: item_of(&unit.path, &unit.device),
                body: unit.body,
                own,
            });
        }
        let found =
            resistor_routing::findings(&strips, &conductors, &layers).map_err(|_| Failure::Area)?;
        Ok(found
            .into_iter()
            .map(|f| SignoffFinding {
                hazard: resistor_routing::HAZARD.to_string(),
                devices: vec![f.item.clone()],
                item: f.item,
                x_um: Some(f.x_um),
                y_um: Some(f.y_um),
                source: hazard.source.clone(),
                guideline: hazard.guideline,
                context: f.context,
                ..Default::default()
            })
            .collect())
    }
}

/// How many cuts each of `statements` waives of `measured` that fall short
/// of their figures, each cut once (the Python's `stated`): those that
/// every matched device whose metal they serve declines, and that one of
/// its devices serves, so that a cut that two statements waive together
/// counts for both.
fn stated_counts(statements: &[Declined], measured: &[Measured]) -> Vec<usize> {
    let covered: Vec<HashSet<&str>> = statements
        .iter()
        .map(|s| s.devices.iter().map(String::as_str).collect())
        .collect();
    let excluded: HashSet<String> = statements
        .iter()
        .flat_map(|s| s.devices.iter().cloned())
        .collect();
    let mut waived_cuts: Vec<HashSet<(&str, Rect)>> = vec![HashSet::new(); statements.len()];
    for (cut, _, figure, value) in measured {
        if !waived(cut, &excluded) || value >= figure {
            continue;
        }
        let owners: HashSet<&str> = if cut.owners.is_empty() {
            HashSet::from([cut.device.as_str()])
        } else {
            cut.owners.iter().map(String::as_str).collect()
        };
        for (devices, cuts) in covered.iter().zip(&mut waived_cuts) {
            if owners.iter().any(|o| devices.contains(o)) {
                cuts.insert((cut.layer.as_str(), cut.rect));
            }
        }
    }
    waived_cuts.iter().map(HashSet::len).collect()
}

/// Whether the statements waive `cut`: where they decline every matched
/// device whose metal it serves (the Python's `_waived`).
fn waived(cut: &MatchedCut, excluded: &HashSet<String>) -> bool {
    if cut.owners.is_empty() {
        excluded.contains(&cut.device)
    } else {
        cut.owners.iter().all(|o| excluded.contains(o))
    }
}

/// The device that holds `cut`: the first of its owners that no statement
/// declines (the Python's `_held_by`).
fn held_by<'c>(cut: &'c MatchedCut, excluded: &HashSet<String>) -> &'c str {
    let owners: &[String] = if cut.owners.is_empty() {
        std::slice::from_ref(&cut.device)
    } else {
        &cut.owners
    };
    owners
        .iter()
        .find(|o| !excluded.contains(*o))
        .map_or(cut.device.as_str(), String::as_str)
}

/// The finding of `item`, a device's cut layer, whose least enclosure,
/// `value` nm by `layer` around `cut`, holds against `figure` nm
/// (the Python's `_finding`).
fn finding(
    item: String,
    ratio: f64,
    value: i64,
    figure: i64,
    layer: &str,
    cut: &MatchedCut,
    hazard: &MatchedCuts,
) -> SignoffFinding {
    let context = if value < 0 {
        format!("{layer} doesn't cover a {}", cut.layer)
    } else {
        format!(
            "{layer} reaches {} um past a {} on its narrowest side",
            python_format::format_g(python_format::true_divide(value, 1000)),
            cut.layer
        )
    };
    SignoffFinding {
        hazard: "matched_cuts".to_string(),
        item,
        x_um: Some(python_format::true_divide(cut.rect.cx(), 1000)),
        y_um: Some(python_format::true_divide(cut.rect.cy(), 1000)),
        value: python_format::true_divide(value.max(0), 1000),
        limit: python_format::true_divide(figure, 1000),
        ratio,
        unit: "um".to_string(),
        at_least: true,
        may_equal: true,
        source: hazard.source.clone(),
        guideline: hazard.guideline,
        context,
        ..Default::default()
    }
}

/// Each cell placed in `tree`'s top but those drawn elsewhere, as the
/// passives' units read them (passive_units.py's `placed`): its path, its
/// name, whether its placement turns it a quarter, the plates whose turn it
/// records, each where it is in the top with its device, and its shapes,
/// flat, of `by_path`; of a cell whose module the circuit hasn't, no plates
/// nor shapes. The placements composed as `_placements` composed them, the
/// last of a path kept, a composition or a plate past 64 bits refused
/// there.
fn placed_of(
    tree: &Tree,
    by_path: &HashMap<&str, Vec<passive_units::Shape>>,
    modules: &HashMap<&str, &Module>,
) -> Result<Vec<passive_units::Placed>, Failure> {
    let mut placements: HashMap<String, geometry::Transform> = HashMap::new();
    for placed in tree.placed(0, "") {
        let (path, _, transform) = placed?;
        placements.insert(path.to_string(), transform);
    }
    let identity = geometry::Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let mut held = Vec::new();
    for (path, at) in tree.walk(0, "") {
        if tree.external(at).is_some() {
            continue;
        }
        let placement = placements.get(&*path).copied().unwrap_or(identity);
        let name = tree.name(at);
        let read = modules.contains_key(name);
        let mut recorded = Vec::new();
        if read {
            for turned in &tree.geometry(at).turned {
                for plate in &turned.plates {
                    let r = placement
                        .checked_rect(&cell_tree::rect(Some(plate)))
                        .ok_or(Failure::Overflow)?;
                    recorded.push((r, turned.device.clone()));
                }
            }
        }
        held.push(passive_units::Placed {
            path: path.to_string(),
            name: name.to_owned(),
            quarter: placement.rotation % 180 != 0,
            recorded,
            shapes: if read {
                by_path.get(&*path).cloned().unwrap_or_default()
            } else {
                Vec::new()
            },
        });
    }
    Ok(held)
}

/// The passives' units of `tree`'s top cell, the layout of `package`'s top
/// module, by the PDK's layout `rules`, as passive_units.py's `units` gave
/// them to the matching check: every shape's, flat, by its path, and the
/// n-wells, in their order; units that aren't the circuit's refused, in
/// the top's name (`Failure::Units`).
pub fn passive_units_of(
    tree: &Tree,
    package: &Package,
    rules: &LayoutRules,
) -> Result<Vec<passive_units::Unit>, Failure> {
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    passive_units_with_modules(tree, &modules, rules)
}

/// As [`passive_units_of`], reading the circuit's modules from `modules`, a
/// map by name holding the last module of each name in the package.
pub fn passive_units_with_modules(
    tree: &Tree,
    modules: &HashMap<&str, &Module>,
    rules: &LayoutRules,
) -> Result<Vec<passive_units::Unit>, Failure> {
    let mut paths: Vec<(std::rc::Rc<str>, passive_units::Shape)> = Vec::new();
    let mut wells = Vec::new();
    for shape in tree.flat(0) {
        let shape = shape?;
        let message = shape.message(tree);
        if message.layer == "nwell" {
            wells.push(shape.rect);
        }
        paths.push((
            shape.path.clone(),
            passive_units::Shape {
                layer: message.layer.clone(),
                rect: shape.rect,
                net: message.net.clone(),
            },
        ));
    }
    let mut by_path: HashMap<&str, Vec<passive_units::Shape>> = HashMap::new();
    for (path, shape) in &paths {
        by_path.entry(path).or_default().push(shape.clone());
    }
    let placed = placed_of(tree, &by_path, modules)?;
    passive_units::units_with_modules(tree.name(0), &placed, &wells, modules, rules)
        .map_err(Failure::Units)
}
