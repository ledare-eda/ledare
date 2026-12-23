// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The mirror image of each net and device of a block's flat netlist, inside
//! its placed blocks too, by the pairs that its schematic declares
//! ([`flat_mirror`]), and the name of each as sign-off gives it. The symmetry
//! check compares each net's wiring with its mirror image's through it
//! (ledare/signoff/symmetry), and a look's `wiring_ablation(...)` takes the two
//! out together (ledare/spec/runner/wiring_cases.rs). Its refusals are Python's,
//! by their class and words ([`Raised`]), as the symmetry check gave them.

use std::collections::{BTreeSet, HashMap, HashSet};

use circuit::modules::Modules;
use circuit::symmetry::{self, Failure, Map};
use circuit_rust_proto::ledare::{Package, module::Body};
use net_names::{LEVELS, Raised};

#[cfg(test)]
#[path = "flat_mirror_tests.rs"]
mod tests;

/// The mirror images of the nets and devices of a flat netlist, by their
/// flat names, and the nets that have none (`FlatMirror`); and the name of
/// each, by its flat name, as the sign-off table's places and the
/// quantities' words name it (`SymmetryMismatch.nets`): of the top module
/// its own, of a placed block by its instances' path, "X1/mid" for
/// "XX1.mid", a net by the outermost module that has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlatMirror {
    pub nets: HashMap<String, String>,
    pub devices: HashMap<String, String>,
    pub unmirrored: BTreeSet<String>,
    pub net_names: HashMap<String, String>,
    pub device_names: HashMap<String, String>,
}

impl FlatMirror {
    /// The mirror image of `net`, itself where the map has none.
    pub fn net<'a>(&'a self, net: &'a str) -> &'a str {
        self.nets.get(net).map_or(net, String::as_str)
    }

    /// The mirror image of `device`, itself where the map has none.
    pub fn device<'a>(&'a self, device: &'a str) -> &'a str {
        self.devices.get(device).map_or(device, String::as_str)
    }

    /// Net or node `net` of the flat netlist as a place names it: a net of
    /// the circuit by its path, any other node, as a substrate's "0", by
    /// its own name.
    pub fn net_name(&self, net: &str) -> String {
        self.net_names
            .get(net)
            .map_or_else(|| net.to_string(), String::clone)
    }

    /// Device `device` of the flat netlist as a place names it: by its path
    /// in the schematic, "X1/X3/M1a" of "XX1.XX3.M1a".
    pub fn device_name(&self, device: &str) -> String {
        self.device_names
            .get(device)
            .map_or_else(|| device.to_string(), String::clone)
    }
}

/// The symmetry's failure as the Python raised it: a `SymmetryError` in its
/// words; a lookup's `KeyError` in the words of Python's, the key's repr,
/// which the library writes after what it looked up ("part 'M3'", "module
/// 'leaf'", "terminal 'b'"); and an input's `ValueError`, which a validated
/// circuit never gives, in the library's words.
pub fn failed(failure: Failure) -> Raised {
    match failure {
        Failure::Symmetry(words) => Raised::new("ledare.circuit.symmetry.SymmetryError", words),
        Failure::Missing(missing) => {
            let words = ["part ", "module ", "terminal "]
                .iter()
                .find_map(|what| missing.0.strip_prefix(what))
                .unwrap_or(&missing.0);
            Raised::new("KeyError", words)
        }
        Failure::Unsupported(unsupported) => Raised::new("ValueError", unsupported.0),
    }
}

/// `name`, a net's or a device's of the module that `instances` place, as a
/// place names it: "M3", "X1/X3/M3".
fn placed_name(instances: &[String], name: &str) -> String {
    circuit_references::join(instances.iter().map(String::as_str).chain([name]))
}

/// Which of the pairs that the modules of a schematic declare give the nets and
/// the devices their mirror images ([`flat_mirror`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pairs {
    /// Every module's symmetric pairs.
    Symmetric,
    /// Those, and the top module's mirrored pairs: what the symmetry check
    /// compares a block by, which leaves a placed block's mirrored pairs to
    /// that block's own check.
    SymmetricAndTopMirrored,
    /// Every module's pairs of both kinds.
    All,
}

/// A module of the walk of `flat_mirror`: its name, the prefixes of its
/// flat names and of their mirror images', whether it is its own mirror
/// image, and how deep it is.
struct Frame {
    name: String,
    path: String,
    instances: Vec<String>,
    mirror_path: String,
    own: bool,
    level: usize,
}

/// The mirror image of each net and each device of the flat netlist of
/// `package`'s top module, by the pairs that `pairs` says. Where a module's
/// mirrored pairs are among them, some of its nets may have none; where they
/// aren't, the mirrored parts are their own mirror images. Inside an instance
/// that is its own mirror image, nets and devices map by its module's pairs,
/// but a net that a port carries out by its parent's; inside one of a pair, to
/// the same in the other. The
/// walk is the Python's, depth first in the instances' order, on a stack of
/// its own, refused `LEVELS` deep as the names' walk is. It names each net
/// and device as a place names it too (`net_names`, `device_names`), a net
/// of a placed block that a port carries out by its parent's.
pub fn flat_mirror(package: &Package, pairs: Pairs) -> Result<FlatMirror, Raised> {
    let modules = Modules::of(package);
    let mut found = FlatMirror::default();
    let mut stack = vec![Frame {
        name: package.top.clone(),
        path: String::new(),
        instances: Vec::new(),
        mirror_path: String::new(),
        own: true,
        level: 0,
    }];
    while let Some(frame) = stack.pop() {
        if frame.level >= LEVELS {
            return Err(Raised::new(
                "RecursionError",
                "maximum recursion depth exceeded",
            ));
        }
        let module = modules
            .get(&frame.name)
            .ok_or_else(|| Raised::new("KeyError", ledare_literals::quoted(&frame.name)))?;
        let top = frame.name == package.top;
        let mirrored = match pairs {
            Pairs::Symmetric => false,
            Pairs::SymmetricAndTopMirrored => top,
            Pairs::All => true,
        };
        let (local_nets, local_parts): (Map, Map) = if frame.own && mirrored {
            let nets = symmetry::partial(&modules, &frame.name).map_err(failed)?;
            let mut parts = symmetry::pairs(module).map_err(failed)?;
            parts.extend(symmetry::mirrored(module).map_err(failed)?);
            (nets, parts)
        } else if frame.own {
            let nets = symmetry::mirror(&modules, &frame.name).map_err(failed)?;
            (nets, symmetry::pairs(module).map_err(failed)?)
        } else {
            (Map::new(), Map::new())
        };
        let ports: HashSet<&str> = if top {
            HashSet::new()
        } else {
            module.ports.iter().map(|p| p.name.as_str()).collect()
        };
        let Some(Body::Netlist(netlist)) = &module.body else {
            continue;
        };
        for net in &netlist.nets {
            if ports.contains(net.as_str()) {
                continue;
            }
            let flat = format!("{}{net}", frame.path);
            (found.net_names).insert(flat.clone(), placed_name(&frame.instances, net));
            // One of a pair maps to the same net in the other.
            let image = if frame.own {
                local_nets.get(net)
            } else {
                Some(net)
            };
            match image {
                Some(image) => {
                    (found.nets).insert(flat, format!("{}{image}", frame.mirror_path));
                }
                None => {
                    found.unmirrored.insert(flat);
                }
            }
        }
        for device in &netlist.devices {
            let image = local_parts.get(&device.name).unwrap_or(&device.name);
            found.device_names.insert(
                format!("{}{}", frame.path, device.name),
                placed_name(&frame.instances, &device.name),
            );
            found.devices.insert(
                format!("{}{}", frame.path, device.name),
                format!("{}{image}", frame.mirror_path),
            );
        }
        // Pushed last first, so that they are walked in their order.
        for instance in netlist.instances.iter().rev() {
            let other = local_parts.get(&instance.name).unwrap_or(&instance.name);
            let mut instances = frame.instances.clone();
            instances.push(instance.name.clone());
            stack.push(Frame {
                name: instance.module.clone(),
                path: format!("{}{}", frame.path, net_names::inside(&instance.name, "")),
                instances,
                mirror_path: format!("{}{}", frame.mirror_path, net_names::inside(other, "")),
                own: frame.own && *other == instance.name,
                level: frame.level + 1,
            });
        }
    }
    Ok(found)
}
