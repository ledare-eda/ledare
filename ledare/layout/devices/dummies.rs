//! The circuit that LVS compares a layout with: the schematic's, each
//! module's netlist with the dummies that its cell reports added, and the
//! MIM capacitors that its cell turns a quarter with their width and length
//! swapped, as Magic reads them in the cell's frame, which dummies.py calls
//! through ledare.layout._core (proposals/layout_in_rust.md, step 3;
//! dummies.py's docstring says what reads it).
//!
//! The words are dummies.py's, and the corners its Python's: a module named
//! among the dummies with none is still a module that the circuit must have,
//! two dummies of one name are both added, the turned devices of a module
//! that the circuit hasn't are passed over, and a module whose body is SPICE
//! text that gets dummies becomes a netlist of them alone, as setting a
//! protobuf's oneof replaces its other member.

use circuit_rust_proto::ledare::{Device, Module, Netlist, Package, device, module};
use std::collections::HashSet;

/// What `drawn` refuses, in its words: Python's ValueError.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal(pub String);

/// `package` as drawn: a copy of it, each module's netlist with its cell's
/// `dummies` (by module's name, in its order) added to its devices after
/// them, and the MIM capacitors that `turned` names for its module (each
/// module's devices that its cell turns a quarter) with their width and
/// length swapped (`swap`). The modules keep their names, which name the
/// cells, so that LVS pairs each cell with its subcircuit.
///
/// Refused: dummies of a module that the circuit hasn't, by the names in
/// code points' order, as Python's `sorted` of strs orders them; and a
/// dummy named as a device or an instance of its module, which the module's
/// own devices and instances name, not the dummies added before it.
pub fn drawn(
    package: &Package,
    dummies: &[(&str, &[Device])],
    turned: &[(&str, &[&str])],
) -> Result<Package, Refusal> {
    let names: HashSet<&str> = package.modules.iter().map(|m| m.name.as_str()).collect();
    let mut unknown: Vec<&str> = (dummies.iter())
        .map(|(name, _)| *name)
        .filter(|name| !names.contains(name))
        .collect();
    unknown.sort_unstable();
    unknown.dedup();
    if !unknown.is_empty() {
        return Err(Refusal(format!(
            "dummies of {}, which the circuit has no module of",
            unknown.join(", ")
        )));
    }
    let mut copy = package.clone();
    for module in &mut copy.modules {
        let own = turned.iter().find(|(name, _)| *name == module.name);
        swap(module, own.map_or(&[][..], |(_, devices)| devices));
        let added = dummies.iter().find(|(name, _)| *name == module.name);
        let Some((_, added)) = added.filter(|(_, added)| !added.is_empty()) else {
            continue;
        };
        let netlist = netlist(module);
        let taken: HashSet<String> = (netlist.devices.iter().map(|d| d.name.clone()))
            .chain(netlist.instances.iter().map(|i| i.name.clone()))
            .collect();
        for device in *added {
            if taken.contains(&device.name) {
                return Err(Refusal(format!(
                    "{} has a device or instance {}, the name of one of its cell's dummies",
                    module.name, device.name
                )));
            }
            netlist.devices.push(device.clone());
        }
    }
    Ok(copy)
}

/// The places among `module`'s devices of its MIM capacitors that `turned`
/// names, whose width and length `swap` swaps (turned.py's `swap` too,
/// which writes them through the Python message); a module whose body is
/// no netlist has none.
pub fn swapped(module: &Module, turned: &[&str]) -> Vec<usize> {
    let Some(module::Body::Netlist(netlist)) = &module.body else {
        return Vec::new();
    };
    (netlist.devices.iter().enumerate())
        .filter(|(_, d)| {
            matches!(d.kind, Some(device::Kind::PdkCapacitor(_)))
                && turned.contains(&d.name.as_str())
        })
        .map(|(i, _)| i)
        .collect()
}

/// `module`, in place, with the width and the length of each of its MIM
/// capacitors that `turned` names swapped, as Magic reads one that its cell
/// turns a quarter (`swapped`).
pub fn swap(module: &mut Module, turned: &[&str]) {
    let places = swapped(module, turned);
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        return;
    };
    for i in places {
        if let Some(device::Kind::PdkCapacitor(c)) = &mut netlist.devices[i].kind {
            std::mem::swap(&mut c.width_nm, &mut c.length_nm);
        }
    }
}

/// `module`'s netlist, made its body where its body is none or SPICE text,
/// as Python's `module.netlist.devices.add()` sets the oneof.
fn netlist(module: &mut Module) -> &mut Netlist {
    if !matches!(module.body, Some(module::Body::Netlist(_))) {
        module.body = Some(module::Body::Netlist(Box::default()));
    }
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        unreachable!("the body was just made a netlist");
    };
    netlist
}

#[cfg(test)]
#[path = "dummies_tests.rs"]
mod tests;
