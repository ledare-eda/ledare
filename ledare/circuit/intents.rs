//! What validation reads of a module's intents: circuit/intents.py's
//! `classified_nets`, `carrying`, `complements` and `ratio`, and whether a
//! number names one of `GEOMETRY`'s or `ELECTRICAL`'s properties, whose
//! display names the Rust doesn't need.
//!
//! What the layout and sign-off read of intents.py (`speed_critical`,
//! `resistance_critical`, `enclosed_as_matched`, `forward_biased`,
//! `aging_critical`, `matched_members`, `asking`), its presets,
//! `geometric_grade` and the properties' display names stay Python's
//! alone.

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::{
    Device, DummySwitch, Intent, Module, intent,
    match_group::{Electrical, Geometry},
    module, port,
};

use crate::devices::{self, Kind};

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

/// The intents of `module`'s netlist, or none where its body is another,
/// as Python reads `module.netlist` of one, its default.
fn intents(module: &Module) -> &[Intent] {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => &netlist.intents,
        Some(module::Body::ExternalSpice(_)) | None => &[],
    }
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

#[cfg(test)]
#[path = "intents_tests.rs"]
mod tests;
