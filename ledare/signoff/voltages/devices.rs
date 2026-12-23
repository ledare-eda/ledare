// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The block's devices as the pool's checks read them, of the voltage
//! check's crate (voltages.rs), which they share without its report's
//! schema, so that an edit of that schema reruns none of the others'
//! actions (proposals/done/layout_in_rust.md, step 16e): the crate
//! `signoff_devices`. Each device of a block at every level, in
//! operating_point.py's `flat_devices` order, named as voltages.py's
//! `placed` names its terminals' nets (`placed`, `flat_devices`); a
//! terminal's values over a period and NumPy's operations on them
//! (`series`); and the analyses' tolerances of a voltage.

use std::collections::{HashMap, HashSet};

use circuit::devices;
use circuit_rust_proto::ledare::{Device, Package, device};
use signoff_readings::pool_measuring::{modules, netlist};
use signoff_readings::{Class, Dict, Raised};

pub mod series;

use series::Series;

/// A held DC state's reltol, the `Op`'s (ledare/sim/tolerances.py's
/// `STATIC_RELTOL`, of "option reltol=1e-6"), which voltages_test.py holds
/// to the Python's.
pub const STATIC_RELTOL: f64 = 1e-6;

/// A transient's reltol (tolerances.py's `TRANSIENT_RELTOL`, of "option
/// reltol=1e-3").
pub const TRANSIENT_RELTOL: f64 = 1e-3;

/// ngspice's absolute tolerance of a node's voltage, in volts (tolerances.py's
/// `VNTOL`), the unit's absolute tolerance by which holding.rs's `tolerance`
/// holds a voltage.
pub const VNTOL: f64 = 1e-6;

/// A device of the block, as the check holds it: by its name in the
/// block's flat netlist (`flat`), with the path of the instances that
/// place it, and each of its terminals' nets in the block's terms
/// (voltages.py's `Placed`).
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub flat: String,
    pub instances: Vec<String>,
    pub device: Device,
    pub nets: Dict<String, String>,
    /// For a device inside a direct level-1 child (`!instances.is_empty()`):
    /// each terminal's net in `instances[0]`'s own net terms, together with
    /// whether that net is tied to one of `instances[0]`'s ports (`true`) vs
    /// internal to `instances[0]` (`false`). Empty for top-cell devices.
    pub local_nets: Dict<String, (String, bool)>,
    /// The names that the readings give its units, by which a check reads its
    /// terminals: its own flat name, or of a block whose extraction the pool
    /// simulated each of its fingers' or cards' (`with_units`).
    pub units: Vec<String>,
}

/// The name in the block's flat netlist of a unit of the device `flat`, whose
/// card is `card`: `M5#X12`. No device's name holds a `#`.
pub fn unit_name(flat: &str, card: &str) -> String {
    format!("{flat}#{card}")
}

/// The name by which the readings of an activity's period of an extraction give
/// the voltages of the block's ports, each a terminal: no device's and no
/// unit's.
pub const PORTS: &str = "#ports";

/// The device of the unit `name` (`unit_name`), or `name` itself, a device's.
pub fn device_of(name: &str) -> &str {
    name.split_once('#').map_or(name, |(device, _)| device)
}

/// `device` as one unit of itself: one finger, or one unit in parallel.
pub fn one_unit(device: &Device) -> Device {
    let mut unit = device.clone();
    match &mut unit.kind {
        Some(device::Kind::Mosfet(mosfet)) => {
            mosfet.fingers = 1;
            mosfet.multiplier = 1;
        }
        Some(device::Kind::PdkResistor(resistor)) => resistor.multiplier = 1,
        Some(device::Kind::PdkCapacitor(capacitor)) => capacitor.multiplier = 1,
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
        | None => {}
    }
    unit
}

/// `devices` as `names`, the names that a reading of the pool keys its devices
/// by, name them: each device by its units (`unit_name`) where `names` holds
/// units, as one unit of itself; a device that they hold as it is, or not at
/// all, by its own name.
pub fn with_units<'n>(
    devices: Vec<Placed>,
    names: impl Iterator<Item = &'n String>,
) -> Vec<Placed> {
    let mut units: HashMap<&str, Vec<String>> = HashMap::new();
    for name in names.filter(|name| name.contains('#') && *name != PORTS) {
        units.entry(device_of(name)).or_default().push(name.clone());
    }
    devices
        .into_iter()
        .map(|device| match units.remove(device.flat.as_str()) {
            Some(units) => Placed {
                device: one_unit(&device.device),
                units,
                ..device
            },
            None => device,
        })
        .collect()
}

/// A module that `placed` walks: the instances that place it, the prefix
/// of its flat names, its ports' nets in the block's terms, its ports' nets
/// in the direct level-1 child's terms (with whether each reaches a port of
/// that level-1 child), and its next instance to walk.
struct Walk<'a> {
    module: &'a circuit_rust_proto::ledare::Module,
    instances: Vec<String>,
    prefix: String,
    outer: HashMap<String, String>,
    local_outer: HashMap<String, (String, bool)>,
    next: usize,
}

impl Walk<'_> {
    /// `net` of the walked module in the block's terms: a port's by the net
    /// that the placing module gives it, another by the instances' path.
    fn named(&self, net: &str) -> String {
        self.outer
            .get(net)
            .cloned()
            .unwrap_or_else(|| signoff_items::device(&self.instances, net))
    }

    /// `net` of the walked module in its direct level-1 instance's own net
    /// terms (`self.instances[0]`), together with whether the net is tied to
    /// one of that level-1 instance's ports.
    fn local_named(&self, net: &str) -> (String, bool) {
        self.local_outer.get(net).cloned().unwrap_or_else(|| {
            let below = if self.instances.is_empty() {
                &[][..]
            } else {
                &self.instances[1..]
            };
            (signoff_items::device(below, net), false)
        })
    }
}

/// The devices of `walk`'s module, with their terminals' nets, into
/// `walked`, `nets` and `local_nets`: a ValueError of a device without a kind.
#[allow(clippy::type_complexity)]
fn enter<'a>(
    walk: &Walk<'a>,
    walked: &mut Vec<(Vec<String>, String, &'a Device)>,
    nets: &mut HashMap<(Vec<String>, String), Dict<String, String>>,
    local_nets: &mut HashMap<(Vec<String>, String), Dict<String, (String, bool)>>,
) -> Result<(), Raised> {
    if let Some(netlist) = netlist(walk.module) {
        for device in &netlist.devices {
            let terminals = devices::terminals(device).map_err(|_| {
                Raised::new(
                    Class::ValueError,
                    format!(
                        "device {} has no kind",
                        ledare_literals::quoted(&device.name)
                    ),
                )
            })?;
            let key = (walk.instances.clone(), device.name.clone());
            nets.insert(
                key.clone(),
                terminals
                    .iter()
                    .map(|&(terminal, net)| (terminal.to_string(), walk.named(net)))
                    .collect(),
            );
            local_nets.insert(
                key,
                if walk.instances.is_empty() {
                    Dict::new()
                } else {
                    terminals
                        .into_iter()
                        .map(|(terminal, net)| (terminal.to_string(), walk.local_named(net)))
                        .collect()
                },
            );
            walked.push((
                walk.instances.clone(),
                format!("{}{}", walk.prefix, device.name),
                device,
            ));
        }
    }
    Ok(())
}

/// Each device of `dut`, at every level of its hierarchy, in the order of
/// operating_point.py's `flat_devices`, with each of its terminals' nets
/// named as voltages.py's `placed` names them. Walked with a stack, as a
/// cycle of modules, on which the Python recursed without end, raises its
/// RecursionError.
pub fn placed(dut: &Package) -> Result<Vec<Placed>, Raised> {
    let modules = modules(dut);
    let top = modules
        .get(dut.top.as_str())
        .ok_or_else(|| Raised::key(&dut.top))?;
    // Each device, in the walk's order, by the instances that place it, its
    // flat name, and the nets of the last device of its name in its module,
    // as the Python's dict of them kept.
    let mut walked: Vec<(Vec<String>, String, &Device)> = Vec::new();
    let mut nets: HashMap<(Vec<String>, String), Dict<String, String>> = HashMap::new();
    let mut local_nets = HashMap::new();
    let mut stack: Vec<Walk<'_>> = Vec::new();
    let mut within: HashSet<&str> = HashSet::new();
    let first = Walk {
        module: top,
        instances: Vec::new(),
        prefix: String::new(),
        outer: HashMap::new(),
        local_outer: HashMap::new(),
        next: 0,
    };
    enter(&first, &mut walked, &mut nets, &mut local_nets)?;
    within.insert(top.name.as_str());
    stack.push(first);
    while let Some(walk) = stack.last_mut() {
        let instances = netlist(walk.module).map_or(&[][..], |n| &n.instances[..]);
        let Some(inner) = instances.get(walk.next) else {
            let done = stack.pop().expect("a module being walked");
            within.remove(done.module.name.as_str());
            continue;
        };
        walk.next += 1;
        let walk = &*walk;
        let module = modules
            .get(inner.module.as_str())
            .ok_or_else(|| Raised::key(&inner.module))?;
        if within.contains(module.name.as_str()) {
            return Err(Raised::recursion());
        }
        let mut instances_inner = walk.instances.clone();
        instances_inner.push(inner.name.clone());
        let local_outer: HashMap<String, (String, bool)> = if walk.instances.is_empty() {
            // Entering direct level-1 child: its own ports map to (port, true).
            let mut ports: HashMap<String, (String, bool)> = module
                .ports
                .iter()
                .map(|p| (p.name.clone(), (p.name.clone(), true)))
                .collect();
            for c in &inner.connections {
                ports.insert(c.port.clone(), (c.port.clone(), true));
            }
            ports
        } else {
            // Deeper descendant: propagate connections through the parent's local_named.
            inner
                .connections
                .iter()
                .map(|c| (c.port.clone(), walk.local_named(&c.net)))
                .collect()
        };
        let next = Walk {
            module,
            prefix: format!("{}X{}.", walk.prefix, inner.name),
            outer: inner
                .connections
                .iter()
                .map(|c| (c.port.clone(), walk.named(&c.net)))
                .collect(),
            local_outer,
            instances: instances_inner,
            next: 0,
        };
        enter(&next, &mut walked, &mut nets, &mut local_nets)?;
        within.insert(module.name.as_str());
        stack.push(next);
    }
    Ok(walked
        .into_iter()
        .map(|(instances, flat, device)| {
            let key = (instances.clone(), device.name.clone());
            let nets = nets[&key].clone();
            let local_nets = local_nets[&key].clone();
            Placed {
                units: vec![flat.clone()],
                flat,
                instances,
                device: device.clone(),
                nets,
                local_nets,
            }
        })
        .collect())
}

/// The devices of `dut`, as operating_point.py's `flat_devices(Block(dut))`
/// walked them (`placed`): a bare StopIteration where `dut` has no module
/// of its top's name, as `Block.module`'s `next` raised it, before the
/// walk.
pub fn flat_devices(dut: &Package) -> Result<Vec<Placed>, Raised> {
    if !dut.modules.iter().any(|m| m.name == dut.top) {
        return Err(Raised::new(Class::StopIteration, ""));
    }
    placed(dut)
}

/// A terminal's voltage at each time, by terminal.
pub type Terminals = Dict<String, Series>;

#[cfg(test)]
#[path = "devices_tests.rs"]
mod tests;
