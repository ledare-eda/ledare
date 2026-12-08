// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The speed-critical fanout check of a block's circuit: the devices whose
//! gates each net that the block states speed-critical drives, against a
//! figure, in the sign-off report's findings (docs/proposals/done/pdk_rules.md,
//! G12). The sign-off program runs it on a block's circuit; its tests of
//! circuits read this package's fixtures
//! (speed_critical_fanout_fixtures_test.rs; proposals/done/layout_in_rust.md, step
//! 15j).
//!
//! GF180MCU §14.1.4.1 c recommends splitting loads across drivers above
//! ten loads on a timing-critical signal. The block identifies its
//! speed-critical nets because only its use determines which edges need to be fast:
//! block's module states so (`SpeedCritical` in ledare/schematic/intents.py),
//! which validation holds to a signal net of the module (circuit/validate.py).
//! A net's fanout is the devices whose gates are on it, each once, as a logic
//! gate's input counts once however many fingers or copies its transistors
//! have: a MOSFET of several fingers, or a multiplier, is one device. It counts
//! through the hierarchy: a module that the block places, at every level, whose
//! port is on the net, adds the devices whose gates are on that port's net
//! within it. A device whose source or drain alone is on the net, or a resistor
//! or a capacitor, is no fanout.
//!
//! It reads the circuit, as the well bias's check does (the crate `well_bias`):
//! each module's statements, the block's own and those of the modules that it
//! places, at every level, each where it is placed, each net's devices within
//! the module that states it, whatever the module that places it joins to the
//! net, as a child's intents stay local to it (decisions/schematics.md,
//! "Coupling classifications use the typed intents API ..."). A module of SPICE
//! text, whose devices it can't see, is its error. Its items are the stated
//! nets, as the block lists them: the block's own by its name, "clk", and a
//! placed block's by the path of its instances, "X1/clk", as the well bias
//! names a placed block's other nets; its value the net's fanout, against the
//! figure, which it must not exceed; its `context` names the devices, "M0, M7,
//! M8 and 2 more", and its `nets` and `devices` give the net, by the
//! outermost module that has it, as the voltage check names a node ("clk",
//! "X1:clk"), and each device, so that the sign-off view can show them. A
//! circuit that states no net has no finding. The answer says
//! whether it runs: by its figure (`limits`); one that is unchecked the report
//! lists without a finding.
//!
//! A net's fanout is the devices whose gates are on it, each once, of its
//! module and, through each port of a module that it places on the net, that
//! module's on the port's net, at every level. Each module states its own nets,
//! where it is placed, and a placed module's are named by the path of its
//! instances, "X1/clk". The walks keep explicit stacks, and each module's gates
//! and connections are indexed by their nets once, so that a net's walk costs
//! the devices and the connections on it, not every device of the modules that
//! it reaches (`each_gate_is_compared_once`).

use std::collections::{BTreeSet, HashMap, HashSet};

use circuit::intents::speed_critical;
use circuit::modules::Modules;
use circuit_rust_proto::ledare::{Instance, Module, Netlist, Package, device, module};
use report_rust_proto::ledare::{
    FindingPart, SignoffFinding, SpeedCriticalFanoutPart, finding_part,
};
use signoff_items::{Placements, ROOT, natural};
use signoff_rust_proto::ledare::__buffa::oneof::speed_critical_fanout::Answer;
use signoff_rust_proto::ledare::SpeedCriticalFanout;

/// The hazard's field in the catalogue.
pub const HAZARD: &str = "speed_critical_fanout";

/// How many of a net's devices its finding names before it counts the rest.
const NAMED: usize = 3;

/// Why the check can't measure a circuit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// A module of cards, whose devices the check can't see: the
    /// check's own error (`FanoutError`), in its words.
    Spice(String),
    /// A module that the package doesn't have, by its name, where the
    /// Python's `modules[name]` raised a `KeyError`.
    Missing(String),
    /// A figure of 0, where the Python's ratio raised a
    /// `ZeroDivisionError`.
    ZeroDivision,
    /// A module placed within itself, or a net that reaches itself through
    /// the ports of the modules placed on it, where the Python's recursion
    /// raised a `RecursionError`.
    Recursion,
}

/// A net that a module states speed-critical, as an item names it; the
/// net in the block's terms, by the outermost module that has it, as an
/// item names a device (`signoff_items::device`: "clk", "X1:clk"), where a
/// port of the module that states it carries it out; and the devices whose
/// gates it drives, as an item names a device, in their natural order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Net {
    pub item: String,
    pub net: String,
    pub devices: Vec<String>,
}

/// The nets of the module that places a module on which its ports are, as
/// the block names them: each by the placement of the outermost module
/// that has it and its name there.
type Joined<'a> = HashMap<&'a str, (usize, &'a str)>;

struct MeasuredNet {
    net: Net,
    instance: String,
    local_item: String,
    local_devices: Vec<String>,
}

/// The speed-critical fanout's findings of the circuit `package`, its top
/// module the block's: each stated net's fanout against the figure,
/// whether or not it exceeds it; none where the circuit states none, or the
/// PDK doesn't answer the hazard by its figure.
pub fn findings(
    package: &Package,
    hazard: &SpeedCriticalFanout,
) -> Result<Vec<SignoffFinding>, Error> {
    let Some(Answer::Limits(limits)) = &hazard.answer else {
        return Ok(Vec::new());
    };
    let figure = limits.at_most;
    let mut found = Vec::new();
    for entry in measured_nets(package)? {
        if figure == 0 {
            return Err(Error::ZeroDivision);
        }
        let net = entry.net;
        let fanout = i64::try_from(net.devices.len()).expect("a count fits in 64 bits");
        found.push(SignoffFinding {
            hazard: HAZARD.to_owned(),
            item: net.item,
            value: fanout as f64,
            limit: f64::from(figure),
            ratio: python_format::true_divide(fanout, i64::from(figure)),
            unit: "devices".to_owned(),
            source: hazard.source.clone(),
            guideline: hazard.guideline,
            context: named(&net.devices),
            nets: vec![net.net],
            devices: net.devices,
            parts: vec![FindingPart {
                instance: entry.instance,
                local_item: entry.local_item,
                detail: Some(finding_part::Detail::SpeedCriticalFanout(Box::new(
                    SpeedCriticalFanoutPart {
                        devices: entry.local_devices,
                        fanout,
                        limit: i64::from(figure),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    Ok(found)
}

/// The devices that a net drives, as a finding's context names them: each
/// where they are four at most, else the first three and how many more,
/// as the sign-off table names a line's items.
pub fn named(devices: &[String]) -> String {
    if devices.is_empty() {
        return "No device's gate".to_owned();
    }
    let mut named: Vec<String> = if devices.len() <= NAMED + 1 {
        devices.to_vec()
    } else {
        let mut shown = devices[..NAMED].to_vec();
        shown.push(format!("{} more", devices.len() - NAMED));
        shown
    };
    let last = named.pop().expect("a device is named");
    if named.is_empty() {
        return last;
    }
    format!("{} and {last}", named.join(", "))
}

/// How many nets of the circuit `package` the check holds: each that a
/// module states speed-critical, where it is placed (`nets`).
pub fn held(package: &Package) -> Result<usize, Error> {
    Ok(nets(package)?.len())
}

/// A module's gates and its placed modules' connections, by their nets.
#[derive(Default)]
struct Index<'a> {
    /// The devices whose gates are on each net, in the netlist's order.
    gates: HashMap<&'a str, Vec<&'a str>>,
    /// The instances with a port on each net, and that port, in the
    /// instances' order and each one's connections'.
    ports: HashMap<&'a str, Vec<(&'a Instance, &'a str)>>,
}

impl<'a> Index<'a> {
    fn of(netlist: &'a Netlist) -> Index<'a> {
        let mut index = Index::default();
        for device in &netlist.devices {
            count();
            if let Some(device::Kind::Mosfet(mosfet)) = &device.kind {
                index
                    .gates
                    .entry(mosfet.g.as_str())
                    .or_default()
                    .push(device.name.as_str());
            }
        }
        for instance in &netlist.instances {
            for connection in &instance.connections {
                count();
                index
                    .ports
                    .entry(connection.net.as_str())
                    .or_default()
                    .push((instance, connection.port.as_str()));
            }
        }
        index
    }
}

/// The modules of a package, their indexes, each made where a gate's walk
/// first reaches its module, and the placements that the walks reach.
struct Circuit<'a> {
    modules: Modules<'a>,
    indexes: HashMap<&'a str, Index<'a>>,
    placements: Placements<'a>,
}

impl<'a> Circuit<'a> {
    fn module(&self, name: &str) -> Result<&'a Module, Error> {
        self.modules
            .get(name)
            .ok_or_else(|| Error::Missing(name.to_owned()))
    }

    /// The netlist of `module`, placed at `at`; a [`Error::Spice`] where it
    /// is SPICE text, whose devices the check can't see.
    fn see(&self, module: &'a Module, at: usize) -> Result<&'a Netlist, Error> {
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            let path = self.placements.path(at);
            let what = if path.is_empty() {
                "the block is".to_owned()
            } else {
                format!("{}, a module of", path.join("/"))
            };
            // A module of cards, in the words of the SPICE text that its body was
            // until step 6 of proposals/done/pdk_packages.md, which the reports keep.
            return Err(Error::Spice(format!(
                "{what} SPICE text ({}), whose devices the check can't see",
                module.name
            )));
        };
        Ok(netlist)
    }

    /// The index of `module`'s `netlist`, made where a gate's walk first
    /// needs it.
    fn index(&mut self, module: &'a Module, netlist: &'a Netlist) -> &Index<'a> {
        self.indexes
            .entry(module.name.as_str())
            .or_insert_with(|| Index::of(netlist))
    }
}

/// A step of a walk: a module to visit, by its name but the first's, with
/// what the walk carries to it, or its branch left, by its placement and
/// its key.
enum Step<'a, T, K> {
    Visit(Option<&'a str>, T, usize),
    Leave(usize, K),
}

/// `names` in their natural order, and of those alike in it ("M1", "M01"),
/// in their own order.
fn ordered(names: Vec<String>) -> Vec<String> {
    let mut keyed: Vec<(Vec<signoff_items::NamePart>, String)> = names
        .into_iter()
        .map(|name| (natural(&name), name))
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    keyed.into_iter().map(|(_, name)| name).collect()
}

/// Each net that a module of the circuit `package` states speed-critical,
/// its top module's and those of the modules that it places, at every
/// level, where each is placed, with the net as the block names it and the
/// devices whose gates it drives within that module, in the natural order
/// of their items. Each module's nets come in their order, then its
/// instances' modules', depth first, as speed_critical_fanout.py walked
/// them, and its errors so.
pub fn nets(package: &Package) -> Result<Vec<Net>, Error> {
    Ok(measured_nets(package)?
        .into_iter()
        .map(|entry| entry.net)
        .collect())
}

fn measured_nets(package: &Package) -> Result<Vec<MeasuredNet>, Error> {
    let mut circuit = Circuit {
        modules: Modules::of(package),
        indexes: HashMap::new(),
        placements: Placements::default(),
    };
    let top = circuit.module(&package.top)?;
    let mut found = Vec::new();
    let mut active: HashSet<&str> = HashSet::new();
    let mut pending: Vec<Step<'_, Joined<'_>, &str>> = vec![Step::Visit(None, Joined::new(), ROOT)];
    while let Some(step) = pending.pop() {
        let (name, joined, at) = match step {
            Step::Visit(name, joined, at) => (name, joined, at),
            Step::Leave(at, key) => {
                active.remove(key);
                circuit.placements.release(at);
                continue;
            }
        };
        let module = match name {
            None => top,
            Some(name) => circuit.module(name)?,
        };
        if !active.insert(module.name.as_str()) {
            return Err(Error::Recursion);
        }
        pending.push(Step::Leave(at, module.name.as_str()));
        let netlist = circuit.see(module, at)?;
        for net in speed_critical(module) {
            let declaring_path = circuit.placements.path(at);
            let has_holder = declaring_path.first().is_some_and(|s| !s.is_empty());
            let (driven, local_driven) = gates(&mut circuit, module, net, at, has_holder)?;
            // By their natural order, and of those alike in it ("M1",
            // "M01"), by their names, where the Python kept a set's order.
            let devices = ordered(driven.into_iter().collect());
            let local_devices = if has_holder {
                ordered(local_driven.into_iter().collect())
            } else {
                devices.clone()
            };
            let mut item_parts = declaring_path.clone();
            item_parts.push(net);
            let item = item_parts.join("/");
            let (instance, local_item) = if has_holder {
                let mut local_parts = declaring_path[1..].to_vec();
                local_parts.push(net);
                (declaring_path[0].to_owned(), local_parts.join("/"))
            } else {
                (String::new(), item.clone())
            };
            let (owner, outer) = joined.get(net).copied().unwrap_or((at, net));
            found.push(MeasuredNet {
                net: Net {
                    item,
                    net: signoff_items::device(&circuit.placements.path(owner), outer),
                    devices,
                },
                instance,
                local_item,
                local_devices,
            });
        }
        for instance in netlist.instances.iter().rev() {
            let inner = circuit.placements.place(at, instance.name.as_str());
            let carried: Joined<'_> = instance
                .connections
                .iter()
                .map(|c| {
                    let net = c.net.as_str();
                    (
                        c.port.as_str(),
                        joined.get(net).copied().unwrap_or((at, net)),
                    )
                })
                .collect();
            pending.push(Step::Visit(Some(instance.module.as_str()), carried, inner));
        }
    }
    let mut keyed: Vec<(Vec<signoff_items::NamePart>, MeasuredNet)> = found
        .into_iter()
        .map(|entry| (natural(&entry.net.item), entry))
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    let found: Vec<MeasuredNet> = keyed.into_iter().map(|(_, entry)| entry).collect();
    #[cfg(test)]
    PEAK.with(|p| p.set(circuit.placements.peak()));
    Ok(found)
}

/// The devices whose gates `net` of `module`, placed at `at`, drives: its
/// own, and, through each port of a module that it places on `net`, that
/// module's on the port's net, as items name them, each once (and, when
/// `has_holder`, in the level-1 holder's frame as well). A module and
/// a net met again on their own branch are a [`Error::Recursion`].
fn gates<'a>(
    circuit: &mut Circuit<'a>,
    module: &'a Module,
    net: &'a str,
    at: usize,
    has_holder: bool,
) -> Result<(BTreeSet<String>, BTreeSet<String>), Error> {
    let mut driven = BTreeSet::new();
    let mut local_driven = BTreeSet::new();
    let mut active: HashSet<(&str, &str)> = HashSet::new();
    // The first step's placement is the nets' walk's, which it keeps.
    let mut pending: Vec<Step<'_, &str, (&str, &str)>> = vec![Step::Visit(None, net, at)];
    let first = at;
    while let Some(step) = pending.pop() {
        let (name, net, at) = match step {
            Step::Visit(name, net, at) => (name, net, at),
            Step::Leave(at, key) => {
                active.remove(&key);
                if at != first {
                    circuit.placements.release(at);
                }
                continue;
            }
        };
        let module = match name {
            None => module,
            Some(name) => circuit.module(name)?,
        };
        let key = (module.name.as_str(), net);
        if !active.insert(key) {
            return Err(Error::Recursion);
        }
        pending.push(Step::Leave(at, key));
        let netlist = circuit.see(module, at)?;
        let index = circuit.index(module, netlist);
        let gated = index.gates.get(net).cloned().unwrap_or_default();
        let ports = index.ports.get(net).cloned().unwrap_or_default();
        if !gated.is_empty() {
            let path = circuit.placements.path(at);
            for device in gated {
                count();
                driven.insert(signoff_items::device(&path, device));
                if has_holder {
                    local_driven.insert(signoff_items::device(&path[1..], device));
                }
            }
        }
        for (instance, port) in ports.into_iter().rev() {
            count();
            let inner = circuit.placements.place(at, instance.name.as_str());
            pending.push(Step::Visit(Some(instance.module.as_str()), port, inner));
        }
    }
    Ok((driven, local_driven))
}

/// The most placements that a walk of `package`'s nets holds at once, for
/// the tests of what it holds.
#[cfg(test)]
fn peak(package: &Package) -> usize {
    PEAK.with(|p| p.set(0));
    nets(package).expect("the walk measures the package");
    PEAK.with(std::cell::Cell::get)
}

#[cfg(test)]
thread_local! {
    static PEAK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
thread_local! {
    /// How many devices and connections the check has read, for
    /// `each_gate_is_compared_once`.
    static COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts a device or a connection read.
fn count() {
    #[cfg(test)]
    COUNT.with(|c| c.set(c.get() + 1));
}

#[cfg(test)]
#[path = "speed_critical_fanout_tests.rs"]
mod tests;
