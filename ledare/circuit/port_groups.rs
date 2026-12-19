// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Ordered port groups derived from a module's flat port list (`Port.group`),
//! as `ledare/circuit/port_groups.py` derives them.
//!
//! Each group is a contiguous non-empty run of ports sharing the same non-empty
//! `Port.group` name, preserving the declaration order of `Module.ports`.

use std::fmt;

use circuit_rust_proto::ledare::{Module, Port};
use ledare_literals::quoted;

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

#[cfg(test)]
#[path = "port_groups_tests.rs"]
mod tests;
