// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matching check's report of a cell, as matching.py's `report` made it
//! (proposals/done/layout_in_rust.md, step 16g): its module's matched groups
//! and those of the blocks placed in it, each with its level, why it isn't
//! checked, its waivers and its rules as measured; the cells placed that
//! another block's code made and that no test of its own draws; and the
//! estimates that the non-minimum size rests on. The cell is read by the
//! crate `matching_cell` (cell.rs), a group of transistors', resistors' or
//! capacitors' rules measured by the crate `matching_measures`, the same
//! wiring by its wiring.rs; and what the rules' crate names, the groups and
//! the levels, is `matching_rules`', which the test's verdict shares.
//!
//! What it refuses, it refuses as the Python did: what the report's error
//! said (`Fault::Reported`), fingers that aren't the circuit's, passives
//! that aren't, and a net that the same wiring can't build, in their words;
//! and what the Python raised (`Fault::Raised`), the last line of its
//! traceback, which the program writes and exits 1 with.
//!
//! Two things it does otherwise than the Python, neither of which a drawing
//! makes: the instances of a placed block's cells that its own test checks
//! are read in the order of their names, where the Python read them in its
//! set's order, which its str hashes randomized, so that of two cells that
//! both refuse, the first named is reported; and a hierarchy is walked on a
//! stack of its own, so that one deeper than Python's recursion, which it
//! refused, is reported.

use std::collections::{BTreeSet, HashMap, HashSet};

use buffa::Message;
use cell_rust_proto::ledare::{Cell as CellMessage, Rect as CellRect, cell as cell_body};
use cell_tree::{Nets, Tree, flat_name};
use circuit::devices::Kind as DeviceKind;
use circuit_rust_proto::ledare::{Device, Module, Netlist, Package, device, intent, module};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use ledare_literals::quoted;
use matching_cell::{Asked, Failure as CellFailure, Read};
use matching_measures::wiring::{Failure as WiringFailure, Terminals};
use matching_measures::{Devices, Kind, Member, Outcome, Part, Parts, Raised as Measuring, Sizes};
use matching_report_rust_proto::ledare::{
    MatchingCrossing, MatchingGroup, MatchingReport, MatchingRule, MatchingWaiver,
};
use matching_rules::{Part as NamePart, group_name, in_words, natural};
use pdk_rust_proto::ledare::{LayoutRules, Pdk};

/// A placed block's group, measured in its parent and in its cell by
/// itself, differs only by rounding, the cell being moved and turned,
/// unless the parent's shapes change it: by more than this, relative to the
/// value (matching_measures.py's `ROUNDING`).
pub const ROUNDING: f64 = 1e-9;

/// GF180MCU's MP.9, the rule of `NON_MINIMUM_SIZE`.
pub const NON_MINIMUM: &str = "non-minimum size";

/// GF180MCU's MP.6, the rule of `EQUAL_WIRING`.
pub const SAME_WIRING: &str = "same wiring";

/// Of the largest member's wiring on a net (matching_wiring.py's `WIRING`).
const WIRING: f64 = 0.10;

/// The layer of a transistor's diffusion, whose cuts the same contact
/// positions reads.
const DIFFUSION: &str = "diff";

/// The kinds of device that the rules measure: a transistor's fingers, a
/// resistor's strips and a capacitor's plates (matching.py's `_KINDS`).
const KINDS: [&str; 3] = ["mosfet", "resistor", "capacitor"];

/// The conductor of a MOSFET's gate (matching_passives.py's `GATE`).
const GATE: &str = "poly";

/// The rules that weigh a channel's diffusion and the wells near it, which
/// no rule measures on a strip of another conductor than the gate's
/// (matching_passives.py's `CHANNEL`).
const CHANNEL: [&str; 2] = ["same diffusion lengths", "same well edges"];

/// Why the report stopped: its error, in the words that the report keeps,
/// or what the Python raised, the last line of its traceback.
#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    Reported(String),
    Raised(String),
}

/// The last line of a traceback of `class`, by the name that it gives it,
/// and `words`, `str()` of the error: the class alone where they are empty.
pub fn line(class: &str, words: &str) -> String {
    if words.is_empty() {
        class.to_string()
    } else {
        format!("{class}: {words}")
    }
}

fn raised(class: &str, words: &str) -> Fault {
    Fault::Raised(line(class, words))
}

/// A KeyError of the str `key`, whose words are its repr.
fn key_error(key: &str) -> Fault {
    raised("KeyError", &quoted(key))
}

/// What the rules' crate raised, as the Python raised it.
fn measuring(error: Measuring) -> Fault {
    match error {
        Measuring::Value(words) => raised("ValueError", words),
        Measuring::ZeroDivision(words) => raised("ZeroDivisionError", words),
        Measuring::Overflow(words) => raised("OverflowError", words),
        Measuring::Index(words) => raised("IndexError", words),
        Measuring::Rule(rule) => key_error(&rule),
        Measuring::Sizes(class, polarity) => {
            raised("KeyError", &format!("({}, {polarity})", quoted(&class)))
        }
        Measuring::PassiveSizes(kind, class) => raised(
            "KeyError",
            &format!("({}, {})", quoted(kind), quoted(&class)),
        ),
        Measuring::Assertion => raised("AssertionError", ""),
    }
}

/// The rules' refusal as tech.py's: its TechError, with the rules' words,
/// or the Python's arithmetic's.
fn tech_raised(failure: tech::Error) -> Fault {
    match failure {
        tech::Error::Rules(message) => raised("ledare.layout.tech.TechError", &message),
        tech::Error::NoGrid => raised("ZeroDivisionError", &failure.to_string()),
        tech::Error::Overflow => raised("OverflowError", &failure.to_string()),
        tech::Error::NoStep => raised("IndexError", &failure.to_string()),
    }
}

/// What the electromigration check's readings raised, as the Python raised
/// it: an int key, as the network's build raised it, keeping its type.
fn readings_raised(error: signoff_readings::Raised) -> Fault {
    let class = error.class.traceback();
    if error.class == signoff_readings::Class::KeyError {
        return match error.words.parse::<i64>() {
            Ok(key) => raised(&class, &key.to_string()),
            Err(_) => raised(&class, &quoted(&error.words)),
        };
    }
    raised(&class, &error.words)
}

/// What reading a cell refused: fingers that aren't the circuit's
/// (fingers.py's FingerError), passives that aren't (passive_units.py's
/// UnitError) and network.py's ElectromigrationError, which the report's
/// error says, as matching.py's `except` took them; and what the Python
/// raised past them.
fn read_fault(failure: CellFailure) -> Fault {
    match failure {
        CellFailure::Cells(
            found @ (signoff_cells::Failure::Fingers(_) | signoff_cells::Failure::Units(_)),
        ) => Fault::Reported(found.python().1),
        CellFailure::Cells(signoff_cells::Failure::Tech(error)) => tech_raised(error),
        CellFailure::Cells(other) => {
            let (class, words) = other.python();
            raised(class, &words)
        }
        CellFailure::Electromigration(words) => Fault::Reported(words),
        CellFailure::Raised(error) => readings_raised(error),
    }
}

/// What the same wiring refused (matching_extension.rs's `wiring_error`):
/// network.py's ElectromigrationError, which the report's error says;
/// tech.py's TechError, SciPy's RuntimeError of a matrix that won't factor,
/// NumPy's LinAlgError of a block that won't invert, the KeyError of a net
/// that the cell draws no network of, and the Python's arithmetic's, which
/// it raised.
fn wiring_fault(failure: WiringFailure) -> Fault {
    use em_network::measuring::Refused;
    use em_network::solve::Error;
    match failure {
        WiringFailure::Refused(Refused::Raised(error)) => match error {
            em_network::Raised::Electromigration(words) => Fault::Reported(words),
            em_network::Raised::Assertion(words) => raised("AssertionError", &words),
            em_network::Raised::Overflow(words) => raised("OverflowError", &words),
            em_network::Raised::Value(words) => raised("ValueError", &words),
            em_network::Raised::Index(words) => raised("IndexError", &words),
            em_network::Raised::ZeroDivision(words) => raised("ZeroDivisionError", &words),
            em_network::Raised::Memory(words) => raised("MemoryError", &words),
            em_network::Raised::Key(key) => raised("KeyError", &key.to_string()),
        },
        WiringFailure::Refused(Refused::Tech(error)) => tech_raised(error),
        WiringFailure::Refused(Refused::Solve(Error::OutOfMemory)) => {
            raised("MemoryError", &Error::OutOfMemory.to_string())
        }
        WiringFailure::Refused(Refused::Solve(_)) => {
            raised("RuntimeError", "Factor is exactly singular")
        }
        WiringFailure::Singular => raised("numpy.linalg.LinAlgError", "Singular matrix"),
        WiringFailure::NoNetwork(net) => key_error(&net),
    }
}

/// The rule of each geometric intent, by its number in circuit.proto's
/// `MatchGroup.Geometry` (intents.py's `GEOMETRY`).
fn rule_of(property: i32) -> Option<&'static str> {
    Some(match property {
        1 => "unit devices",
        2 => "gate direction",
        3 => "distance",
        4 => "current direction",
        5 => "interdigitation",
        6 => "dummies",
        7 => "same diffusion lengths",
        8 => "same metal",
        9 => "common centroid",
        10 => "dispersion",
        11 => "compactness",
        12 => "same well edges",
        13 => "no unrelated conductors",
        14 => "no MIM above",
        15 => "non-minimum size",
        16 => "same well",
        17 => "same wiring",
        18 => "same contact positions",
        _ => return None,
    })
}

/// The presets' intents (intents.py's `MINIMAL`, `MODERATE` and `PRECISE`):
/// minimal's the first three, the same well and the same contact positions;
/// moderate's those, the five after the first three, no MIM above, the
/// non-minimum size and the same wiring; precise's every one.
const MINIMAL: &[i32] = &[1, 2, 3, 16, 18];
const MODERATE: &[i32] = &[1, 2, 3, 16, 18, 4, 5, 6, 7, 8, 14, 15, 17];
const PRECISE: &[i32] = &[
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18,
];
const PRESETS: [(&str, &[i32]); 3] = [
    ("minimal", MINIMAL),
    ("moderate", MODERATE),
    ("precise", PRECISE),
];

/// A display label of a group's geometric intents, `properties`
/// (intents.py's `geometric_grade`): the preset that it is, or that preset
/// "without" some of its intents, where the preset nearest the set, by the
/// intents that it leaves out and adds together, holds it, ties to the
/// smaller; "custom" otherwise, and of no intent.
pub fn grade(properties: &[i32]) -> String {
    let found: BTreeSet<i32> = properties.iter().copied().collect();
    if found.is_empty() {
        return "custom".to_string();
    }
    let distance = |preset: &[i32]| {
        let preset: BTreeSet<i32> = preset.iter().copied().collect();
        found.symmetric_difference(&preset).count()
    };
    let mut nearest = PRESETS[0];
    for candidate in &PRESETS[1..] {
        if distance(candidate.1) < distance(nearest.1) {
            nearest = *candidate;
        }
    }
    let (label, preset) = nearest;
    let preset: BTreeSet<i32> = preset.iter().copied().collect();
    if !found.is_subset(&preset) {
        return "custom".to_string();
    }
    let left: Vec<&str> = (preset.difference(&found))
        .filter_map(|&p| rule_of(p))
        .collect();
    if left.is_empty() {
        label.to_string()
    } else {
        format!("{label} without {}", in_words(&left))
    }
}

/// `name`'s key by its letters and numbers (matching_rules.py's `natural`).
fn key(name: &str) -> Vec<NamePart> {
    natural(name)
}

/// `names` sorted by their keys (`key`), stable, every key read first, as
/// `sorted` reads them.
fn sorted_by_key<T: Clone>(names: &[T], name: impl Fn(&T) -> &str) -> Vec<T> {
    let mut keyed: Vec<(Vec<NamePart>, T)> =
        (names.iter()).map(|n| (key(name(n)), n.clone())).collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    keyed.into_iter().map(|(_, n)| n).collect()
}

/// `member` of a group of the cell placed at `path` as the sign-off table's
/// places name a device (`MatchingGroup.members`): itself in the top cell,
/// "X1:M1" in a placed block's, as `group_name` puts the path before the
/// members.
fn member_name(path: &str, member: &str) -> String {
    if path.is_empty() {
        member.to_string()
    } else {
        format!("{path}:{member}")
    }
}

/// A matched group of the module of the cell placed at `path` ("" for the
/// top cell), as matching.py's `Group` held it.
pub struct Group<'p> {
    pub path: String,
    pub module: &'p Module,
    pub members: Vec<String>,
    pub level: String,
    pub rules: Vec<&'static str>,
    pub name: String,
}

/// The netlist of `module`, None where it has none.
fn netlist(module: &Module) -> Option<&Netlist> {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => Some(netlist),
        _ => None,
    }
}

/// `package`'s modules, by name, the last of a name.
fn modules_of(package: &Package) -> HashMap<&str, &Module> {
    (package.modules.iter())
        .map(|m| (m.name.as_str(), m))
        .collect()
}

/// The cell made at 0 of `tree` and the cells placed in it, each with its
/// path and module, depth first in the order they were placed; cells drawn
/// elsewhere, cells of no module and of no netlist left out with what they
/// place (matching.py's `_placed`).
fn placed<'p>(
    tree: &Tree,
    modules: &HashMap<&str, &'p Module>,
) -> Vec<(String, usize, &'p Module)> {
    let mut found = Vec::new();
    let mut stack = vec![(0usize, String::new())];
    while let Some((at, path)) = stack.pop() {
        let Some(&module) = modules.get(tree.name(at)) else {
            continue;
        };
        if tree.external(at).is_some() || netlist(module).is_none() {
            continue;
        }
        for instance in tree.cells()[at].instances.iter().rev() {
            let child = if path.is_empty() {
                instance.name.clone()
            } else {
                format!("{path}/{}", instance.name)
            };
            stack.push((instance.cell, child));
        }
        found.push((path, at, module));
    }
    found
}

/// The matched groups of `tree`'s top module, sorted by name, then those of
/// the cells placed in it, by path and name (matching.py's `groups`).
pub fn groups<'p>(tree: &Tree, package: &'p Package) -> Result<Vec<Group<'p>>, Fault> {
    let modules = modules_of(package);
    groups_with_modules(tree, &modules)
}

fn groups_with_modules<'p>(
    tree: &Tree,
    modules: &HashMap<&str, &'p Module>,
) -> Result<Vec<Group<'p>>, Fault> {
    let mut found = Vec::new();
    for (path, _, module) in placed(tree, modules) {
        let Some(netlist) = netlist(module) else {
            continue;
        };
        for intent in &netlist.intents {
            let Some(intent::Kind::Match(group)) = &intent.kind else {
                continue;
            };
            if group.geometry.is_empty() {
                continue;
            }
            let properties: Vec<i32> = group.geometry.iter().map(|g| g.to_i32()).collect();
            let level = grade(&properties);
            let members = sorted_by_key(&group.members, |m: &String| m.as_str());
            let rules = (properties.iter())
                .map(|&p| rule_of(p).ok_or_else(|| raised("KeyError", &p.to_string())))
                .collect::<Result<Vec<_>, Fault>>()?;
            let named: Vec<&str> = members.iter().map(String::as_str).collect();
            let name = group_name(&path, &named);
            found.push(Group {
                path: path.clone(),
                module,
                members,
                level,
                rules,
                name,
            });
        }
    }
    found.sort_by(|a, b| {
        (!a.path.is_empty(), &a.path, &a.name).cmp(&(!b.path.is_empty(), &b.path, &b.name))
    });
    Ok(found)
}

/// The message of `cell` as cell.py wrote it again of the cell that
/// `from_library` made of it, which its fingerprint hashes: without the
/// fields that cell.proto doesn't name, of the cell, its geometry, its
/// drawing (shapes, placements, pins and their rectangles) and its turned
/// devices, which the Python read into its own values
/// and wrote of those; its dummies as protobuf parsed them, unknown fields
/// and all, as the Python kept each device's message.
pub fn rebuilt(cell: &CellMessage) -> Vec<u8> {
    fn rect(r: &mut buffa::MessageField<CellRect, buffa::Inline<CellRect>>) {
        if let Some(r) = r.as_option_mut() {
            r.__buffa_unknown_fields.clear();
        }
    }
    let mut cell = cell.clone();
    cell.__buffa_unknown_fields.clear();
    match &mut cell.body {
        Some(cell_body::Body::Geometry(geometry)) => {
            geometry.__buffa_unknown_fields.clear();
            for shape in &mut geometry.shapes {
                shape.__buffa_unknown_fields.clear();
                rect(&mut shape.rect);
            }
            for placement in &mut geometry.placements {
                placement.__buffa_unknown_fields.clear();
            }
            for pin in &mut geometry.pins {
                pin.__buffa_unknown_fields.clear();
                rect(&mut pin.rect);
            }
            for turned in &mut geometry.turned {
                turned.__buffa_unknown_fields.clear();
                for plate in &mut turned.plates {
                    plate.__buffa_unknown_fields.clear();
                }
            }
        }
        Some(cell_body::Body::ExternalGds(external)) => {
            external.__buffa_unknown_fields.clear();
            for pin in &mut external.pins {
                pin.__buffa_unknown_fields.clear();
                rect(&mut pin.rect);
            }
        }
        None => {}
    }
    cell.encode_to_vec()
}

/// Each cell's fingerprint of `tree`, cell.py's (`cell_library::fingerprint`)
/// of the cell that `from_library` made: of its message as the Python wrote
/// it again (`rebuilt`), then of the cells that it places, by their
/// instances' names, as Python sorts them; children first, on a stack of
/// its own.
pub fn fingerprints(tree: &Tree) -> Result<Vec<String>, Fault> {
    let cells = tree.cells();
    let mut prints: Vec<Option<String>> = vec![None; cells.len()];
    for start in 0..cells.len() {
        let mut stack = vec![(start, false)];
        while let Some((at, ready)) = stack.pop() {
            if prints[at].is_some() {
                continue;
            }
            if !ready {
                stack.push((at, true));
                stack.extend(
                    (cells[at].instances.iter())
                        .filter(|i| prints[i.cell].is_none())
                        .map(|i| (i.cell, false)),
                );
                continue;
            }
            let mut named: Vec<(&str, usize)> = (cells[at].instances.iter())
                .map(|i| (i.name.as_str(), i.cell))
                .collect();
            named.sort_by(|a, b| a.0.cmp(b.0));
            let children: Vec<&str> = (named.iter())
                .map(|&(_, child)| prints[child].as_deref().unwrap_or_default())
                .collect();
            let print =
                cell_library::fingerprint(&rebuilt(tree.message(at)), &children).map_err(|_| {
                    raised(
                        "ValueError",
                        &format!("the cell {} can't be fingerprinted", tree.name(at)),
                    )
                })?;
            prints[at] = Some(print);
        }
    }
    Ok(prints.into_iter().map(Option::unwrap_or_default).collect())
}

/// The cells placed in `tree`'s top whose modules another block's code made
/// (`foreign`, by name, with whose code each is) and that no test of its
/// own draws (`drawn`, their fingerprints), each named by its first
/// instance's path, with whose code it is and how many more instances it
/// has, by every path to it (matching.py's `_untested`): inside a cell
/// that a block's own test checks, that test looks; inside one of the
/// block's own modules, this one; cells drawn elsewhere, which have no
/// netlist, are left out. Walked on a stack of its own, each cell's
/// instances in the order of their names.
fn untested(
    tree: &Tree,
    modules: &HashMap<&str, &Module>,
    drawn: &HashSet<String>,
    foreign: &HashMap<String, String>,
    prints: &[String],
) -> Vec<String> {
    let mut found: Vec<(String, String, usize)> = Vec::new();
    let mut at_name: HashMap<String, usize> = HashMap::new();
    let instances = |parent: usize| -> Vec<(String, usize)> {
        let given: Vec<(String, usize)> = (tree.cells()[parent].instances.iter())
            .map(|i| (i.name.clone(), i.cell))
            .collect();
        sorted_by_key(&given, |i: &(String, usize)| i.0.as_str())
    };
    // Each level's instances still to visit, and its prefix.
    let mut stack: Vec<(std::vec::IntoIter<(String, usize)>, String)> =
        vec![(instances(0).into_iter(), String::new())];
    while let Some((next, prefix)) = stack.last_mut() {
        let Some((name, placed)) = next.next() else {
            stack.pop();
            continue;
        };
        let Some(module) = modules.get(tree.name(placed)) else {
            continue;
        };
        if tree.external(placed).is_some() || netlist(module).is_none() {
            continue;
        }
        let place = format!("{prefix}{name}");
        let cell = tree.name(placed);
        let Some(whose) = foreign.get(cell) else {
            let below = instances(placed);
            stack.push((below.into_iter(), format!("{place}/")));
            continue;
        };
        if !drawn.contains(&prints[placed]) {
            match at_name.get(cell) {
                Some(&k) => found[k].2 += 1,
                None => {
                    at_name.insert(cell.to_string(), found.len());
                    found.push((place, whose.clone(), 0));
                }
            }
        }
    }
    found
        .into_iter()
        .map(|(place, whose, more)| {
            let mut words = format!("{place}, {whose}");
            if more > 0 {
                let plural = if more > 1 { "s" } else { "" };
                words.push_str(&format!(" (and {more} more instance{plural})"));
            }
            words
        })
        .collect()
}

/// The kind of device that the rules measure of a device of the circuit's
/// `kind`, or, where they measure none, the circuit's kind ("" of none)
/// (matching.py's `_measured`).
fn measured_kind(kind: Option<DeviceKind>) -> &'static str {
    match kind {
        Some(DeviceKind::Mosfet) => "mosfet",
        Some(DeviceKind::PdkResistor) => "resistor",
        Some(DeviceKind::PdkCapacitor) => "capacitor",
        Some(other) => other.name(),
        None => "",
    }
}

/// `module`'s devices, by name, the last of a name.
fn devices_of(module: &Module) -> HashMap<&str, &Device> {
    match netlist(module) {
        Some(netlist) => (netlist.devices.iter())
            .map(|d| (d.name.as_str(), d))
            .collect(),
        None => HashMap::new(),
    }
}

/// The kind of `group`'s members: "mosfet", "resistor", "capacitor", or
/// what else they are ("instance"), the kinds joined by " and " in their
/// order (matching.py's `_kind`).
fn kind_of(group: &Group<'_>) -> String {
    let devices = devices_of(group.module);
    let kinds: BTreeSet<&str> = (group.members.iter())
        .map(|m| match devices.get(m.as_str()) {
            Some(d) => measured_kind(circuit::devices::kind(d)),
            None => "instance",
        })
        .collect();
    kinds.into_iter().collect::<Vec<_>>().join(" and ")
}

/// Why `group`'s rules aren't measured, "" where they are: a group of
/// instances, or of resistors of another conductor than the gate's, by the
/// PDK's `layout` of their cells, that asks for a rule that weighs a
/// channel's diffusion and wells (matching.py's `_unchecked`,
/// matching_passives.py's `unmeasured`).
fn unchecked(group: &Group<'_>, layout: Option<&LayoutRules>) -> String {
    let kind = kind_of(group);
    if !KINDS.contains(&kind.as_str()) {
        return format!("its members are {kind}s, which have no rules yet");
    }
    let Some(layout) = layout else {
        return String::new();
    };
    if kind != "resistor" {
        return String::new();
    }
    let devices = devices_of(group.module);
    let default = circuit_rust_proto::ledare::PdkResistor::default();
    let cells: HashSet<&str> = (group.members.iter())
        .filter_map(|m| devices.get(m.as_str()))
        .map(|d| match &d.kind {
            Some(device::Kind::PdkResistor(r)) => r.cell.as_str(),
            _ => default.cell.as_str(),
        })
        .collect();
    let heads: BTreeSet<&str> = (layout.resistors.iter())
        .filter(|r| cells.contains(r.cell.as_str()))
        .map(|r| r.head.as_str())
        .collect();
    let others: Vec<&str> = heads.into_iter().filter(|&h| h != GATE).collect();
    let asked: Vec<&str> = CHANNEL
        .into_iter()
        .filter(|rule| group.rules.contains(rule))
        .collect();
    if others.is_empty() || asked.is_empty() {
        return String::new();
    }
    format!(
        "its members are resistors of {}, whose {} no rule measures on a strip",
        in_words(&others),
        in_words(&asked)
    )
}

/// Whether a device's kind is a resistor's or a capacitor's of the PDK,
/// whose units are recognised (devices.py's `unit_passive`).
fn unit_passive(kind: Option<DeviceKind>) -> bool {
    matches!(
        kind,
        Some(DeviceKind::PdkResistor | DeviceKind::PdkCapacitor)
    )
}

/// Whether any module of `package` has a PDK resistor or capacitor, whose
/// units a group's compactness counts as another device's (matching.py's
/// `_passives`).
fn passives(package: &Package) -> bool {
    (package.modules.iter())
        .filter_map(netlist)
        .flat_map(|n| n.devices.iter())
        .any(|d| unit_passive(circuit::devices::kind(d)))
}

/// The members of the groups of `group`'s cell that share a member with
/// it, but for its own (matching.py's `_related`), of `cell`, the groups of
/// that cell, as `every` holds them by path.
fn related(group: &Group<'_>, cell: &[&Group<'_>]) -> HashSet<String> {
    let mine: HashSet<&str> = group.members.iter().map(String::as_str).collect();
    (cell.iter())
        .filter(|other| other.members.iter().any(|m| mine.contains(m.as_str())))
        .flat_map(|other| other.members.iter())
        .filter(|m| !mine.contains(m.as_str()))
        .cloned()
        .collect()
}

/// The path in a cell of the drawing at `scope` of the cell placed at
/// `path` in it (matching_measures.py's `drawing`).
fn drawing(path: &str, scope: &str) -> String {
    matching_cell::drawing(path, scope)
}

/// Each waiver of `group`'s keep-off that a drawing states, by the
/// drawing's path in the report's cell, in the order of their paths, with
/// its reason (matching.py's `_waivers`). `holders` are the report's cell
/// and the cells placed in it, by their paths: every cell that encloses the
/// group may state one, the holder naming its members bare and an
/// enclosing cell by their paths from it, each by its own drawing and its
/// flattened subcells', the first stated of a drawing kept.
fn waivers(
    tree: &Tree,
    holders: &HashMap<String, usize>,
    group: &Group<'_>,
) -> Vec<(String, String)> {
    let parts: Vec<&str> = if group.path.is_empty() {
        Vec::new()
    } else {
        group.path.split('/').collect()
    };
    let mut found: Vec<(String, String)> = Vec::new();
    let mut known: HashSet<String> = HashSet::new();
    for depth in 0..=parts.len() {
        let at = parts[..depth].join("/");
        let Some(&holder) = holders.get(&at) else {
            continue;
        };
        let rest = parts[depth..].join("/");
        let members: HashSet<String> = (group.members.iter())
            .map(|m| {
                if rest.is_empty() {
                    m.clone()
                } else {
                    format!("{rest}/{m}")
                }
            })
            .collect();
        let geometry = tree.geometry(holder);
        let stated = (geometry.allow_unrelated_conductors.iter())
            .map(|s| ("", s))
            .chain((geometry.subcells.iter()).flat_map(|scope| {
                (scope.allow_unrelated_conductors.iter()).map(move |s| (scope.path.as_str(), s))
            }));
        for (path, s) in stated {
            let theirs: HashSet<String> = s.members.iter().cloned().collect();
            if theirs == members {
                let name = drawing(&at, path);
                if known.insert(name.clone()) {
                    found.push((name, s.why.clone()));
                }
            }
        }
    }
    found.sort();
    found
}

/// A quantity's value as Python compared it: an int exactly.
#[derive(Clone, Copy, Debug)]
enum Number {
    Int(i64),
    Float(f64),
}

impl Number {
    fn of(part: &Part) -> Number {
        match part {
            Part::Int(n) => Number::Int(*n),
            Part::Float(f) => Number::Float(*f),
        }
    }

    /// As a float, as Python's arithmetic of an int and a float takes it.
    fn float(self) -> f64 {
        match self {
            Number::Int(n) => n as f64,
            Number::Float(f) => f,
        }
    }

    /// Whether it is larger than `bound`, exactly, as Python compares an
    /// int with a float.
    fn above(self, bound: f64) -> bool {
        match self {
            Number::Float(f) => f > bound,
            Number::Int(n) => {
                if bound.is_nan() || bound == f64::INFINITY {
                    false
                } else if bound == f64::NEG_INFINITY {
                    true
                } else {
                    // An int is above a float exactly where it is above
                    // the float's floor; past i128, the float's sign says.
                    i128::from(n) > bound.floor() as i128
                }
            }
        }
    }
}

/// Whether a placed block's group falls further short of a rule where it is
/// placed (`here`) than in the cell that holds it by itself (`alone`):
/// whether any quantity that the rule's verdict depends on is larger there,
/// beyond rounding (matching.py's `_adds`).
fn adds(here: &Parts, alone: &Parts) -> bool {
    let alone: HashMap<&str, Number> = (alone.iter())
        .map(|(name, part)| (name.as_str(), Number::of(part)))
        .collect();
    let here: HashMap<&str, Number> = (here.iter())
        .map(|(name, part)| (name.as_str(), Number::of(part)))
        .collect();
    here.iter().any(|(name, &value)| {
        let base = alone.get(name).copied().unwrap_or(Number::Float(0.0));
        // `max(1.0, abs(base))`, a float or an int, times a float, which
        // takes the int as a float.
        let magnitude = match base {
            Number::Int(n) if i128::from(n).abs() > 1 => i128::from(n).abs() as f64,
            Number::Float(f) if f.abs() > 1.0 => f.abs(),
            _ => 1.0,
        };
        value.above(base.float() + ROUNDING * magnitude)
    })
}

/// Which cell's reading in [`Cells`]: the report's top cell, or one unique
/// tested child cell by its index in the cell tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ReadKey {
    Top,
    Child(usize),
}

#[cfg(test)]
#[derive(Default, Debug, PartialEq, Eq)]
struct ReportStats {
    child_reads: usize,
    alone_rule_measures: usize,
}

#[cfg(test)]
thread_local! {
    static REPORT_STATS: std::cell::RefCell<Option<ReportStats>> =
        const { std::cell::RefCell::new(None) };
}

/// The cell placed at a group's head (deduplicated by child cell index), or
/// the report's own (`ReadKey::Top`), as the rules see it, and poly's
/// resistance per square, by which the same wiring meshes its poly, None where
/// the PDK gives none.
struct Cells<'p> {
    pdk: &'p str,
    poly: Option<f64>,
    read: HashMap<ReadKey, Read>,
}

impl Cells<'_> {
    /// The cell at `at`'s nets, crossed to the wiring's crate the first time
    /// (matching_wiring.py's `Wiring.crossed`): its ElectromigrationError,
    /// reported, where the PDK gives no resistance of poly; then the cell
    /// and its rules, then the crossing.
    fn crossed(&mut self, at: ReadKey) -> Result<&mut matching_measures::wiring::Wiring, Fault> {
        let Some(poly) = self.poly else {
            return Err(Fault::Reported(format!(
                "{}'s sign-off file gives no resistance of poly (signoff.poly_resistance), by \
                 which the same wiring meshes a net's poly",
                self.pdk
            )));
        };
        let read = self.read.get_mut(&at).expect("a cell read for its groups");
        let pending = read
            .wiring
            .as_mut()
            .ok_or_else(|| raised("AssertionError", ""))?;
        pending.prepare().map_err(read_fault)?;
        pending.cross(poly).map_err(read_fault)?;
        Ok(pending.wiring().expect("crossed"))
    }
}

/// A member's nets as the crate takes them, and its terminals that the same
/// wiring compares, by the module's names.
struct Members {
    crossed: Vec<Member>,
    wired: Vec<(String, Terminals)>,
}

/// The group `names` of `module`, of `kind`, as the crate measures it
/// (matching_measures.py's and matching_passives.py's `measure`), its nets
/// as the cell `nets` names those of the cell placed at `path`: a KeyError
/// of a member that isn't a device of the kind.
fn members(
    module: &Module,
    names: &[String],
    kind: &str,
    nets: &Nets,
    path: &str,
) -> Result<Members, Fault> {
    let named = |net: &str| nets.net(path, net);
    let mut crossed = Vec::with_capacity(names.len());
    let mut wired: Vec<(String, Terminals)> = Vec::new();
    let mut wired_at: HashMap<String, usize> = HashMap::new();
    let mut wire = |name: &str, terminals: Terminals| match wired_at.get(name) {
        Some(&k) => wired[k].1 = terminals,
        None => {
            wired_at.insert(name.to_string(), wired.len());
            wired.push((name.to_string(), terminals));
        }
    };
    let netlist_devices = netlist(module).map(|n| n.devices.as_slice()).unwrap_or(&[]);
    if kind == "mosfet" {
        let mut devices: HashMap<&str, &circuit_rust_proto::ledare::Mosfet> = HashMap::new();
        for d in netlist_devices {
            if let Some(device::Kind::Mosfet(m)) = &d.kind {
                devices.insert(d.name.as_str(), m);
            }
        }
        for name in names {
            let m = devices.get(name.as_str()).ok_or_else(|| key_error(name))?;
            crossed.push(Member {
                name: name.clone(),
                own: [&m.d, &m.g, &m.s, &m.b]
                    .into_iter()
                    .map(|net| named(net))
                    .collect(),
                class: m.device_class.clone(),
                polarity: i64::from(m.polarity.to_i32()),
            });
        }
        for name in names {
            let m = devices[name.as_str()];
            wire(
                name,
                vec![
                    ("d".to_string(), m.d.clone()),
                    ("g".to_string(), m.g.clone()),
                    ("s".to_string(), m.s.clone()),
                ],
            );
        }
    } else {
        let resistor = kind == "resistor";
        // Each passive's a, b, its body for a resistor, and its class.
        let mut devices: HashMap<&str, (String, String, Option<String>, String)> = HashMap::new();
        for d in netlist_devices {
            if !unit_passive(circuit::devices::kind(d)) {
                continue;
            }
            let found = match (&d.kind, resistor) {
                (Some(device::Kind::PdkResistor(r)), true) => (
                    r.a.clone(),
                    r.b.clone(),
                    Some(r.body.clone()),
                    r.device_class.clone(),
                ),
                (_, true) => (
                    String::new(),
                    String::new(),
                    Some(String::new()),
                    String::new(),
                ),
                (Some(device::Kind::PdkCapacitor(c)), false) => {
                    (c.a.clone(), c.b.clone(), None, c.device_class.clone())
                }
                (_, false) => (String::new(), String::new(), None, String::new()),
            };
            devices.insert(d.name.as_str(), found);
        }
        for name in names {
            let (a, b, body, class) = devices.get(name.as_str()).ok_or_else(|| key_error(name))?;
            let mut own = vec![named(a), named(b)];
            if let Some(body) = body {
                own.push(named(body));
            }
            crossed.push(Member {
                name: name.clone(),
                own: own.into_iter().collect(),
                class: class.clone(),
                polarity: 0,
            });
        }
        for name in names {
            let (a, b, _, _) = &devices[name.as_str()];
            wire(
                name,
                vec![("a".to_string(), a.clone()), ("b".to_string(), b.clone())],
            );
        }
    }
    Ok(Members { crossed, wired })
}

/// A rule's result as the report keeps it.
fn rule_message(found: &matching_measures::Rule) -> MatchingRule {
    MatchingRule {
        rule: found.rule.to_string(),
        value: found.value,
        limit: found.limit,
        unit: found.unit.to_string(),
        passed: found.passed,
        detail: found.detail.clone(),
        inapplicable: found.inapplicable.to_string(),
        crossings: (found.crossings.iter())
            .map(|(drawing, percent)| MatchingCrossing {
                drawing: drawing.clone(),
                percent: *percent,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// Each rule's result, by rule, the last of a rule, and the quantities that
/// each one's verdict depends on.
type Measures = (HashMap<String, MatchingRule>, HashMap<String, Parts>);

/// `rules` of `group`, of `kind`, measured where the cell read at `at`
/// holds it, at `path` in it (matching_measures.py's `by_the_crate`): the
/// crate's, each rule but the same wiring, which wiring.rs measures in its
/// place; an error that the crate met raised at its rule, after the same
/// wiring of a rule before it, or before every rule where it was met first.
#[allow(clippy::too_many_arguments)]
fn measure(
    cells: &mut Cells<'_>,
    at: ReadKey,
    path: &str,
    group: &Group<'_>,
    kind: &str,
    rules: &[&'static str],
    related: &HashSet<String>,
    sizes: Option<&Sizes>,
) -> Result<Measures, Fault> {
    let devices = match kind {
        "resistor" => Devices::Passives(Kind::Resistor),
        "capacitor" => Devices::Passives(Kind::Capacitor),
        _ => Devices::Mosfets,
    };
    let unit = match kind {
        "resistor" => "strip",
        "capacitor" => "plate",
        _ => "finger",
    };
    let read = cells.read.get(&at).expect("a cell read for its groups");
    let found_members = members(group.module, &group.members, kind, &read.nets, path)?;
    let measured = read.measured.as_ref().ok_or_else(|| {
        raised(
            "ValueError",
            "the cell crossed nothing to measure: it has no group",
        )
    })?;
    let asked: Vec<String> = rules.iter().map(|r| r.to_string()).collect();
    let sizes = sizes.filter(|_| rules.contains(&NON_MINIMUM));
    let found = matching_measures::measure(
        measured,
        path,
        devices,
        &found_members.crossed,
        &asked,
        related,
        sizes,
    );
    if let Some(failed) = &found.failed
        && failed.before
    {
        return Err(measuring(failed.error.clone()));
    }
    let mut out: HashMap<String, MatchingRule> = HashMap::new();
    let mut parts: HashMap<String, Parts> = HashMap::new();
    for (k, &rule) in rules.iter().enumerate() {
        if rule == SAME_WIRING {
            let (result, spreads) = same_wiring(cells, at, path, &found_members.wired, unit)?;
            out.insert(rule.to_string(), result);
            parts.insert(rule.to_string(), spreads);
        } else if let Some(Outcome::Measured(result, own)) = found.outcomes.get(k) {
            out.insert(rule.to_string(), rule_message(result));
            if let Some(own) = own {
                parts.insert(rule.to_string(), own.clone());
            }
        } else if let Some(failed) = &found.failed {
            return Err(measuring(failed.error.clone()));
        }
        let value = out.get(rule).map(|r| r.value).unwrap_or_default();
        parts
            .entry(rule.to_string())
            .or_insert_with(|| vec![("value".to_string(), Part::Float(value))]);
    }
    Ok((out, parts))
}

/// The same wiring of a group whose members' terminals are on the nets
/// that `members` gives, by their module's names, of the cell placed at
/// `path` in the cell read at `at` (matching_wiring.py's `same_wiring`),
/// and how far apart the members' wiring is on each net that they share.
fn same_wiring(
    cells: &mut Cells<'_>,
    at: ReadKey,
    path: &str,
    members: &[(String, Terminals)],
    unit: &str,
) -> Result<(MatchingRule, Parts), Fault> {
    let shared = matching_measures::wiring::shared(members)
        .ok_or_else(|| raised("IndexError", "list index out of range"))?;
    let read = cells.read.get(&at).expect("a cell read for its groups");
    let named: HashMap<String, String> = (shared.iter())
        .map(|(local, _)| (local.clone(), read.nets.net(path, local)))
        .collect();
    let flat: Vec<(String, String)> = (members.iter())
        .map(|(member, _)| (flat_name(path, member), member.clone()))
        .collect();
    let wiring = if shared.is_empty() {
        None
    } else {
        Some(cells.crossed(at)?)
    };
    let (verdict, spreads) =
        matching_measures::wiring::same_wiring(wiring, &flat, members, &shared, &named, unit)
            .map_err(wiring_fault)?;
    let rule = MatchingRule {
        rule: SAME_WIRING.to_string(),
        value: verdict.value.unwrap_or_default(),
        limit: WIRING * 100.0,
        unit: "%".to_string(),
        passed: verdict.passed,
        detail: verdict.detail,
        ..Default::default()
    };
    let spreads = (spreads.into_iter())
        .map(|(net, spread)| (net, Part::Float(spread)))
        .collect();
    Ok((rule, spreads))
}

/// What the non-minimum size holds a matched group's fingers to on `pdk`,
/// by its sign-off file's answer, `least_multiple`, None where it states
/// none (matching_measures.py's `Sizes.of`): each device class's and
/// polarity's least width and length of the descriptor, and each resistor
/// and capacitor class's.
pub fn sizes_of(pdk: &Pdk, least_multiple: Option<f64>) -> Option<Sizes> {
    let multiple = least_multiple?;
    let mut least = HashMap::new();
    for c in &pdk.device_classes {
        for (polarity, cell) in [(1i64, &c.nmos), (2i64, &c.pmos)] {
            let cell = cell.as_option().cloned().unwrap_or_default();
            if !cell.cell.is_empty() {
                least.insert(
                    (c.name.clone(), polarity),
                    (cell.min_finger_width_nm, cell.min_length_nm),
                );
            }
        }
    }
    let mut passive = HashMap::new();
    for r in &pdk.resistor_classes {
        passive.insert(
            (Kind::Resistor, r.name.clone()),
            (r.min_width_nm, r.min_length_nm),
        );
    }
    for k in &pdk.capacitor_classes {
        passive.insert(
            (Kind::Capacitor, k.name.clone()),
            (k.min_width_nm, k.min_length_nm),
        );
    }
    Some(Sizes {
        multiple,
        least,
        passive,
    })
}

/// What a report is made of beside the cell: `package`, the circuit, which
/// the cells are named after; `pdk`, the PDK's descriptor, whose layout
/// rules say how it draws its resistors and capacitors and whose rules the
/// same wiring reads; `sizes`, what the PDK holds the non-minimum size to,
/// None where it states no multiple, so that a group's rule of it isn't
/// measured or reported; `estimated`, Ledare's estimates that it rests on,
/// each as an answers file keeps it; `tested`, the fingerprints of the
/// placed cells that their blocks' own matching tests check; `foreign`, the
/// modules that other blocks' code made, by name, with whose code each is,
/// None where the report isn't told (a sweep's).
pub struct Given<'a> {
    pub package: &'a Package,
    pub pdk: &'a Pdk,
    pub sizes: Option<Sizes>,
    pub estimated: Vec<EstimatedFigure>,
    pub tested: HashSet<String>,
    pub foreign: Option<HashMap<String, String>>,
}

/// The tree of the cell made at `at` of `tree`, as its own library's top,
/// as `Cell._library_bytes` wrote a placed cell's: of the cells that it
/// reaches alone, each once, their messages as the library held them, so
/// that reading it is the work of that cell's hierarchy, not its parent's.
fn subtree(tree: &Tree, at: usize) -> Result<Tree, Fault> {
    let cells = tree.cells();
    // The cells met, as many as the subtree's, not as the parent's.
    let mut seen: HashSet<usize> = HashSet::new();
    let mut messages: Vec<Vec<u8>> = Vec::new();
    let mut stack = vec![at];
    while let Some(k) = stack.pop() {
        if !seen.insert(k) {
            continue;
        }
        messages.push(tree.bytes(k).to_vec());
        stack.extend(cells[k].instances.iter().rev().map(|i| i.cell));
    }
    let library = cell_library::library(&messages, tree.name(at), &tree.library().pdk);
    Tree::read(library).map_err(|refusal| raised("ValueError", &format!("the library: {refusal}")))
}

/// The source of a shape of the cells that `tree`'s top reaches that
/// cell.proto names none of, a ValueError where a group is measured, as
/// writing the cell's library refused it (matching_measures.py's
/// `Measured`, its KeyError of `Cell._library_bytes`).
fn sources(tree: &Tree) -> Result<(), Fault> {
    for at in 0..tree.cells().len() {
        for shape in &tree.geometry(at).shapes {
            if shape.source.is_unknown() {
                return Err(raised(
                    "ValueError",
                    &format!(
                        "{}'s cells name a shape's source {}, which cell.proto names no \
                         source of, so that the matching check, which reads their library, \
                         can't read them",
                        tree.name(0),
                        shape.source.to_i32()
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// How well `tree`'s top meets the levels of its module's matched groups
/// and those of the blocks placed in it (matching.py's `report`): what the
/// check's action measures, without what the block lists. `poly` gives
/// poly's typical resistance per square, None where the PDK gives none,
/// asked where a checked group asks for the same wiring. The report, or
/// what the Python raised.
pub fn report(
    tree: &Tree,
    given: &Given<'_>,
    poly: impl FnOnce() -> Result<Option<f64>, Fault>,
) -> Result<MatchingReport, String> {
    match measured(tree, given, poly) {
        Ok(out) => Ok(out),
        Err(Fault::Raised(line)) => Err(line),
        Err(Fault::Reported(words)) => Err(line("ValueError", &words)),
    }
}

fn measured(
    tree: &Tree,
    given: &Given<'_>,
    poly: impl FnOnce() -> Result<Option<f64>, Fault>,
) -> Result<MatchingReport, Fault> {
    let package = given.package;
    let mut out = MatchingReport {
        cell: tree.name(0).to_string(),
        pdk: given.pdk.name.clone(),
        ..Default::default()
    };
    let modules = modules_of(package);
    let every = groups_with_modules(tree, &modules)?;
    let default_layout = LayoutRules::default();
    let layout = given.pdk.layout.as_option().unwrap_or(&default_layout);
    let why: Vec<String> = every.iter().map(|g| unchecked(g, Some(layout))).collect();
    let checked: Vec<usize> = (0..every.len()).filter(|&k| why[k].is_empty()).collect();
    let mut children: HashMap<&str, usize> = HashMap::new();
    for instance in &tree.cells()[0].instances {
        children.insert(instance.name.as_str(), instance.cell);
    }
    let foreign = given.foreign.as_ref().filter(|f| !f.is_empty());
    let heads: BTreeSet<&str> = (checked.iter())
        .map(|&k| every[k].path.as_str())
        .filter(|path| !path.is_empty())
        .map(|path| path.split('/').next().unwrap_or_default())
        .collect();
    let prints = if foreign.is_some() || (!given.tested.is_empty() && !heads.is_empty()) {
        fingerprints(tree)?
    } else {
        Vec::new()
    };
    if let Some(foreign) = foreign {
        out.untested = untested(tree, &modules, &given.tested, foreign, &prints);
    }
    // Each head is an instance of the cell, a KeyError of one that isn't,
    // as the Python looked each up, of an instance whose name holds "/".
    if let Some(missing) = heads.iter().find(|head| !children.contains_key(*head)) {
        return Err(key_error(missing));
    }
    // The instances of this cell whose cells a block's own test checks,
    // which hold groups, in the order of their names.
    let own: BTreeSet<&str> = if given.tested.is_empty() {
        BTreeSet::new()
    } else {
        (heads.iter().copied())
            .filter(|head| {
                children
                    .get(head)
                    .is_some_and(|&at| given.tested.contains(&prints[at]))
            })
            .collect()
    };
    // The passives' units are recognised where a group is checked and the
    // circuit has passives.
    let recognised = (!checked.is_empty() && passives(package)).then_some(layout);
    // The cell's nets' wiring is read where a group asks for the same
    // wiring, poly's figure with it.
    let wiring = checked
        .iter()
        .any(|&k| every[k].rules.contains(&SAME_WIRING));
    let poly = if wiring { poly()? } else { None };
    let wired = wiring.then_some(given.pdk);
    // The cuts to the sources' and drains' diffusion, whose places the same
    // contact positions compares.
    let contacts: Vec<String> = (layout.cuts.iter())
        .filter(|c| c.below.iter().any(|b| b == DIFFUSION))
        .map(|c| c.name.clone())
        .collect();
    let head_of = |group: &Group<'_>| -> (String, String) {
        match group.path.split_once('/') {
            Some((head, rest)) => (head.to_string(), rest.to_string()),
            None => (group.path.clone(), String::new()),
        }
    };
    let asked = |indices: &[usize], placed: bool| -> Vec<Asked> {
        (indices.iter())
            .map(|&k| {
                let g = &every[k];
                Asked {
                    path: if placed { head_of(g).1 } else { g.path.clone() },
                    kind: kind_of(g),
                    members: g.members.clone(),
                    rules: g.rules.iter().map(|r| r.to_string()).collect(),
                }
            })
            .collect()
    };
    let mut cells = Cells {
        pdk: &given.pdk.name,
        poly,
        read: HashMap::new(),
    };
    let read = |cell: &Tree, groups: Vec<Asked>| {
        matching_cell::read_with_modules(
            cell,
            package,
            &modules,
            recognised,
            wired,
            &contacts,
            Some(&groups),
        )
        .map_err(read_fault)
    };
    // The checked groups that each head's cell holds, found once.
    let mut held: HashMap<String, Vec<usize>> = HashMap::new();
    for &k in &checked {
        held.entry(head_of(&every[k]).0).or_default().push(k);
    }
    // Unique tested child cell indices in the deterministic order of each
    // cell's first instance name in `own`, so each unique child cell is read
    // once and error-reporting order across distinct child cells is preserved.
    let mut unique_own: Vec<usize> = Vec::new();
    let mut own_heads_by_cell: HashMap<usize, Vec<&str>> = HashMap::new();
    for &head in &own {
        let at = children[head];
        own_heads_by_cell
            .entry(at)
            .or_insert_with(|| {
                unique_own.push(at);
                Vec::new()
            })
            .push(head);
    }
    let first: Result<(), Fault> = (|| {
        if !checked.is_empty() {
            sources(tree)?;
            let found = read(tree, asked(&checked, false))?;
            cells.read.insert(ReadKey::Top, found);
        }
        for &at in &unique_own {
            let mut asked_child: Vec<Asked> = Vec::new();
            let mut seen_asked: HashSet<(String, String, Vec<String>, Vec<String>)> =
                HashSet::new();
            for &head in &own_heads_by_cell[&at] {
                let mine = held.get(head).map(Vec::as_slice).unwrap_or_default();
                for item in asked(mine, true) {
                    let key = (
                        item.path.clone(),
                        item.kind.clone(),
                        item.members.clone(),
                        item.rules.clone(),
                    );
                    if seen_asked.insert(key) {
                        asked_child.push(item);
                    }
                }
            }
            let cell = subtree(tree, at)?;
            #[cfg(test)]
            REPORT_STATS.with(|s| {
                if let Some(stats) = s.borrow_mut().as_mut() {
                    stats.child_reads += 1;
                }
            });
            let found = read(&cell, asked_child)?;
            cells.read.insert(ReadKey::Child(at), found);
        }
        Ok(())
    })();
    match first {
        Err(Fault::Reported(words)) => {
            out.error = words;
            return Ok(out);
        }
        Err(raised) => return Err(raised),
        Ok(()) => {}
    }
    let holders: HashMap<String, usize> = (placed(tree, &modules).into_iter())
        .map(|(path, at, _)| (path, at))
        .collect();
    let sizes = given.sizes.as_ref();
    // Each cell's last group, after which its reading is dropped, its
    // crate's copy, its nets and its wiring with it, as the Python dropped
    // its `Measured`.
    let mut ends: HashMap<usize, Vec<ReadKey>> = HashMap::new();
    if let Some(&k) = checked.last() {
        ends.entry(k).or_default().push(ReadKey::Top);
    }
    for &at in &unique_own {
        let last = own_heads_by_cell[&at]
            .iter()
            .filter_map(|&head| held.get(head).and_then(|mine| mine.last().copied()))
            .max();
        if let Some(k) = last {
            ends.entry(k).or_default().push(ReadKey::Child(at));
        }
    }
    // Each cell's groups, by path, among which a group's related ones are.
    let mut by_path: HashMap<&str, Vec<&Group<'_>>> = HashMap::new();
    for group in &every {
        by_path.entry(group.path.as_str()).or_default().push(group);
    }
    // Cached `alone` rule measurements keyed by unique child cell index,
    // relative path inside that cell, group members, and sorted related
    // members, storing each measured rule's `(MatchingRule, Parts)` so
    // repeated placements reuse earlier `alone` measurements.
    type AloneKey = (usize, String, Vec<String>, Vec<String>);
    let mut alone_cache: HashMap<AloneKey, HashMap<&'static str, (MatchingRule, Parts)>> =
        HashMap::new();
    for (k, group) in every.iter().enumerate() {
        let mut entry = MatchingGroup {
            name: group.name.clone(),
            module: group.module.name.clone(),
            level: group.level.clone(),
            unchecked: why[k].clone(),
            waivers: (waivers(tree, &holders, group).into_iter())
                .map(|(drawing, why)| MatchingWaiver {
                    drawing,
                    why,
                    ..Default::default()
                })
                .collect(),
            members: (group.members.iter())
                .map(|member| member_name(&group.path, member))
                .collect(),
            ..Default::default()
        };
        if !entry.unchecked.is_empty() {
            out.groups.push(entry);
            continue;
        }
        let near = related(group, &by_path[group.path.as_str()]);
        let rules: Vec<&'static str> = (group.rules.iter().copied())
            .filter(|&r| r != NON_MINIMUM || sizes.is_some())
            .collect();
        let (head, rest) = head_of(group);
        let kind = kind_of(group);
        let child_at = own.contains(head.as_str()).then(|| children[head.as_str()]);
        let found: Result<(Measures, Option<AloneKey>, Vec<&'static str>), Fault> = (|| {
            let (results, parts) = measure(
                &mut cells,
                ReadKey::Top,
                &group.path,
                group,
                &kind,
                &rules,
                &near,
                sizes,
            )?;
            let failing: Vec<&'static str> = (rules.iter().copied())
                .filter(|r| !results[*r].passed)
                .collect();
            // The rules that fall short here, measured in the cell of the
            // instance that holds the group, by itself, reusing cached rule
            // measurements across placements of the same tested child cell.
            let alone_key = if let Some(at) = child_at
                && !failing.is_empty()
            {
                let mut near_key: Vec<String> = near.iter().cloned().collect();
                near_key.sort();
                let key: AloneKey = (at, rest.clone(), group.members.clone(), near_key);
                let mut missing: Vec<&'static str> = Vec::new();
                {
                    let cached = alone_cache.get(&key);
                    for &rule in &failing {
                        if cached.is_none_or(|c| !c.contains_key(rule)) && !missing.contains(&rule)
                        {
                            missing.push(rule);
                        }
                    }
                }
                if !missing.is_empty() {
                    #[cfg(test)]
                    REPORT_STATS.with(|s| {
                        if let Some(stats) = s.borrow_mut().as_mut() {
                            stats.alone_rule_measures += missing.len();
                        }
                    });
                    let (mut alone_results, mut alone_parts) = measure(
                        &mut cells,
                        ReadKey::Child(at),
                        &rest,
                        group,
                        &kind,
                        &missing,
                        &near,
                        sizes,
                    )?;
                    let cached = alone_cache.entry(key.clone()).or_default();
                    for &rule in &missing {
                        let res = alone_results.remove(rule).expect("measured rule");
                        let pts = alone_parts.remove(rule).expect("measured parts");
                        cached.insert(rule, (res, pts));
                    }
                }
                Some(key)
            } else {
                None
            };
            Ok(((results, parts), alone_key, failing))
        })();
        let ((mut results, parts), alone_key, failing) = match found {
            Err(Fault::Reported(words)) => {
                // A net's network that the same wiring can't build.
                out.groups.push(entry);
                out.error = words;
                return Ok(out);
            }
            Err(raised) => return Err(raised),
            Ok(found) => found,
        };
        if let Some(key) = &alone_key {
            let cached = &alone_cache[key];
            for &rule in &failing {
                let (alone_rule, alone_parts) = &cached[rule];
                let inner = !alone_rule.passed && !adds(&parts[rule], alone_parts);
                results.get_mut(rule).expect("measured").inner = inner;
            }
        }
        entry.rules = rules.iter().map(|r| results[*r].clone()).collect();
        let passed: Vec<(&str, bool)> = {
            let mut found: Vec<(&str, bool)> = Vec::new();
            for r in &entry.rules {
                match found.iter_mut().find(|(rule, _)| *rule == r.rule) {
                    Some(known) => known.1 = r.passed,
                    None => found.push((&r.rule, r.passed)),
                }
            }
            found
        };
        let unmeasured: &[&str] = if sizes.is_some() { &[] } else { &[NON_MINIMUM] };
        entry.meets = matching_rules::meets(&passed, &group.level, unmeasured);
        out.groups.push(entry);
        for key in ends.remove(&k).unwrap_or_default() {
            cells.read.remove(&key);
            if let ReadKey::Child(at) = key {
                alone_cache.retain(|(cell_idx, _, _, _), _| *cell_idx != at);
            }
        }
    }
    let held = (out.groups.iter())
        .filter(|g| g.rules.iter().any(|r| r.rule == NON_MINIMUM))
        .count() as i32;
    for fill in &given.estimated {
        let mut words = fill.clone();
        words.held = held;
        if fill.field == "sizes" {
            for group in &mut out.groups {
                for rule in &mut group.rules {
                    if rule.rule == NON_MINIMUM {
                        rule.estimate = words.estimate.clone();
                    }
                }
            }
        }
        out.estimated.push(words);
    }
    Ok(out)
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
