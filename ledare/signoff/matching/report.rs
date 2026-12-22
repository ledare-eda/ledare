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
//! What it measures is a `Measurement`, of which the report and the
//! target's matching evidence (evidence.rs) are two projections: each
//! rule as measured (`MeasuredRule`), its value, verdict and the parts
//! that its verdict depends on, and apart from it the report's judgments,
//! whose a shortfall is, the waivers and the levels met, which the
//! evidence leaves out (decisions/signoff.md, "A matching report's action
//! writes the target's matching evidence beside its report, ...").
//!
//! A shortfall of a group of a placed block's cell is the block's where its
//! own test checks the cell placed and the block's own measurement of the
//! cell by itself falls as far short (`inner`): that measurement is the
//! child's matching evidence where the report is given it, else it is made
//! again here, as the child's own report made it (baselines.rs; `Coverage`).
//! Of such a group, a rule that the parent can't change, the same wiring
//! and those of the block's drawing, is that measurement's as it stands,
//! its shortfall the block's, and isn't measured here (reuse.rs): so the
//! cell's wiring is read flat, its networks built, only where a group of
//! the cell's own, or of a cell that no block's own test checks, asks for
//! the same wiring. The rules that the parent's shapes near the block can
//! change are measured again where those shapes reach them (scoped.rs),
//! with every shape of the parent's that they read: along the axes of the
//! cell that the block's measurement measured the group along, its frame, of
//! the frame's cell read by itself and moved where the parent places it,
//! and a transistor group's rules of its diffusion and contacts where the
//! cell places it, on the cell read whole. The cell is read whole only for
//! a group that it measures in full, the cell's own or below a cell that no
//! block's own test checks, and for those rules of diffusion and contacts.
//!
//! `reference_measurement` is the reference evaluator, which tests hold the
//! report to: it reads the cell whole and measures every such rule again on
//! it (`Framings`; matching_cell's frame.rs), and the report falls back to
//! it where a cell can't be read by itself.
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
use std::rc::Rc;

pub use cell_fingerprint::rebuilt;
use cell_tree::{Nets, Tree, flat_name};
use circuit::devices::Kind as DeviceKind;
use circuit::names::{NamePart, natural};
use circuit_rust_proto::ledare::{Device, Module, Netlist, Package, device, intent, module};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use geometry::Transform;
use ledare_literals::quoted;
use matching_cell::frame::{self, Frame};
use matching_cell::{Asked, Failure as CellFailure, Read};
use matching_measures::wiring::{Failure as WiringFailure, Placed, Terminals};
use matching_measures::{
    Devices, Kind, Measured, Member, Outcome, Part, Parts, Raised as Measuring, Sizes,
};
use matching_report_rust_proto::ledare::{
    MatchingCrossing, MatchingGroup, MatchingReport, MatchingRule, MatchingWaiver,
};
use matching_rules::{group_name, in_words};
pub use matching_scope::Scope;
use matching_surroundings::bounds::Bounds;
use pdk_rust_proto::ledare::{LayoutRules, Pdk};

use baselines::Imported;
use evidence::{Identity, Provenance};
use reuse::Reuse;

pub mod baselines;
pub mod evidence;
pub mod reuse;
mod scoped;

/// A placed block's group, measured in its parent and in its cell by
/// itself, differs only by rounding, the cell being moved and turned,
/// unless the parent's shapes change it: by more than this, relative to the
/// value (matching_measures.py's `ROUNDING`).
pub const ROUNDING: f64 = 1e-9;

/// GF180MCU's MP.9, the rule of `NON_MINIMUM_SIZE`.
pub const NON_MINIMUM: &str = matching_measures::NON_MINIMUM;

/// GF180MCU's MP.6, the rule of `EQUAL_WIRING`.
pub const SAME_WIRING: &str = matching_measures::SAME_WIRING;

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
const CHANNEL: [&str; 2] = [
    matching_measures::SAME_DIFFUSION_LENGTHS,
    matching_measures::SAME_WELL_EDGES,
];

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
/// `MatchGroup.Geometry`: its word in the crate `match_properties`.
fn rule_of(property: i32) -> Option<&'static str> {
    match_properties::geometry_of(property).map(|named| named.word)
}

/// A display label of a group's geometric intents, `properties`
/// (intents.py's `geometric_grade`), the crate `match_properties`'.
pub use match_properties::grade;

/// `names` sorted by their keys in the natural order of names
/// (`circuit::names::natural`), stable, every key read first, as `sorted`
/// reads them.
fn sorted_by_key<T: Clone>(names: &[T], name: impl Fn(&T) -> &str) -> Vec<T> {
    let mut keyed: Vec<(Vec<NamePart>, T)> = (names.iter())
        .map(|n| (natural(name(n)), n.clone()))
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    keyed.into_iter().map(|(_, n)| n).collect()
}

/// `member` of a group of the cell placed at `path` as the sign-off table's
/// places name a device (`MatchingGroup.members`): itself in the top cell,
/// "X1/M1" in a placed block's, as `group_name` puts the path before the
/// members.
fn member_name(path: &str, member: &str) -> String {
    if path.is_empty() {
        member.to_string()
    } else {
        circuit_references::join([path, member])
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
            let members: Vec<String> = circuit::names::in_order(&group.members)
                .into_iter()
                .map(str::to_string)
                .collect();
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

/// Each cell's fingerprint of `tree`, cell.py's (`cell_library::fingerprint`)
/// of the cell that `from_library` made (`cell_fingerprint::fingerprints`),
/// mapped to matching's `Fault`.
pub fn fingerprints(tree: &Tree) -> Result<Vec<String>, Fault> {
    cell_fingerprint::fingerprints(tree).map_err(|e| raised("ValueError", &e.to_string()))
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
        Some(
            other @ (DeviceKind::PdkDiode
            | DeviceKind::IdealResistor
            | DeviceKind::IdealCapacitor
            | DeviceKind::IdealInductor
            | DeviceKind::VoltageSource
            | DeviceKind::CurrentSource
            | DeviceKind::Vcvs
            | DeviceKind::Vccs
            | DeviceKind::Switch),
        ) => other.name(),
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
    let asked: Vec<&str> = (asked.iter())
        .map(|&rule| match_properties::label_of(rule).unwrap_or(rule))
        .collect();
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

/// What a test counts of a report's work, at any depth.
#[cfg(test)]
#[derive(Clone, Default, Debug, PartialEq, Eq)]
struct ReportStats {
    /// The cells read whole for their groups
    /// (`matching_cell::read_with_modules`).
    reads: usize,
    /// The measurements by themselves of tested children's cells made
    /// again (`reconstructed`).
    reconstructed: usize,
    /// The cells read flat with their inlets for the same wiring
    /// (`matching_cell::read_with_modules`'s `wired`), whose networks
    /// are built of them.
    networks: usize,
    /// The readings of a cell along a frame's axes (`Framings::read`,
    /// `scoped::Readings::reading`), one per frame placed.
    frames: usize,
    /// The verified placements holding a checked group that a scoped
    /// evaluation weighs, and of them those whose rules are all their
    /// blocks' own, and those of which a rule is measured on the cell read
    /// whole, an active fallback's.
    placements: usize,
    untouched: usize,
    fallbacks: usize,
    /// The scoped evaluations that read the cell whole, as the reference
    /// does, a cell around a frame not read by itself.
    wholes: usize,
    /// The cells read by themselves for the frames measured along, each
    /// once, by name, in the order read.
    canonical: Vec<String>,
    /// The cells whose own devices are read by themselves around a frame,
    /// each once, by name, in the order read.
    around: Vec<String>,
    /// The parent's n-wells built for the frames' well rules
    /// (`scoped::Readings`), at most once per report.
    wells: usize,
}

#[cfg(test)]
thread_local! {
    static REPORT_STATS: std::cell::RefCell<Option<ReportStats>> =
        const { std::cell::RefCell::new(None) };
}

/// `count` of the report's work, where a test counts it.
#[cfg(test)]
fn counted(count: impl FnOnce(&mut ReportStats)) {
    REPORT_STATS.with(|s| {
        if let Some(stats) = s.borrow_mut().as_mut() {
            count(stats);
        }
    });
}

/// The cell as the rules see it, once read for its groups, and poly's
/// resistance per square, by which the same wiring meshes its poly, None
/// where the PDK gives none.
struct Cells<'p> {
    pdk: &'p str,
    poly: Option<f64>,
    read: Option<Read>,
}

impl Cells<'_> {
    /// The cell's nets, crossed to the wiring's crate the first time
    /// (matching_wiring.py's `Wiring.crossed`): its ElectromigrationError,
    /// reported, where the PDK gives no resistance of poly; then the cell
    /// and its rules, then the crossing.
    fn crossed(&mut self) -> Result<&mut matching_measures::wiring::Wiring, Fault> {
        let Some(poly) = self.poly else {
            return Err(Fault::Reported(format!(
                "{}'s sign-off file gives no resistance of poly (signoff.poly_resistance), by \
                 which the same wiring meshes a net's poly",
                self.pdk
            )));
        };
        let read = self.read.as_mut().expect("the cell read for its groups");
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
                (
                    None
                    | Some(
                        device::Kind::Mosfet(_)
                        | device::Kind::PdkCapacitor(_)
                        | device::Kind::PdkDiode(_)
                        | device::Kind::IdealResistor(_)
                        | device::Kind::IdealCapacitor(_)
                        | device::Kind::IdealInductor(_)
                        | device::Kind::VoltageSource(_)
                        | device::Kind::CurrentSource(_)
                        | device::Kind::Vcvs(_)
                        | device::Kind::Vccs(_)
                        | device::Kind::Switch(_),
                    ),
                    true,
                ) => (
                    String::new(),
                    String::new(),
                    Some(String::new()),
                    String::new(),
                ),
                (Some(device::Kind::PdkCapacitor(c)), false) => {
                    (c.a.clone(), c.b.clone(), None, c.device_class.clone())
                }
                (
                    None
                    | Some(
                        device::Kind::Mosfet(_)
                        | device::Kind::PdkResistor(_)
                        | device::Kind::PdkDiode(_)
                        | device::Kind::IdealResistor(_)
                        | device::Kind::IdealCapacitor(_)
                        | device::Kind::IdealInductor(_)
                        | device::Kind::VoltageSource(_)
                        | device::Kind::CurrentSource(_)
                        | device::Kind::Vcvs(_)
                        | device::Kind::Vccs(_)
                        | device::Kind::Switch(_),
                    ),
                    false,
                ) => (String::new(), String::new(), None, String::new()),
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

/// A rule of a group as measured, before any judgment of whose a shortfall
/// is: what the report and the evidence both say of it, by
/// `MatchingRule`'s fields and `MatchingRuleEvidence`'s.
#[derive(Clone, Debug, PartialEq)]
pub struct MeasuredRule {
    pub rule: String,
    pub value: f64,
    pub limit: f64,
    pub unit: String,
    pub passed: bool,
    /// What was measured, for people: text that nothing parses.
    pub detail: String,
    /// The cell whose names `detail` uses, by its instance path in the cell
    /// measured: "" of every rule measured here.
    pub namespace: String,
    pub inapplicable: String,
    /// Of no unrelated conductors, each drawing's path in the cell measured
    /// and its share.
    pub crossings: Vec<(String, f64)>,
    /// The estimate whose figure is the limit, by its name; "" where the
    /// PDK's or the check's own.
    pub estimate: String,
    /// The quantities that the verdict depends on, by name, which `adds`
    /// compares: the rule's own, or its value alone, `value`.
    pub parts: Parts,
}

impl MeasuredRule {
    /// As the cell measured has it of a placed cell's measurement by
    /// itself, the cell placed at `head`: its namespace and its crossings'
    /// drawings by their paths in the cell measured, the rest as measured.
    fn placed(&self, head: &str) -> MeasuredRule {
        MeasuredRule {
            namespace: drawing(head, &self.namespace),
            crossings: (self.crossings.iter())
                .map(|(scope, percent)| (drawing(head, scope), *percent))
                .collect(),
            ..self.clone()
        }
    }

    /// `found`, as the crate measured it, with the quantities that its
    /// verdict depends on, `own`, or its value alone where it has none.
    fn of(found: &matching_measures::Rule, own: Option<&Parts>) -> MeasuredRule {
        MeasuredRule {
            rule: found.rule.to_string(),
            value: found.value,
            limit: found.limit,
            unit: found.unit.to_string(),
            passed: found.passed,
            detail: found.detail.clone(),
            namespace: String::new(),
            inapplicable: found.inapplicable.to_string(),
            crossings: found.crossings.clone(),
            estimate: String::new(),
            parts: match own {
                Some(own) => own.clone(),
                None => vec![("value".to_string(), Part::Float(found.value))],
            },
        }
    }
}

/// A rule of a group as the report gives it: as measured; whether its
/// shortfall is the placed block's, the report's judgment
/// (`MatchingRule.inner`); and the cell whose axes its detail names, by its
/// path in the cell measured, where the frame's placement turns or
/// (for directed/signed details) reverses them, "" where aligned or it
/// names none (`reuse::axes_of`), which labels the detail: the evidence
/// leaves both out.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleResult {
    pub measured: MeasuredRule,
    pub inner: bool,
    pub axes: String,
}

impl RuleResult {
    fn report(&self) -> MatchingRule {
        let found = &self.measured;
        MatchingRule {
            rule: found.rule.clone(),
            value: found.value,
            limit: found.limit,
            unit: found.unit.clone(),
            passed: found.passed,
            detail: reuse::shown(found, &self.axes),
            inner: self.inner,
            estimate: found.estimate.clone(),
            inapplicable: found.inapplicable.clone(),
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
}

/// A matched group as measured, by the path of the cell that holds it in
/// the cell measured, its module and its members by the module's names; and
/// the report's judgments of it, its waivers and the highest level that it
/// meets, "" where it wasn't measured.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupResult {
    pub path: String,
    pub module: String,
    pub level: String,
    pub members: Vec<String>,
    pub unchecked: String,
    /// The cell whose axes its rules' values are measured along, by its
    /// instance path in the cell measured: "" of every group measured here
    /// in full, and of one not measured; of a verified placement's group,
    /// the frame of its block's own measurement, the instance's path
    /// before it.
    pub frame: String,
    pub rules: Vec<RuleResult>,
    pub waivers: Vec<(String, String)>,
    pub meets: String,
}

impl GroupResult {
    fn report(&self) -> MatchingGroup {
        let named: Vec<&str> = self.members.iter().map(String::as_str).collect();
        MatchingGroup {
            name: group_name(&self.path, &named),
            module: self.module.clone(),
            level: self.level.clone(),
            unchecked: self.unchecked.clone(),
            rules: self.rules.iter().map(RuleResult::report).collect(),
            meets: self.meets.clone(),
            waivers: (self.waivers.iter())
                .map(|(drawing, why)| MatchingWaiver {
                    drawing: drawing.clone(),
                    why: why.clone(),
                    ..Default::default()
                })
                .collect(),
            members: (self.members.iter())
                .map(|member| member_name(&self.path, member))
                .collect(),
            ..Default::default()
        }
    }
}

/// What the check measured of a cell, of which the report and the
/// evidence are projections: the cell's name and its PDK's; its groups;
/// why it stopped, "" where it didn't, the groups then up to the one that
/// it stopped at, which has no rules; and the report's judgments of the
/// cell, the cells placed that no test checks and the estimates that it
/// rests on.
#[derive(Clone, Debug, PartialEq)]
pub struct Measurement {
    pub cell: String,
    pub pdk: String,
    pub groups: Vec<GroupResult>,
    pub error: String,
    pub untested: Vec<String>,
    pub estimated: Vec<EstimatedFigure>,
}

impl Measurement {
    /// The report of it, which the block's test judges.
    pub fn report(&self) -> MatchingReport {
        MatchingReport {
            cell: self.cell.clone(),
            pdk: self.pdk.clone(),
            groups: self.groups.iter().map(GroupResult::report).collect(),
            error: self.error.clone(),
            untested: self.untested.clone(),
            estimated: self.estimated.clone(),
            ..Default::default()
        }
    }
}

/// Each rule as measured, by rule, the last of a rule.
type Measures = HashMap<String, MeasuredRule>;

/// The devices that the rules measure of a group whose members are of
/// `kind`, as `kind_of` names it: transistors' fingers, but of resistors'
/// strips and capacitors' plates.
fn measured_devices(kind: &str) -> Devices {
    match kind {
        "resistor" => Devices::Passives(Kind::Resistor),
        "capacitor" => Devices::Passives(Kind::Capacitor),
        _ => Devices::Mosfets,
    }
}

/// `rules` of `group`, of `kind`, measured where the cell read holds it, at
/// `path` in it (matching_measures.py's `by_the_crate`), or, given
/// `framed`, in that reading of the cell along the axes of a cell placed in
/// it (frame.rs), which asks for no same wiring, the nets named by `nets`
/// where given, else by the cell read's: the crate's, each rule but the
/// same wiring, which wiring.rs measures in its place; an error that the
/// crate met raised at its rule, after the same wiring of a rule before it,
/// or before every rule where it was met first.
#[allow(clippy::too_many_arguments)]
fn measure(
    cells: &mut Cells<'_>,
    framed: Option<&Measured>,
    nets: Option<&Nets>,
    path: &str,
    group: &Group<'_>,
    kind: &str,
    rules: &[&'static str],
    related: &HashSet<String>,
    sizes: Option<&Sizes>,
) -> Result<Measures, Fault> {
    let devices = measured_devices(kind);
    let unit = match kind {
        "resistor" => "strip",
        "capacitor" => "plate",
        _ => "finger",
    };
    let read = cells.read.as_ref();
    let nets = match nets {
        Some(nets) => nets,
        None => &read.expect("the cell read for its groups").nets,
    };
    let found_members = members(group.module, &group.members, kind, nets, path)?;
    let measured = match framed {
        Some(framed) => framed,
        None => (read
            .expect("the cell read for its groups")
            .measured
            .as_ref())
        .ok_or_else(|| {
            raised(
                "ValueError",
                "the cell crossed nothing to measure: it has no group",
            )
        })?,
    };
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
    let mut out: Measures = HashMap::new();
    for (k, &rule) in rules.iter().enumerate() {
        if rule == SAME_WIRING {
            let result = same_wiring(cells, path, group.module, &found_members.wired, unit)?;
            out.insert(rule.to_string(), result);
        } else if let Some(Outcome::Measured(result, own)) = found.outcomes.get(k) {
            out.insert(rule.to_string(), MeasuredRule::of(result, own.as_ref()));
        } else if let Some(failed) = &found.failed {
            return Err(measuring(failed.error.clone()));
        }
    }
    Ok(out)
}

/// The same wiring of a group whose members' terminals are on the nets
/// that `members` gives, by their module's names, of the cell placed at
/// `path` in the cell read (matching_wiring.py's `same_wiring`), its parts
/// how far apart the members' wiring is on each net that they share, by the
/// module's name of the net, none where they share none.
fn same_wiring(
    cells: &mut Cells<'_>,
    path: &str,
    module: &Module,
    members: &[(String, Terminals)],
    unit: &str,
) -> Result<MeasuredRule, Fault> {
    let shared = matching_measures::wiring::shared(members)
        .ok_or_else(|| raised("IndexError", "list index out of range"))?;
    let read = cells.read.as_ref().expect("the cell read for its groups");
    let named: HashMap<String, String> = (shared.iter())
        .map(|(local, _)| (local.clone(), read.nets.net(path, local)))
        .collect();
    let flat: Vec<(String, String)> = (members.iter())
        .map(|(member, _)| (flat_name(path, member), member.clone()))
        .collect();
    let prefix = flat_name(path, "");
    let ports: Vec<String> = module.ports.iter().map(|p| p.name.clone()).collect();
    let placed = Placed {
        prefix: &prefix,
        ports: &ports,
    };
    let placed = (!path.is_empty()).then_some(&placed);
    let wiring = if shared.is_empty() {
        None
    } else {
        Some(cells.crossed()?)
    };
    let (verdict, spreads) = matching_measures::wiring::same_wiring(
        wiring, &flat, members, &shared, &named, placed, unit,
    )
    .map_err(wiring_fault)?;
    Ok(MeasuredRule {
        rule: SAME_WIRING.to_string(),
        value: verdict.value.unwrap_or_default(),
        limit: WIRING * 100.0,
        unit: "%".to_string(),
        passed: verdict.passed,
        detail: verdict.detail,
        namespace: String::new(),
        inapplicable: String::new(),
        crossings: Vec::new(),
        estimate: String::new(),
        parts: (spreads.into_iter())
            .map(|(net, spread)| (net, Part::Float(spread)))
            .collect(),
    })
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
/// placed cells, at any depth, that their blocks' own matching tests check,
/// so that a cell of another block's code among them isn't untested;
/// `foreign`, the modules that other blocks' code made, by name, with whose
/// code each is, None where the report isn't told (a sweep's); `coverage`,
/// which of the cell's direct placements are such cells, whose shortfalls
/// are compared with their blocks' own measurements of them.
pub struct Given<'a> {
    pub package: &'a Package,
    pub pdk: &'a Pdk,
    pub sizes: Option<Sizes>,
    pub estimated: Vec<EstimatedFigure>,
    pub tested: HashSet<String>,
    pub foreign: Option<HashMap<String, String>>,
    pub coverage: Coverage<'a>,
}

/// How a report knows which of its cell's direct placements are cells that
/// their blocks' own tests check, its verified children, and what each
/// block measured of its cell by itself.
pub enum Coverage<'a> {
    /// By `Given::tested` alone, one set at every depth (`--tested`, a
    /// direct caller's, which can't say which descendants each child's own
    /// test covered): a direct placement whose cell is among them is
    /// verified, and its measurement by itself is made again with the same
    /// set below it. Without `tested`, none is.
    Flat,
    /// By the graph of targets (`--self-index`, `--tested-index`).
    Scoped(Scoped<'a>),
}

/// The targets of a report given scoped indices: a direct placement is
/// verified where its cell is the drawn cell of one of `target`'s
/// effective direct children, by name and fingerprint, not of a target
/// further down, which a child without a layout forwards for the untested
/// check alone.
pub struct Scoped<'a> {
    /// The graph of the report's target and the targets below it.
    pub scope: &'a Scope,
    /// The label of the target whose cell is measured.
    pub target: String,
    /// The direct children's matching evidence as given
    /// (`--child-evidence`); a verified child's measurement by itself that
    /// isn't given is made again with its own target's children.
    pub evidence: Vec<Imported>,
    /// The digests of the PDK's descriptor and matching configuration that
    /// the report read, which the evidence is to have been measured of;
    /// None where no evidence is given.
    pub inputs: Option<Inputs>,
}

/// The digests of the files that a report read beside the cells and the
/// circuit (`evidence::digest`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inputs {
    pub descriptor: String,
    pub configuration: String,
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
pub fn report<'f>(
    tree: &Tree,
    given: &Given<'_>,
    poly: impl FnOnce() -> Result<Option<f64>, Fault> + 'f,
) -> Result<MatchingReport, String> {
    measurement(tree, given, None, poly).map(|found| found.report())
}

/// What `report` measures, of which the report and the evidence are
/// projections (`Measurement::report`, `Measurement::evidence`); or what the
/// Python raised. Reuse the fingerprints of `tree` if the caller has
/// already computed them to validate the scoped index.
pub fn measurement<'f>(
    tree: &Tree,
    given: &Given<'_>,
    prints: Option<Vec<String>>,
    poly: impl FnOnce() -> Result<Option<f64>, Fault> + 'f,
) -> Result<Measurement, String> {
    evaluated(tree, given, prints, poly, Evaluation::Scoped)
}

/// What `measurement` measures as the reference evaluator measures it,
/// which tests hold the report to (proposals/done/hierarchical_matching.md,
/// "Verification"): the cell read whole wherever a group is checked, and
/// every rule of a verified placement's groups that its surroundings can
/// change measured again on that reading, whatever reaches it; a child's
/// measurement that isn't given made again so, at every level. Its
/// semantics are the report's: its ownership, frames and passive end
/// dummies. A rule that the report inherits where nothing reaches it, the
/// reference measures again in the parent's names, the same but for its
/// words; and it recognises the devices of every cell placed, where the
/// report recognises those that it reads.
pub fn reference_measurement<'f>(
    tree: &Tree,
    given: &Given<'_>,
    prints: Option<Vec<String>>,
    poly: impl FnOnce() -> Result<Option<f64>, Fault> + 'f,
) -> Result<Measurement, String> {
    evaluated(tree, given, prints, poly, Evaluation::Whole)
}

/// How a report evaluates the rules of a verified placement's groups that
/// its surroundings can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Evaluation {
    /// Measured again where its surroundings reach them, along a frame of
    /// the cells that they read, each read by itself (scoped.rs); the
    /// cell read whole for the groups that the report measures in full,
    /// and for a placement's transistors' runs and contacts where active
    /// shapes reach them.
    Scoped,
    /// Measured again every one, on the cell read whole.
    Whole,
}

fn evaluated<'f>(
    tree: &Tree,
    given: &Given<'_>,
    prints: Option<Vec<String>>,
    poly: impl FnOnce() -> Result<Option<f64>, Fault> + 'f,
    evaluation: Evaluation,
) -> Result<Measurement, String> {
    if matches!(given.coverage, Coverage::Scoped(_)) {
        evidence::check_placements(tree, given.package)
            .map_err(|words| line("ValueError", &words))?;
    }
    let mut poly = Poly::of(poly);
    let mut made = Made::new();
    match measured(tree, given, prints, &mut poly, &mut made, evaluation) {
        Ok(out) => Ok(out),
        Err(Fault::Raised(line)) => Err(line),
        Err(Fault::Reported(words)) => Err(line("ValueError", &words)),
    }
}

/// How poly's resistance per square is asked: None where the PDK gives
/// none.
type AskPoly<'f> = Box<dyn FnOnce() -> Result<Option<f64>, Fault> + 'f>;

/// Poly's resistance per square, asked the first time that a cell measured,
/// the report's or a child's by itself, asks for the same wiring, and known
/// from then on.
struct Poly<'f> {
    ask: Option<AskPoly<'f>>,
    found: Option<Result<Option<f64>, Fault>>,
}

impl<'f> Poly<'f> {
    fn of(ask: impl FnOnce() -> Result<Option<f64>, Fault> + 'f) -> Poly<'f> {
        Poly {
            ask: Some(Box::new(ask)),
            found: None,
        }
    }

    fn get(&mut self) -> Result<Option<f64>, Fault> {
        if let Some(ask) = self.ask.take() {
            self.found = Some(ask());
        }
        self.found.clone().expect("poly asked")
    }
}

/// The measurements by themselves of verified children's cells that a
/// report made again, as their evidence, by the cell's fingerprint and the
/// coverage that it was measured with, its target's label ("" of
/// `Coverage::Flat`): each made once, however often and at whatever depth
/// its cell is placed.
type Made = HashMap<(String, String), Rc<Imported>>;

/// A direct placement whose cell its block's own test checks: its
/// instance's name, its cell, and the target whose cell it is, by its
/// label (None of `Coverage::Flat`).
struct Verified<'t> {
    head: &'t str,
    at: usize,
    target: Option<String>,
}

/// The direct placements of `tree`'s top whose cells their blocks' own
/// tests check, in the order of their instances' names, by `given`'s
/// coverage, of `prints`, the fingerprint of each cell of `tree`: by
/// `Given::tested`, or as the drawn cell, by name and fingerprint, of a
/// direct child of the report's target. Where two children draw it, the
/// first by its label is taken, as both are measured alike, unless their
/// equivalences differ (matching_scope.rs's `Scope::equivalence`), which
/// is refused: their own tests take other cells below them for their
/// children's, so which of them the placement is would change what it is
/// compared with.
fn verified<'t>(
    tree: &'t Tree,
    given: &Given<'_>,
    prints: &[String],
) -> Result<Vec<Verified<'t>>, Fault> {
    let mut instances: Vec<(&str, usize)> = (tree.cells()[0].instances.iter())
        .map(|i| (i.name.as_str(), i.cell))
        .collect();
    instances.sort();
    let mut found = Vec::new();
    match &given.coverage {
        Coverage::Flat => {
            for (head, at) in instances {
                if given.tested.contains(&prints[at]) {
                    found.push(Verified {
                        head,
                        at,
                        target: None,
                    });
                }
            }
        }
        Coverage::Scoped(scoped) => {
            let scope = scoped.scope;
            let own = scope.target(&scoped.target).ok_or_else(|| {
                raised(
                    "ValueError",
                    &format!("{} has no matching index", scoped.target),
                )
            })?;
            let drawn: Vec<&matching_scope::Target> =
                scope.children(own).filter(|c| c.cell.is_some()).collect();
            for (head, at) in instances {
                if let Some(first) = drawn_child(scope, &drawn, tree, prints, at, head)? {
                    found.push(Verified {
                        head,
                        at,
                        target: Some(first.label.clone()),
                    });
                }
            }
        }
    }
    Ok(found)
}

/// The child of `drawn`, a target's direct children with a layout in
/// `scope`, whose drawn cell is `at` of `tree`, the cell of the instance
/// `head`, by name and fingerprint (`prints`): the first by its label,
/// None where none draws it; or the refusal where two that draw it differ
/// in their equivalences (`verified`).
fn drawn_child<'s>(
    scope: &'s Scope,
    drawn: &[&'s matching_scope::Target],
    tree: &Tree,
    prints: &[String],
    at: usize,
    head: &str,
) -> Result<Option<&'s matching_scope::Target>, Fault> {
    let candidates: Vec<&matching_scope::Target> = (drawn.iter().copied())
        .filter(|child| {
            child
                .cell
                .as_ref()
                .is_some_and(|cell| cell.name == tree.name(at) && cell.fingerprint == prints[at])
        })
        .collect();
    let Some(&first) = candidates.first() else {
        return Ok(None);
    };
    let alike = scope.equivalence(&first.label);
    if let Some(other) = (candidates.iter()).find(|c| scope.equivalence(&c.label) != alike) {
        return Err(raised(
            "ValueError",
            &format!(
                "{head} is the cell that both {} and {} draw, whose own tests take other cells \
                 below them for their children's, so that which of them it is would change \
                 what its groups are compared with",
                first.label, other.label
            ),
        ));
    }
    Ok(Some(first))
}

/// The frame that a verified child's own measurement gives a group below
/// its cell, by the group's path there: the instances along the path, from
/// the child's cell down, while each places the drawn cell of a direct
/// child of the target above it in the scope (`drawn_child`), as each
/// level's own report takes its verified children; the walk stops at a
/// cell of the block's own code, which its own report measures along its
/// axes. Each cell's instances and each target's child of a cell are found
/// once, however many groups ask.
struct Frames<'s, 't> {
    scope: &'s Scope,
    tree: &'t Tree,
    prints: &'t [String],
    drawn: HashMap<&'s str, Vec<&'s matching_scope::Target>>,
    instances: HashMap<usize, HashMap<&'t str, usize>>,
    children: HashMap<(&'s str, usize), Option<&'s matching_scope::Target>>,
}

impl<'s, 't> Frames<'s, 't> {
    fn new(scope: &'s Scope, tree: &'t Tree, prints: &'t [String]) -> Frames<'s, 't> {
        Frames {
            scope,
            tree,
            prints,
            drawn: HashMap::new(),
            instances: HashMap::new(),
            children: HashMap::new(),
        }
    }

    /// The frame of a group at `path` in the cell `at`, the drawn cell of
    /// the target `label`.
    fn of(&mut self, label: &str, mut at: usize, path: &str) -> Result<String, Fault> {
        let (scope, tree, prints) = (self.scope, self.tree, self.prints);
        let mut target = scope.target(label).expect("a verified child's target");
        let mut frame: Vec<&str> = Vec::new();
        for name in path.split('/').filter(|name| !name.is_empty()) {
            // The first instance of a name, as `placement` finds it.
            let named = self.instances.entry(at).or_insert_with(|| {
                let mut named = HashMap::new();
                for instance in &tree.cells()[at].instances {
                    named.entry(instance.name.as_str()).or_insert(instance.cell);
                }
                named
            });
            let Some(&inner) = named.get(name) else {
                break;
            };
            let key = (target.label.as_str(), inner);
            let child = match self.children.get(&key) {
                Some(&child) => child,
                None => {
                    let drawn = self.drawn.entry(key.0).or_insert_with(|| {
                        scope
                            .children(target)
                            .filter(|c| c.cell.is_some())
                            .collect()
                    });
                    let child = drawn_child(scope, drawn, tree, prints, inner, name)?;
                    self.children.insert(key, child);
                    child
                }
            };
            let Some(child) = child else {
                break;
            };
            frame.push(name);
            (target, at) = (child, inner);
        }
        Ok(frame.join("/"))
    }
}

/// The circuit that the block of `top`, a module of `package`, holds of
/// itself: `top` and the modules below it, by their netlists' instances and
/// by the cells of `cell`, its cells, as many of each name and in the order
/// that `package` holds them, so that a module of a name is the last, as
/// the check reads it.
fn below(package: &Package, top: &str, cell: &Tree) -> Package {
    let modules = modules_of(package);
    let mut names: HashSet<&str> = HashSet::new();
    let mut stack: Vec<&str> = vec![top];
    stack.extend((0..cell.cells().len()).map(|at| cell.name(at)));
    while let Some(name) = stack.pop() {
        if !names.insert(name) {
            continue;
        }
        if let Some(netlist) = modules.get(name).and_then(|m| netlist(m)) {
            stack.extend(netlist.instances.iter().map(|i| i.module.as_str()));
        }
    }
    Package {
        modules: (package.modules.iter())
            .filter(|m| names.contains(m.name.as_str()))
            .cloned()
            .collect(),
        top: top.to_string(),
        ..Default::default()
    }
}

/// The measurement by itself of `child`'s cell, a verified direct
/// placement of `tree`, as its own block's report measures it, as its
/// evidence: of the cell's own hierarchy (`subtree`), its circuit
/// (`below`), the report's PDK, figures and estimates, and the child's
/// coverage, `tested` again (`Coverage::Flat`) or its target's own children
/// (`Coverage::Scoped`), whose cells' measurements by themselves are made
/// again in turn; once per cell and coverage (`made`). `prints` are the
/// fingerprints of `tree`'s cells, one cell to a name, as its cells' are.
fn reconstructed(
    tree: &Tree,
    child: &Verified<'_>,
    given: &Given<'_>,
    prints: &[String],
    poly: &mut Poly<'_>,
    made: &mut Made,
    evaluation: Evaluation,
) -> Result<Rc<Imported>, Fault> {
    let at = child.at;
    let label = child.target.clone().unwrap_or_default();
    let key = (prints[at].clone(), label.clone());
    if let Some(found) = made.get(&key) {
        return Ok(found.clone());
    }
    let cell = subtree(tree, at)?;
    let by_name: HashMap<&str, usize> =
        (0..tree.cells().len()).map(|k| (tree.name(k), k)).collect();
    let cell_prints: Vec<String> = (0..cell.cells().len())
        .map(|k| prints[by_name[cell.name(k)]].clone())
        .collect();
    let package = below(given.package, tree.name(at), &cell);
    let (tested, coverage) = match &given.coverage {
        Coverage::Flat => (given.tested.clone(), Coverage::Flat),
        Coverage::Scoped(scoped) => (
            HashSet::new(),
            Coverage::Scoped(Scoped {
                scope: scoped.scope,
                target: label.clone(),
                evidence: Vec::new(),
                inputs: None,
            }),
        ),
    };
    let alone = Given {
        package: &package,
        pdk: given.pdk,
        sizes: given.sizes.clone(),
        estimated: given.estimated.clone(),
        tested,
        foreign: None,
        coverage,
    };
    #[cfg(test)]
    counted(|stats| stats.reconstructed += 1);
    let found = measured(&cell, &alone, Some(cell_prints), poly, made, evaluation)?;
    let identity = Identity {
        target: label,
        fingerprint: prints[at].clone(),
        provenance: Provenance::default(),
    };
    let made_again = Rc::new(Imported {
        source: format!("{}'s matching measurement by itself", tree.name(at)),
        evidence: found.evidence(&identity),
    });
    made.insert(key, made_again.clone());
    Ok(made_again)
}

/// The estimate whose figure is the non-minimum size's limit, of
/// `estimated`, "" where none: the last that fills the sizes, as the report
/// names it.
fn sizes_estimate(estimated: &[EstimatedFigure]) -> &str {
    (estimated.iter())
        .rfind(|fill| fill.field == "sizes")
        .map(|fill| fill.estimate.as_str())
        .unwrap_or("")
}

/// The rules that don't apply to `kind`'s devices, as `kind_of` names them.
fn inapplicable_of(kind: &str) -> Vec<&'static str> {
    match kind {
        "resistor" => matching_measures::inapplicable_rules(Kind::Resistor),
        "capacitor" => matching_measures::inapplicable_rules(Kind::Capacitor),
        _ => Vec::new(),
    }
}

/// The cell placed at `path` in `tree`'s top, by its instances' names from
/// the top's down, the first of each name (`Bounds::place_of`), with its
/// instances' turns and mirrors composed, and where it stands, their
/// transforms composed, None where an offset passes 64 bits
/// (`Bounds::transform`); None where a cell has no instance of a name.
fn placement(tree: &Tree, path: &str) -> Option<(usize, Transform, Option<Transform>)> {
    let identity = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let (mut at, mut linear, mut standing) = (0, identity, Some(identity));
    for name in path.split('/') {
        let instance = (tree.cells()[at].instances.iter()).find(|i| i.name == name)?;
        let turn = Transform {
            x: 0,
            y: 0,
            ..instance.transform
        };
        linear = turn.then(&linear);
        standing = standing.and_then(|s| instance.transform.checked_then(&s));
        at = instance.cell;
    }
    Some((at, linear, standing))
}

/// The cell read along the axes of the cells placed in it that groups are
/// measured along (frame.rs), each reading made once, by the frame's path,
/// and each frame's orientation against the cell measured; and the bounds of
/// the cells' shapes, which give a frame's box, made with the first reading.
struct Framings<'t> {
    tree: &'t Tree,
    bounds: Option<Bounds<'t>>,
    read: HashMap<String, Measured>,
    orientations: HashMap<String, reuse::Orientation>,
}

impl<'t> Framings<'t> {
    /// How the cell placed at `path` is oriented in the top: aligned,
    /// reversed (mirrored or turned 180 degrees) or turned a quarter.
    fn orientation(&mut self, path: &str) -> reuse::Orientation {
        if let Some(&found) = self.orientations.get(path) {
            return found;
        }
        let found =
            placement(self.tree, path).map_or(reuse::Orientation::Aligned, |(_, linear, _)| {
                if matches!(linear.rotation, 90 | 270) {
                    reuse::Orientation::Turned
                } else if linear.rotation == 180 || linear.mirror {
                    reuse::Orientation::Reversed
                } else {
                    reuse::Orientation::Aligned
                }
            });
        self.orientations.insert(path.to_string(), found);
        found
    }

    /// `read`, the cell read, along the axes of the cell placed at `path`,
    /// along which `group`'s `rules` are measured: its devices and the
    /// conductors over and under its box, in its own coordinates
    /// (`frame::framed`). The report's error, naming the group, its rules
    /// and the frame, where the frame's place or a shape that its rules
    /// read passes 64 bits in its coordinates, which its block's own
    /// coordinates hold.
    fn read(
        &mut self,
        path: &str,
        read: Option<&Read>,
        group: &Group<'_>,
        rules: &[&str],
    ) -> Result<&Measured, Fault> {
        if !self.read.contains_key(path) {
            let measured = read.and_then(|r| r.measured.as_ref()).ok_or_else(|| {
                raised(
                    "ValueError",
                    "the cell crossed nothing to measure: it has no group",
                )
            })?;
            let unmeasured = |why: &str| {
                Fault::Reported(format!(
                    "{}: {} can't be measured along the axes of {path}, along which its block's \
                     own test measures it: {why}",
                    group.name,
                    in_words(rules)
                ))
            };
            let (at, _, standing) = placement(self.tree, path).ok_or_else(|| key_error(path))?;
            let transform = standing.ok_or_else(|| unmeasured("its place passes 64 bits"))?;
            if self.bounds.is_none() {
                let bounds = Bounds::of(self.tree)
                    .map_err(|_| unmeasured("a shape of the cell passes 64 bits"))?;
                self.bounds = Some(bounds);
            }
            let bbox = (self.bounds.as_ref()).and_then(|bounds| bounds.cell(at).bbox);
            let framed = frame::framed(measured, &Frame::of(transform), path, bbox)
                .map_err(|_| unmeasured("a shape that it reads passes 64 bits there"))?;
            #[cfg(test)]
            counted(|stats| stats.frames += 1);
            self.read.insert(path.to_string(), framed);
        }
        Ok(&self.read[path])
    }
}

fn measured(
    tree: &Tree,
    given: &Given<'_>,
    prints: Option<Vec<String>>,
    poly: &mut Poly<'_>,
    made: &mut Made,
    evaluation: Evaluation,
) -> Result<Measurement, Fault> {
    let package = given.package;
    let mut out = Measurement {
        cell: tree.name(0).to_string(),
        pdk: given.pdk.name.clone(),
        groups: Vec::new(),
        error: String::new(),
        untested: Vec::new(),
        estimated: Vec::new(),
    };
    // The direct children's evidence as given, each checked by itself and
    // bound to its target, before anything is read of the cells.
    let imported: HashMap<String, Rc<Imported>> = match &given.coverage {
        Coverage::Scoped(scoped) if !scoped.evidence.is_empty() => baselines::bound(
            &given.pdk.name,
            scoped.scope,
            &scoped.target,
            &scoped.evidence,
        )
        .map_err(|words| raised("ValueError", &words))?,
        Coverage::Scoped(_) | Coverage::Flat => HashMap::new(),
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
    // Whether a direct placement can be a verified child's.
    let verifying = match &given.coverage {
        Coverage::Flat => !given.tested.is_empty(),
        Coverage::Scoped(scoped) => (scoped.scope.target(&scoped.target))
            .is_some_and(|own| scoped.scope.children(own).any(|c| c.cell.is_some())),
    };
    let prints = if let Some(prints) = prints {
        prints
    } else if foreign.is_some() || (verifying && (!heads.is_empty() || !imported.is_empty())) {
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
    let verified = if verifying && !prints.is_empty() {
        verified(tree, given, &prints)?
    } else {
        Vec::new()
    };
    // The verified instances that hold checked groups, in the order of
    // their names.
    let own: BTreeSet<&str> = (verified.iter())
        .map(|v| v.head)
        .filter(|head| heads.contains(head))
        .collect();
    // What each given evidence whose target's cell is placed here was
    // measured of, against what this report derives of its own inputs for
    // that cell, before its outcome is read: stale evidence is refused even
    // where it failed. Evidence of a child whose cell isn't placed here is
    // left alone.
    if let Coverage::Scoped(scoped) = &given.coverage
        && !imported.is_empty()
    {
        let inputs = scoped.inputs.as_ref().ok_or_else(|| {
            raised(
                "ValueError",
                "child evidence is given without the descriptor and configuration that it is \
                 to have been measured of",
            )
        })?;
        let scope = scoped.scope;
        let own_target = scope.target(&scoped.target).expect("the bound target");
        let mut instances: Vec<(&str, usize)> = (tree.cells()[0].instances.iter())
            .map(|i| (i.name.as_str(), i.cell))
            .collect();
        instances.sort();
        let mut fresh: HashSet<&str> = HashSet::new();
        for (_, at) in instances {
            for child in scope.children(own_target) {
                let placed = child.cell.as_ref().is_some_and(|cell| {
                    cell.name == tree.name(at) && cell.fingerprint == prints[at]
                });
                let Some(found) = imported.get(&child.label) else {
                    continue;
                };
                if !placed || !fresh.insert(child.label.as_str()) {
                    continue;
                }
                let expected = Provenance {
                    circuit: evidence::circuit(package, tree.name(at))
                        .map_err(|words| raised("ValueError", &words))?,
                    descriptor: inputs.descriptor.clone(),
                    configuration: inputs.configuration.clone(),
                    coverage: scope.coverage(&child.label).unwrap_or_default().to_string(),
                };
                baselines::fresh(found, &expected).map_err(|words| raised("ValueError", &words))?;
            }
        }
    }
    // The passives' units are recognised where a group is checked and the
    // circuit has passives.
    let recognised = (!checked.is_empty() && passives(package)).then_some(layout);
    let head_of = |group: &Group<'_>| -> (String, String) {
        match group.path.split_once('/') {
            Some((head, rest)) => (head.to_string(), rest.to_string()),
            None => (group.path.clone(), String::new()),
        }
    };
    let kinds: Vec<String> = every.iter().map(kind_of).collect();
    // What the report makes of a group's rule (reuse.rs): None of a group
    // that it measures in full where it is, the cell's own or one below a
    // placement whose cell no block's own test checks.
    let verified_group = |k: usize| -> bool {
        let group = &every[k];
        !group.path.is_empty() && own.contains(head_of(group).0.as_str())
    };
    let reuse_of = |k: usize, rule: &str| -> Option<Reuse> {
        verified_group(k).then(|| reuse::of_rule(rule, measured_devices(&kinds[k])))
    };
    // Whether a group's rule is one that the parent can't change of its
    // verified instance's cell, its measurement by itself as it stands.
    let inherits = |k: usize, rule: &str| reuse_of(k, rule) == Some(Reuse::Inherited);
    // The cell's nets' wiring is read where a group asks for the same
    // wiring that it doesn't inherit, poly's figure with it: a group of the
    // cell's own module or of a cell that no block's own test checks.
    let wiring = checked
        .iter()
        .any(|&k| every[k].rules.contains(&SAME_WIRING) && !inherits(k, SAME_WIRING));
    let poly_ohms = if wiring { poly.get()? } else { None };
    let wired = wiring.then_some(given.pdk);
    // The cuts to the sources' and drains' diffusion, whose places the same
    // contact positions compares.
    let contacts: Vec<String> = (layout.cuts.iter())
        .filter(|c| c.below.iter().any(|b| b == DIFFUSION))
        .map(|c| c.name.clone())
        .collect();
    if !checked.is_empty() {
        sources(tree)?;
    }
    // The measurement by itself of each verified instance's cell, the
    // first instance of each cell by name first: its evidence where given,
    // else, where it holds a checked group, made again. Where one stopped,
    // so does this report, with its error, before anything is measured
    // here: a broken child never passes in its parent.
    let mut first_of: Vec<&Verified<'_>> = Vec::new();
    {
        let mut seen: HashSet<usize> = HashSet::new();
        for child in &verified {
            if seen.insert(child.at) {
                first_of.push(child);
            }
        }
    }
    let own_cells: HashSet<usize> = (verified.iter())
        .filter(|v| own.contains(v.head))
        .map(|v| v.at)
        .collect();
    let mut alone_of: HashMap<usize, Rc<Imported>> = HashMap::new();
    for child in &first_of {
        let given_evidence = (child.target.as_ref()).and_then(|label| imported.get(label));
        let found = match given_evidence {
            Some(found) => found.clone(),
            None if own_cells.contains(&child.at) => {
                reconstructed(tree, child, given, &prints, poly, made, evaluation)?
            }
            None => continue,
        };
        if let Some(error) = baselines::failed(&found.evidence) {
            out.error = format!(
                "{} ({}), whose cell its block's own test checks, can't be measured by itself: \
                 {error}",
                child.head,
                tree.name(child.at)
            );
            return Ok(out);
        }
        alone_of.insert(child.at, found);
    }
    // The groups below each instance, all of them, in their order, and
    // each group's place among them, by which it is found in its cell's
    // measurement by itself.
    let mut below_head: HashMap<String, Vec<usize>> = HashMap::new();
    let mut place: Vec<usize> = vec![0; every.len()];
    for (k, group) in every.iter().enumerate() {
        if group.path.is_empty() {
            continue;
        }
        let list = below_head.entry(head_of(group).0).or_default();
        place[k] = list.len();
        list.push(k);
    }
    // Each measurement by itself holds the groups found below its cell's
    // first instance, as they are found: else it is refused.
    let unmeasured_size = given.sizes.is_none();
    let estimate = sizes_estimate(&given.estimated);
    let mut compared: HashMap<usize, Vec<baselines::Group>> = HashMap::new();
    // Of a scope, the frame that each child's measurement gives a checked
    // group, derived of the child's own target, never taken from its
    // evidence: "" of an unchecked group, which isn't measured.
    let mut frames = match &given.coverage {
        Coverage::Scoped(scoped) => Some(Frames::new(scoped.scope, tree, &prints)),
        Coverage::Flat => None,
    };
    for child in &first_of {
        let Some(found) = alone_of.get(&child.at) else {
            continue;
        };
        let held = below_head
            .get(child.head)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut expected: Vec<baselines::Expected<'_>> = Vec::with_capacity(held.len());
        for &k in held {
            let group = &every[k];
            let path = head_of(group).1;
            let frame = match (&mut frames, &child.target) {
                (Some(_), _) if !why[k].is_empty() => Some(String::new()),
                (Some(frames), Some(label)) => Some(frames.of(label, child.at, &path)?),
                (Some(_), None) | (None, _) => None,
            };
            expected.push(baselines::Expected {
                path,
                module: &group.module.name,
                level: &group.level,
                members: &group.members,
                unchecked: &why[k],
                rules: (group.rules.iter().copied())
                    .filter(|&r| r != NON_MINIMUM || !unmeasured_size)
                    .collect(),
                inapplicable: inapplicable_of(&kind_of(group)),
                size_limit: given.sizes.as_ref().map(|s| s.multiple),
                estimate,
                frame,
            });
        }
        let groups = baselines::baseline(&found.source, &found.evidence, &expected)
            .map_err(|words| raised("ValueError", &words))?;
        compared.insert(child.at, groups);
    }
    let sizes = given.sizes.as_ref();
    // The rules of each verified placement's groups that its surroundings
    // reach, measured again, and the cells read by themselves that they are
    // measured on (scoped.rs); where a cell can't be read by itself, the
    // cell is read whole, as the reference reads it, and every such rule
    // measured again.
    let mut plan: Option<scoped::Plan<'_>> = None;
    if evaluation == Evaluation::Scoped && !own.is_empty() {
        let mut instance_of: HashMap<&str, usize> = HashMap::new();
        for (at, instance) in tree.cells()[0].instances.iter().enumerate() {
            instance_of.entry(instance.name.as_str()).or_insert(at);
        }
        let placed: Vec<scoped::Placed<'_>> = (checked.iter())
            .filter_map(|&k| {
                let group = &every[k];
                let head = head_of(group).0;
                if group.path.is_empty() || !own.contains(head.as_str()) {
                    return None;
                }
                let alone = &compared.get(&children[head.as_str()])?[place[k]];
                Some(scoped::Placed {
                    index: k,
                    instance: *instance_of.get(head.as_str())?,
                    path: &group.path,
                    frame: drawing(&head, &alone.frame),
                    members: &group.members,
                    devices: measured_devices(&kinds[k]),
                    rules: (group.rules.iter().copied())
                        .filter(|&r| r != NON_MINIMUM || sizes.is_some())
                        .collect(),
                    alone,
                })
            })
            .collect();
        plan = scoped::plan(tree, &modules, layout, recognised, &placed);
        #[cfg(test)]
        if plan.is_none() {
            counted(|stats| stats.wholes += 1);
        }
    }
    let (reopened, mut readings) = match plan {
        Some(plan) => (Some(plan.reopened), Some(plan.readings)),
        None => (None, None),
    };
    let scoped = reopened.is_some();
    // Whether a group's rule is its verified block's own measurement as it
    // stands: one that the parent can't change, or, scoped, one that
    // nothing around the placement reaches.
    let inherited_here = |k: usize, rule: &str| -> bool {
        match (reuse_of(k, rule), reopened.as_ref().and_then(|r| r.get(&k))) {
            (None, _) => false,
            (Some(_), Some(again)) => !again.contains(&rule),
            (Some(reuse), None) => reuse == Reuse::Inherited,
        }
    };
    // Whether a group's rule is measured on the cell read whole: every rule
    // measured here of a group measured in full, and of a verified
    // placement's group, those not measured along its frame, unless the
    // report reads whole.
    let on_whole = |k: usize, rule: &str| -> bool {
        !inherited_here(k, rule) && !(scoped && reuse_of(k, rule) == Some(Reuse::Framed))
    };
    // The groups that the cell is read whole for: every checked group,
    // where the report reads whole; scoped, those that it measures in
    // full, and a verified placement's group of which a rule is measured
    // where the cell places it.
    let measured_whole = |k: usize| -> bool {
        !scoped || !verified_group(k) || every[k].rules.iter().any(|rule| on_whole(k, rule))
    };
    let whole: Vec<usize> = (checked.iter().copied())
        .filter(|&k| measured_whole(k))
        .collect();
    let asked: Vec<Asked> = (whole.iter())
        .map(|&k| {
            let g = &every[k];
            Asked {
                path: g.path.clone(),
                kind: kinds[k].clone(),
                members: g.members.clone(),
                rules: (g.rules.iter())
                    .filter(|rule| on_whole(k, rule))
                    .map(|r| r.to_string())
                    .collect(),
            }
        })
        .collect();
    // The passives' units are recognised in the cell read whole where it
    // is read for a group measured in full or of passives; read for
    // transistors' runs and contacts alone, none are.
    let whole_recognised =
        if !scoped || (whole.iter()).any(|&k| !verified_group(k) || kinds[k] != "mosfet") {
            recognised
        } else {
            None
        };
    let mut cells = Cells {
        pdk: &given.pdk.name,
        poly: poly_ohms,
        read: None,
    };
    if !whole.is_empty() {
        #[cfg(test)]
        counted(|stats| {
            stats.reads += 1;
            stats.networks += usize::from(wired.is_some());
        });
        let found = matching_cell::read_with_modules(
            tree,
            package,
            &modules,
            whole_recognised,
            wired,
            &contacts,
            Some(&asked),
        )
        .map_err(read_fault);
        match found {
            Err(Fault::Reported(words)) => {
                out.error = words;
                return Ok(out);
            }
            Err(raised) => return Err(raised),
            Ok(found) => cells.read = Some(found),
        }
    }
    let holders: HashMap<String, usize> = (placed(tree, &modules).into_iter())
        .map(|(path, at, _)| (path, at))
        .collect();
    // Each cell's groups, by path, among which a group's related ones are.
    let mut by_path: HashMap<&str, Vec<&Group<'_>>> = HashMap::new();
    for group in &every {
        by_path.entry(group.path.as_str()).or_default().push(group);
    }
    // The cell read along each frame's axes, by the frame's path, made the
    // first time that a group measured along them asks; and the bounds of
    // the cells' shapes, which give each frame's box, made with the first.
    let mut framings = Framings {
        tree,
        bounds: None,
        read: HashMap::new(),
        orientations: HashMap::new(),
    };
    for (k, group) in every.iter().enumerate() {
        let mut entry = GroupResult {
            path: group.path.clone(),
            module: group.module.name.clone(),
            level: group.level.clone(),
            members: group.members.clone(),
            unchecked: why[k].clone(),
            frame: String::new(),
            rules: Vec::new(),
            waivers: waivers(tree, &holders, group),
            meets: String::new(),
        };
        if !entry.unchecked.is_empty() {
            out.groups.push(entry);
            continue;
        }
        let near = related(group, &by_path[group.path.as_str()]);
        let rules: Vec<&'static str> = (group.rules.iter().copied())
            .filter(|&r| r != NON_MINIMUM || sizes.is_some())
            .collect();
        let head = head_of(group).0;
        let kind = &kinds[k];
        let devices = measured_devices(kind);
        // The group as its block measured its cell by itself, where the
        // instance that holds it is verified.
        let alone: Option<&baselines::Group> = if own.contains(head.as_str()) {
            (compared.get(&children[head.as_str()])).map(|groups| &groups[place[k]])
        } else {
            None
        };
        // The cell whose axes the block measured the group along, by its
        // path here: the instance's path before the block's own.
        if let Some(alone) = alone {
            entry.frame = drawing(&head, &alone.frame);
        }
        // Each rule that the group has of that measurement as it stands;
        // the rest are measured here, those that its surroundings change
        // along its frame's axes, the rest where the cell places it.
        let inherited = |rule: &str| -> Option<&MeasuredRule> {
            (alone.filter(|_| inherited_here(k, rule))).and_then(|alone| alone.rules.get(rule))
        };
        let measuring: Vec<&'static str> = (rules.iter().copied())
            .filter(|&rule| inherited(rule).is_none())
            .collect();
        let along_frame = |rule: &str| alone.is_some() && reuse_of(k, rule) == Some(Reuse::Framed);
        let (framed_rules, flat_rules): (Vec<&'static str>, Vec<&'static str>) =
            measuring.iter().partition(|&&rule| along_frame(rule));
        // Scoped, a verified placement's group none of whose rules is
        // measured where the cell places it may have no cell read whole.
        let mut found = if flat_rules.is_empty() && cells.read.is_none() {
            Ok(Measures::new())
        } else {
            measure(
                &mut cells,
                None,
                None,
                &group.path,
                group,
                kind,
                &flat_rules,
                &near,
                sizes,
            )
        };
        if let Ok(results) = &mut found
            && !framed_rules.is_empty()
        {
            let along = match readings.as_mut() {
                Some(readings) => readings
                    .reading(&entry.frame, group, &framed_rules)
                    .and_then(|(nets, framed)| {
                        measure(
                            &mut cells,
                            Some(framed),
                            Some(nets),
                            &group.path,
                            group,
                            kind,
                            &framed_rules,
                            &near,
                            sizes,
                        )
                    }),
                None => framings
                    .read(&entry.frame, cells.read.as_ref(), group, &framed_rules)
                    .and_then(|framed| {
                        measure(
                            &mut cells,
                            Some(framed),
                            None,
                            &group.path,
                            group,
                            kind,
                            &framed_rules,
                            &near,
                            sizes,
                        )
                    }),
            };
            match along {
                Ok(more) => results.extend(more),
                Err(fault) => found = Err(fault),
            }
        }
        let results = match found {
            Err(Fault::Reported(words)) => {
                // A net's network that the same wiring can't build, or a
                // frame whose shapes pass 64 bits.
                out.groups.push(entry);
                out.error = words;
                return Ok(out);
            }
            Err(raised) => return Err(raised),
            Ok(found) => found,
        };
        // How the frame's axes stand against the cell's, which labels a
        // detail whose words depend on them.
        let orientation = if entry.frame.is_empty() {
            reuse::Orientation::Aligned
        } else {
            framings.orientation(&entry.frame)
        };
        let members = entry.members.len();
        let axes = |found: &MeasuredRule| -> String {
            let along = reuse_of(k, &found.rule) != Some(Reuse::Flat);
            let frame_orientation = if along {
                orientation
            } else {
                reuse::Orientation::Aligned
            };
            reuse::axes_of(found, devices, members, &entry.frame, frame_orientation)
        };
        // Whose each shortfall is: the placed block's where its cell falls
        // as far short by itself.
        let inner = |rule: &str| -> bool {
            let here = &results[rule];
            !here.passed
                && (alone.and_then(|group| group.rules.get(rule)))
                    .is_some_and(|alone| !alone.passed && !adds(&here.parts, &alone.parts))
        };
        // An inherited rule's shortfall is the placed block's, which its
        // own test reports.
        entry.rules = (rules.iter())
            .map(|&rule| match inherited(rule) {
                Some(found) => {
                    let measured = found.placed(&head);
                    RuleResult {
                        axes: axes(&measured),
                        inner: !found.passed,
                        measured,
                    }
                }
                None => RuleResult {
                    axes: axes(&results[rule]),
                    measured: results[rule].clone(),
                    inner: inner(rule),
                },
            })
            .collect();
        let passed: Vec<(&str, bool)> = {
            let mut found: Vec<(&str, bool)> = Vec::new();
            for r in &entry.rules {
                let r = &r.measured;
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
        // The cell's reading is dropped after its last group, its crate's
        // copy, its nets and its wiring with it, as the Python dropped its
        // `Measured`.
        if checked.last() == Some(&k) {
            cells.read = None;
        }
    }
    let held = (out.groups.iter())
        .filter(|g| g.rules.iter().any(|r| r.measured.rule == NON_MINIMUM))
        .count() as i32;
    for fill in &given.estimated {
        let mut words = fill.clone();
        words.held = held;
        if fill.field == "sizes" {
            for group in &mut out.groups {
                for rule in &mut group.rules {
                    if rule.measured.rule == NON_MINIMUM {
                        rule.measured.estimate = words.estimate.clone();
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
