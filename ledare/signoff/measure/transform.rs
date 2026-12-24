// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The testbenches that sign-off's own measurements simulate, built of the
//! block's circuit and its spec's testbenches as
//! ledare/signoff/symmetry/operating_point.py built them, each a circuit as
//! `Netlist.build` builds one (`Testbench`), so that its request is the one
//! that the Python's made, until step 8 deleted it:
//!
//! - each device of the block at every level of its hierarchy, by its name
//!   in its flat netlist (`flat_devices`, the crate `signoff_devices`'
//!   walk), and placed in a testbench, with where each of its terminals'
//!   nets is in a simulation of it (`placed_in`);
//! - of a block extracted from its layout (`Under`), each unit of a device in
//!   the device's place, a card in a module of its own, and the wiring and the
//!   cards of no device in one instance, `rest`;
//! - at a DC state, the nets inside the block that the operating point
//!   probes (`current_probes`), then a copy of each device held at its
//!   terminals' voltages there (`held_devices`);
//! - over an activity's period, a copy of its testbench with the block's
//!   devices placed in it, each terminal through a 0 V source (`metered`),
//!   and which of its vectors each net that the block's devices connect and
//!   each of their terminals' currents is, by its path in the testbench
//!   (`metered_paths`);
//! - of the symmetry test's calibration, two diode-connected unit fingers
//!   of a MOSFET fed a current (`unit_bench`), and two units of a resistor
//!   or a capacitor driven by 1 V (`passive_bench`), at the analysis that
//!   measures them (`passive_analyses`).
//!
//! What the Python raised, these fail with, by its class and its words
//! (`Raised`): a `SchematicError` as the `ValueError` that it is.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use buffa::{EnumValue, MessageField};
use circuit::devices::{self, Kind, PassiveKinds, module_passive_kinds};
use circuit::{canonical, names, validate};
use circuit_rust_proto::ledare::cards::{Card, card::Element};
use circuit_rust_proto::ledare::{
    Cards, Connection, CurrentSource, Device, Instance, Module, Mosfet, Netlist, Package, Polarity,
    Port, SourceValue, VoltageSource, device, module, port,
};
use quantity_rust_proto::ledare::Quantity;
use signoff_devices::Placed;
use signoff_readings::{Class, Raised};
use spec_fixtures::compile;

use crate::extract::Analysis;
use crate::extracted::{CARD, Extraction, Unit, one_unit, unit_name};

/// The block under test that sign-off's own testbenches measure: its circuit,
/// whose devices they place, or the extraction of its layout, whose cards they
/// place in the devices' stead, each unit of a device apart.
#[derive(Clone, Copy, Debug)]
pub struct Under<'a> {
    pub circuit: &'a Package,
    pub extracted: Option<&'a Extraction>,
}

impl<'a> From<&'a Package> for Under<'a> {
    fn from(circuit: &'a Package) -> Under<'a> {
        Under {
            circuit,
            extracted: None,
        }
    }
}

/// The ground of every testbench that these build, its one port, as the
/// Python's `schematic.GROUND`.
pub const GROUND: &str = "gnd";

/// The frequency at which a capacitor's unit is measured, in Hz: far below
/// where its plates' series resistance matters, as the CDAC's bench
/// measures its bits (operating_point.py's `_FREQUENCY_HZ`).
pub const FREQUENCY_HZ: f64 = 1e6;

/// A `ValueError` of `words`, as a `SchematicError` or a `CircuitError` of
/// the Python's, each a `ValueError`.
fn refused(words: impl Into<String>) -> Raised {
    Raised::new(Class::ValueError, words)
}

/// `package`'s top module, as the Python's `Block.module` finds it: a bare
/// `StopIteration` where it has none.
pub(crate) fn top(package: &Package) -> Result<&Module, Raised> {
    package
        .modules
        .iter()
        .find(|found| found.name == package.top)
        .ok_or_else(|| Raised::new(Class::StopIteration, ""))
}

/// `module`'s netlist; none of a module of cards.
fn netlist(module: &Module) -> Option<&Netlist> {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => Some(netlist),
        _ => None,
    }
}

/// Each device of `dut`, at every level of its hierarchy, by its name in
/// its flat netlist, with the path of the instances that place it, () for
/// a device of `dut`'s own module, ("X1", "X3") for one of X3 in X1: in the
/// order in which `held_devices` and `metered` number them
/// (operating_point.py's `flat_devices`, which the crate `signoff_devices`
/// walks).
pub fn flat_devices(dut: &Package) -> Result<Vec<Placed>, Raised> {
    signoff_devices::flat_devices(dut)
}

/// A device of the block placed in a testbench: its name in the block's
/// flat netlist, the device, and where each of its terminals' nets is in a
/// simulation of the testbench, in its card's order: a net of the testbench,
/// `["iin"]`, or the path of instances to a net inside one, ending with the
/// net, `["DUT", "X1", "mid"]` (operating_point.py's `_Where`). Beside
/// them, the path of the instances inside the block that place it,
/// `["X1"]`, and each terminal's net by its path inside the block, in the
/// same order: of the module that holds it, `["X1", "mid"]`, or of the
/// block's own, a port's among them, `["iin"]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub flat: String,
    pub device: Device,
    pub nets: Vec<(String, Vec<String>)>,
    pub instances: Vec<String>,
    pub inside: Vec<Vec<String>>,
}

/// `net`, as the crate `signoff_devices` names a net of the block, by its
/// path inside the block, read as a reference (`circuit_references`):
/// "X1/X3/mid" as `["X1", "X3", "mid"]`, a net of the block's own module,
/// "mid", as `["mid"]`. Instances' names hold no "/", nor do nets'.
fn inside_of(net: &str) -> Vec<String> {
    circuit_references::Reference::split(net)
        .parts()
        .into_iter()
        .map(str::to_string)
        .collect()
}

/// Where `net`, of a device that `instances` place in the block, as the
/// crate `signoff_devices` names it, is in the testbench whose instance
/// `placing` places the block, its ports on the nets `ports`. That crate
/// names a net of a placed module by the path of the instances that place
/// it and the net, "X1/X3/mid" (`signoff_items::device`), and a net of the
/// block's own module by its name, a port's being the testbench's net that
/// the port is on. Instances' and nets' names hold no "/", so the name's
/// path, read as a reference's, is that of the module that holds the net,
/// which one of `instances`' paths is.
fn where_of(
    net: &str,
    instances: &[String],
    placing: &str,
    ports: &HashMap<&str, &str>,
) -> Vec<String> {
    let reference = circuit_references::Reference::split(net);
    let depth = reference.path.len();
    if depth > 0
        && depth <= instances.len()
        && reference.path.iter().zip(instances).all(|(a, b)| *a == b)
    {
        let mut found = vec![placing.to_string()];
        found.extend(instances[..depth].iter().cloned());
        found.push(reference.leaf.to_string());
        return found;
    }
    match ports.get(net) {
        Some(outer) => vec![(*outer).to_string()],
        None => vec![placing.to_string(), net.to_string()],
    }
}

/// Each device of `dut` placed in `bench`, which places it once, in the
/// order of `flat_devices`, with where each of its terminals' nets is in a
/// simulation of `bench` (operating_point.py's `_flat_devices`), and the
/// instance that places it; refused where `bench` places it otherwise
/// than once.
pub(crate) fn placed_in<'a>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
) -> Result<(Instance, Vec<Found>), Raised> {
    let Under {
        circuit: dut,
        extracted,
    } = dut.into();
    let module = top(bench)?;
    let instances = netlist(module).map_or(&[][..], |found| &found.instances[..]);
    let placed: Vec<&Instance> = instances.iter().filter(|i| i.module == dut.top).collect();
    let [instance] = placed[..] else {
        return Err(refused(format!(
            "the operating point's testbench {} places {} {} times; it is to place it once",
            bench.top,
            dut.top,
            placed.len()
        )));
    };
    // The block's devices as the bench's package holds its modules.
    let walked = signoff_devices::placed(&Package {
        top: dut.top.clone(),
        modules: bench.modules.clone(),
        ..Default::default()
    })?;
    let ports: HashMap<&str, &str> = instance
        .connections
        .iter()
        .map(|c| (c.port.as_str(), c.net.as_str()))
        .collect();
    let found = walked
        .into_iter()
        .map(|placed| Found {
            inside: placed.nets.values().map(|net| inside_of(net)).collect(),
            nets: placed
                .nets
                .iter()
                .map(|(terminal, net)| {
                    let at = where_of(net, &placed.instances, &instance.name, &ports);
                    (terminal.clone(), at)
                })
                .collect(),
            flat: placed.flat,
            device: placed.device,
            instances: placed.instances,
        })
        .collect::<Vec<Found>>();
    let found = match extracted {
        None => found,
        Some(extracted) => extracted
            .units
            .iter()
            .map(|unit| unit_in(unit, &found[unit.device], &instance.name))
            .collect(),
    };
    Ok((instance.clone(), found))
}

/// `unit` of the device that `of` is, placed in the testbench whose instance
/// `placing` places the block: one unit of the device, named by its card
/// (`unit_name`), each terminal at the extraction's node.
fn unit_in(unit: &Unit, of: &Found, placing: &str) -> Found {
    Found {
        flat: unit_name(&of.flat, &unit.card.name),
        device: one_unit(&of.device),
        nets: unit
            .pins
            .iter()
            .map(|(terminal, node)| (terminal.clone(), node_at(node, placing)))
            .collect(),
        instances: of.instances.clone(),
        inside: of.inside.clone(),
    }
}

/// Where the extraction's node `node` is in the testbench, as `where_of` says
/// it of a net: in the instance `placing`, a port's own node too, which a 0 V
/// source joins to the testbench's net that the port is on (`port_meter`).
fn node_at(node: &str, placing: &str) -> Vec<String> {
    vec![placing.to_string(), node.to_string()]
}

/// Of a block extracted from its layout, each port with the net of testbench
/// `bench` that it is on; none of a schematic.
pub(crate) fn port_nets(bench: &Package, dut: Under<'_>) -> Result<Vec<(String, String)>, Raised> {
    if dut.extracted.is_none() {
        return Ok(Vec::new());
    }
    let (placed, _) = placed_in(bench, dut.circuit)?;
    Ok(placed
        .connections
        .into_iter()
        .map(|c| (c.port, c.net))
        .collect())
}

/// The metered testbench's 0 V source of the block's `at`th port, of a block
/// extracted from its layout, whose current, from the testbench's net into the
/// block, is what its units and its wiring take there.
pub(crate) fn port_meter(at: usize) -> String {
    format!("VMETERED_PORT{at}")
}

/// The nets inside the block, each by the path of instances to it in
/// `bench`, "DUT/X1/mid", which the operating point of `bench` probes so
/// that `held_devices` reads them, sorted, each once (operating_point.py's
/// `current_probes`).
pub fn current_probes<'a>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
) -> Result<Vec<String>, Raised> {
    let (_, found) = placed_in(bench, dut)?;
    let probes: BTreeSet<String> = found
        .iter()
        .flat_map(|f| f.nets.iter())
        .filter(|(_, at)| at.len() > 1)
        .map(|(_, at)| at.join("/"))
        .collect();
    Ok(probes.into_iter().collect())
}

/// A module under construction, as the Python's `Netlist` of a testbench
/// holds one: its nets, its devices and its instances, each part's name
/// once, and the modules that its instances place, one of each name.
#[derive(Default)]
struct Testbench {
    nets: BTreeSet<String>,
    names: HashSet<String>,
    devices: Vec<Device>,
    instances: Vec<Instance>,
    modules: Vec<Module>,
}

impl Testbench {
    /// Declares net `name`, as `Netlist.net` does, and gives it back.
    fn net(&mut self, name: String) -> String {
        self.nets.insert(name.clone());
        name
    }

    /// Takes part `name`'s place, refused as `Netlist.place` refuses a part
    /// of a name that isn't a part's, and then one of a name given before.
    fn named(&mut self, name: &str) -> Result<(), Raised> {
        if !names::is_name(name) {
            return Err(refused(format!(
                "invalid part name {}",
                ledare_literals::quoted(name)
            )));
        }
        if !self.names.insert(name.to_string()) {
            return Err(refused(format!("part {name} is placed more than once")));
        }
        Ok(())
    }

    /// Refused as `Netlist.place` refuses part `name` with pins, by their
    /// names in their order, that `nets` doesn't put on a net.
    fn connected(name: &str, pins: &[&str], nets: &HashMap<&str, &str>) -> Result<(), Raised> {
        let unconnected: Vec<&str> = pins
            .iter()
            .copied()
            .filter(|pin| nets.get(pin).is_none_or(|net| net.is_empty()))
            .collect();
        if !unconnected.is_empty() {
            return Err(refused(format!(
                "connection {} of part {name} is not connected",
                unconnected.join(", ")
            )));
        }
        Ok(())
    }

    /// Places `device`, its terminals on their nets, as `Netlist.place`
    /// places a device's part, refused as it refuses its name or a pin on
    /// no net.
    fn device(&mut self, device: Device) -> Result<(), Raised> {
        self.named(&device.name)?;
        let terminals = devices::terminals(&device).map_err(|e| refused(e.0))?;
        let pins: Vec<&str> = terminals.iter().map(|(pin, _)| *pin).collect();
        Self::connected(&device.name, &pins, &terminals.iter().copied().collect())?;
        for (_, net) in terminals {
            self.nets.insert(net.to_string());
        }
        self.devices.push(device);
        Ok(())
    }

    /// Places `instance`, of a module whose closure is `modules`, as
    /// `Netlist.place` places a block: an instance of its module, each of
    /// the module's ports, in their order, on the net that `instance`
    /// connects it to; refused as it refuses its name, a pin that the
    /// module lacks or one on no net, and two different modules of a name.
    fn instance(&mut self, instance: &Instance, modules: Vec<Module>) -> Result<(), Raised> {
        self.named(&instance.name)?;
        let ports: Vec<&str> = modules
            .iter()
            .find(|found| found.name == instance.module)
            .map(|found| found.ports.iter().map(|port| port.name.as_str()).collect())
            .unwrap_or_default();
        // The pins' nets, a later connection of a port in an earlier one's
        // place, as the Python's dict of them.
        let nets: HashMap<&str, &str> = instance
            .connections
            .iter()
            .map(|c| (c.port.as_str(), c.net.as_str()))
            .collect();
        let mut unknown: Vec<&str> = nets
            .keys()
            .copied()
            .filter(|pin| !ports.contains(pin))
            .collect();
        unknown.sort_unstable();
        if !unknown.is_empty() {
            return Err(refused(format!(
                "part {} has no connection {} (its connections are {})",
                instance.name,
                unknown.join(", "),
                ports.join(", ")
            )));
        }
        Self::connected(&instance.name, &ports, &nets)?;
        let placed = Instance {
            name: instance.name.clone(),
            module: instance.module.clone(),
            connections: ports
                .iter()
                .map(|port| Connection {
                    port: (*port).to_string(),
                    net: nets[port].to_string(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        for module in modules {
            match self.modules.iter().find(|found| found.name == module.name) {
                Some(found) if *found != module => {
                    return Err(refused(format!(
                        "two different modules are named {}",
                        module.name
                    )));
                }
                Some(_) => {}
                None => self.modules.push(module),
            }
        }
        for connection in &placed.connections {
            self.nets.insert(connection.net.clone());
        }
        self.instances.push(placed);
        Ok(())
    }

    /// The testbench of ports `ports`, as `Netlist.build` builds it: a
    /// module of kind TESTBENCH, its nets sorted, named `base`, `_` and the
    /// first twelve digits of its content's hash (`canonical.module_hash`),
    /// in a package with the modules that its instances place, canonical
    /// and valid; refused, as `build` refuses it, for a port that no part
    /// is on.
    fn build(self, base: &str, ports: Vec<Port>) -> Result<Package, Raised> {
        let missing: Vec<&str> = ports
            .iter()
            .map(|port| port.name.as_str())
            .filter(|name| !self.nets.contains(*name))
            .collect();
        if !missing.is_empty() {
            return Err(refused(format!(
                "port {} of {base} is not connected to anything: put a pin on it, or state it \
                 no_connect=True",
                missing.join(", ")
            )));
        }
        let module = Module {
            kind: EnumValue::from(module::Kind::TESTBENCH),
            ports,
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: self.nets.into_iter().collect(),
                instances: self.instances,
                devices: self.devices,
                ..Default::default()
            }))),
            ..Default::default()
        };
        let mut package = Package {
            modules: self.modules,
            ..Default::default()
        };
        package.modules.push(module);
        let digest = canonical::module_hash(&package, "").map_err(|e| refused(e.to_string()))?;
        let name = format!("{base}_{}", &digest[..12]);
        for found in &mut package.modules {
            if found.name.is_empty() {
                found.name.clone_from(&name);
            }
        }
        package.top = name;
        let package = canonical::canonicalize(&package).map_err(|e| refused(e.to_string()))?;
        validate::validate(&package).map_err(|e| refused(e.to_string()))?;
        Ok(package)
    }
}

/// The testbench's one port, its ground (`ground(GROUND)`).
fn ground() -> Port {
    Port {
        name: GROUND.to_string(),
        direction: EnumValue::from(port::Direction::INOUT),
        role: EnumValue::from(port::Role::GROUND),
        ..Default::default()
    }
}

/// A source's value, as parts.py's `vsource` and `isource` state it: a DC
/// value and an AC magnitude, at no phase.
fn value(dc: f64, ac: f64) -> SourceValue {
    SourceValue {
        dc,
        ac_magnitude: ac,
        ac_phase_degrees: 0.0,
        ..Default::default()
    }
}

/// The voltage source `name` from `p` to `n` (parts.py's `vsource`).
fn voltage_source(name: String, value: SourceValue, p: &str, n: &str) -> Device {
    Device {
        name,
        kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
            p: p.to_string(),
            n: n.to_string(),
            value: MessageField::some(value),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A copy of `device` named `name`, each terminal on its net of `nets`
/// (operating_point.py's `_Copy`).
fn copy(name: &str, device: &Device, nets: &BTreeMap<String, String>) -> Result<Device, Raised> {
    let kind = device.kind.clone().ok_or_else(|| {
        refused(format!(
            "device {} has no kind",
            ledare_literals::quoted(&device.name)
        ))
    })?;
    devices::placed(name, kind, nets).map_err(|e| Raised::key(&e.0))
}

/// A copy of each device of `dut`, which testbench `bench` places once,
/// each terminal held by a voltage source, `V<k>_<terminal>` from its net
/// `n<k>_<terminal>` to ground, at the voltage that `point`, the operating
/// point of `bench` probed at `current_probes`, gives the terminal's net:
/// each `D<k>`, in the order of `flat_devices` (operating_point.py's
/// `held_devices`), a device drawing the same current at the same voltages.
pub fn held_devices<'a>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
    point: &Analysis,
) -> Result<Package, Raised> {
    let dut = dut.into();
    let (_, found) = placed_in(bench, dut)?;
    let mut held = Testbench::default();
    let mut cards = UnitModules::default();
    for (k, placed) in found.iter().enumerate() {
        let mut nets = BTreeMap::new();
        for (terminal, at) in &placed.nets {
            let net = held.net(format!("n{k}_{terminal}"));
            // The extraction's nodes are the testbench's own (`metered`).
            let volts = if dut.extracted.is_some() {
                point.scalar_v(&flat_net(at), &[])?
            } else {
                let (inner, inside) = at.split_last().expect("a net at least");
                point.scalar_v(inner, inside)?
            };
            held.device(voltage_source(
                format!("V{k}_{terminal}"),
                value(volts, 0.0),
                &net,
                GROUND,
            ))?;
            nets.insert(terminal.clone(), net);
        }
        let name = format!("D{k}");
        match dut.extracted {
            Some(extracted) => cards.place(&mut held, &name, &extracted.units[k], &nets)?,
            None => held.device(copy(&name, &placed.device, &nets)?)?,
        }
    }
    held.build("currents", vec![ground()])
}

/// The modules of the units that a testbench places, one of each card but for
/// its name and its nets.
#[derive(Default)]
struct UnitModules {
    cards: Vec<Card>,
}

/// The pin of a unit's module that its card's pin `at` is on.
fn pin(at: usize) -> String {
    format!("t{at}")
}

/// A port of a module of cards.
fn plain_port(name: String) -> Port {
    Port {
        name,
        direction: EnumValue::from(port::Direction::INOUT),
        ..Default::default()
    }
}

impl UnitModules {
    /// Places `unit` in `bench` as `name`, the terminal of each of its pins on
    /// its net of `nets`: an instance of its card's module.
    fn place(
        &mut self,
        bench: &mut Testbench,
        name: &str,
        unit: &Unit,
        nets: &BTreeMap<String, String>,
    ) -> Result<(), Raised> {
        let mut card = unit.card.clone();
        card.name = CARD.to_string();
        if let Some(Element::Device(device)) = &mut card.element {
            for (at, net) in device.nets.iter_mut().enumerate() {
                *net = pin(at);
            }
        }
        let at = self.cards.iter().position(|found| *found == card);
        let at = at.unwrap_or_else(|| {
            self.cards.push(card.clone());
            self.cards.len() - 1
        });
        let module = Module {
            name: format!("{UNIT_MODULE}{at}"),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: (0..unit.pins.len()).map(|at| plain_port(pin(at))).collect(),
            body: Some(module::Body::Cards(Box::new(Cards {
                cards: vec![card],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let instance = Instance {
            name: name.to_string(),
            module: module.name.clone(),
            connections: unit
                .pins
                .iter()
                .enumerate()
                .map(|(at, (terminal, _))| Connection {
                    port: pin(at),
                    net: nets[terminal].clone(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        bench.instance(&instance, vec![module])
    }
}

/// What the name of a unit's module starts with.
const UNIT_MODULE: &str = "ledare_unit_";

/// The instance `placing` of what is left of `extracted` without its units,
/// each of its `nodes` a port of it, on the net
/// that `at` gives the node.
fn rest(
    extracted: &Extraction,
    placing: &str,
    at: impl Fn(&str) -> String,
) -> Result<(Instance, Module), Raised> {
    let ports: BTreeMap<&str, String> = extracted
        .nodes()
        .into_iter()
        .enumerate()
        .map(|(at, node)| (node, format!("ledare_node_{at}")))
        .collect();
    let mut module = extracted.rest.clone();
    let Some(module::Body::Cards(cards)) = &mut module.body else {
        return Err(refused(format!("{} has no cards", module.name)));
    };
    for card in &mut cards.cards {
        let nets = match &mut card.element {
            Some(Element::Device(device)) => &mut device.nets,
            Some(Element::Resistor(ideal) | Element::Capacitor(ideal)) => &mut ideal.nets,
            None => continue,
        };
        for net in nets {
            if let Some(port) = ports.get(net.as_str()) {
                net.clone_from(port);
            }
        }
    }
    module.ports = ports.values().cloned().map(plain_port).collect();
    let instance = Instance {
        name: placing.to_string(),
        module: module.name.clone(),
        connections: ports
            .iter()
            .map(|(node, port)| Connection {
                port: port.clone(),
                net: at(node),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    Ok((instance, module))
}

/// Which of the PDK's passive kinds `bench` places, a testbench of `dut`'s
/// (`devices::pdk_passive_kinds`): of a module of the extraction's cards,
/// those among them.
pub fn passive_kinds(bench: &Package, dut: Under<'_>) -> PassiveKinds {
    bench
        .modules
        .iter()
        .map(|module| match dut.extracted {
            Some(found)
                if module.name == found.rest.name || module.name.starts_with(UNIT_MODULE) =>
            {
                found.passives
            }
            _ => module_passive_kinds(module),
        })
        .fold(PassiveKinds::NONE, PassiveKinds::union)
}

/// What the netlister reads of the modules of cards that `bench` places of
/// `extracted`: the scale of their fingers' stress, where the extraction has
/// one.
pub fn annotated_cards(bench: &Package, dut: Under<'_>) -> Vec<compile::Annotated> {
    let Some(scale) = dut.extracted.and_then(|found| found.stress_scale) else {
        return Vec::new();
    };
    bench
        .modules
        .iter()
        .filter(|module| matches!(module.body, Some(module::Body::Cards(_))))
        .map(|module| compile::Annotated {
            module: module.name.clone(),
            stress_scale: Some(scale),
            ..Default::default()
        })
        .collect()
}

/// Which devices of `dut` [`metered_with_mode`] isolates through 0 V sources
/// so their terminal currents are saved in an activity's transient.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Metering {
    /// Every device of `dut` (needed by layout-level electromigration).
    #[default]
    All,
    /// Only PDK resistors (enough for `circuit_mode` checks: `voltages`,
    /// `diode_bias`, `hot_carriers`, `resistor_currents`, and
    /// `preferred_resistor_currents`).
    ResistorsOnly,
    /// None: the operating point of an extraction, whose nodes are the
    /// testbench's own.
    None,
}

impl Metering {
    /// Whether `device` receives 0 V terminal meters under this mode.
    pub fn meters(self, device: &Device) -> bool {
        match self {
            Metering::All => true,
            Metering::ResistorsOnly => matches!(device.kind, Some(device::Kind::PdkResistor(_))),
            Metering::None => false,
        }
    }
}

/// The result of [`metered_with_mode`]: the transformed testbench package,
/// the synthetic device-side meter nets (`metered<k>_<terminal>`) that callers
/// can omit from deck saves (`Simulation.unsaved_nets`), and whether any 0 V
/// meter source was inserted (`has_meters`, which determines whether the
/// transient needs SPARSE rather than KLU).
#[derive(Clone, Debug, PartialEq)]
pub struct Metered {
    pub package: Package,
    pub unsaved_nets: Vec<String>,
    pub has_meters: bool,
    /// The path in the testbench of each MOSFET of the block that it places,
    /// whose channel's current a simulation of it keeps.
    pub mosfets: Vec<Vec<String>>,
}

/// A copy of testbench `bench`, which places `dut` once, with `dut`'s
/// devices placed in it instead, at every level of its hierarchy: each
/// `METERED<k>`, in the order of `flat_devices`, each terminal joined to
/// its net through a 0 V source, `VMETERED<k>_<terminal>`, from the net to
/// the terminal, whose current ngspice saves, as it does every source of a
/// testbench; a net inside `dut` is the testbench's net of its path,
/// "DUT.X1.mid" (operating_point.py's `metered`). The bench's own devices
/// are copied as they are, of every kind, so that a fixture's switch is
/// the metered deck's too. Its ports are the bench's, by their names,
/// directions and roles. Refused as the Python
/// refuses it, in its order: a part of the bench that `Netlist.place`
/// refuses, as it copies the bench's devices and then its instances; a net
/// of `bench` named as one inside `dut`, which the copy would join; and a
/// name that it would give twice.
pub fn metered<'a>(bench: &Package, dut: impl Into<Under<'a>>) -> Result<Package, Raised> {
    metered_with_mode(bench, dut, Metering::All).map(|found| found.package)
}

/// Like [`metered`], also returning the synthetic device-side meter nets
/// (`metered<k>_<terminal>`) added to the testbench so callers can omit them
/// from deck saves (`Simulation.unsaved_nets`) and read each terminal's
/// voltage from its circuit net (`flat_net`) instead.
pub fn metered_with_unsaved<'a>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
) -> Result<(Package, Vec<String>), Raised> {
    let found = metered_with_mode(bench, dut, Metering::All)?;
    Ok((found.package, found.unsaved_nets))
}

/// Like [`metered_with_unsaved`], inserting 0 V terminal meters only on the
/// devices selected by `mode`. Devices not selected by `mode` are still placed
/// flat as `METERED<k>` (preserving `flat_devices` numbering for channel
/// currents and terminal voltages), connected directly to their circuit nets
/// (`flat_net`) with no 0 V sources or synthetic meter nets.
pub fn metered_with_mode<'a>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
    mode: Metering,
) -> Result<Metered, Raised> {
    let dut = dut.into();
    let (placed, found) = placed_in(bench, dut)?;
    let module = top(bench)?;
    let empty = Netlist::default();
    let own = netlist(module).unwrap_or(&empty);
    let mut copied = Testbench::default();
    for net in &own.nets {
        copied.net(net.clone());
    }
    for device in &own.devices {
        copied.device(device.clone())?;
    }
    for instance in own.instances.iter().filter(|i| i.name != placed.name) {
        let closure = canonical::closure(bench, &instance.module).map_err(|e| refused(e.0))?;
        copied.instance(instance, closure.modules)?;
    }
    let inner: BTreeSet<String> = found
        .iter()
        .flat_map(|f| f.nets.iter())
        .filter(|(_, at)| at.len() > 1)
        .map(|(_, at)| flat_net(at))
        .collect();
    let named: HashSet<&str> = own.nets.iter().map(String::as_str).collect();
    let grounds: HashSet<&str> = module
        .ports
        .iter()
        .filter(|p| p.role.as_known() == Some(port::Role::GROUND))
        .map(|p| p.name.as_str())
        .collect();
    let clashes: Vec<&str> = inner
        .iter()
        .map(String::as_str)
        .filter(|net| named.contains(net))
        .collect();
    if !clashes.is_empty() {
        return Err(refused(format!(
            "{} has nets named as nets inside {}, {}, which the metered copy would join",
            bench.top,
            placed.name,
            clashes.join(", ")
        )));
    }
    let mut cards = UnitModules::default();
    if let Some(extracted) = dut.extracted {
        let ports: HashMap<&str, &str> = placed
            .connections
            .iter()
            .map(|c| (c.port.as_str(), c.net.as_str()))
            .collect();
        let (instance, module) = rest(extracted, &placed.name, |node| {
            flat_net(&node_at(node, &placed.name))
        })?;
        copied.instance(&instance, vec![module])?;
        for (at, port) in extracted.rest.ports.iter().enumerate() {
            let outer = ports.get(port.name.as_str()).ok_or_else(|| {
                refused(format!(
                    "{} doesn't connect the extraction's port {}",
                    bench.top, port.name
                ))
            })?;
            copied.device(voltage_source(
                port_meter(at),
                value(0.0, 0.0),
                outer,
                &flat_net(&node_at(&port.name, &placed.name)),
            ))?;
        }
    }
    let mut unsaved = Vec::new();
    let mut has_meters = false;
    let mut mosfets = Vec::new();
    for (k, device) in found.iter().enumerate() {
        let mut nets = BTreeMap::new();
        if mode.meters(&device.device) {
            for (terminal, at) in &device.nets {
                has_meters = true;
                let net = copied.net(format!("metered{k}_{terminal}"));
                if !named.contains(net.as_str()) && !grounds.contains(net.as_str()) {
                    unsaved.push(net.clone());
                }
                copied.device(voltage_source(
                    meter(k, terminal),
                    value(0.0, 0.0),
                    &flat_net(at),
                    &net,
                ))?;
                nets.insert(terminal.clone(), net);
            }
        } else {
            for (terminal, at) in &device.nets {
                nets.insert(terminal.clone(), flat_net(at));
            }
        }
        let name = format!("METERED{k}");
        let mosfet = matches!(device.device.kind, Some(device::Kind::Mosfet(_)));
        match dut.extracted {
            Some(extracted) => {
                cards.place(&mut copied, &name, &extracted.units[k], &nets)?;
                if mosfet {
                    mosfets.push(vec![name, CARD.to_string()]);
                }
            }
            None => {
                copied.device(copy(&name, &device.device, &nets)?)?;
                if mosfet {
                    mosfets.push(vec![name]);
                }
            }
        }
    }
    let ports = module
        .ports
        .iter()
        .map(|p| Port {
            name: p.name.clone(),
            direction: p.direction,
            role: p.role,
            ..Default::default()
        })
        .collect();
    Ok(Metered {
        package: copied.build("metered", ports)?,
        unsaved_nets: unsaved,
        has_meters,
        mosfets,
    })
}

/// The net of the metered testbench where a terminal's net is, `at`, as
/// `Found.nets` gives it: a net of the testbench, "iin", or of a net inside
/// the block, the testbench's net of its path, "DUT.X1.mid".
pub(crate) fn flat_net(at: &[String]) -> String {
    at.join(".")
}

/// The metered testbench's 0 V source of the `k`th device's `terminal`,
/// `VMETERED<k>_<terminal>`, whose current, from p, the net, through it to
/// n, the terminal, is the current into the terminal.
pub(crate) fn meter(k: usize, terminal: &str) -> String {
    format!("VMETERED{k}_{terminal}")
}

/// What a simulation of the metered testbench (`metered`) keeps of a path:
/// the voltage of its own net (`Net`), or the current through its own
/// voltage source (`Source`), each by its name in the testbench, which the
/// stage's index binds to the vector of the simulation's plot
/// (index.proto's `Bindings.nets` and `Bindings.sources`).
#[derive(Clone, Debug, PartialEq)]
pub enum MeteredVector {
    Net(String),
    Source(String),
    /// The voltage at a device's terminal or an instance's port: of the
    /// testbench's net that it is on (proposals/done/names_and_terminals.md,
    /// step 5).
    Reading(String),
    /// The currents through several sources, each unit's of a device of an
    /// extraction, whose sum is the current into the device's terminal.
    Sources(Vec<String>),
    /// The mean of the voltages of the testbench's nets, each with its weight:
    /// of a terminal of a device of an extraction, its units'; of a port of an
    /// instance, its points'.
    Mean(Vec<(String, f64)>),
}

/// A path of the testbench into the block, as a look writes it, and the
/// vector of a simulation of the metered testbench that is it.
#[derive(Clone, Debug, PartialEq)]
pub struct MeteredPath {
    pub path: String,
    pub vector: MeteredVector,
}

/// Of `metered(bench, dut)`, the vector of each path into the block that
/// its simulation keeps: of each net that the block's devices connect, by
/// the instance that places the block and the net's path inside it,
/// "DUT/tail", "DUT/X1/mid", its voltage, the testbench's net of a net
/// inside the block, "DUT.X1.mid", or the net that a port of the block is
/// on, which may be the testbench's ground; then of each terminal of each
/// device of the block, by the instance that places the block, the
/// instances inside it that place the device, its name and the terminal,
/// "DUT/M1.d", "DUT/X1/M3.d", the current into the terminal, its 0 V
/// source's. The nets sorted by their paths, each once, a net by the path
/// of the module that holds it, as the crate `signoff_devices` names it, so
/// that a port of an instance inside the block is the net that it is on;
/// the terminals in the order of `flat_devices`, each device's in its
/// card's order. Refused where `bench` places `dut` otherwise than once.
pub fn metered_paths<'a>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
) -> Result<Vec<MeteredPath>, Raised> {
    metered_paths_with_mode(bench, dut, Metering::All)
}

/// Like [`metered_paths`], publishing `MeteredVector::Source` entries only for
/// devices that [`metered_with_mode`] meters under `mode`, while still
/// publishing every net (`Net`) and terminal/pin voltage (`Reading`).
pub fn metered_paths_with_mode<'a>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
    mode: Metering,
) -> Result<Vec<MeteredPath>, Raised> {
    let Under {
        circuit: dut,
        extracted,
    } = dut.into();
    if let Some(extracted) = extracted {
        return extracted_paths(bench, dut, extracted, mode);
    }
    let (placed, found) = placed_in(bench, dut)?;
    let mut nets: BTreeMap<String, String> = BTreeMap::new();
    for device in &found {
        for ((_, at), inside) in device.nets.iter().zip(&device.inside) {
            let path = std::iter::once(placed.name.as_str())
                .chain(inside.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join("/");
            nets.insert(path, flat_net(at));
        }
    }
    let mut paths: Vec<MeteredPath> = nets
        .into_iter()
        .map(|(path, net)| MeteredPath {
            path,
            vector: MeteredVector::Net(net),
        })
        .collect();
    for (k, device) in found.iter().enumerate() {
        if !mode.meters(&device.device) {
            continue;
        }
        let mut named = vec![placed.name.as_str()];
        named.extend(device.instances.iter().map(String::as_str));
        named.push(&device.device.name);
        let named = named.join("/");
        for (terminal, _) in &device.nets {
            paths.push(MeteredPath {
                path: format!("{named}.{terminal}"),
                vector: MeteredVector::Source(meter(k, terminal)),
            });
        }
    }
    // The voltage at each terminal but a body, of the net that it is on,
    // the device's terminals in the order of its meters'; then at each pin of
    // each instance inside the block, by the reading's walk of `bench`, sorted
    // by their paths (proposals/done/names_and_terminals.md, step 5).
    for device in &found {
        let mut named = vec![placed.name.as_str()];
        named.extend(device.instances.iter().map(String::as_str));
        named.push(&device.device.name);
        let named = named.join("/");
        for (terminal, at) in &device.nets {
            if is_body(&device.device, terminal) {
                continue;
            }
            paths.push(MeteredPath {
                path: format!("{named}.{terminal}"),
                vector: MeteredVector::Reading(flat_net(at)),
            });
        }
    }
    let ground = top(bench)?
        .ports
        .iter()
        .find(|found| found.role.as_known() == Some(port::Role::GROUND))
        .map(|found| found.name.clone())
        .unwrap_or_default();
    let mut pins: BTreeMap<String, String> = BTreeMap::new();
    for path in instance_pins(bench, &dut.top, &placed.name)? {
        // A pin that the walk refuses, as of a port that no connection
        // joins, is published not, which a look then refuses by its path.
        let Ok(reading) = sim_compile_reading::reading_with(bench, |_| None, &path, |_| Ok(None))
        else {
            continue;
        };
        let net = match reading.terms.first().and_then(|term| term.node.as_ref()) {
            Some(node) => node
                .inside
                .iter()
                .map(String::as_str)
                .chain(std::iter::once(node.node.as_str()))
                .collect::<Vec<_>>()
                .join("."),
            None => ground.clone(),
        };
        pins.insert(path, net);
    }
    paths.extend(pins.into_iter().map(|(path, net)| MeteredPath {
        path,
        vector: MeteredVector::Reading(net),
    }));
    Ok(paths)
}

/// As [`metered_paths_with_mode`], of the metered copy of a testbench that
/// places the extraction `extracted` of `dut`: each net of the schematic that
/// the extraction has by its name; the current into each terminal of each
/// device, of its units'; the voltage at it, their mean; and that at each port
/// of each instance, as the extraction places its points.
fn extracted_paths(
    bench: &Package,
    dut: &Package,
    extracted: &Extraction,
    mode: Metering,
) -> Result<Vec<MeteredPath>, Raised> {
    let (placed, found) = placed_in(bench, dut)?;
    let net = |node: &str| flat_net(&node_at(node, &placed.name));
    let nodes = extracted.nodes();
    let mut nets: BTreeMap<String, String> = BTreeMap::new();
    for inside in found.iter().flat_map(|device| &device.inside) {
        let node = extraction_name(inside);
        if nodes.contains(node.as_str()) {
            nets.insert(format!("{}/{}", placed.name, inside.join("/")), net(&node));
        }
    }
    let mut paths: Vec<MeteredPath> = nets
        .into_iter()
        .map(|(path, net)| MeteredPath {
            path,
            vector: MeteredVector::Net(net),
        })
        .collect();
    let mut voltages = Vec::new();
    for (at, device) in found.iter().enumerate() {
        let units: Vec<(usize, &Unit)> = extracted
            .units
            .iter()
            .enumerate()
            .filter(|(_, unit)| unit.device == at)
            .collect();
        let mut named = vec![placed.name.as_str()];
        named.extend(device.instances.iter().map(String::as_str));
        named.push(&device.device.name);
        let named = named.join("/");
        for (terminal, _) in &device.nets {
            let path = format!("{named}.{terminal}");
            if mode.meters(&device.device) {
                paths.push(MeteredPath {
                    path: path.clone(),
                    vector: MeteredVector::Sources(
                        units.iter().map(|(k, _)| meter(*k, terminal)).collect(),
                    ),
                });
            }
            if is_body(&device.device, terminal) || units.is_empty() {
                continue;
            }
            let weight = 1.0 / units.len() as f64;
            let terms = units
                .iter()
                .flat_map(|(_, unit)| unit.pins.iter())
                .filter(|(pin, _)| pin == terminal)
                .map(|(_, node)| (net(node), weight))
                .collect();
            voltages.push(MeteredPath {
                path,
                vector: MeteredVector::Mean(terms),
            });
        }
    }
    paths.extend(voltages);
    let mut pins: BTreeMap<String, Vec<(String, f64)>> = BTreeMap::new();
    for pin in &extracted.pins {
        let bound = pin.points.iter().filter(|point| !point.nodes.is_empty());
        let points = bound.clone().count();
        let terms: Vec<(String, f64)> = bound
            .flat_map(|point| &point.nodes)
            .map(|read| (net(&read.node), read.weight / points as f64))
            .collect();
        if !terms.is_empty() {
            let path = circuit_references::connection(&pin.instance, &pin.pin);
            pins.insert(format!("{}/{path}", placed.name), terms);
        }
    }
    paths.extend(pins.into_iter().map(|(path, terms)| MeteredPath {
        path,
        vector: MeteredVector::Mean(terms),
    }));
    Ok(paths)
}

/// The name that an extraction gives the net at `inside`, its path inside the
/// block: `XX1.XX3.mid` of `["X1", "X3", "mid"]`.
fn extraction_name(inside: &[String]) -> String {
    let (net, instances) = inside.split_last().expect("a net at least");
    instances.iter().rev().fold(net.clone(), |name, instance| {
        net_names::inside(instance, &name)
    })
}

/// Whether `terminal` of `device` is its body, which no reading takes: a
/// MOSFET's `b`, a PDK resistor's `body`.
fn is_body(device: &Device, terminal: &str) -> bool {
    match &device.kind {
        Some(device::Kind::Mosfet(_)) => terminal == "b",
        Some(device::Kind::PdkResistor(_)) => terminal == "body",
        Some(
            device::Kind::PdkCapacitor(_)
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
        | None => false,
    }
}

/// The path of each pin of each instance inside `dut`, the module of
/// `bench` that its instance `placing` places, at any depth, as a look writes
/// one, `DUT/X1.out`, `DUT/X1/X3.i`, in the order of the walk.
fn instance_pins(bench: &Package, dut: &str, placing: &str) -> Result<Vec<String>, Raised> {
    let modules: HashMap<&str, &Module> = bench
        .modules
        .iter()
        .map(|module| (module.name.as_str(), module))
        .collect();
    let mut found = Vec::new();
    // Each module to walk, and the path of instances to it; a hierarchy that
    // instantiates itself the block's walk has refused (`placed_in`).
    let mut stack: Vec<(&str, Vec<String>)> = vec![(dut, vec![placing.to_string()])];
    while let Some((name, path)) = stack.pop() {
        let module = modules.get(name).ok_or_else(|| Raised::key(name))?;
        for instance in netlist(module).map_or(&[][..], |found| &found.instances[..]) {
            let inner = modules
                .get(instance.module.as_str())
                .ok_or_else(|| Raised::key(&instance.module))?;
            for port in &inner.ports {
                found.push(circuit_references::join(
                    path.iter().map(String::as_str).chain(std::iter::once(
                        circuit_references::connection(&instance.name, &port.name).as_str(),
                    )),
                ));
            }
            let mut deeper = path.clone();
            deeper.push(instance.name.clone());
            stack.push((instance.module.as_str(), deeper));
        }
    }
    Ok(found)
}

/// The same pair of diode-connected unit fingers for every sample: `M1`
/// and `M2`, each a finger of `unit`'s cell, finger width and length, its
/// gate and drain on its own net, `g1` and `g2`, its source and bulk on
/// ground, each fed `amperes` by `I1` and `I2`, into an NMOS's drain, out
/// of another's (operating_point.py's `unit_bench`).
pub fn unit_bench(unit: &Mosfet, amperes: f64) -> Result<Package, Raised> {
    let mut units = Testbench::default();
    for k in 1..=2 {
        let gate = units.net(format!("g{k}"));
        units.device(Device {
            name: format!("M{k}"),
            kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                d: gate.clone(),
                g: gate.clone(),
                s: GROUND.to_string(),
                b: GROUND.to_string(),
                cell: unit.cell.clone(),
                device_class: unit.device_class.clone(),
                polarity: unit.polarity,
                finger_width_nm: unit.finger_width_nm,
                length_nm: unit.length_nm,
                fingers: 1,
                multiplier: 1,
                ..Default::default()
            }))),
            ..Default::default()
        })?;
        // A source's current flows from p through it to n.
        let (p, n) = if unit.polarity == EnumValue::from(Polarity::NMOS) {
            (GROUND, gate.as_str())
        } else {
            (gate.as_str(), GROUND)
        };
        units.device(Device {
            name: format!("I{k}"),
            kind: Some(device::Kind::CurrentSource(Box::new(CurrentSource {
                p: p.to_string(),
                n: n.to_string(),
                value: MessageField::some(value(amperes, 0.0)),
                ..Default::default()
            }))),
            ..Default::default()
        })?;
    }
    units.build("units", vec![ground()])
}

/// The kind of `unit`, a resistor's or a capacitor's of the PDK, the
/// kinds whose units the calibration compares; refused, as the Python
/// refuses it, for a device of no kind, and for one of another kind.
fn passive_kind(unit: &Device) -> Result<Kind, Raised> {
    let kind = devices::kind(unit).ok_or_else(|| {
        refused(format!(
            "device {} has no kind",
            ledare_literals::quoted(&unit.name)
        ))
    })?;
    match kind {
        Kind::PdkResistor | Kind::PdkCapacitor => Ok(kind),
        Kind::Mosfet
        | Kind::PdkDiode
        | Kind::IdealResistor
        | Kind::IdealCapacitor
        | Kind::IdealInductor
        | Kind::VoltageSource
        | Kind::CurrentSource
        | Kind::Vcvs
        | Kind::Vccs
        | Kind::Switch => Err(refused(format!("{} has no units to compare", kind.name()))),
    }
}

/// Two units of `unit`, a resistor or a capacitor of multiplier 1
/// (mirror.py's `unit_of`), `U1` and `U2`, each from its own net, `n1` and
/// `n2`, to ground, its body on ground, each driven by a source of 1 V,
/// `V1` and `V2`: at DC for a resistor, AC for a capacitor
/// (operating_point.py's `passive_bench`). A kind without two ends fails
/// the Python's assertion before its kind is refused.
pub fn passive_bench(unit: &Device) -> Result<Package, Raised> {
    if let Some(kind) = devices::kind(unit)
        && devices::facts(kind).ends.is_none()
    {
        return Err(Raised::new(
            Class::AssertionError,
            format!("{} has two ends", kind.name()),
        ));
    }
    let kind = passive_kind(unit)?;
    let facts = devices::facts(kind);
    let (end, _) = facts.ends.expect("a resistor's and a capacitor's ends");
    let mut units = Testbench::default();
    for k in 1..=2 {
        let top = units.net(format!("n{k}"));
        let mut nets: BTreeMap<String, String> = facts
            .terminals
            .iter()
            .map(|terminal| (terminal.to_string(), GROUND.to_string()))
            .collect();
        nets.insert(end.to_string(), top.clone());
        let source = match kind {
            Kind::PdkResistor => value(1.0, 0.0),
            _ => value(0.0, 1.0),
        };
        units.device(voltage_source(format!("V{k}"), source, &top, GROUND))?;
        units.device(copy(&format!("U{k}"), unit, &nets)?)?;
    }
    units.build("passive_units", vec![ground()])
}

/// The analysis of `passive_bench(unit)`: an operating point of resistors,
/// an AC analysis at one frequency, `FREQUENCY_HZ`, of capacitors, as the
/// deck compiler takes them (operating_point.py's `passive_analyses`, as
/// protocol.py's `_analysis_proto` gives each).
pub fn passive_analyses(unit: &Device) -> Result<Vec<compile::Analysis>, Raised> {
    let hertz = || {
        MessageField::some(Quantity {
            value: Some(FREQUENCY_HZ),
            unit: Some("Hz".to_string()),
            ..Default::default()
        })
    };
    let kind = match passive_kind(unit)? {
        Kind::PdkResistor => compile::analysis::Kind::Op(Box::default()),
        _ => compile::analysis::Kind::Ac(Box::new(compile::Ac {
            start: hertz(),
            stop: hertz(),
            points_per_decade: 1,
            ..Default::default()
        })),
    };
    Ok(vec![compile::Analysis {
        kind: Some(kind),
        ..Default::default()
    }])
}

#[cfg(test)]
#[path = "transform_tests.rs"]
mod tests;
