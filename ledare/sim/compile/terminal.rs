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
//! (circuit_names' `is_name`), so the parts are the path's own. Through a
//! module of cards, an extracted block, it walks the block's source
//! schematic, which its caller gives, so that the walk finds the
//! schematic's identity of the device, before layout and after it: there,
//! the device's path in the schematic (`Extracted`), by which the block's
//! places name its fingers and the cut finds them (cut.rs).

use std::collections::HashMap;

use circuit_rust_proto::ledare::{Module, Mosfet, Netlist, Package, device, module};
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
    let named = quoted(path);
    let parts: Vec<&str> = path.split('/').collect();
    let [instances @ .., last] = parts.as_slice() else {
        unreachable!("a split gives at least one part");
    };
    if instances.is_empty() {
        return Err(format!(
            "terminal {named} isn't inside an instance of the testbench: {FORM}"
        ));
    }
    let Some((device_name, pin_name)) = last.split_once('.') else {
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
                    parts[..=at].join("/")
                ));
            };
            extracted.get_or_insert_with(|| (module.name.clone(), at + 1));
            within = modules(own);
            module = *within.get(own.top.as_str()).ok_or_else(|| {
                format!(
                    "terminal {named}: the schematic of {} has no top module {}",
                    parts[..=at].join("/"),
                    quoted(&own.top)
                )
            })?;
        }
        netlist = netlist_of(module, &named, &parts[..=at].join("/"))?;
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
    let Some(device::Kind::Mosfet(mosfet)) = &device.kind else {
        return Err(format!(
            "terminal {named}: {} of {}, of kind {}, isn't a MOSFET: a loop breaks at a \
             MOSFET's drain, gate or source, before layout and after it, where a passive's \
             extracted card has no place that names it; {GATE}",
            quoted(device_name),
            module.name,
            kind_name(device.kind.as_ref())
        ));
    };
    if pin_name == BODY {
        return Err(format!(
            "terminal {named}: {}, a body, isn't a terminal at which a loop breaks: after \
             layout a body is a well that many devices share, which no one node or wire of its \
             net separates from theirs; {GATE}",
            quoted(pin_name)
        ));
    }
    let Some(pin) = Pin::of_name(pin_name) else {
        return Err(format!(
            "terminal {named}: {} isn't a terminal at which a loop breaks: a MOSFET's drain, \
             gate or source, d, g or s",
            quoted(pin_name)
        ));
    };
    let extracted = extracted.map(|(module, reached)| Extracted {
        module,
        device: inside[reached..]
            .iter()
            .map(String::as_str)
            .chain([device_name])
            .collect::<Vec<&str>>()
            .join("/"),
        reached,
    });
    Ok(Terminal {
        inside,
        device: (*device_name).to_string(),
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

#[cfg(test)]
#[path = "terminal_tests.rs"]
mod tests;
