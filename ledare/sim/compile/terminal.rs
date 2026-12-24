// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The walk that finds a terminal of a device inside a circuit's instances
//! (`terminal`; decisions/netlists_and_simulation.md, "A break moves a
//! device's terminal onto a node of its own, ..."), its own and never the
//! probe walk (probed.rs): a terminal's path is written as a device's
//! terminal is in a path, the instances that hold the device joined by a
//! slash and the terminal as a pin is written, `DUT/X1/M3.g`, where a
//! probe's names a net, whose name may hold a dot, as the drawing parser
//! names an unlabelled net after a terminal, `DUT/M1.d`. It follows the
//! path's instances, takes the device that the last part names of the
//! module that they reach and the terminal of the device, and refuses
//! anything else; instances' and devices' names hold no dot or slash
//! (circuit_names' `is_name`), so the parts are the path's own. The path is
//! split by the references' syntax (`circuit_references`): its leaf at the
//! last slash, and the leaf at its first dot. Through a
//! module of cards, an extracted block, it walks the block's source
//! schematic, which its caller gives, so that the walk finds the
//! schematic's identity of the device, before layout and after it: there,
//! the device's path in the schematic (`Extracted`), by which the block's
//! places name its fingers and the cut finds them (cut.rs).
//!
//! A look's meter of a device's terminal (proposals/done/looks.md, "A device's
//! terminal current") shares the walk (`metered`) with rules of its own: a
//! MOSFET's `d`, `g`, `s` and `b`, a PDK resistor's `a`, `b` and `body`, and
//! a PDK capacitor's `a` and `b`, as circuit.proto names their nets, and no
//! other kind of device.

use std::collections::HashMap;

use circuit_references::{Reference, join};
use circuit_rust_proto::ledare::{Device, Module, Mosfet, Netlist, Package, device, module};
use ledare_literals::quoted;

/// A terminal that a break may name: a MOSFET's drain, gate or source. A
/// body is a well that many devices share after layout, so it is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pin {
    Drain,
    Gate,
    Source,
}

impl Pin {
    /// Every pin, in the order in which a message names them.
    pub const ALL: [Pin; 3] = [Pin::Drain, Pin::Gate, Pin::Source];

    /// Its name in a path, as circuit.proto's `Mosfet` names its net: `d`,
    /// `g` or `s`.
    pub fn name(self) -> &'static str {
        match self {
            Pin::Drain => "d",
            Pin::Gate => "g",
            Pin::Source => "s",
        }
    }

    /// The pin of the name `name`, if any.
    pub fn of_name(name: &str) -> Option<Pin> {
        Pin::ALL.into_iter().find(|pin| pin.name() == name)
    }

    /// Its word in a refusal: `drain`, `gate` or `source`.
    pub fn word(self) -> &'static str {
        match self {
            Pin::Drain => "drain",
            Pin::Gate => "gate",
            Pin::Source => "source",
        }
    }

    /// Its position among a MOSFET's terminals, in the order in which an
    /// extracted card lists its nets, drain, gate, source and body.
    pub fn position(self) -> usize {
        match self {
            Pin::Drain => 0,
            Pin::Gate => 1,
            Pin::Source => 2,
        }
    }

    /// The net on it of `mosfet`.
    pub fn net(self, mosfet: &Mosfet) -> &str {
        match self {
            Pin::Drain => &mosfet.d,
            Pin::Gate => &mosfet.g,
            Pin::Source => &mosfet.s,
        }
    }

    /// `mosfet` with `net` on it.
    pub fn set(self, mosfet: &mut Mosfet, net: &str) {
        let on = match self {
            Pin::Drain => &mut mosfet.d,
            Pin::Gate => &mut mosfet.g,
            Pin::Source => &mut mosfet.s,
        };
        *on = net.to_string();
    }
}

/// The terminal that a path names inside an instance of a testbench
/// (`terminal`): the instances that hold its device, outermost first, the
/// device's name in the innermost one's module, its pin and the net on it
/// there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Terminal {
    pub inside: Vec<String>,
    pub device: String,
    pub pin: Pin,
    pub net: String,
    /// The module of cards, an extracted block, through whose source
    /// schematic the walk found the device, the first on the path where
    /// there are several; none where every module on it is a schematic's.
    pub extracted: Option<Extracted>,
}

/// The module of cards, an extracted block, that a terminal's path enters,
/// and the device in its source schematic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extracted {
    /// Its name in the testbench.
    pub module: String,
    /// How many of the path's instances reach it, its instance the last of
    /// them: `inside[..reached]`.
    pub reached: usize,
    /// The device's path in its schematic, the instances that hold it there
    /// and its name, joined by a slash, `M11` or `X1/M3`, as the block's
    /// places name a finger's device (`Place.device`).
    pub device: String,
}

/// A MOSFET's body, as circuit.proto's `Mosfet` names its net.
const BODY: &str = "b";

/// What the refusal of a passive's terminal or a body suggests in its
/// place: a gate, which a break after layout separates from its net at one
/// node or wire wherever its fingers meet the net at one point, as Tian's
/// method needs one wire that carries the loop, its critical wire at the
/// scale of one net. A refusal of a cut after layout suggests terminals of
/// its own (cut.rs).
pub const GATE: &str = "break at a MOSFET's gate instead, whose fingers no other device shares: \
     a break needs one node or one wire that carries the loop, as Tian's method needs a \
     critical wire, here at the scale of one net";

/// What a terminal's path is, as a refusal states it.
const FORM: &str = "a terminal's path is the instances that hold its device, joined by a slash, and the \
     device's name and the terminal's, joined by a dot, as DUT/M1.g or DUT/X1/M3.g";

/// The kind of `kind`, circuit.proto's field's name, matching every kind
/// (decisions/schematics.md, "Code that branches on a device's kind matches
/// every kind, ...").
fn kind_name(kind: Option<&device::Kind>) -> &'static str {
    match kind {
        Some(device::Kind::Mosfet(_)) => "mosfet",
        Some(device::Kind::PdkResistor(_)) => "pdk_resistor",
        Some(device::Kind::PdkCapacitor(_)) => "pdk_capacitor",
        Some(device::Kind::PdkDiode(_)) => "pdk_diode",
        Some(device::Kind::IdealResistor(_)) => "ideal_resistor",
        Some(device::Kind::IdealCapacitor(_)) => "ideal_capacitor",
        Some(device::Kind::IdealInductor(_)) => "ideal_inductor",
        Some(device::Kind::VoltageSource(_)) => "voltage_source",
        Some(device::Kind::CurrentSource(_)) => "current_source",
        Some(device::Kind::Vcvs(_)) => "vcvs",
        Some(device::Kind::Vccs(_)) => "vccs",
        Some(device::Kind::Switch(_)) => "switch",
        None => "device of no kind",
    }
}

/// The netlist of `module`, which the walk reaches as `what`; or why it has
/// none, of the terminal `named`.
fn netlist_of<'a>(module: &'a Module, named: &str, what: &str) -> Result<&'a Netlist, String> {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => Ok(netlist),
        Some(module::Body::Cards(_)) | None => {
            Err(format!("terminal {named}: {what} has no netlist"))
        }
    }
}

/// The modules of `package`, by their names.
fn modules(package: &Package) -> HashMap<&str, &Module> {
    package
        .modules
        .iter()
        .map(|module| (module.name.as_str(), module))
        .collect()
}

/// What the walk finds of a path, before a break's rules or a meter's: the
/// path quoted, the instances that hold the device, the module that they
/// reach, the device of it, the terminal's name as the path writes it, and
/// the module of cards that the path enters, where it enters one.
struct Found<'a> {
    named: String,
    inside: Vec<String>,
    module: String,
    device: &'a Device,
    terminal: String,
    extracted: Option<Extracted>,
}

/// Walks `package`, a testbench, to the device whose terminal `path` names,
/// as `DUT/M11.g` or `DUT/X1/M3.g`, calling `schematic(module)` for the
/// source schematic of each module of cards that the path enters, an
/// extracted block's (`Annotated.schematic`), whose top is the module's
/// schematic. Refuses a path outside an instance, of no slash, one whose
/// last part isn't a device's name and a terminal's, one whose instances a
/// module lacks, a device that the module reached lacks, and a module of
/// cards without its schematic.
fn walk_with<'a, F>(package: &'a Package, path: &str, schematic: F) -> Result<Found<'a>, String>
where
    F: Fn(&str) -> Option<&'a Package>,
{
    let named = quoted(path);
    let reference = Reference::split(path);
    let parts = reference.parts();
    let (instances, last) = (reference.path.as_slice(), reference.leaf);
    if instances.is_empty() {
        return Err(format!(
            "terminal {named} isn't inside an instance of the testbench: {FORM}"
        ));
    }
    let Some(circuit_references::ConnectionForm {
        part: device_name,
        name: terminal_name,
    }) = circuit_references::ConnectionForm::split(last)
    else {
        return Err(format!(
            "terminal {named}: {} names no device's terminal; {FORM}",
            quoted(last)
        ));
    };
    let mut within = modules(package);
    let mut module = *within
        .get(package.top.as_str())
        .ok_or_else(|| format!("the testbench has no top module {}", quoted(&package.top)))?;
    // The module of cards that the path enters, and how many of its
    // instances reach it.
    let mut extracted: Option<(String, usize)> = None;
    let mut inside: Vec<String> = Vec::with_capacity(instances.len());
    let mut netlist = netlist_of(module, &named, "the testbench")?;
    for (at, part) in instances.iter().enumerate() {
        let Some(instance) = netlist.instances.iter().find(|i| i.name == *part) else {
            let is = if netlist.devices.iter().any(|d| d.name == *part) {
                format!("{} is a device of {}", quoted(part), module.name)
            } else {
                format!("{} has no instance {}", module.name, quoted(part))
            };
            return Err(format!("terminal {named}: {is}; {FORM}"));
        };
        inside.push((*part).to_string());
        module = *within.get(instance.module.as_str()).ok_or_else(|| {
            format!(
                "terminal {named}: the circuit has no module {}",
                quoted(&instance.module)
            )
        })?;
        if let Some(module::Body::Cards(_)) = &module.body {
            let Some(own) = schematic(&module.name) else {
                return Err(format!(
                    "terminal {named}: {} is a module of cards without its schematic, whose \
                     devices no path names",
                    join(&parts[..=at])
                ));
            };
            extracted.get_or_insert_with(|| (module.name.clone(), at + 1));
            within = modules(own);
            module = *within.get(own.top.as_str()).ok_or_else(|| {
                format!(
                    "terminal {named}: the schematic of {} has no top module {}",
                    join(&parts[..=at]),
                    quoted(&own.top)
                )
            })?;
        }
        netlist = netlist_of(module, &named, &join(&parts[..=at]))?;
    }
    let Some(device) = netlist.devices.iter().find(|d| d.name == *device_name) else {
        let is = if netlist.instances.iter().any(|i| i.name == *device_name) {
            format!(
                "{} is an instance of {}, not a device",
                quoted(device_name),
                module.name
            )
        } else {
            format!("{} has no device {}", module.name, quoted(device_name))
        };
        return Err(format!("terminal {named}: {is}; {FORM}"));
    };
    let extracted = extracted.map(|(module, reached)| Extracted {
        module,
        device: join(
            inside[reached..]
                .iter()
                .map(String::as_str)
                .chain([device_name]),
        ),
        reached,
    });
    Ok(Found {
        named,
        inside,
        module: module.name.clone(),
        device,
        terminal: terminal_name.to_string(),
        extracted,
    })
}

/// Walks `package`, a testbench, to the terminal that `path` names, as
/// `DUT/M11.g` or `DUT/X1/M3.g`, calling `schematic(module)` for the source
/// schematic of each module of cards that the path enters, an extracted
/// block's (`Annotated.schematic`), whose top is the module's schematic.
/// Refuses a path outside an instance, of no slash, one whose last part
/// isn't a device's name and a terminal's, one whose instances a module
/// lacks, a device that the module reached lacks or that isn't a MOSFET, a
/// terminal other than `d`, `g` or `s`, and a module of cards without its
/// schematic.
pub fn terminal_with<'a, F>(
    package: &'a Package,
    path: &str,
    schematic: F,
) -> Result<Terminal, String>
where
    F: Fn(&str) -> Option<&'a Package>,
{
    let Found {
        named,
        inside,
        module,
        device,
        terminal: terminal_name,
        extracted,
    } = walk_with(package, path, schematic)?;
    let Some(device::Kind::Mosfet(mosfet)) = &device.kind else {
        return Err(format!(
            "terminal {named}: {} of {module}, of kind {}, isn't a MOSFET: a loop breaks at a \
             MOSFET's drain, gate or source, before layout and after it, where a passive's \
             extracted card has no place that names it; {GATE}",
            quoted(&device.name),
            kind_name(device.kind.as_ref())
        ));
    };
    if terminal_name == BODY {
        return Err(format!(
            "terminal {named}: {}, a body, isn't a terminal at which a loop breaks: after \
             layout a body is a well that many devices share, which no one node or wire of its \
             net separates from theirs; {GATE}",
            quoted(&terminal_name)
        ));
    }
    let Some(pin) = Pin::of_name(&terminal_name) else {
        return Err(format!(
            "terminal {named}: {} isn't a terminal at which a loop breaks: a MOSFET's drain, \
             gate or source, d, g or s",
            quoted(&terminal_name)
        ));
    };
    Ok(Terminal {
        inside,
        device: device.name.clone(),
        pin,
        net: pin.net(mosfet).to_string(),
        extracted,
    })
}

/// The terminal that `path` names inside an instance of `package`, a
/// testbench, through the source schematics `schematics` of its modules of
/// cards, by their modules' names ([`terminal_with`]).
pub fn terminal(
    package: &Package,
    path: &str,
    schematics: &HashMap<String, Package>,
) -> Result<Terminal, String> {
    terminal_with(package, path, |module| schematics.get(module))
}

/// The kind of a device whose terminal a look meters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeteredKind {
    Mosfet,
    PdkResistor,
    PdkCapacitor,
}

impl MeteredKind {
    /// Its words in a refusal.
    pub fn word(self) -> &'static str {
        match self {
            MeteredKind::Mosfet => "MOSFET",
            MeteredKind::PdkResistor => "PDK resistor",
            MeteredKind::PdkCapacitor => "PDK capacitor",
        }
    }
}

/// What a look meters of each kind, as a refusal says it.
const METERED: &str = "a look meters a MOSFET's d, g, s or b, a PDK resistor's a, b or body, and a \
     PDK capacitor's a or b";

/// The terminals of `device` that a look meters, each its name as
/// circuit.proto names its net and the net on it, in circuit.proto's order,
/// which is the order in which an extracted card lists a MOSFET's nets,
/// drain, gate, source and body; none of a kind that no look meters, each
/// kind matched (decisions/schematics.md, "Code that branches on a device's
/// kind matches every kind, ...").
pub fn metered_terminals(device: &Device) -> Option<(MeteredKind, Vec<(&'static str, &str)>)> {
    match &device.kind {
        Some(device::Kind::Mosfet(mosfet)) => Some((
            MeteredKind::Mosfet,
            vec![
                ("d", mosfet.d.as_str()),
                ("g", mosfet.g.as_str()),
                ("s", mosfet.s.as_str()),
                (BODY, mosfet.b.as_str()),
            ],
        )),
        Some(device::Kind::PdkResistor(resistor)) => Some((
            MeteredKind::PdkResistor,
            vec![
                ("a", resistor.a.as_str()),
                ("b", resistor.b.as_str()),
                ("body", resistor.body.as_str()),
            ],
        )),
        Some(device::Kind::PdkCapacitor(capacitor)) => Some((
            MeteredKind::PdkCapacitor,
            vec![("a", capacitor.a.as_str()), ("b", capacitor.b.as_str())],
        )),
        Some(
            device::Kind::PdkDiode(_)
            | device::Kind::IdealResistor(_)
            | device::Kind::IdealCapacitor(_)
            | device::Kind::IdealInductor(_)
            | device::Kind::VoltageSource(_)
            | device::Kind::CurrentSource(_)
            | device::Kind::Vcvs(_)
            | device::Kind::Vccs(_)
            | device::Kind::Switch(_),
        )
        | None => None,
    }
}

/// `device` with `net` on its terminal `terminal`, one of
/// [`metered_terminals`]'s; whether it has that terminal.
pub fn set_terminal(device: &mut Device, terminal: &str, net: &str) -> bool {
    let on = match (&mut device.kind, terminal) {
        (Some(device::Kind::Mosfet(mosfet)), "d") => &mut mosfet.d,
        (Some(device::Kind::Mosfet(mosfet)), "g") => &mut mosfet.g,
        (Some(device::Kind::Mosfet(mosfet)), "s") => &mut mosfet.s,
        (Some(device::Kind::Mosfet(mosfet)), BODY) => &mut mosfet.b,
        (Some(device::Kind::PdkResistor(resistor)), "a") => &mut resistor.a,
        (Some(device::Kind::PdkResistor(resistor)), "b") => &mut resistor.b,
        (Some(device::Kind::PdkResistor(resistor)), "body") => &mut resistor.body,
        (Some(device::Kind::PdkCapacitor(capacitor)), "a") => &mut capacitor.a,
        (Some(device::Kind::PdkCapacitor(capacitor)), "b") => &mut capacitor.b,
        _ => return false,
    };
    *on = net.to_string();
    true
}

/// A terminal that a look's query meters (proposals/done/looks.md, "A device's
/// terminal current"), found by the walk that a break's shares, as
/// [`Terminal`] is: the instances that hold its device, the device's name
/// in the innermost one's module, its kind, the terminal's name, its
/// position among the device's terminals ([`metered_terminals`]) and the
/// net on it there, and the module of cards that the walk entered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Metered {
    pub inside: Vec<String>,
    pub device: String,
    pub kind: MeteredKind,
    pub terminal: &'static str,
    pub position: usize,
    pub net: String,
    pub extracted: Option<Extracted>,
}

/// Walks `package`, a testbench, to the terminal that `path` names, as a
/// look's meter names one, `DUT/M1.d` or `DUT/X1/R3.body`, by the walk that
/// a break's shares ([`terminal_with`]), with the meter's rules: a MOSFET's
/// `d`, `g`, `s` and `b`, a PDK resistor's `a`, `b` and `body`, and a PDK
/// capacitor's `a` and `b`. Refuses what the walk refuses, any other kind of
/// device and any other terminal. What the meter refuses after layout, where
/// the path enters a module of cards, is the deck compiler's to refuse.
pub fn metered_with<'a, F>(
    package: &'a Package,
    path: &str,
    schematic: F,
) -> Result<Metered, String>
where
    F: Fn(&str) -> Option<&'a Package>,
{
    let Found {
        named,
        inside,
        module,
        device,
        terminal: terminal_name,
        extracted,
    } = walk_with(package, path, schematic)?;
    let Some((kind, terminals)) = metered_terminals(device) else {
        return Err(format!(
            "terminal {named}: {} of {module}, of kind {}, isn't a device whose terminal a look \
             meters: {METERED}",
            quoted(&device.name),
            kind_name(device.kind.as_ref())
        ));
    };
    let Some((position, &(terminal, net))) = terminals
        .iter()
        .enumerate()
        .find(|(_, (name, _))| *name == terminal_name)
    else {
        let names: Vec<&str> = terminals.iter().map(|(name, _)| *name).collect();
        return Err(format!(
            "terminal {named}: {} isn't a terminal of {}, a {}, that a look meters: its \
             terminals are {}",
            quoted(&terminal_name),
            quoted(&device.name),
            kind.word(),
            names.join(", ")
        ));
    };
    Ok(Metered {
        inside,
        device: device.name.clone(),
        kind,
        terminal,
        position,
        net: net.to_string(),
        extracted,
    })
}

/// The terminal that `path` names inside an instance of `package`, a
/// testbench, as a look's meter names one, through the source schematics
/// `schematics` of its modules of cards ([`metered_with`]).
pub fn metered(
    package: &Package,
    path: &str,
    schematics: &HashMap<String, Package>,
) -> Result<Metered, String> {
    metered_with(package, path, |module| schematics.get(module))
}

#[cfg(test)]
#[path = "terminal_tests.rs"]
mod tests;
