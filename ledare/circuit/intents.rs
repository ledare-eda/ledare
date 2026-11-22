//! What validation reads of a module's intents: circuit/intents.py's
//! `classified_nets`, `carrying`, `complements` and `ratio`, and whether a
//! number names one of `GEOMETRY`'s or `ELECTRICAL`'s properties, whose
//! display names the Rust doesn't need; and what the rows' placement reads
//! of them, which its request's derivation calls (rows/inputs.rs):
//! `matched_members`, `resistance_critical` and `enclosed_as_matched`,
//! which sign-off reads in Python too, held alike by the circuit's parity
//! test, and `asking`, which no Python reads, held by this crate's tests.
//!
//! What the layout and sign-off read of intents.py besides
//! (`speed_critical`, `forward_biased`, `aging_critical`), its presets,
//! `geometric_grade` and the properties' display names stay Python's
//! alone.

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::{
    Device, DummySwitch, Module, Package, intent,
    match_group::{Electrical, Geometry},
    port,
};

use crate::devices::{self, Kind};
use crate::modules::{Modules, instances, intents, netlist};

/// `GEOMETRY`'s properties, in its order.
const GEOMETRY: [Geometry; 18] = [
    Geometry::UNIT_DEVICES,
    Geometry::GATE_DIRECTION,
    Geometry::PROXIMITY,
    Geometry::CURRENT_DIRECTION,
    Geometry::INTERDIGITATION,
    Geometry::END_DUMMIES,
    Geometry::EQUAL_DIFFUSION_LENGTHS,
    Geometry::EQUAL_METAL_COVERAGE,
    Geometry::COMMON_CENTROID,
    Geometry::EQUAL_SECOND_MOMENTS,
    Geometry::COMPACT_PLACEMENT,
    Geometry::EQUAL_WELL_EDGES,
    Geometry::NO_UNRELATED_CONDUCTORS,
    Geometry::NO_MIM_ABOVE,
    Geometry::NON_MINIMUM_SIZE,
    Geometry::SAME_WELL,
    Geometry::EQUAL_WIRING,
    Geometry::SAME_CONTACT_POSITIONS,
];

/// `ELECTRICAL`'s properties, in its order.
const ELECTRICAL: [Electrical; 2] = [
    Electrical::WIRING_DROP_MATCH,
    Electrical::EQUAL_COUPLING_PER_UNIT,
];

/// Whether `property` names one of `GEOMETRY`'s properties, a matched
/// group's geometric intents, as `property in GEOMETRY` reads it: not
/// `GEOMETRY_UNSPECIFIED`, nor a number that the enum doesn't name.
pub fn is_geometry(property: i32) -> bool {
    GEOMETRY.iter().any(|known| *known as i32 == property)
}

/// Whether `property` names one of `ELECTRICAL`'s properties, a matched
/// group's electrical intents, as `property in ELECTRICAL` reads it.
pub fn is_electrical(property: i32) -> bool {
    ELECTRICAL.iter().any(|known| *known as i32 == property)
}

/// A classification of a module's nets that `classified_nets` reads, its
/// `kind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Classification {
    /// `"sensitive"`: the nets stated `Sensitive`, and the bias ports.
    Sensitive,
    /// `"aggressor"`: the nets stated `Aggressor`, and the clock ports.
    Aggressor,
}

/// The nets of `module` of `classification`: those that its intents state
/// so, and the ports whose role implies it by default, a bias port's
/// sensitive and a clock port's an aggressor, which the circuit doesn't
/// hold, so that existing modules keep their identities.
pub fn classified_nets(module: &Module, classification: Classification) -> BTreeSet<&str> {
    let role = match classification {
        Classification::Sensitive => port::Role::BIAS,
        Classification::Aggressor => port::Role::CLOCK,
    };
    let stated = intents(module)
        .iter()
        .filter_map(|intent| match (&intent.kind, classification) {
            (Some(intent::Kind::Sensitive(value)), Classification::Sensitive) => {
                Some(value.net.as_str())
            }
            (Some(intent::Kind::Aggressor(value)), Classification::Aggressor) => {
                Some(value.net.as_str())
            }
            _ => None,
        });
    let ports = module
        .ports
        .iter()
        .filter(|port| port.role == role)
        .map(|port| port.name.as_str());
    stated.chain(ports).collect()
}

/// Whether `device` carries a current of one of `nets` through its cuts: a
/// transistor with its source or drain on one, or a PDK resistor with one
/// of its ends; a transistor's gate carries none, and no other kind's cuts
/// are drawn as a matched device's.
pub fn carrying(device: &Device, nets: &[&str]) -> bool {
    let Some(kind) = devices::kind(device) else {
        return false;
    };
    match kind {
        Kind::Mosfet | Kind::PdkResistor => {}
        Kind::PdkCapacitor
        | Kind::PdkDiode
        | Kind::IdealResistor
        | Kind::IdealCapacitor
        | Kind::IdealInductor
        | Kind::VoltageSource
        | Kind::CurrentSource
        | Kind::Vcvs
        | Kind::Vccs => return false,
    }
    let Some((a, b)) = devices::facts(kind).ends else {
        return false;
    };
    // A device of a kind has its terminals.
    devices::terminals(device)
        .unwrap_or_default()
        .into_iter()
        .any(|(terminal, net)| (terminal == a || terminal == b) && nets.contains(&net))
}

/// The members of `module`'s matched groups, devices or instances, by
/// name: of every group, whatever its level or intents
/// (`matched_members`). The rows and the resistors draw the cuts of the
/// matched transistors and resistors among them, and the sign-off check
/// holds them, by the PDK's figure for a matched device's cuts
/// (`Pdk.signoff.matched_cuts` in ledare/pdk/pdk.proto).
pub fn matched_members(module: &Module) -> BTreeSet<&str> {
    intents(module)
        .iter()
        .filter_map(|intent| match &intent.kind {
            Some(intent::Kind::Match(group)) => Some(group.members.iter().map(String::as_str)),
            _ => None,
        })
        .flatten()
        .collect()
}

/// The nets that `module` states resistance-critical
/// (`ResistanceCritical` in ledare/schematic/intents.py;
/// `resistance_critical`).
pub fn resistance_critical(module: &Module) -> BTreeSet<&str> {
    intents(module)
        .iter()
        .filter_map(|intent| match &intent.kind {
            Some(intent::Kind::ResistanceCritical(value)) => Some(value.net.as_str()),
            _ => None,
        })
        .collect()
}

/// The devices of `module` whose cuts the rows and the resistors enclose,
/// and the sign-off check holds, by the PDK's figure for a matched
/// device's (`enclosed_as_matched`): the members of its matched groups
/// ([`matched_members`]), and every device that carries a current of a net
/// that it states resistance-critical ([`resistance_critical`],
/// [`carrying`]).
pub fn enclosed_as_matched(module: &Module) -> BTreeSet<&str> {
    let nets: Vec<&str> = resistance_critical(module).into_iter().collect();
    let mut found = matched_members(module);
    if !nets.is_empty() {
        let devices = netlist(module).map_or(&[][..], |netlist| &netlist.devices);
        found.extend(
            devices
                .iter()
                .filter(|device| carrying(device, &nets))
                .map(|device| device.name.as_str()),
        );
    }
    found
}

/// The members of each of `module`'s matched groups that ask for the
/// geometric property `geometry`, in the order of its intents (`asking`).
pub fn asking(module: &Module, geometry: Geometry) -> Vec<BTreeSet<&str>> {
    intents(module)
        .iter()
        .filter_map(|intent| match &intent.kind {
            Some(intent::Kind::Match(group))
                if group.geometry.iter().any(|g| g.to_i32() == geometry as i32) =>
            {
                Some(group.members.iter().map(String::as_str).collect())
            }
            _ => None,
        })
        .collect()
}

/// Each port of `module` that states its complement (`Port.complement`),
/// with that complement: of two ports of one name, the last's. Both ports
/// of a pair state it, each naming the other, which validation holds, so
/// that clk's is clkb and clkb's clk.
pub fn complements(module: &Module) -> BTreeMap<&str, &str> {
    module
        .ports
        .iter()
        .filter(|port| !port.complement.is_empty())
        .map(|port| (port.name.as_str(), port.complement.as_str()))
        .collect()
}

/// A dummy switch's ratio as text: "1/2", or "2" for a whole one.
pub fn ratio(value: &DummySwitch) -> String {
    if value.denominator == 1 {
        return value.numerator.to_string();
    }
    format!("{}/{}", value.numerator, value.denominator)
}

/// A matched group of a block that a module places, at any depth, named by
/// its members' paths from the module, as a parent's statements name it
/// (`same_metal(["XC/M1", "XC/M2"], ...)`, `allow_unrelated_conductors`;
/// [`placed_groups`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedGroup {
    /// As the matching test names it: its block's path, ":", and its
    /// members' names in the order of their letters and numbers, joined by
    /// "/" ("XC:M1/M2", "X1/X3:M3/M4").
    pub group: String,
    /// Every member by its path, MOSFET or not, in that order ("XC/M1").
    pub members: Vec<String>,
    /// Those of `members` that are MOSFETs of the block's module.
    pub mosfets: Vec<String>,
    /// Whether it asks for no unrelated conductors over its gates
    /// (`NO_UNRELATED_CONDUCTORS`).
    pub no_unrelated_conductors: bool,
    /// Whether it asks for the same metal over them
    /// (`EQUAL_METAL_COVERAGE`).
    pub equal_metal_coverage: bool,
}

/// The matched groups of the blocks that `module`, of `package`, places,
/// at any depth, that ask for no unrelated conductors or for the same
/// metal and have two MOSFET members or more, block by block in the order
/// of the instances, depth first, and in each block's order of its
/// intents: the groups that the rows of
/// cells record of the blocks that they place, as rows/matched.rs selects
/// them (placed.proto's `Rows.matched_groups`), which a parent's statement
/// names by its members' paths. A block whose module the package lacks, or
/// a cell drawn elsewhere, with no netlist, gives none; groups are
/// module-local, so none spans a block's boundary. A module placed inside
/// itself, which validation refuses, is read once on each path.
pub fn placed_groups(package: &Package, module: &Module) -> Vec<PlacedGroup> {
    let modules = Modules::of(package);
    let mut found = Vec::new();
    // Each block's path, its module and the modules of the blocks that
    // hold it, its own and the layout's among them.
    let mut pending: Vec<(String, &Module, Vec<&str>)> = instances(module)
        .iter()
        .rev()
        .filter_map(|i| {
            let placed = modules.get(&i.module)?;
            (placed.name != module.name)
                .then(|| (i.name.clone(), placed, vec![module.name.as_str()]))
        })
        .collect();
    while let Some((path, placed, mut within)) = pending.pop() {
        within.push(placed.name.as_str());
        let mosfets: BTreeSet<&str> = netlist(placed)
            .map_or(&[][..], |netlist| &netlist.devices)
            .iter()
            .filter(|d| devices::kind(d) == Some(Kind::Mosfet))
            .map(|d| d.name.as_str())
            .collect();
        for intent in intents(placed) {
            let Some(intent::Kind::Match(group)) = &intent.kind else {
                continue;
            };
            let asks = |what: Geometry| group.geometry.iter().any(|g| g.to_i32() == what as i32);
            let unrelated = asks(Geometry::NO_UNRELATED_CONDUCTORS);
            let equal = asks(Geometry::EQUAL_METAL_COVERAGE);
            let held: Vec<&String> = group
                .members
                .iter()
                .filter(|m| mosfets.contains(m.as_str()))
                .collect();
            if !(unrelated || equal) || held.len() < 2 {
                continue;
            }
            let mut members = group.members.clone();
            members.sort_by_cached_key(|m| natural(m));
            let at = |m: &String| format!("{path}/{m}");
            found.push(PlacedGroup {
                group: format!("{path}:{}", members.join("/")),
                mosfets: members
                    .iter()
                    .filter(|m| mosfets.contains(m.as_str()))
                    .map(at)
                    .collect(),
                members: members.iter().map(at).collect(),
                no_unrelated_conductors: unrelated,
                equal_metal_coverage: equal,
            });
        }
        pending.extend(instances(placed).iter().rev().filter_map(|i| {
            let inner = modules.get(&i.module)?;
            (!within.contains(&inner.name.as_str()))
                .then(|| (format!("{path}/{}", i.name), inner, within.clone()))
        }));
    }
    found
}

/// A part of a name as the matching test orders names (matching_rules.py's
/// `natural`): its letters before its numbers, its numbers by their value.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum NamePart {
    Text(String),
    // Its digits without their leading zeros, by their count first, so that
    // two numbers are in the order of their values.
    Number(usize, String),
}

/// `name`'s key in the matching test's order of names (`natural`): M9
/// before M10.
fn natural(name: &str) -> Vec<NamePart> {
    let mut parts = Vec::new();
    let mut run = String::new();
    let mut digits = false;
    for c in name.chars() {
        let digit = c.is_ascii_digit();
        if digit != digits && !run.is_empty() {
            let part = std::mem::take(&mut run);
            parts.push(if digits {
                let value = part.trim_start_matches('0').to_string();
                NamePart::Number(value.len(), value)
            } else {
                NamePart::Text(part)
            });
        }
        digits = digit;
        run.push(c);
    }
    if !run.is_empty() {
        parts.push(if digits {
            let value = run.trim_start_matches('0').to_string();
            NamePart::Number(value.len(), value)
        } else {
            NamePart::Text(run)
        });
    }
    parts
}

#[cfg(test)]
#[path = "intents_tests.rs"]
mod tests;
