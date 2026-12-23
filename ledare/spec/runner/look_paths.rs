// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The paths inside the block under test that a look's columns read, held to
//! the block's schematic, the crate `spec_look_paths`
//! (proposals/done/explicit_references.md, "Measuring the same object in different
//! ways"): `net` names a net of it, `term` a device's terminal and `port` an instance's
//! port, and `extracted_net` what it names nothing by. The look's check, its
//! plan's listing and its tables (ledare/spec/look) and the planning of its
//! own pool (`spec_runner plan --look`) hold a look by it alike, each apart
//! from the others.

use std::collections::HashMap;

use circuit_rust_proto::ledare::{Module, Netlist, Package, module};
use dut_rust_proto::ledare::dut::BlockUnderTest;
use pdk_rust_proto::ledare::Pdk;
use reference_kinds::Kind;
use sim_compile_reading::connection_at;
use spec_format::{At, CURRENT, Inside, Vector, listed};

/// A place in a look and what is refused there.
pub type Fault = (Option<At>, String);

/// The paths inside the block that a look's columns read, walked: those that
/// are refused, and the extracted circuit's nets, which its schematic can't
/// say are there and which what reads that circuit finds.
#[derive(Debug, Default)]
pub struct Walked {
    pub faults: Vec<Fault>,
    pub left: Vec<Fault>,
}

/// The schematic of `block`, by which a look's paths inside it are walked, or
/// of a block that carries none beside it, its own circuit.
pub fn schematic_of(block: &BlockUnderTest) -> Option<&Package> {
    block
        .schematic
        .as_option()
        .or_else(|| (block.dut.as_option()).and_then(|dut| dut.testbench.as_option()))
}

/// `inside`, the paths inside the block that a look's columns read, each held
/// to what its kind says that it names on `schematic`, the block's: a net; a
/// connection, a terminal at which `pdk`'s devices are read, never a body or a
/// diode's other side; for a current, a device's terminal; and for an
/// extracted net, nothing, of a look whose queries read an extracted circuit,
/// which `extracted` says of its target.
pub fn walked(inside: &[Inside], schematic: &Package, pdk: &Pdk, extracted: bool) -> Walked {
    let mut found_walked = Walked::default();
    for found in inside {
        let vector = &found.vector;
        let written = vector.written();
        let refused = match (vector.word, vector.kind) {
            (CURRENT, _) => terminal(schematic, &vector.name)
                .err()
                .map(|why| nothing(&written, &why)),
            (_, kind) if kind.is_connection() => connection(schematic, pdk, vector),
            (_, Kind::ExtractedNet) => {
                let refused = extracted_net(schematic, pdk, vector, extracted);
                if refused.is_none() {
                    found_walked.left.push((
                        found.at,
                        format!(
                            "{written} of query {} is left to the look's tables, which read the extracted circuit",
                            found.query
                        ),
                    ));
                }
                refused
            }
            _ => net(schematic, pdk, vector, extracted && !found.activity),
        };
        if let Some(why) = refused {
            found_walked.faults.push((found.at, why));
        }
    }
    found_walked
}

/// The refusal of `written`, which the schematic names nothing by, for `why`.
fn nothing(written: &str, why: &str) -> String {
    format!("{written} names nothing of the block's schematic: {why}")
}

/// `vector` with another kind, as a refusal says to write it.
fn rewritten(vector: &Vector, kind: Kind) -> String {
    Vector {
        kind,
        ..vector.clone()
    }
    .written()
}

/// `schematic` placed as the element that `vector`'s path starts at.
fn placed_for(schematic: &Package, vector: &Vector) -> Package {
    let element = vector.name.split('/').next().unwrap_or_default();
    placed(schematic, element)
}

/// Why the path of `vector` is at no connection of `placed` that is read.
fn unread(placed: &Package, pdk: &Pdk, vector: &Vector) -> Option<String> {
    sim_compile_reading::reading_with(
        placed,
        |_| None,
        &vector.name,
        |cell| sim_compile_reading::diode_side(pdk, cell),
    )
    .err()
}

/// Why `vector`, the voltage of a net, isn't of a net of `schematic`, with the
/// extracted net to write where its query may read one, which `extracted`
/// says. A path that a connection has is told to be written as the connection, or why no
/// voltage is read there, as of a body.
fn net(schematic: &Package, pdk: &Pdk, vector: &Vector, extracted: bool) -> Option<String> {
    let placed = placed_for(schematic, vector);
    let written = vector.written();
    if let Some(kind) = connection_at(&placed, |_| None, &vector.name) {
        if let Some(why) = unread(&placed, pdk, vector) {
            return Some(format!("{written} is refused: {why}"));
        }
        return Some(format!(
            "{written} names a device's terminal or an instance's port, whose voltage is read where it is: write {}",
            rewritten(vector, kind)
        ));
    }
    let why = sim_names::probed(&placed, &vector.name).err()?;
    let mut refusal = nothing(&written, &why);
    if extracted && !names_port(schematic, &vector.name) {
        refusal.push_str(&format!(
            "; a net that the extracted circuit alone names is {}",
            rewritten(vector, Kind::ExtractedNet)
        ));
    }
    Some(refusal)
}

/// Why `vector`, the voltage at a connection, isn't at one of `schematic`
/// that is read, a net of its spelling none of its concern.
fn connection(schematic: &Package, pdk: &Pdk, vector: &Vector) -> Option<String> {
    let placed = placed_for(schematic, vector);
    let had = connection_at(&placed, |_| None, &vector.name);
    let written = vector.written();
    if let Some(had) = had
        && had != vector.kind
    {
        return Some(format!(
            "{written} is refused: a device has terminals and a block has ports: write {}",
            rewritten(vector, had)
        ));
    }
    let why = unread(&placed, pdk, vector)?;
    Some(if had.is_some() {
        format!("{written} is refused: {why}")
    } else {
        nothing(&written, &why)
    })
}

/// Why `vector`, the voltage of an extracted net, is none that a look reads:
/// `schematic` names what its path does, which has the kind to write, or the
/// look reads no extracted circuit.
fn extracted_net(
    schematic: &Package,
    pdk: &Pdk,
    vector: &Vector,
    extracted: bool,
) -> Option<String> {
    let placed = placed_for(schematic, vector);
    let written = vector.written();
    let of_schematic = |what: &str, kind: Kind| {
        Some(format!(
            "{written} names {what} of the block's schematic, before layout and after: write {}",
            rewritten(vector, kind)
        ))
    };
    if let Some(kind) = connection_at(&placed, |_| None, &vector.name) {
        if let Some(why) = unread(&placed, pdk, vector) {
            return Some(format!("{written} is refused: {why}"));
        }
        return of_schematic("a device's terminal or an instance's port", kind);
    }
    match sim_names::probed(&placed, &vector.name) {
        Ok(_) => return of_schematic("a net", Kind::Net),
        Err(why) if names_port(schematic, &vector.name) => {
            return Some(format!("{written} is refused: {why}"));
        }
        Err(_) => {}
    }
    (!extracted).then(|| {
        format!(
            "{written} names a net of an extracted circuit, and the look reads none: set postlayout = True on its target, or read a net, a terminal or a port of the schematic"
        )
    })
}

/// Whether `path` names a port of a module of `schematic`, which is the net
/// that it is connected to.
fn names_port(schematic: &Package, path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').skip(1).collect();
    let Some((leaf, instances)) = parts.split_last() else {
        return false;
    };
    reached(schematic, instances)
        .is_ok_and(|module| module.ports.iter().any(|port| port.name == *leaf))
}

/// `schematic`, a block's, placed as `element` in a testbench of it alone,
/// so that a path inside it walks as a probe's does inside a fixture's block
/// under test: each of its ports on a net of the testbench of the port's
/// name, and its ground's ports the testbench's ground, so that the
/// reading's walk carries a terminal on a port's net up to the testbench.
fn placed(schematic: &Package, element: &str) -> Package {
    let mut placed = schematic.clone();
    let mut name = "look".to_string();
    while placed.modules.iter().any(|found| found.name == name) {
        name.push('_');
    }
    let ports: &[circuit_rust_proto::ledare::Port] = schematic
        .modules
        .iter()
        .find(|found| found.name == schematic.top)
        .map_or(&[], |top| &top.ports);
    placed.modules.push(Module {
        name: name.clone(),
        ports: ports
            .iter()
            .filter(|found| {
                found.role.as_known() == Some(circuit_rust_proto::ledare::port::Role::GROUND)
            })
            .cloned()
            .collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ports.iter().map(|found| found.name.clone()).collect(),
            instances: vec![circuit_rust_proto::ledare::Instance {
                name: element.to_string(),
                module: schematic.top.clone(),
                connections: ports
                    .iter()
                    .map(|found| circuit_rust_proto::ledare::Connection {
                        port: found.name.clone(),
                        net: found.name.clone(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    });
    placed.top = name;
    placed
}

/// The module that `instances` reach from `schematic`'s top module.
fn reached<'a>(schematic: &'a Package, instances: &[&str]) -> Result<&'a Module, String> {
    let modules: HashMap<&str, &Module> = schematic
        .modules
        .iter()
        .map(|found| (found.name.as_str(), found))
        .collect();
    let mut module = *modules
        .get(schematic.top.as_str())
        .ok_or_else(|| format!("the schematic has no top module {}", schematic.top))?;
    for part in instances {
        let instance = netlist(module)?
            .instances
            .iter()
            .find(|instance| instance.name == *part)
            .ok_or_else(|| format!("{} has no instance {part}", module.name))?;
        module = *modules
            .get(instance.module.as_str())
            .ok_or_else(|| format!("the schematic has no module {}", instance.module))?;
    }
    Ok(module)
}

/// The netlist of `module`, one of a schematic's.
fn netlist(module: &Module) -> Result<&Netlist, String> {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => Ok(netlist),
        _ => Err(format!("{} has no netlist to walk", module.name)),
    }
}

/// That `path`, of a device's terminal inside `schematic`'s block,
/// `DUT/X1/M1.d`, names one: after the block's element, each instance before
/// its last part, its last a device of the module that they reach and, after
/// the last dot, a terminal of it, as a connection is written.
fn terminal(schematic: &Package, path: &str) -> Result<(), String> {
    let parts: Vec<&str> = path.split('/').skip(1).collect();
    let (last, instances) = parts.split_last().ok_or("the path is empty")?;
    let module = reached(schematic, instances)?;
    let (device, connection) = last
        .rsplit_once('.')
        .ok_or_else(|| format!("{last} names no terminal, as M1.d"))?;
    let found = netlist(module)?;
    let Some(placed) = found.devices.iter().find(|found| found.name == device) else {
        let devices: Vec<&str> = found.devices.iter().map(|d| d.name.as_str()).collect();
        return Err(format!(
            "{} has no device {device}: its devices are {}",
            module.name,
            listed(&devices)
        ));
    };
    let terminals = circuit::devices::terminals(placed).map_err(|error| error.0)?;
    if !terminals.iter().any(|(name, _)| *name == connection) {
        let names: Vec<&str> = terminals.iter().map(|(name, _)| *name).collect();
        return Err(format!(
            "{device} has no terminal {connection}: its terminals are {}",
            listed(&names)
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "look_paths_tests.rs"]
mod tests;
