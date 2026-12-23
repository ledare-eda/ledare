// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The kinds of device, the facts of each that the Rust reads, a device's
//! terminals and a device placed on its nets: devices.py's `Kind`, the
//! three of `KINDS`' facts that the Rust reads, `which`, `terminals`, and
//! what parts.py's `device(name, nets)` does.
//!
//! A site that does something for each kind matches [`device::Kind`] with
//! an arm for each variant and no `_`, so that the compiler names each
//! site that a new kind must reach (decisions/schematics.md, "Code that
//! branches on a device's kind matches every kind, ..."). `KINDS`' other
//! facts stay Python's alone, as no Rust reads them.

use std::collections::BTreeMap;

use circuit_rust_proto::ledare::{Device, Package, device, module};

use crate::{Missing, Unsupported};

/// A kind of device: a field of the `kind` oneof of circuit.proto's
/// `Device`, in the oneof's order, as devices.py's `Kind` names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// `mosfet`.
    Mosfet,
    /// `pdk_resistor`.
    PdkResistor,
    /// `pdk_capacitor`.
    PdkCapacitor,
    /// `pdk_diode`.
    PdkDiode,
    /// `ideal_resistor`.
    IdealResistor,
    /// `ideal_capacitor`.
    IdealCapacitor,
    /// `ideal_inductor`.
    IdealInductor,
    /// `voltage_source`.
    VoltageSource,
    /// `current_source`.
    CurrentSource,
    /// `vcvs`.
    Vcvs,
    /// `vccs`.
    Vccs,
    /// `switch`.
    Switch,
}

impl Kind {
    /// Every kind, in the oneof's order.
    pub const ALL: [Kind; 12] = [
        Kind::Mosfet,
        Kind::PdkResistor,
        Kind::PdkCapacitor,
        Kind::PdkDiode,
        Kind::IdealResistor,
        Kind::IdealCapacitor,
        Kind::IdealInductor,
        Kind::VoltageSource,
        Kind::CurrentSource,
        Kind::Vcvs,
        Kind::Vccs,
        Kind::Switch,
    ];

    /// The kind's name, its field's in the oneof: "mosfet".
    pub fn name(self) -> &'static str {
        match self {
            Kind::Mosfet => "mosfet",
            Kind::PdkResistor => "pdk_resistor",
            Kind::PdkCapacitor => "pdk_capacitor",
            Kind::PdkDiode => "pdk_diode",
            Kind::IdealResistor => "ideal_resistor",
            Kind::IdealCapacitor => "ideal_capacitor",
            Kind::IdealInductor => "ideal_inductor",
            Kind::VoltageSource => "voltage_source",
            Kind::CurrentSource => "current_source",
            Kind::Vcvs => "vcvs",
            Kind::Vccs => "vccs",
            Kind::Switch => "switch",
        }
    }

    /// The kind of the oneof's value.
    pub fn of(kind: &device::Kind) -> Kind {
        match kind {
            device::Kind::Mosfet(_) => Kind::Mosfet,
            device::Kind::PdkResistor(_) => Kind::PdkResistor,
            device::Kind::PdkCapacitor(_) => Kind::PdkCapacitor,
            device::Kind::PdkDiode(_) => Kind::PdkDiode,
            device::Kind::IdealResistor(_) => Kind::IdealResistor,
            device::Kind::IdealCapacitor(_) => Kind::IdealCapacitor,
            device::Kind::IdealInductor(_) => Kind::IdealInductor,
            device::Kind::VoltageSource(_) => Kind::VoltageSource,
            device::Kind::CurrentSource(_) => Kind::CurrentSource,
            device::Kind::Vcvs(_) => Kind::Vcvs,
            device::Kind::Vccs(_) => Kind::Vccs,
            device::Kind::Switch(_) => Kind::Switch,
        }
    }
}

/// What a kind of device is, of devices.py's `Facts`, the facts that the
/// Rust reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    /// Its terminals' field names, in the order of its SPICE card.
    pub terminals: &'static [&'static str],
    /// The terminals that are the same either way round, or `None`.
    pub ends: Option<(&'static str, &'static str)>,
    /// Whether it is an ideal element, allowed only in testbenches.
    pub ideal: bool,
    /// The letters that its cards' names begin with in an extracted
    /// netlist, a subcircuit's "X", a MOSFET's "M" and a diode's "D"; none of
    /// an ideal element's.
    pub extracted_prefixes: &'static str,
}

/// What `kind` is, as `KINDS` says.
pub fn facts(kind: Kind) -> Facts {
    match kind {
        Kind::Mosfet => Facts {
            terminals: &["d", "g", "s", "b"],
            ends: Some(("d", "s")),
            ideal: false,
            extracted_prefixes: "XM",
        },
        Kind::PdkResistor => Facts {
            terminals: &["a", "b", "body"],
            ends: Some(("a", "b")),
            ideal: false,
            extracted_prefixes: "X",
        },
        Kind::PdkCapacitor => Facts {
            terminals: &["a", "b"],
            ends: Some(("a", "b")),
            ideal: false,
            extracted_prefixes: "X",
        },
        Kind::PdkDiode => Facts {
            terminals: &["a", "c"],
            ends: None,
            ideal: false,
            extracted_prefixes: "XD",
        },
        Kind::IdealResistor | Kind::IdealCapacitor | Kind::IdealInductor => Facts {
            terminals: &["a", "b"],
            ends: Some(("a", "b")),
            ideal: true,
            extracted_prefixes: "",
        },
        Kind::VoltageSource | Kind::CurrentSource => Facts {
            terminals: &["p", "n"],
            ends: None,
            ideal: true,
            extracted_prefixes: "",
        },
        Kind::Vcvs | Kind::Vccs => Facts {
            terminals: &["p", "n", "cp", "cn"],
            ends: None,
            ideal: true,
            extracted_prefixes: "",
        },
        Kind::Switch => Facts {
            terminals: &["a", "b", "cp", "cn"],
            ends: Some(("a", "b")),
            ideal: true,
            extracted_prefixes: "",
        },
    }
}

/// The device's kind, or `None` where it has none, as a circuit that isn't
/// valid may: Python's `which`.
pub fn kind(device: &Device) -> Option<Kind> {
    device.kind.as_ref().map(Kind::of)
}

/// The nets of the oneof's value's terminals, in its facts' order.
fn nets(kind: &device::Kind) -> Vec<&String> {
    match kind {
        device::Kind::Mosfet(m) => vec![&m.d, &m.g, &m.s, &m.b],
        device::Kind::PdkResistor(r) => vec![&r.a, &r.b, &r.body],
        device::Kind::PdkCapacitor(c) => vec![&c.a, &c.b],
        device::Kind::PdkDiode(d) => vec![&d.a, &d.c],
        device::Kind::IdealResistor(r) => vec![&r.a, &r.b],
        device::Kind::IdealCapacitor(c) => vec![&c.a, &c.b],
        device::Kind::IdealInductor(l) => vec![&l.a, &l.b],
        device::Kind::VoltageSource(v) => vec![&v.p, &v.n],
        device::Kind::CurrentSource(i) => vec![&i.p, &i.n],
        device::Kind::Vcvs(e) => vec![&e.p, &e.n, &e.cp, &e.cn],
        device::Kind::Vccs(g) => vec![&g.p, &g.n, &g.cp, &g.cn],
        device::Kind::Switch(s) => vec![&s.a, &s.b, &s.cp, &s.cn],
    }
}

/// The oneof's value's terminals' nets, to set, in its facts' order.
pub(crate) fn nets_mut(kind: &mut device::Kind) -> Vec<&mut String> {
    match kind {
        device::Kind::Mosfet(m) => vec![&mut m.d, &mut m.g, &mut m.s, &mut m.b],
        device::Kind::PdkResistor(r) => vec![&mut r.a, &mut r.b, &mut r.body],
        device::Kind::PdkCapacitor(c) => vec![&mut c.a, &mut c.b],
        device::Kind::PdkDiode(d) => vec![&mut d.a, &mut d.c],
        device::Kind::IdealResistor(r) => vec![&mut r.a, &mut r.b],
        device::Kind::IdealCapacitor(c) => vec![&mut c.a, &mut c.b],
        device::Kind::IdealInductor(l) => vec![&mut l.a, &mut l.b],
        device::Kind::VoltageSource(v) => vec![&mut v.p, &mut v.n],
        device::Kind::CurrentSource(i) => vec![&mut i.p, &mut i.n],
        device::Kind::Vcvs(e) => vec![&mut e.p, &mut e.n, &mut e.cp, &mut e.cn],
        device::Kind::Vccs(g) => vec![&mut g.p, &mut g.n, &mut g.cp, &mut g.cn],
        device::Kind::Switch(s) => vec![&mut s.a, &mut s.b, &mut s.cp, &mut s.cn],
    }
}

/// The device's (terminal, net) pairs, in the order of its SPICE card. Fails with
/// [`Unsupported`] for a device of no kind, as Python's `kind` raises.
pub fn terminals(device: &Device) -> Result<Vec<(&'static str, &str)>, Unsupported> {
    let Some(value) = &device.kind else {
        return Err(Unsupported(format!(
            "device {} has no kind",
            ledare_literals::quoted(&device.name)
        )));
    };
    let names = facts(Kind::of(value)).terminals;
    Ok(names
        .iter()
        .copied()
        .zip(nets(value).into_iter().map(String::as_str))
        .collect())
}

/// The device `name` of `kind`, each of its terminals on its net of `nets`,
/// by the terminal's name, as parts.py's `device(name, nets)` makes it; a
/// net that `kind` holds already is replaced. Fails with [`Missing`] for a
/// terminal that `nets` lacks, the first in the order of its SPICE card, as the Python
/// raises a `KeyError`.
pub fn placed(
    name: &str,
    mut kind: device::Kind,
    nets: &BTreeMap<String, String>,
) -> Result<Device, Missing> {
    let names = facts(Kind::of(&kind)).terminals;
    for (terminal, net) in names.iter().zip(nets_mut(&mut kind)) {
        let Some(given) = nets.get(*terminal) else {
            return Err(Missing(format!("{name}'s terminal {terminal}")));
        };
        net.clone_from(given);
    }
    Ok(Device {
        name: name.to_string(),
        kind: Some(kind),
        ..Default::default()
    })
}

#[cfg(test)]
#[path = "devices_tests.rs"]
mod tests;

/// Which PDK passive device kinds a circuit package may place.
///
/// A module of SPICE cards (such as an extracted netlist) is conservatively
/// treated as placing both resistors and capacitors (`PassiveKinds::ALL`),
/// since its text is not parsed here for passive devices.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PassiveKinds {
    /// Whether the circuit may place a PDK resistor.
    pub resistors: bool,
    /// Whether the circuit may place a PDK capacitor.
    pub capacitors: bool,
}

impl PassiveKinds {
    /// Neither PDK resistors nor PDK capacitors.
    pub const NONE: PassiveKinds = PassiveKinds {
        resistors: false,
        capacitors: false,
    };

    /// Both PDK resistors and PDK capacitors (including SPICE card modules).
    pub const ALL: PassiveKinds = PassiveKinds {
        resistors: true,
        capacitors: true,
    };

    /// Whether the circuit may place any PDK resistor or capacitor.
    pub const fn any(self) -> bool {
        self.resistors || self.capacitors
    }

    /// The union of passive kinds across two circuits or simulations.
    pub const fn union(self, other: PassiveKinds) -> PassiveKinds {
        PassiveKinds {
            resistors: self.resistors || other.resistors,
            capacitors: self.capacitors || other.capacitors,
        }
    }

    /// Whether every passive kind in `self` is also allowed by `other`.
    pub const fn subset_of(self, other: PassiveKinds) -> bool {
        (!self.resistors || other.resistors) && (!self.capacitors || other.capacitors)
    }
}

/// Which PDK passive device kinds `package` may hold across `package.modules`:
/// `resistors` for any `pdk_resistor`, `capacitors` for any `pdk_capacitor`,
/// and both (`PassiveKinds::ALL`) for any module of SPICE cards, which an
/// extracted block's are. A fact of the circuit, which the ngspice
/// simulator's deck compiler reads to choose passive corner library sections
/// and the layout pools' grouping reads to find conditions whose passive
/// corner changes nothing.
pub fn pdk_passive_kinds(package: &Package) -> PassiveKinds {
    let mut found = PassiveKinds::NONE;
    for module in &package.modules {
        match &module.body {
            Some(module::Body::Cards(_)) => return PassiveKinds::ALL,
            Some(module::Body::Netlist(netlist)) => {
                for device in &netlist.devices {
                    match &device.kind {
                        Some(device::Kind::PdkResistor(_)) => found.resistors = true,
                        Some(device::Kind::PdkCapacitor(_)) => found.capacitors = true,
                        Some(
                            device::Kind::Mosfet(_)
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
                        | None => {}
                    }
                    if found == PassiveKinds::ALL {
                        return found;
                    }
                }
            }
            None => {}
        }
    }
    found
}

/// Whether `package` may hold the PDK's resistors or capacitors: any module
/// of cards, which an extracted block's are, or any `pdk_resistor` or
/// `pdk_capacitor` device across `package.modules`. A fact of the circuit,
/// which the ngspice simulator's deck compiler reads to take a package's
/// passive corner and the layout pools' grouping to find the conditions
/// whose passive corner changes nothing (proposals/done/pdk_packages.md, "What
/// planning reads of the simulator").
pub fn pdk_passives(package: &Package) -> bool {
    pdk_passive_kinds(package).any()
}
