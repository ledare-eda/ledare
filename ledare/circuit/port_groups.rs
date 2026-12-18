// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Ordered port groups derived from a module's flat port list (`Port.group`),
//! as `ledare/circuit/port_groups.py` derives them.
//!
//! Each group is a contiguous non-empty run of ports sharing the same non-empty
//! `Port.group` name, preserving the declaration order of `Module.ports`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use circuit_rust_proto::ledare::{Instance, Module, Netlist, Package, Port, module};
use ledare_literals::quoted;

use crate::devices;

/// One ordered port group from a module's flat port list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortGroup<'a> {
    /// The group's name.
    pub name: &'a str,
    /// The group's member ports in declaration order.
    pub ports: &'a [Port],
}

/// Error returned when a requested port group is not declared on a module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingGroup {
    /// The requested group name.
    pub name: String,
    /// The declared group names on the module, in declaration order.
    pub available: Vec<String>,
}

impl fmt::Display for MissingGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.available.is_empty() {
            write!(
                f,
                "no port group {} (no port groups are declared)",
                quoted(&self.name)
            )
        } else {
            let listed: Vec<String> = self.available.iter().map(|n| quoted(n)).collect();
            write!(
                f,
                "no port group {} (available port groups: {})",
                quoted(&self.name),
                listed.join(", ")
            )
        }
    }
}

impl std::error::Error for MissingGroup {}

/// Returns every declared port group in `ports`, in declaration order.
///
/// In a validated module, each group name appears once as a single contiguous
/// slice of `ports`.
pub fn of_ports(ports: &[Port]) -> Vec<PortGroup<'_>> {
    let mut found = Vec::new();
    let mut index = 0;
    while index < ports.len() {
        let name = ports[index].group.as_str();
        if name.is_empty() {
            index += 1;
            continue;
        }
        let start = index;
        while index < ports.len() && ports[index].group == name {
            index += 1;
        }
        found.push(PortGroup {
            name,
            ports: &ports[start..index],
        });
    }
    found
}

/// Returns every declared port group of `module`, in declaration order.
pub fn groups(module: &Module) -> Vec<PortGroup<'_>> {
    of_ports(&module.ports)
}

/// Returns the ordered group names declared in `ports`.
pub fn names(ports: &[Port]) -> Vec<&str> {
    of_ports(ports)
        .into_iter()
        .map(|group| group.name)
        .collect()
}

/// Looks up the port group named `name` in `ports`, returning `None` if absent.
pub fn find<'a>(ports: &'a [Port], name: &str) -> Option<&'a [Port]> {
    if name.is_empty() {
        return None;
    }
    of_ports(ports)
        .into_iter()
        .find(|group| group.name == name)
        .map(|group| group.ports)
}

/// Looks up the port group named `name` in `ports`, or returns [`MissingGroup`]
/// listing all available groups in declaration order.
pub fn lookup<'a>(ports: &'a [Port], name: &str) -> Result<&'a [Port], MissingGroup> {
    if let Some(found) = find(ports, name) {
        return Ok(found);
    }
    Err(MissingGroup {
        name: name.to_string(),
        available: names(ports).into_iter().map(str::to_string).collect(),
    })
}

/// One member of a child instance's ordered port group, resolved against the
/// parent module's connectivity.
///
/// `port` is the child's own port declaration (in canonical flat `Module.ports`
/// order, with child-local `name`, `direction`, `role`, `edge`, `complement`,
/// and `group`). `net` is the connected parent net, or `None` when the pin is
/// unconnected or, in a `MANUFACTURABLE` parent, deliberately open
/// (`no_connect`, identified as a non-port net connected to at most one pin).
/// In non-manufacturable parents such as `TESTBENCH` modules, named one-pin
/// nets are legal and are preserved as `Some(net)`. `pin` is the selector-ready
/// `<instance>.<port>` reference.
#[derive(Clone, Debug, PartialEq)]
pub struct InstancePortMember<'a> {
    /// The child's port declaration.
    pub port: &'a Port,
    /// The parent net connected to this pin, or `None` if open.
    pub net: Option<&'a str>,
    /// Selector-ready pin reference, `<instance>.<port>`.
    pub pin: String,
}

/// Error returned when resolving a direct schematic instance or one of its port
/// groups against a parent module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstanceGroupError {
    /// The parent module has no netlist body (e.g. an extracted `Cards` module).
    MissingNetlist {
        /// The parent module's name.
        module: String,
    },
    /// The parent module places no instance with this name.
    MissingInstance {
        /// The parent module's name.
        module: String,
        /// The requested instance name.
        instance: String,
        /// Direct instance names in `module`, in netlist order.
        available: Vec<String>,
    },
    /// The instance refers to a child module missing from the package.
    MissingChildModule {
        /// The instance name.
        instance: String,
        /// The referenced child module name.
        module: String,
    },
    /// The child module declares no port group with the requested name.
    MissingGroup {
        /// The instance name.
        instance: String,
        /// The child module name.
        child_module: String,
        /// The underlying missing-group details.
        group: MissingGroup,
    },
}

impl fmt::Display for InstanceGroupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InstanceGroupError::MissingNetlist { module } => {
                write!(f, "module {module} has no netlist")
            }
            InstanceGroupError::MissingInstance {
                module,
                instance,
                available,
            } => {
                if available.is_empty() {
                    write!(
                        f,
                        "{module} has no instance {} (no instances are placed)",
                        quoted(instance)
                    )
                } else {
                    let listed: Vec<String> = available.iter().map(|n| quoted(n)).collect();
                    write!(
                        f,
                        "{module} has no instance {} (available instances: {})",
                        quoted(instance),
                        listed.join(", ")
                    )
                }
            }
            InstanceGroupError::MissingChildModule { instance, module } => {
                write!(
                    f,
                    "instance {} refers to missing module {}",
                    quoted(instance),
                    quoted(module)
                )
            }
            InstanceGroupError::MissingGroup {
                instance,
                child_module,
                group,
            } => {
                write!(
                    f,
                    "instance {} ({child_module}) has {group}",
                    quoted(instance)
                )
            }
        }
    }
}

impl std::error::Error for InstanceGroupError {}

/// Finds the netlist of `parent` and the direct instance named `instance_name`.
fn find_instance<'a>(
    parent: &'a Module,
    instance_name: &str,
) -> Result<(&'a Netlist, &'a Instance), InstanceGroupError> {
    let Some(module::Body::Netlist(netlist)) = &parent.body else {
        return Err(InstanceGroupError::MissingNetlist {
            module: parent.name.clone(),
        });
    };
    let Some(instance) = netlist.instances.iter().find(|i| i.name == instance_name) else {
        return Err(InstanceGroupError::MissingInstance {
            module: parent.name.clone(),
            instance: instance_name.to_string(),
            available: netlist.instances.iter().map(|i| i.name.clone()).collect(),
        });
    };
    Ok((netlist, instance))
}

/// Checks that `parent` places a direct schematic instance named
/// `instance_name`, returning [`InstanceGroupError`] listing available
/// instances otherwise.
pub fn has_instance(parent: &Module, instance_name: &str) -> Result<(), InstanceGroupError> {
    find_instance(parent, instance_name).map(|_| ())
}

/// Counts total pin appearances of each net in `netlist` across all devices and
/// instances. A net that is not a module port and appears on at most one pin is
/// deliberately open (`no_connect`).
fn pin_counts<'a>(netlist: &'a Netlist) -> BTreeMap<&'a str, usize> {
    let mut counts: BTreeMap<&'a str, usize> = BTreeMap::new();
    for device in &netlist.devices {
        if let Ok(terminals) = devices::terminals(device) {
            for (_, net) in terminals {
                if !net.is_empty() {
                    *counts.entry(net).or_insert(0) += 1;
                }
            }
        }
    }
    for instance in &netlist.instances {
        for connection in &instance.connections {
            if !connection.net.is_empty() {
                *counts.entry(connection.net.as_str()).or_insert(0) += 1;
            }
        }
    }
    counts
}

/// Precomputed connectivity tables for resolving one or more port groups of
/// `instance` inside `parent`.
struct InstanceContext<'a> {
    instance_name: &'a str,
    connections: BTreeMap<&'a str, &'a str>,
    open_pin_check: Option<(BTreeSet<&'a str>, BTreeMap<&'a str, usize>)>,
}

impl<'a> InstanceContext<'a> {
    fn new(parent: &'a Module, netlist: &'a Netlist, instance: &'a Instance) -> Self {
        let connections = instance
            .connections
            .iter()
            .map(|c| (c.port.as_str(), c.net.as_str()))
            .collect();
        // Manufacturable modules reject one-pin non-port nets unless created by
        // `no_connect`, so a singleton non-port net identifies a deliberately
        // open pin there. Non-manufacturable parents (e.g. testbenches) may
        // legally carry named one-pin nets, which are preserved as `Some(net)`.
        let open_pin_check =
            (parent.kind.as_known() == Some(module::Kind::MANUFACTURABLE)).then(|| {
                let parent_ports = parent.ports.iter().map(|p| p.name.as_str()).collect();
                (parent_ports, pin_counts(netlist))
            });
        Self {
            instance_name: instance.name.as_str(),
            connections,
            open_pin_check,
        }
    }

    fn resolve(&self, ports: &'a [Port]) -> Vec<InstancePortMember<'a>> {
        ports
            .iter()
            .map(|port| {
                let net = self
                    .connections
                    .get(port.name.as_str())
                    .copied()
                    .filter(|net| !net.is_empty())
                    .filter(|net| match &self.open_pin_check {
                        Some((parent_ports, counts)) => {
                            parent_ports.contains(*net)
                                || counts.get(*net).copied().unwrap_or(0) > 1
                        }
                        None => true,
                    });
                InstancePortMember {
                    port,
                    net,
                    pin: format!("{}.{}", self.instance_name, port.name),
                }
            })
            .collect()
    }
}

/// Resolves port group `group_name` of direct instance `instance_name` in
/// `parent`, using `package` to look up the child module definition.
///
/// Order follows the child module's flat canonical `Module.ports` order. Two
/// members tied to the same parent net remain two distinct records. In a
/// `MANUFACTURABLE` parent, a pin left deliberately open (`no_connect`)
/// resolves to `net: None`; in non-manufacturable parents (such as
/// `TESTBENCH`), named one-pin nets are preserved.
pub fn instance_port_group<'a>(
    package: &'a Package,
    parent: &'a Module,
    instance_name: &str,
    group_name: &str,
) -> Result<Vec<InstancePortMember<'a>>, InstanceGroupError> {
    let (netlist, instance) = find_instance(parent, instance_name)?;
    let Some(child) = package.modules.iter().find(|m| m.name == instance.module) else {
        return Err(InstanceGroupError::MissingChildModule {
            instance: instance.name.clone(),
            module: instance.module.clone(),
        });
    };
    let ports =
        lookup(&child.ports, group_name).map_err(|group| InstanceGroupError::MissingGroup {
            instance: instance.name.clone(),
            child_module: child.name.clone(),
            group,
        })?;
    let context = InstanceContext::new(parent, netlist, instance);
    Ok(context.resolve(ports))
}

/// Resolves every declared port group of direct instance `instance_name` in
/// `parent`, in the child module's declaration order.
pub fn instance_port_groups<'a>(
    package: &'a Package,
    parent: &'a Module,
    instance_name: &str,
) -> Result<Vec<(&'a str, Vec<InstancePortMember<'a>>)>, InstanceGroupError> {
    let (netlist, instance) = find_instance(parent, instance_name)?;
    let Some(child) = package.modules.iter().find(|m| m.name == instance.module) else {
        return Err(InstanceGroupError::MissingChildModule {
            instance: instance.name.clone(),
            module: instance.module.clone(),
        });
    };
    let context = InstanceContext::new(parent, netlist, instance);
    Ok(of_ports(&child.ports)
        .into_iter()
        .map(|group| (group.name, context.resolve(group.ports)))
        .collect())
}

#[cfg(test)]
#[path = "port_groups_tests.rs"]
mod tests;
