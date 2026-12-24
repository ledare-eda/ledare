// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the finish replays of schematic.py's `Netlist`: a module under
//! construction, its parts placed on named nets, with `place`'s checks;
//! its intents added; and `build`, which holds the nets to `_check_nets`'
//! rule, names the module by its content's hash, and gives the package
//! canonical and validated.
//!
//! Its words are `Netlist`'s, but for the hint of a drawing's label and the
//! nearest net that `difflib` finds, which a script meets only in declarations
//! that aren't the host's, as the host checks the nets' rule first and names
//! the nearest net itself (proposals/done/procedural_schematics.md, "Errors in
//! Rust"). A module is always manufacturable, as a script's is, and nets come
//! only from the connections placed on them: `net()`, by which a drawing states
//! a net that no connection is on, has no copy, so neither has `_check_nets`'
//! net that connects no connection, nor its port that connects none, which
//! `build` refuses before, as connected to nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use circuit::{canonical, devices, names, validate};
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Module, Netlist as Body, Package, Port, device, module,
};
use declarations_rust_proto::ledare::procedural::DeclaredPort;
use ledare_literals::quoted;

use crate::intents::Sourced;

/// Why a part wasn't placed or the module wasn't built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The script's error, in `Netlist`'s words or validation's: at the
    /// part's place for a part that can't be placed, and at no place for
    /// the module.
    Script(String),
    /// A child or a module that the build never gives: a child whose
    /// package lacks its top module, or a package that the library fails
    /// on, with [`circuit::Missing`] or [`circuit::Unsupported`], which a
    /// package of the build's children never is.
    Caller(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Script(words) | Refused::Caller(words) => f.write_str(words),
        }
    }
}

impl std::error::Error for Refused {}

/// What a connection is connected to, as `Netlist.place` takes it: a net, or
/// `no_connect()`, a net of its own, named by the name given, or by its part
/// and connection, `XL.b`, where the name is empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Connected {
    /// A net, by its name; an empty name connects nothing.
    Net(String),
    /// `no_connect(name)`, or `no_connect()` for an empty name.
    Open(String),
}

/// The module under construction, as `Netlist` holds it: its nets, its devices
/// and instances in the order placed, the modules of the children that it
/// places, by name in the order of their first placing, its intents in the
/// order added, and the connections on each net.
#[derive(Clone, Debug, Default)]
pub struct Netlist {
    /// Every net that a connection is on.
    nets: BTreeSet<String>,
    devices: Vec<Device>,
    instances: Vec<Instance>,
    /// The children's modules, each name once, where it first came, with
    /// its last module, as `_modules`, a dict, holds them.
    modules: Vec<Module>,
    intents: Vec<circuit_rust_proto::ledare::Intent>,
    /// The parts placed, by name.
    names: BTreeSet<String>,
    /// The connections on each net, as (part, connection), in the order placed.
    connections: BTreeMap<String, Vec<(String, String)>>,
    /// The nets of the connections left open: how each was stated,
    /// `no_connect()`, and its part and connection, the last for a net that
    /// several connections open.
    open: BTreeMap<String, (String, String, String)>,
}

impl Netlist {
    /// Places the device `name` of `kind`, whose terminals' nets
    /// [`devices::placed`] sets, each connection on its net of `connections`, as
    /// `place` places a `DevicePart`.
    pub fn place_device(
        &mut self,
        name: &str,
        kind: device::Kind,
        connections: &BTreeMap<String, Connected>,
    ) -> Result<(), Refused> {
        self.check_name(name)?;
        let facts = devices::facts(devices::Kind::of(&kind));
        let resolved = self.connect(name, facts.terminals, facts.ideal, connections)?;
        // Every terminal is on its net, as `connect` holds.
        let device = devices::placed(name, kind, &resolved)
            .map_err(|missing| Refused::Caller(missing.to_string()))?;
        self.devices.push(device);
        Ok(())
    }

    /// Places the module of `child`, its top, as the instance `name`, each
    /// of its ports on its net of `connections`, and adds the child's modules, as
    /// `place` places a `Block`: its ports are those of the first module of
    /// its top's name, as `Block.module` finds it, and it is ideal where
    /// that module isn't manufacturable. Refuses, as its caller's, a child
    /// whose package lacks its top, on which `Block.connections` raises a
    /// `StopIteration`.
    pub fn place_instance(
        &mut self,
        name: &str,
        child: &Package,
        connections: &BTreeMap<String, Connected>,
    ) -> Result<(), Refused> {
        self.check_name(name)?;
        let Some(top) = child.modules.iter().find(|module| module.name == child.top) else {
            return Err(Refused::Caller(format!(
                "the child that {name} places has no module {}, its top; it is no circuit of the \
                 build's",
                quoted(&child.top)
            )));
        };
        let ports: Vec<&str> = top.ports.iter().map(|port| port.name.as_str()).collect();
        let ideal = top.kind != module::Kind::MANUFACTURABLE;
        let resolved = self.connect(name, &ports, ideal, connections)?;
        for module in &child.modules {
            match self
                .modules
                .iter_mut()
                .find(|known| known.name == module.name)
            {
                Some(known) if known != module => {
                    return Err(Refused::Script(format!(
                        "two different modules are named {}",
                        module.name
                    )));
                }
                Some(known) => known.clone_from(module),
                None => self.modules.push(module.clone()),
            }
        }
        self.instances.push(Instance {
            name: name.to_string(),
            module: child.top.clone(),
            connections: ports
                .iter()
                .filter_map(|port| {
                    resolved.get(*port).map(|net| Connection {
                        port: port.to_string(),
                        net: net.clone(),
                        ..Default::default()
                    })
                })
                .collect(),
            ..Default::default()
        });
        Ok(())
    }

    /// Adds the intents of `sourced`, in their order, as `add_intents`
    /// adds a declaration's expansion: the canonical form merges them.
    pub fn add_intents(&mut self, sourced: &[Sourced]) {
        self.intents
            .extend(sourced.iter().map(|sourced| sourced.intent.clone()));
    }

    /// The package of the module whose ports are `ports`, in their order,
    /// and of the children's modules, as `Netlist.build` makes it: its
    /// ports each on a net, or stated `no_connect`, and its nets held to
    /// the nets' rule; the module named `<base>_` and the first 12 of the
    /// hex of its content's hash, of a package of the children's modules
    /// and the module, named `""`, its top `""`; then renamed, the top,
    /// canonical and validated.
    ///
    /// Refuses ports and nets that break the rule, and a package that
    /// validation refuses, as the script's errors at no place; and, as its
    /// caller's, a package that the library fails on.
    pub fn build(self, base: &str, ports: &[DeclaredPort]) -> Result<Package, Refused> {
        let missing: Vec<&str> = ports
            .iter()
            .filter(|declared| !declared.no_connect && !self.nets.contains(&declared.port.name))
            .map(|declared| declared.port.name.as_str())
            .collect();
        if !missing.is_empty() {
            return Err(Refused::Script(format!(
                "port {} of {base} is not connected to anything",
                missing.join(", ")
            )));
        }
        self.check_nets(base, ports)?;
        let mut nets = self.nets;
        nets.extend(
            ports
                .iter()
                .filter(|declared| declared.no_connect)
                .map(|declared| declared.port.name.clone()),
        );
        let module = Module {
            kind: module::Kind::MANUFACTURABLE.into(),
            ports: ports.iter().map(port_of).collect(),
            body: Some(module::Body::Netlist(Box::new(Body {
                nets: nets.into_iter().collect(),
                instances: self.instances,
                devices: self.devices,
                intents: self.intents,
                ..Default::default()
            }))),
            ..Default::default()
        };
        let mut modules = self.modules;
        modules.push(module);
        let mut package = Package {
            modules,
            ..Default::default()
        };
        let digest = canonical::module_hash(&package, "").map_err(|failure| {
            Refused::Caller(format!("the module of {base} can't be hashed: {failure}"))
        })?;
        let name = format!("{base}_{}", digest.get(..12).unwrap_or(&digest));
        for candidate in &mut package.modules {
            if candidate.name.is_empty() {
                candidate.name.clone_from(&name);
            }
        }
        package.top = name;
        let package = canonical::canonicalize(&package).map_err(|unsupported| {
            Refused::Caller(format!(
                "the package of {base} can't be canonical: {unsupported}"
            ))
        })?;
        match validate::validate(&package) {
            Ok(()) => Ok(package),
            Err(validate::Failure::Circuit(error)) => Err(Refused::Script(error.to_string())),
            Err(validate::Failure::Unsupported(unsupported)) => Err(Refused::Caller(format!(
                "the package of {base} can't be validated: {unsupported}"
            ))),
        }
    }

    /// `place`'s checks of the part's name: a name of `_NAME`, and placed
    /// once.
    fn check_name(&self, name: &str) -> Result<(), Refused> {
        if !names::is_name(name) {
            return Err(Refused::Script(format!(
                "invalid part name {}",
                quoted(name)
            )));
        }
        if self.names.contains(name) {
            return Err(Refused::Script(format!(
                "part {name} is placed more than once"
            )));
        }
        Ok(())
    }

    /// The part `name`'s connections, `part`, in their order, each on its net
    /// of `connections`, after `place`'s checks of them, which refuse a connection
    /// that the part lacks, a connection of the part that `connections` connects to
    /// nothing, and an ideal part, as this module is manufacturable. Records
    /// the part, its nets and the connections on them, and each connection left
    /// open on its net of its own.
    fn connect(
        &mut self,
        name: &str,
        part: &[&str],
        ideal: bool,
        connections: &BTreeMap<String, Connected>,
    ) -> Result<BTreeMap<String, String>, Refused> {
        let unknown: Vec<&str> = connections
            .keys()
            .map(String::as_str)
            .filter(|connection| !part.contains(connection))
            .collect();
        if !unknown.is_empty() {
            return Err(Refused::Script(format!(
                "part {name} has no connection {} (its connections are {})",
                unknown.join(", "),
                part.join(", ")
            )));
        }
        let mut connected = Vec::new();
        let mut unconnected = Vec::new();
        for connection in part {
            match connections.get(*connection) {
                Some(Connected::Net(net)) if net.is_empty() => unconnected.push(*connection),
                Some(given) => connected.push((*connection, given)),
                None => unconnected.push(*connection),
            }
        }
        if !unconnected.is_empty() {
            return Err(Refused::Script(format!(
                "connection {} of part {name} is not connected",
                unconnected.join(", ")
            )));
        }
        if ideal {
            return Err(Refused::Script(format!(
                "part {name} is ideal (a testbench element) but this is a manufacturable block"
            )));
        }
        let mut resolved = BTreeMap::new();
        for (connection, given) in connected {
            let net = match given {
                Connected::Net(net) => net.clone(),
                Connected::Open(open) => {
                    let (stated, net) = if open.is_empty() {
                        (
                            "no_connect()".to_string(),
                            circuit_references::connection(name, connection),
                        )
                    } else {
                        (format!("no_connect(\"{open}\")"), open.clone())
                    };
                    self.open.insert(
                        net.clone(),
                        (stated, name.to_string(), connection.to_string()),
                    );
                    net
                }
            };
            self.connections
                .entry(net.clone())
                .or_default()
                .push((name.to_string(), connection.to_string()));
            resolved.insert(connection.to_string(), net);
        }
        self.names.insert(name.to_string());
        self.nets.extend(resolved.values().cloned());
        Ok(resolved)
    }

    /// `_check_nets`: a connection left open is on a net of its own, which is
    /// no port, and a port stated `no_connect` has no connection on it; a net
    /// that is no port joins two connections at least. Refuses every net that
    /// breaks it, each on a line of its own.
    fn check_nets(&self, base: &str, ports: &[DeclaredPort]) -> Result<(), Refused> {
        let named: BTreeSet<&str> = ports
            .iter()
            .map(|declared| declared.port.name.as_str())
            .collect();
        let on = |net: &str| self.connections.get(net).map_or(&[][..], Vec::as_slice);
        let mut errors = Vec::new();
        for (net, (stated, part, connection)) in &self.open {
            if named.contains(net.as_str()) {
                errors.push(format!(
                    "connection {connection} of {part} is left open, {stated}, on {net}, which is a port of {base}"
                ));
            } else if on(net).len() > 1 {
                errors.push(format!(
                    "{} on {net}, which {stated} states open: each connection left open is on a net of its \
                     own",
                    listed(on(net))
                ));
            }
        }
        for declared in ports {
            let name = &declared.port.name;
            if declared.no_connect && !on(name).is_empty() {
                errors.push(format!(
                    "port {name} of {base} is stated no_connect, but {} on it",
                    listed(on(name))
                ));
            }
        }
        for net in &self.nets {
            if self.open.contains_key(net) || named.contains(net.as_str()) {
                continue;
            }
            // Every net is on a connection at least, as a connection placed it.
            if let [(part, connection)] = on(net) {
                errors.push(format!(
                    "connection {connection} of {part} is connected to nothing else: its net, {net}, is no port \
                     of {base} and on no other connection; a connection left open on purpose is on no_connect()"
                ));
            }
        }
        if errors.is_empty() {
            return Ok(());
        }
        Err(Refused::Script(errors.join("\n")))
    }
}

/// The connections `on` a net and the verb that agrees with them, as
/// `_check_nets`' `connections` gives them: `connection b of C1 is`,
/// `connections a of C1, a of C2 and b of C3 are`.
fn listed(on: &[(String, String)]) -> String {
    let named: Vec<String> = on
        .iter()
        .map(|(part, connection)| format!("{connection} of {part}"))
        .collect();
    match named.split_last() {
        Some((last, [])) => format!("connection {last} is"),
        Some((last, rest)) => format!("connections {} and {last} are", rest.join(", ")),
        // No caller lists a net that no connection is on.
        None => "no connection is".to_string(),
    }
}

/// The port that `declared` states, built anew as `PortSpec.proto` builds
/// it: its name, direction, role, complement, and optional group.
fn port_of(declared: &DeclaredPort) -> Port {
    let given = &declared.port;
    Port {
        name: given.name.clone(),
        direction: given.direction,
        role: given.role,
        complement: given.complement.clone(),
        group: given.group.clone(),
        ..Default::default()
    }
}

#[cfg(test)]
#[path = "netlist_tests.rs"]
mod tests;
