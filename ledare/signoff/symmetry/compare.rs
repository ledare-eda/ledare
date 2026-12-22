// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The symmetry check's comparison of the pairs: each net's capacitances and
//! the resistances in its network, of the extracted netlist, with its
//! mirror image's, through the mirror images that the top module's symmetric
//! and mirrored pairs give, where its explicit intents ask for them
//! (`compare`, with `flat_mirror`, `Mirrors`, `required` and `symmetric`),
//! of the flat schematic that a report's comparisons share (`Schematic`).
//! mirror.py's docstring says what it holds and why.
//!
//! The capacitances are summed (`parasitics`); the resistances are
//! solved (`networks`), on sign-off's sparse LU. Each count, name, order and
//! refusal is the one that mirror.py's comparison gave, which this crate
//! replaced (proposals/done/layout_in_rust.md, step 16h), and every block's
//! symmetry reports are held to main's bytes by each MR that edits it.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use circuit::devices;
use circuit::electrical::{self, Comparison as Kind};
use circuit::modules::Modules;
use circuit::symmetry::{self, Failure, Map};
use circuit_rust_proto::ledare::{Intent, Module, Package, intent, module::Body};

use crate::Raised;
use crate::allocation::{self, Owner, Sizing, Transistors, Unowned};
use crate::cards::Card;
use crate::networks;
use crate::parasitics;
use net_names::{self as names, Card as _, LEVELS};

#[cfg(test)]
#[path = "compare_tests.rs"]
mod tests;

/// A value matches its mirror image's if they differ by at most the
/// absolute tolerance plus the relative tolerance of the larger (`check`):
/// of capacitances in fF, of resistances in ohms.
pub const CAPACITANCE_TOLERANCE: (f64, f64) = (0.01, 0.01);
pub const RESISTANCE_TOLERANCE: (f64, f64) = (1.0, 0.02);

/// What a parasitic is of, as the sign-off table's places name it
/// (`SymmetryMismatch.nets`): its nets, and a resistance's terminals'
/// devices. Shared, as the names are, by every comparison of a group.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Of {
    pub nets: Vec<String>,
    pub devices: Vec<String>,
}

/// A parasitic of the layout that differs from its mirror image's
/// (`Mismatch`), and what each is of.
#[derive(Clone, Debug, PartialEq)]
pub struct Mismatch {
    pub quantity: Rc<str>,
    pub mirror: Rc<str>,
    pub value: f64,
    pub mirror_value: f64,
    pub unit: &'static str,
    pub of: Rc<Of>,
    pub mirror_of: Rc<Of>,
}

/// A parasitic of the layout compared with its mirror image's, and the most
/// by which the two may differ (`Compared`), and what each is of.
#[derive(Clone, Debug, PartialEq)]
pub struct Compared {
    pub quantity: Rc<str>,
    pub mirror: Rc<str>,
    pub value: f64,
    pub mirror_value: f64,
    pub unit: &'static str,
    pub limit: f64,
    pub of: Rc<Of>,
    pub mirror_of: Rc<Of>,
}

/// A coupling-placement diagnostic entry comparing `Σ (C_ab / C_tot) · R_eff(a, t)`
/// at a terminal `t` on a resistive net against its mirror image `t'`.
/// Diagnostic only: never counted in `compared` or `mismatches`.
#[derive(Clone, Debug, PartialEq)]
pub struct CouplingPlacement {
    pub quantity: Rc<str>,
    pub mirror: Rc<str>,
    pub value: f64,
    pub mirror_value: f64,
    pub capacitance: f64,
    pub mirror_capacitance: f64,
    pub unit: &'static str,
    pub ported: bool,
    pub of: Rc<Of>,
    pub mirror_of: Rc<Of>,
}

/// How many parasitics were compared, those that differ, the nets that the
/// mirrored pairs give no mirror image, sorted, and each value compared
/// within a limit (`Comparison`), plus diagnostic coupling-placement figures.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comparison {
    pub compared: usize,
    pub mismatches: Vec<Mismatch>,
    pub unmirrored: Vec<String>,
    pub comparisons: Vec<Compared>,
    pub coupling_placements: Vec<CouplingPlacement>,
}

/// The mirror images of the nets and devices of a flat netlist, by their
/// flat names, and the nets that have none (`FlatMirror`); and the name of
/// each, by its flat name, as the sign-off table's places and the
/// quantities' words name it (`SymmetryMismatch.nets`): of the top module
/// its own, of a placed block by its instances' path, "X1/mid" for
/// "XX1.mid", a net by the outermost module that has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlatMirror {
    pub nets: HashMap<String, String>,
    pub devices: HashMap<String, String>,
    pub unmirrored: BTreeSet<String>,
    pub net_names: HashMap<String, String>,
    pub device_names: HashMap<String, String>,
}

impl FlatMirror {
    /// The mirror image of `net`, itself where the map has none.
    pub fn net<'a>(&'a self, net: &'a str) -> &'a str {
        self.nets.get(net).map_or(net, String::as_str)
    }

    /// The mirror image of `device`, itself where the map has none.
    pub fn device<'a>(&'a self, device: &'a str) -> &'a str {
        self.devices.get(device).map_or(device, String::as_str)
    }

    /// Net or node `net` of the flat netlist as a place names it: a net of
    /// the circuit by its path, any other node, as a substrate's "0", by
    /// its own name.
    pub fn net_name(&self, net: &str) -> String {
        self.net_names
            .get(net)
            .map_or_else(|| net.to_string(), String::clone)
    }

    /// Device `device` of the flat netlist as a place names it: by its path
    /// in the schematic, "X1/X3/M1a" of "XX1.XX3.M1a".
    pub fn device_name(&self, device: &str) -> String {
        self.device_names
            .get(device)
            .map_or_else(|| device.to_string(), String::clone)
    }

    /// What a resistance between terminals of `devices` on `net` is of: the
    /// net, and the devices each once, in order, a pin's none, those that
    /// a terminal joins by "+", "R1a+R1b", each, by their names as a place
    /// names them.
    fn resistance_of(&self, net: &str, devices: [&str; 2]) -> Of {
        let mut named: Vec<String> = Vec::new();
        for device in devices.iter().filter(|d| **d != "pin") {
            for one in device.split('+') {
                let name = self
                    .device_names
                    .get(one)
                    .map_or_else(|| one.to_string(), String::clone);
                if !named.contains(&name) {
                    named.push(name);
                }
            }
        }
        Of {
            nets: vec![self.net_name(net)],
            devices: named,
        }
    }

    /// What a coupling-placement diagnostic on `net` coupled to `other` at
    /// `device` is of: both nets and the terminal's device(s), as places name
    /// them.
    fn coupling_placement_of(&self, net: &str, other: &str, device: &str) -> Of {
        let mut named: Vec<String> = Vec::new();
        for one in device.split('+') {
            let name = self
                .device_names
                .get(one)
                .map_or_else(|| one.to_string(), String::clone);
            if !named.contains(&name) {
                named.push(name);
            }
        }
        Of {
            nets: vec![self.net_name(net), self.net_name(other)],
            devices: named,
        }
    }
}

/// The symmetry's failure as the Python raised it: a `SymmetryError` in its
/// words; a lookup's `KeyError` in the words of Python's, the key's repr,
/// which the library writes after what it looked up ("part 'M3'", "module
/// 'leaf'", "terminal 'b'"); and an input's `ValueError`, which a validated
/// circuit never gives, in the library's words.
pub fn failed(failure: Failure) -> Raised {
    match failure {
        Failure::Symmetry(words) => Raised::new("ledare.circuit.symmetry.SymmetryError", words),
        Failure::Missing(missing) => {
            let words = ["part ", "module ", "terminal "]
                .iter()
                .find_map(|what| missing.0.strip_prefix(what))
                .unwrap_or(&missing.0);
            Raised::new("KeyError", words)
        }
        Failure::Unsupported(unsupported) => Raised::new("ValueError", unsupported.0),
    }
}

/// `package`'s top module, as `next` finds it: a StopIteration where it has
/// none (`_top`).
pub fn top(package: &Package) -> Result<&Module, Raised> {
    package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .ok_or_else(|| Raised::new("StopIteration", ""))
}

/// The intents of `module`'s netlist, none where it has no netlist, as
/// protobuf reads an unset message's.
pub fn intents(module: &Module) -> &[Intent] {
    match &module.body {
        Some(Body::Netlist(netlist)) => &netlist.intents,
        _ => &[],
    }
}

/// A module of the walk of `flat_mirror`: its name, the prefixes of its
/// flat names and of their mirror images', whether it is its own mirror
/// image, and how deep it is.
struct Frame {
    name: String,
    path: String,
    instances: Vec<String>,
    mirror_path: String,
    own: bool,
    level: usize,
}

/// The mirror image of each net and each device of the flat netlist of
/// `package`'s top module: with `mirrored`, its
/// mirrored pairs are pairs too, so that some of its nets may have none;
/// without, the mirrored parts are their own mirror images. Inside an
/// instance that is its own mirror image, nets and devices map by its
/// module's symmetry; inside one of a pair, to the same in the other. The
/// walk is the Python's, depth first in the instances' order, on a stack of
/// its own, refused `LEVELS` deep as the names' walk is. It names each net
/// and device as a place names it too (`net_names`, `device_names`), a net
/// of a placed block that a port carries out by its parent's.
pub fn flat_mirror(package: &Package, mirrored: bool) -> Result<FlatMirror, Raised> {
    let modules = Modules::of(package);
    let mut found = FlatMirror::default();
    let mut stack = vec![Frame {
        name: package.top.clone(),
        path: String::new(),
        instances: Vec::new(),
        mirror_path: String::new(),
        own: true,
        level: 0,
    }];
    while let Some(frame) = stack.pop() {
        if frame.level >= LEVELS {
            return Err(Raised::new(
                "RecursionError",
                "maximum recursion depth exceeded",
            ));
        }
        let module = modules
            .get(&frame.name)
            .ok_or_else(|| Raised::new("KeyError", ledare_literals::quoted(&frame.name)))?;
        let top = frame.name == package.top;
        let (local_nets, local_parts): (Map, Map) = if top && mirrored {
            let nets = symmetry::partial(&modules, &frame.name).map_err(failed)?;
            let mut parts = symmetry::pairs(module).map_err(failed)?;
            parts.extend(symmetry::mirrored(module).map_err(failed)?);
            (nets, parts)
        } else if frame.own {
            let nets = symmetry::mirror(&modules, &frame.name).map_err(failed)?;
            (nets, symmetry::pairs(module).map_err(failed)?)
        } else {
            (Map::new(), Map::new())
        };
        let ports: HashSet<&str> = if top {
            HashSet::new()
        } else {
            module.ports.iter().map(|p| p.name.as_str()).collect()
        };
        let Some(Body::Netlist(netlist)) = &module.body else {
            continue;
        };
        for net in &netlist.nets {
            if !ports.contains(net.as_str()) {
                found.net_names.insert(
                    format!("{}{net}", frame.path),
                    signoff_items::device(&frame.instances, net),
                );
            }
            if top && !local_nets.contains_key(net) {
                found.unmirrored.insert(net.clone());
            } else if !ports.contains(net.as_str()) {
                let image = local_nets.get(net).unwrap_or(net);
                found.nets.insert(
                    format!("{}{net}", frame.path),
                    format!("{}{image}", frame.mirror_path),
                );
            }
        }
        for device in &netlist.devices {
            let image = local_parts.get(&device.name).unwrap_or(&device.name);
            found.device_names.insert(
                format!("{}{}", frame.path, device.name),
                signoff_items::device(&frame.instances, &device.name),
            );
            found.devices.insert(
                format!("{}{}", frame.path, device.name),
                format!("{}{image}", frame.mirror_path),
            );
        }
        // Pushed last first, so that they are walked in their order.
        for instance in netlist.instances.iter().rev() {
            let other = local_parts.get(&instance.name).unwrap_or(&instance.name);
            let mut instances = frame.instances.clone();
            instances.push(instance.name.clone());
            stack.push(Frame {
                name: instance.module.clone(),
                path: format!("{}{}", frame.path, names::inside(&instance.name, "")),
                instances,
                mirror_path: format!("{}{}", frame.mirror_path, names::inside(other, "")),
                own: frame.own && *other == instance.name,
                level: frame.level + 1,
            });
        }
    }
    Ok(found)
}

/// The mirror images of the symmetric and the mirrored pairs, and, where
/// they give some net none and the top module has symmetric pairs, those of
/// the symmetric pairs alone (`_mirrors`).
pub struct Mirrors {
    pub flat: FlatMirror,
    symmetric: Option<FlatMirror>,
}

impl Mirrors {
    pub fn of(package: &Package) -> Result<Mirrors, Raised> {
        let flat = flat_mirror(package, true)?;
        let symmetric = if !flat.unmirrored.is_empty()
            && !symmetry::pairs(top(package)?).map_err(failed)?.is_empty()
        {
            Some(flat_mirror(package, false)?)
        } else {
            None
        };
        Ok(Mirrors { flat, symmetric })
    }

    /// The mirror images through which a parasitic of `nets` is compared:
    /// the pairs', unless they give one of the nets none, and then the
    /// symmetric pairs', if any; None if there are none (`through`).
    pub fn through<'a>(&'a self, nets: &[&str]) -> Option<&'a FlatMirror> {
        if nets.iter().any(|net| self.flat.unmirrored.contains(*net)) {
            self.symmetric.as_ref()
        } else {
            Some(&self.flat)
        }
    }
}

/// Whether an explicit intent of `package`'s top module asks for the
/// comparison of `kind` between `pair` and `image`, each of one net or two,
/// a set (`_required`).
pub fn required(
    package: &Package,
    kind: Kind,
    pair: &[&str],
    image: &[&str],
) -> Result<bool, Raised> {
    // A set of one net is the pair of it twice, which an exclusion is only
    // where both its ends are the net, as Python's frozensets compare.
    let two =
        |nets: &[&str]| -> [String; 2] { [nets[0].to_string(), nets[nets.len() - 1].to_string()] };
    let (pair, image) = (two(pair), two(image));
    Ok(intents(top(package)?)
        .iter()
        .any(|intent| match &intent.kind {
            Some(intent::Kind::MirrorParasitics(value)) => {
                electrical::covers(value, kind, [&pair[0], &pair[1]], [&image[0], &image[1]])
            }
            _ => false,
        }))
}

/// A terminal of an extracted device that is a schematic device: its
/// representative label (the first matched schematic device's, as pairs'
/// resistance descriptions name it), each matched schematic device's name and
/// its own terminal label on this net (in device-name order, so parallel
/// devices wired opposite ways each resolve their own terminal), its node and
/// its net.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Terminal {
    pub label: &'static str,
    pub members: Vec<(String, &'static str)>,
    pub node: String,
    pub net: String,
}

/// The terminal labels of one schematic `device` in the pin order of the
/// `extracted` device it matched, with `""` for a MOSFET's bulk.
fn device_labels(
    extracted: &names::Device,
    device: &names::Device,
    mosfets: &HashSet<String>,
    diodes: &HashSet<String>,
) -> Result<Vec<&'static str>, Raised> {
    let (mut labels, ends): (Vec<&'static str>, Option<(usize, usize)>) =
        if mosfets.contains(&device.cell) && device.nets.len() == 4 {
            (vec!["d", "g", "s", ""], Some((0, 2)))
        } else if diodes.contains(&device.cell) {
            // Its anode and cathode, in order, which `matched` holds.
            (vec!["a", "c"], None)
        } else {
            let all = ["a", "b", "body"];
            (all[..device.nets.len().min(3)].to_vec(), Some((0, 1)))
        };
    // Magic writes the ends (a MOSFET's source and drain, or a passive's a
    // and b) either way round; compare against this schematic device's own
    // pin order so parallel devices wired opposite ways each keep their own
    // terminal labels.
    if let Some((first, second)) = ends {
        let index = || Raised::new("IndexError", "list index out of range");
        let (Some(at), Some(schematic)) = (extracted.nets.get(first), device.nets.get(first))
        else {
            return Err(index());
        };
        if at != schematic {
            if second >= labels.len() {
                return Err(index());
            }
            labels.swap(first, second);
        }
    }
    Ok(labels)
}

/// One extracted device card matched to one or more schematic devices: its
/// combined name (`M1a+M1b`), sorted schematic member names, matched extracted
/// device (with cell mapped through `cells`, its name the card's, by which
/// the extraction's typed result gives its size), and its terminals
/// (excluding a MOSFET's bulk).
pub(crate) struct ExtractedCard {
    pub(crate) name: String,
    pub(crate) members: Vec<String>,
    pub(crate) extracted: names::Device,
    pub(crate) terminals: Vec<Terminal>,
}

/// What a report's comparisons, the pairs' and the matched groups', read
/// once of a package's flat schematic: the mirror images of its nets and
/// devices (`Mirrors`); one walk of its devices with their paths
/// (`net_names::schematic_devices_with_paths`); the flat netlist's nets, of
/// the walk and the top module (`net_names::flat_nets_of`); the walk's
/// devices by their keys, each key's in the walk's order the devices that
/// an extracted card of it may be (`net_names::matched`'s), with the cells
/// that make a MOSFET's or a diode's key; and the extracted netlist's cards
/// matched against them, and whose each card of MOSFETs in parallel is, the
/// first time that a comparison asks, of the one netlist, PDK and evidence
/// that a report's comparisons read.
pub struct Schematic<'p> {
    pub(crate) package: &'p Package,
    pub(crate) mirrors: Mirrors,
    pub(crate) walk: Vec<names::SchematicDevice<'p>>,
    pub(crate) nets: HashSet<String>,
    pub(crate) keyed: HashMap<names::Key, Vec<usize>>,
    pub(crate) mosfets: HashSet<String>,
    pub(crate) diodes: HashSet<String>,
    extracted: OnceCell<Vec<ExtractedCard>>,
    transistors: OnceCell<Transistors>,
}

impl<'p> Schematic<'p> {
    /// Of `package`: its mirror images first, then its walk, as each
    /// comparison read them.
    ///
    /// # Errors
    ///
    /// The mirror images' refusal (`Mirrors::of`), the walk's, or a
    /// package without its top module.
    pub fn of(package: &'p Package) -> Result<Schematic<'p>, Raised> {
        let mirrors = Mirrors::of(package)?;
        let walk = names::schematic_devices_with_paths(package)?;
        let nets = names::flat_nets_of(top(package)?, walk.iter().map(|walked| &walked.device));
        let (mosfets, diodes) = (names::mosfet_cells(package), names::diode_cells(package));
        let mut keyed: HashMap<names::Key, Vec<usize>> = HashMap::new();
        for (at, walked) in walk.iter().enumerate() {
            keyed
                .entry(walked.device.key(&mosfets, &diodes))
                .or_default()
                .push(at);
        }
        Ok(Schematic {
            package,
            mirrors,
            walk,
            nets,
            keyed,
            mosfets,
            diodes,
            extracted: OnceCell::new(),
            transistors: OnceCell::new(),
        })
    }

    /// The walk's devices of each key, in the walk's order.
    pub(crate) fn keyed(&self) -> impl Iterator<Item = Vec<&names::Device>> + '_ {
        (self.keyed.values()).map(|at| at.iter().map(|&k| &self.walk[k].device).collect())
    }

    /// The extracted netlist's `cards` matched against the walk's devices,
    /// with `cells` mapping the cells that Magic extracts devices as to the
    /// schematic's (`extracted_cards`), the first time that a comparison
    /// asks.
    pub(crate) fn extracted(
        &self,
        cards: &[Card<'_>],
        cells: &HashMap<String, String>,
    ) -> Result<&[ExtractedCard], Raised> {
        if let Some(found) = self.extracted.get() {
            return Ok(found);
        }
        let found = extracted_cards(cards, self, cells)?;
        Ok(self.extracted.get_or_init(|| found))
    }

    /// Whose each of the matched `cards` of MOSFETs in parallel is, of what
    /// `sizing` reads of the extraction and the cells
    /// (`allocation::transistors`), the first time that a comparison asks.
    pub(crate) fn transistors(
        &self,
        cards: &[ExtractedCard],
        sizing: &Sizing<'_>,
    ) -> Result<&Transistors, Raised> {
        if let Some(found) = self.transistors.get() {
            return Ok(found);
        }
        let found = allocation::transistors(cards, self, sizing)?;
        Ok(self.transistors.get_or_init(|| found))
    }
}

/// Matches extracted device cards against the flat schematic `schematic`
/// (identical to `net_names::matched`) and resolves per-member terminal
/// labels on every non-bulk pin.
fn extracted_cards(
    cards: &[Card<'_>],
    schematic: &Schematic<'_>,
    cells: &HashMap<String, String>,
) -> Result<Vec<ExtractedCard>, Raised> {
    let (nets, mosfets, diodes) = (&schematic.nets, &schematic.mosfets, &schematic.diodes);
    let prefixes: BTreeSet<char> = devices::Kind::ALL
        .iter()
        .flat_map(|kind| devices::facts(*kind).extracted_prefixes.chars())
        .collect();
    let mut extracted_all: Vec<names::Device> = Vec::new();
    for card in cards {
        if !prefixes.contains(&card.kind()?) {
            continue;
        }
        let nodes = card.nodes();
        extracted_all.push(names::Device {
            name: card.name()?.to_string(),
            cell: card.value()?.to_string(),
            nets: nodes.iter().map(|n| names::net(n, nets)).collect(),
            nodes: nodes.iter().map(|n| n.to_string()).collect(),
        });
    }
    let mut found = Vec::new();
    for mut extracted in extracted_all {
        if let Some(cell) = cells.get(&extracted.cell) {
            extracted.cell = cell.clone();
        }
        let Some(devices) = schematic.keyed.get(&extracted.key(mosfets, diodes)) else {
            continue;
        };
        let mut by_member: Vec<(&names::Device, Vec<&'static str>)> = devices
            .iter()
            .map(|&k| {
                let d = &schematic.walk[k].device;
                Ok((d, device_labels(&extracted, d, mosfets, diodes)?))
            })
            .collect::<Result<_, Raised>>()?;
        let primary = by_member[0].1.clone();
        by_member.sort_by(|(a, _), (b, _)| a.name.cmp(&b.name));
        let members: Vec<String> = by_member.iter().map(|(d, _)| d.name.clone()).collect();
        let name = members.join("+");
        let terminals = primary
            .iter()
            .enumerate()
            .zip(&extracted.nodes)
            .zip(&extracted.nets)
            .filter(|(((_, label), _), _)| !label.is_empty())
            .map(|(((i, &label), node), net)| Terminal {
                label,
                members: by_member
                    .iter()
                    .filter_map(|(d, labels)| {
                        labels
                            .get(i)
                            .filter(|l| !l.is_empty())
                            .map(|&l| (d.name.clone(), l))
                    })
                    .collect(),
                node: node.clone(),
                net: net.clone(),
            })
            .collect();
        found.push(ExtractedCard {
            name,
            members,
            extracted,
            terminals,
        });
    }
    Ok(found)
}

/// A terminal as the comparison of resistances names it: its device's name,
/// or "pin", and its label, borrowed from the terminals' list.
type Named<'a> = (&'a str, &'a str);

/// The devices that a terminal's card may be, each with its own pin's
/// label (`Terminal.members`); none of the pin's.
type Members<'a> = &'a [(String, &'static str)];

/// The terminal that is compared with its mirror image as one with another:
/// a part's two ends, which may be either way round in its mirror image
/// (`_end`).
fn end<'a>((device, label): Named<'a>) -> Named<'a> {
    let label = match label {
        "d" | "s" => "d/s",
        "a" | "b" => "a/b",
        other => other,
    };
    (device, label)
}

/// A terminal as a quantity names it: "the pin", or each device that its
/// card may be, by its path in the schematic, with its own pin, as a
/// reference names a pin, " or " between them: "M1.d", "R1.a or R2.a" of
/// resistors in parallel, "R1.a or R2.b" of a pair wired opposite ways,
/// "X1/X3/R1a.a or X1/X3/R1b.a" of a placed block's
/// (proposals/done/names_and_terminals.md, "A device that one card may be").
fn terminal(names: &FlatMirror, (device, _): Named<'_>, members: Members<'_>) -> String {
    if device == "pin" {
        return signoff_checks::symmetry_items::THE_PIN.to_string();
    }
    let pins: Vec<String> = members
        .iter()
        .map(|(member, label)| circuit_references::pin(&names.device_name(member), label))
        .collect();
    signoff_checks::symmetry_items::format_resistance_terminal(&pins)
}

/// A terminal as a quantity names it from a comparison's key alone, which
/// a mirror image with no paths has, no extracted terminal giving its
/// members' pins: "the pin", or each device of the key with each pin that
/// the key's label stands for, a part's ends either way round, `end`'s
/// "d/s" as "M1.d or M1.s", " or " between them.
fn key_terminal(names: &FlatMirror, (device, label): Named<'_>) -> String {
    if device == "pin" {
        return signoff_checks::symmetry_items::THE_PIN.to_string();
    }
    let pins: Vec<&str> = match label {
        "d/s" => vec!["d", "s"],
        "a/b" => vec!["a", "b"],
        other => vec![other],
    };
    let formatted: Vec<String> = device
        .split('+')
        .flat_map(|one| {
            let name = names.device_name(one);
            pins.iter()
                .map(move |pin| circuit_references::pin(&name, pin))
                .collect::<Vec<_>>()
        })
        .collect();
    signoff_checks::symmetry_items::format_resistance_terminal(&formatted)
}

/// The resistances between two terminals of a net, with a part's ends as
/// one: the net and the two, in order, each borrowed, as Python's tuples
/// share their strings.
type Key<'a> = (&'a str, Named<'a>, Named<'a>);

/// A terminal on a net: its name, its node and its card's members, each
/// with its own pin.
type Point<'a> = (Named<'a>, &'a str, Members<'a>);

/// `a` and `b` in order, as Python's `sorted` of two gives them.
fn sorted<T: Ord>(a: T, b: T) -> (T, T) {
    if b < a { (b, a) } else { (a, b) }
}

/// Python's `max` of two floats: the first, unless the second is greater.
fn python_max(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

/// Counts a comparison of `value` with its mirror image's, `other`, within
/// the absolute tolerance plus the relative of the larger; a mismatch where
/// they differ by more (`compare`'s `check`). The names are shared, as the
/// Python's strings are, by every comparison of a group.
fn check(
    found: &mut Comparison,
    (quantity, of): (&Rc<str>, &Rc<Of>),
    (mirror, mirror_of): (&Rc<str>, &Rc<Of>),
    (value, other): (f64, f64),
    unit: &'static str,
    (absolute, relative): (f64, f64),
) {
    found.compared += 1;
    let limit = absolute + relative * python_max(value, other);
    if (value - other).abs() > limit {
        found.mismatches.push(Mismatch {
            quantity: Rc::clone(quantity),
            mirror: Rc::clone(mirror),
            value,
            mirror_value: other,
            unit,
            of: Rc::clone(of),
            mirror_of: Rc::clone(mirror_of),
        });
    }
    found.comparisons.push(Compared {
        quantity: Rc::clone(quantity),
        mirror: Rc::clone(mirror),
        value,
        mirror_value: other,
        unit,
        limit,
        of: Rc::clone(of),
        mirror_of: Rc::clone(mirror_of),
    });
}

/// The capacitance between two nets and its mirror image's, the lesser
/// first (`compared_capacitances`).
pub type MirroredCapacitances = (BTreeSet<String>, BTreeSet<String>);

/// The capacitances that the pairs compare with their mirror images', of
/// `package`'s `capacitances`, each pair of nets that a card of the
/// extracted netlist couples, in fF: each with its image through the mirror
/// that its nets have (`Mirrors::through`), where that is another pair and
/// an explicit intent asks for the comparison (`required`), once, the
/// lesser first, so that the comparison's name, orientation and order don't
/// depend on whether a 0 fF pair has a capacitor card in the extracted
/// netlist. A pair whose image has no card either is compared by neither.
pub fn compared_capacitances(
    package: &Package,
    mirrors: &Mirrors,
    capacitances: &HashMap<BTreeSet<String>, f64>,
) -> Result<BTreeSet<MirroredCapacitances>, Raised> {
    let mut keys: Vec<&BTreeSet<String>> = capacitances.keys().collect();
    keys.sort();
    let mut found: BTreeSet<MirroredCapacitances> = BTreeSet::new();
    for pair in keys {
        let nets: Vec<&str> = pair.iter().map(String::as_str).collect();
        let Some(mirrored) = mirrors.through(&nets) else {
            continue;
        };
        let image: BTreeSet<String> = nets
            .iter()
            .map(|net| mirrored.net(net).to_string())
            .collect();
        if image == *pair {
            continue;
        }
        let canonical = if image < *pair {
            (image, (*pair).clone())
        } else {
            ((*pair).clone(), image)
        };
        if found.contains(&canonical) {
            continue;
        }
        let first_nets: Vec<&str> = canonical.0.iter().map(String::as_str).collect();
        let second_nets: Vec<&str> = canonical.1.iter().map(String::as_str).collect();
        if !required(package, Kind::Capacitance, &first_nets, &second_nets)? {
            continue;
        }
        found.insert(canonical);
    }
    Ok(found)
}

/// Compares the parasitics of the extracted netlist's `cards` of
/// `package`'s top module, whose flat schematic is `schematic`, with those
/// of their mirror images, where they have one; `sizing` maps the cells that
/// Magic extracts devices as to the schematic's, and tells the cards of
/// MOSFETs in parallel apart, each terminal of which is its owner's.
///
/// # Errors
///
/// A MirrorError of a net whose resistances an intent asks to compare, where
/// evidence that tells its cards of MOSFETs in parallel apart is missing or
/// contradicts itself, or one of them has no card.
pub fn compare(
    cards: &[Card<'_>],
    package: &Package,
    schematic: &Schematic<'_>,
    sizing: &Sizing<'_>,
) -> Result<Comparison, Raised> {
    let mirrors = &schematic.mirrors;
    let known = &schematic.nets;
    let mut found = Comparison::default();
    // Its nets, in the order of their flat names, each by its name in the
    // circuit, as a place names it.
    let capacitance = |pair: &BTreeSet<String>| -> Rc<str> {
        let nets: Vec<String> = pair.iter().map(|net| mirrors.flat.net_name(net)).collect();
        signoff_checks::symmetry_items::format_capacitance(&nets).into()
    };
    // Its nets, in the words' order, as a place names them.
    let capacitance_of = |pair: &BTreeSet<String>| -> Rc<Of> {
        Rc::new(Of {
            nets: pair.iter().map(|net| mirrors.flat.net_name(net)).collect(),
            devices: Vec::new(),
        })
    };

    // Each pair's capacitance in fF, of `parasitics`' farads.
    let capacitances: HashMap<BTreeSet<String>, f64> = parasitics::capacitances(cards, known)?
        .into_iter()
        .map(|(pair, farads)| (pair, farads / 1e-15))
        .collect();
    let compared_pairs = compared_capacitances(package, mirrors, &capacitances)?;
    for (first, second) in &compared_pairs {
        let values = (
            capacitances.get(first).copied().unwrap_or(0.0),
            capacitances.get(second).copied().unwrap_or(0.0),
        );
        let (quantity, mirror) = (capacitance(first), capacitance(second));
        let (of, mirror_of) = (capacitance_of(first), capacitance_of(second));
        check(
            &mut found,
            (&quantity, &of),
            (&mirror, &mirror_of),
            values,
            "fF",
            CAPACITANCE_TOLERANCE,
        );
    }

    let top = top(package)?;
    let ports: HashSet<&str> = top.ports.iter().map(|p| p.name.as_str()).collect();
    // The terminals on each net, the nets in the order first met: the
    // schematic device's name and terminal, and the node. A resistor's body
    // is left out, as a MOSFET's bulk is: it touches nothing but its
    // capacitances to the substrate, so it carries their charging current
    // alone. Those count in the totals of the resistor's nets to the
    // substrate's, which the capacitances above compare where a net's image
    // is another net, not resistor by resistor. A card of MOSFETs in
    // parallel is its owner's alone, a dummy's no device's; where its owner
    // isn't known, its nets' resistances can't be compared, and say why.
    let extracted = schematic.extracted(cards, &sizing.extracted_cells)?;
    let transistors = schematic.transistors(extracted, sizing)?;
    let mut unowned: BTreeMap<&str, &str> = (transistors.absent.iter())
        .map(|(net, why)| (net.as_str(), &**why))
        .collect();
    let mut terminals: Vec<(&str, Vec<Point<'_>>)> = Vec::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    for (card_at, card) in extracted.iter().enumerate() {
        let owner = transistors.owner(card_at);
        if owner == Some(&Owner::Dummy) {
            continue;
        }
        for terminal in (card.terminals.iter()).filter(|terminal| terminal.label != "body") {
            let whole = (card.name.as_str(), terminal.label);
            let (named, members) = match owner {
                Some(Owner::Unowned(why)) => {
                    let (Unowned::Missing(why) | Unowned::Contradicted(why)) = &**why;
                    unowned.entry(&terminal.net).or_insert(why);
                    continue;
                }
                Some(Owner::Member(device)) => {
                    let own = terminal.members.iter().find(|(d, _)| d == device);
                    let own = own.expect("an owner on its card's nets");
                    ((own.0.as_str(), own.1), std::slice::from_ref(own))
                }
                Some(Owner::Pooled | Owner::Dummy) | None => (whole, terminal.members.as_slice()),
            };
            let k = *at.entry(terminal.net.as_str()).or_insert_with(|| {
                terminals.push((terminal.net.as_str(), Vec::new()));
                terminals.len() - 1
            });
            terminals[k]
                .1
                .push((named, terminal.node.as_str(), members));
        }
    }
    let names = &mirrors.flat;
    let networks = networks::networks(cards, known)?;
    let none = Vec::new();
    // The resistances between the terminals of two devices (or a pin), by
    // net and the two terminals, with a part's ends as one, and the group's
    // description, by the terminals first met.
    let mut groups: HashMap<Key<'_>, (Vec<f64>, Rc<str>)> = HashMap::new();
    // The mirror images through which a net's resistances are compared, where
    // it has one and an intent asks.
    let asked = |net: &str| -> Result<Option<&FlatMirror>, Raised> {
        let Some(mirrored) = mirrors.through(&[net]) else {
            return Ok(None);
        };
        let asks = required(package, Kind::Resistance, &[net], &[mirrored.net(net)])?;
        Ok(asks.then_some(mirrored))
    };
    for (net, why) in unowned {
        if asked(net)?.is_some() {
            return Err(Raised::new(
                networks::MIRROR_ERROR,
                format!(
                    "the resistances on {} can't be compared: {why}",
                    names.net_name(net)
                ),
            ));
        }
    }
    for (net, on_net) in &terminals {
        let Some(mirrored) = asked(net)? else {
            continue;
        };
        let mut points: Vec<Point<'_>> = on_net.clone();
        if ports.contains(net) && mirrored.net(net) != *net {
            points.push((("pin", ""), net, &[]));
        }
        if points.len() < 2 {
            continue;
        }
        let nodes: Vec<&str> = points.iter().map(|&(_, node, _)| node).collect();
        let ohms = networks::resistances(net, networks.get(*net).unwrap_or(&none), &nodes)?;
        for i in 0..points.len() {
            for j in i + 1..points.len() {
                let (a, b) = sorted((points[i].0, points[i].2), (points[j].0, points[j].2));
                let (ea, eb) = sorted(end(a.0), end(b.0));
                groups
                    .entry((net, ea, eb))
                    .or_insert_with(|| {
                        let words = signoff_checks::symmetry_items::format_resistance(
                            &names.net_name(net),
                            &terminal(names, a.0, a.1),
                            &terminal(names, b.0, b.1),
                            None,
                        );
                        (Vec::new(), words.into())
                    })
                    .0
                    .push(ohms[i][j]);
            }
        }
    }
    for (values, _) in groups.values_mut() {
        values.sort_by(f64::total_cmp);
    }

    let describe = |net: &str, a: Named<'_>, b: Named<'_>| -> String {
        signoff_checks::symmetry_items::format_resistance(
            &names.net_name(net),
            &key_terminal(names, a),
            &key_terminal(names, b),
            None,
        )
    };
    // The groups' devices' names, which an image's must be to be a group's.
    let seen: HashSet<&str> = groups.keys().flat_map(|(_, a, b)| [a.0, b.0]).collect();
    let mut keys: Vec<&Key<'_>> = groups.keys().collect();
    keys.sort();
    // The groups compared as another's image, by the map's own keys.
    let mut compared_groups: HashSet<&Key<'_>> = HashSet::new();
    for key in keys {
        let (net, a, b) = *key;
        let mirrored = mirrors
            .through(&[net])
            .expect("only nets that have mirror images have groups");
        // A terminal's devices' mirror images, sorted, its label the same.
        let mirror_devices = |group: &str| -> String {
            let mut images: Vec<&str> = group.split('+').map(|d| mirrored.device(d)).collect();
            images.sort_unstable();
            images.join("+")
        };
        let (ia, ib) = (mirror_devices(a.0), mirror_devices(b.0));
        let (ma, mb) = sorted((ia.as_str(), a.1), (ib.as_str(), b.1));
        let image_net = mirrored.net(net);
        // The image as a group's key, where its names are the groups'.
        let stored = match (seen.get(ma.0), seen.get(mb.0)) {
            (Some(&da), Some(&db)) => groups.get_key_value(&(image_net, (da, ma.1), (db, mb.1))),
            _ => None,
        };
        if stored.is_some_and(|(k, _)| k == key) || compared_groups.contains(key) {
            continue;
        }
        let (values, quantity) = &groups[key];
        let (others, mirror): (&[f64], Rc<str>) = match stored {
            Some((k, (others, mirror))) => {
                compared_groups.insert(k);
                (others, Rc::clone(mirror))
            }
            None => (&[], describe(image_net, ma, mb).into()),
        };
        // What each is of, the image of the devices that its key names, as
        // its words name them.
        let of = Rc::new(mirrored.resistance_of(net, [a.0, b.0]));
        let mirror_of = Rc::new(mirrored.resistance_of(image_net, [ma.0, mb.0]));
        if values.len() != others.len() {
            found.compared += 1;
            found.mismatches.push(Mismatch {
                quantity: signoff_checks::symmetry_items::with_paths(quantity, values.len()).into(),
                mirror: signoff_checks::symmetry_items::with_paths(&mirror, others.len()).into(),
                value: values.last().copied().unwrap_or(0.0),
                mirror_value: others.last().copied().unwrap_or(0.0),
                unit: "ohm",
                of,
                mirror_of,
            });
            continue;
        }
        for (&value, &other) in values.iter().zip(others) {
            check(
                &mut found,
                (quantity, &of),
                (&mirror, &mirror_of),
                (value, other),
                "ohm",
                RESISTANCE_TOLERANCE,
            );
        }
    }
    found.coupling_placements = coupling_placements(
        cards, package, known, mirrors, &ports, &terminals, &networks,
    )?;
    found.unmirrored = mirrors.flat.unmirrored.iter().cloned().collect();
    Ok(found)
}

/// Computes diagnostic coupling-placement comparisons across mirrored schematic
/// terminals on resistive nets: `Σ (C_ab / C_tot) · R_eff(a, t)` compared
/// against its mirror image `t'`. Never changes `compared` or `mismatches`.
fn coupling_placements(
    cards: &[Card<'_>],
    package: &Package,
    known: &HashSet<String>,
    mirrors: &Mirrors,
    ports: &HashSet<&str>,
    terminals: &[(&str, Vec<Point<'_>>)],
    networks: &HashMap<String, Vec<networks::Resistor>>,
) -> Result<Vec<CouplingPlacement>, Raised> {
    // Per-(host_net, coupled_net) capacitance distribution across host subnodes,
    // in farads, skipping intra-net and non-positive capacitors. Values per
    // subnode are collected and summed in sorted order so both repeated runs
    // and reordered capacitor cards give bit-identical totals and weights.
    let mut raw_pair: BTreeMap<(String, String), BTreeMap<String, Vec<f64>>> = BTreeMap::new();
    for card in cards {
        if card.kind()? != 'C' {
            continue;
        }
        let [node_a, node_b] = names::two(&card.nodes())?;
        let farads = names::number(card.value()?, 0)?;
        if !(farads > 0.0 && farads.is_finite()) {
            continue;
        }
        let net_a = names::net(node_a, known);
        let net_b = names::net(node_b, known);
        if net_a == net_b {
            continue;
        }
        raw_pair
            .entry((net_a.clone(), net_b.clone()))
            .or_default()
            .entry(node_a.to_string())
            .or_default()
            .push(farads);
        raw_pair
            .entry((net_b, net_a))
            .or_default()
            .entry(node_b.to_string())
            .or_default()
            .push(farads);
    }
    let by_pair: BTreeMap<(String, String), BTreeMap<String, f64>> = raw_pair
        .into_iter()
        .map(|(pair, nodes)| {
            let summed = nodes
                .into_iter()
                .map(|(node, mut vals)| {
                    vals.sort_by(f64::total_cmp);
                    (node, vals.into_iter().sum())
                })
                .collect();
            (pair, summed)
        })
        .collect();

    struct Partner<'a> {
        other: &'a str,
        dist: &'a BTreeMap<String, f64>,
        total_ff: f64,
    }

    // Group coupled partners by host net. Both outer and inner maps are
    // `BTreeMap`s so sums and solver distributions always iterate in sorted
    // subnode order.
    let mut partners_of: BTreeMap<&str, Vec<Partner<'_>>> = BTreeMap::new();
    for ((host, other), dist) in &by_pair {
        let total_ff = dist.values().sum::<f64>() / 1e-15;
        if total_ff > 0.0 {
            partners_of.entry(host.as_str()).or_default().push(Partner {
                other: other.as_str(),
                dist,
                total_ff,
            });
        }
    }

    // Keyed by (host_net, coupled_net, device, end_label).
    type PlacementKey<'a> = (&'a str, &'a str, Named<'a>);
    struct Entry<'a> {
        values: Vec<f64>,
        display_terminal: (Named<'a>, Members<'a>),
        capacitance_ff: f64,
        has_resistors: bool,
    }

    let mut entries: HashMap<PlacementKey<'_>, Entry<'_>> = HashMap::new();
    for (net, on_net) in terminals {
        if on_net.is_empty() {
            continue;
        }
        let Some(partners) = partners_of.get(*net) else {
            continue;
        };
        let mut selected: Vec<&Partner<'_>> = Vec::new();
        for partner in partners {
            let Some(mirrored) = mirrors.through(&[net, partner.other]) else {
                continue;
            };
            let image_net = mirrored.net(net);
            let image_other = mirrored.net(partner.other);
            if required(
                package,
                Kind::Capacitance,
                &[net, partner.other],
                &[image_net, image_other],
            )? {
                selected.push(partner);
            }
        }
        if selected.is_empty() {
            continue;
        }
        let res = networks.get(*net).map(Vec::as_slice).unwrap_or(&[]);
        let has_resistors = !res.is_empty();
        let term_nodes: Vec<&str> = on_net.iter().map(|&(_, node, _)| node).collect();
        let per_partner: Vec<Option<Vec<f64>>> = if has_resistors {
            let dists: Vec<Vec<(&str, f64)>> = selected
                .iter()
                .map(|partner| partner.dist.iter().map(|(n, &w)| (n.as_str(), w)).collect())
                .collect();
            networks::weighted_resistances(net, res, &term_nodes, &dists)?
        } else {
            vec![Some(vec![0.0; on_net.len()]); selected.len()]
        };
        for (partner, maybe_vals) in selected.into_iter().zip(per_partner) {
            let Some(vals) = maybe_vals else {
                continue;
            };
            for (&(named, _, members), val) in on_net.iter().zip(vals) {
                let key = (*net, partner.other, end(named));
                entries
                    .entry(key)
                    .or_insert_with(|| Entry {
                        values: Vec::new(),
                        display_terminal: (named, members),
                        capacitance_ff: partner.total_ff,
                        has_resistors,
                    })
                    .values
                    .push(val);
            }
        }
    }

    let seen_devices: HashSet<&str> = entries.keys().map(|(_, _, (dev, _))| *dev).collect();
    let mut keys: Vec<PlacementKey<'_>> = entries.keys().copied().collect();
    keys.sort_unstable();

    let mut compared_keys: HashSet<PlacementKey<'_>> = HashSet::new();
    let mut found: Vec<CouplingPlacement> = Vec::new();
    for key in keys {
        if compared_keys.contains(&key) {
            continue;
        }
        let (net, other, (dev, label)) = key;
        let Some(mirrored) = mirrors.through(&[net, other]) else {
            continue;
        };
        let mut dev_images: Vec<&str> = dev.split('+').map(|d| mirrored.device(d)).collect();
        dev_images.sort_unstable();
        let image_dev = dev_images.join("+");
        let Some(&stored_dev) = seen_devices.get(image_dev.as_str()) else {
            continue;
        };
        let image_key: PlacementKey<'_> =
            (mirrored.net(net), mirrored.net(other), (stored_dev, label));
        if image_key == key {
            continue;
        }
        let Some(other_entry) = entries.get(&image_key) else {
            continue;
        };
        let entry = &entries[&key];
        if !entry.has_resistors && !other_entry.has_resistors {
            continue;
        }
        compared_keys.insert(key);
        compared_keys.insert(image_key);

        let mean = |vals: &[f64]| {
            let mut sorted = vals.to_vec();
            sorted.sort_by(f64::total_cmp);
            sorted.iter().sum::<f64>() / (sorted.len() as f64)
        };
        let value = mean(&entry.values);
        let mirror_value = mean(&other_entry.values);
        let names = &mirrors.flat;
        let (shown, shown_members) = entry.display_terminal;
        let quantity: Rc<str> = format!(
            "coupling placement of {} to {} at {}",
            names.net_name(net),
            names.net_name(other),
            terminal(names, shown, shown_members)
        )
        .into();
        let (image_shown, image_members) = other_entry.display_terminal;
        let mirror: Rc<str> = format!(
            "coupling placement of {} to {} at {}",
            names.net_name(image_key.0),
            names.net_name(image_key.1),
            terminal(names, image_shown, image_members)
        )
        .into();
        let of = Rc::new(mirrored.coupling_placement_of(net, other, dev));
        let mirror_of =
            Rc::new(mirrored.coupling_placement_of(image_key.0, image_key.1, stored_dev));
        found.push(CouplingPlacement {
            quantity,
            mirror,
            value,
            mirror_value,
            capacitance: entry.capacitance_ff,
            mirror_capacitance: other_entry.capacitance_ff,
            unit: "ohm",
            ported: ports.contains(net) || ports.contains(image_key.0),
            of,
            mirror_of,
        });
    }
    Ok(found)
}

/// Whether `package`'s top module has symmetric or mirrored pairs, whose
/// mirror images to compare (`symmetric`).
pub fn symmetric(package: &Package) -> Result<bool, Raised> {
    let top = top(package)?;
    Ok(!symmetry::pairs(top).map_err(failed)?.is_empty()
        || !symmetry::mirrored(top).map_err(failed)?.is_empty())
}
