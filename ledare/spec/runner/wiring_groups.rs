// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The groups of nets that a look's `wiring_ablation(..., together = {...})`
//! names, each one side of the classes ([`Named::groups`]). They are found of
//! the block's schematic alone, so that `<name>_check`, which has no extraction,
//! refuses what the pool's planning would.

use std::collections::BTreeMap;

use circuit::modules::Modules;
use circuit_references::{ConnectionForm, INSIDE, Reference as Path, connection, join};
use circuit_rust_proto::ledare::{Instance, Module, Package, module};
use flat_mirror::{FlatMirror, Pairs, flat_mirror};
use reference_kinds::Kind;
use spec_format::model::{NetGroup, Reference};
use spec_format::references::{kind, written};
use spec_format::{At, listed};
use spec_lowered::Refusal;

use crate::Side;

/// A block's schematic with the name that sign-off gives each of its nets and the
/// net's mirror image.
pub(crate) struct Named<'a> {
    schematic: &'a Package,
    pub mirror: FlatMirror,
    /// Why no net has an image, where the schematic's pairs contradict each other.
    pub one_sided: Option<String>,
}

impl<'a> Named<'a> {
    pub fn of(schematic: &'a Package) -> Result<Named<'a>, String> {
        let contradiction = match flat_mirror(schematic, Pairs::All) {
            Ok(mirror) => {
                return Ok(Named {
                    schematic,
                    mirror,
                    one_sided: None,
                });
            }
            Err(refused) => refused.words,
        };
        let mut unpaired = schematic.clone();
        for module in &mut unpaired.modules {
            if let Some(module::Body::Netlist(netlist)) = &mut module.body {
                netlist.intents.clear();
            }
        }
        let mirror = flat_mirror(&unpaired, Pairs::All).map_err(|refused| refused.words)?;
        Ok(Named {
            schematic,
            mirror,
            one_sided: Some(contradiction),
        })
    }

    /// The groups of `together` of the block placed as `element`, by the flat name
    /// of each net that they have; or why each that can't be one side can't, at its
    /// place.
    pub fn groups(
        &self,
        together: &[NetGroup],
        element: &str,
    ) -> Result<BTreeMap<String, Side>, Vec<Refusal>> {
        let block = Placed {
            element,
            modules: Modules::of(self.schematic),
            top: &self.schematic.top,
            nets: (self.mirror.net_names.iter())
                .map(|(flat, name)| (name.as_str(), flat.as_str()))
                .collect(),
        };
        let mut refusals: Vec<Refusal> = Vec::new();
        // Each net's group, and what lists it there.
        let mut members: BTreeMap<&str, (&NetGroup, &Reference)> = BTreeMap::new();
        for group in together {
            if block.nets.contains_key(&*group.name) {
                let why = format!(
                    "{} is a net of the block, whose cases a group of its name would hide: name the group otherwise",
                    group.name
                );
                refusals.push((At::of(&group.place), why));
            }
            for given in &group.nets {
                let refused = match block.found(given) {
                    Ok(nets) => (nets.into_iter())
                        .find_map(|net| Some((net, members.insert(net, (group, given))?)))
                        .map(|(net, (other, by))| {
                            format!(
                                "the net {} is in {} by {} and in {} by {}, and counts once: leave one out",
                                self.mirror.net_name(net),
                                other.name,
                                written(by),
                                group.name,
                                written(given)
                            )
                        }),
                    Err(why) => Some(why),
                };
                refusals.extend(refused.map(|why| (At::of(&given.place), why)));
            }
        }
        if refusals.is_empty() {
            refusals = self.without_images(&members, &block);
        }
        if !refusals.is_empty() {
            return Err(refusals);
        }
        let mut sides: BTreeMap<&str, Side> = BTreeMap::new();
        for (net, (group, _)) in &members {
            let side = sides.entry(&group.name).or_insert_with(|| Side {
                name: group.name.clone(),
                nets: Vec::new(),
            });
            side.nets.push((*net).to_string());
        }
        Ok((members.iter())
            .map(|(net, (group, _))| ((*net).to_string(), sides[&*group.name].clone()))
            .collect())
    }

    /// Why each reference of `members`, each net's group and what lists it there, that
    /// gives its group a net whose mirror image the group lacks can't, and what to add.
    fn without_images(
        &self,
        members: &BTreeMap<&str, (&NetGroup, &Reference)>,
        block: &Placed,
    ) -> Vec<Refusal> {
        let mut refusals: BTreeMap<(u32, String), Refusal> = BTreeMap::new();
        for (net, (group, given)) in members {
            let image = self.mirror.net(net);
            let Some(name) = self.mirror.net_names.get(image) else {
                continue;
            };
            let other = members.get(image).map(|(other, _)| &*other.name);
            if image == *net || other == Some(&*group.name) {
                continue;
            }
            // A block that is another's image, whole.
            let add = (kind(given) == Some(Kind::Part))
                .then(|| {
                    let (_, part) = given.name.split_once(INSIDE)?;
                    let inner = self.mirror.net_names.get(*net)?.strip_prefix(part)?;
                    let image = name.strip_suffix(inner)?;
                    Some(Kind::Part.written(&join([block.element, image])))
                })
                .flatten()
                .unwrap_or_else(|| block.written(name));
            let of = other.map_or_else(String::new, |other| format!(" of {other}"));
            let why = format!(
                "{} has {} without its mirror image, and taking the wiring off one of the two alone would measure the imbalance that this makes: add {add}{of} to it",
                group.name,
                written(given)
            );
            let place = given.place.as_option().map_or(0, |place| place.start);
            (refusals.entry((place, written(given)))).or_insert((At::of(&given.place), why));
        }
        refusals.into_values().collect()
    }
}

/// A block's schematic as a testbench places it.
struct Placed<'a> {
    /// The instance's name, `DUT`.
    element: &'a str,
    modules: Modules<'a>,
    top: &'a str,
    /// Each net's flat name, by its path inside the block.
    nets: BTreeMap<&'a str, &'a str>,
}

impl<'a> Placed<'a> {
    /// The nets that `given` has, by their flat names; or why it has none.
    fn found(&self, given: &Reference) -> Result<Vec<&'a str>, String> {
        let as_written = written(given);
        let given_kind = kind(given);
        let Path { mut path, mut leaf } = Path::split(&given.name);
        if let (Some(Kind::PartPort), Some(ConnectionForm { part, name })) =
            (given_kind, ConnectionForm::split(leaf))
        {
            path.push(part);
            leaf = name;
        }
        let as_net = Kind::Net.written(&join([self.element, "tail"]));
        let Some((_, path)) = (path.split_first()).filter(|(first, _)| **first == self.element)
        else {
            return Err(format!(
                "{as_written} is of nothing inside {}, the fixture's block under test, as {as_net} is",
                self.element
            ));
        };
        let whole = join(path.iter().chain([&leaf]));
        let none = |what: &str| {
            let mut why = format!("{as_written} names no {what} of the block's schematic");
            // What it could have been, where the block that would have it is there.
            let module = self.reached(path).map(|(module, _)| module);
            let names = module.map_or_else(Vec::new, |module| names(module, given_kind));
            if !names.is_empty() {
                why.push_str(&format!(": those there are {}", listed(&names)));
            }
            why
        };
        match given_kind {
            Some(Kind::Part) => {
                let nets: Vec<&str> = (self.nets.iter())
                    .filter(|(name, _)| {
                        (name.strip_prefix(&*whole)).is_some_and(|rest| rest.starts_with(INSIDE))
                    })
                    .map(|(_, flat)| *flat)
                    .collect();
                if !nets.is_empty() {
                    return Ok(nets);
                }
                if let Some((block, _)) = self.reached(&[path, &[leaf]].concat()) {
                    let port = block.ports.first().map_or("p", |port| &port.name);
                    return Err(format!(
                        "{as_written} has no net of its own: name those that its ports are on, as {}",
                        Kind::PartPort.written(&connection(&join([self.element, &*whole]), port))
                    ));
                }
                let device = (self.reached(path))
                    .and_then(|(module, _)| netlist(module))
                    .is_some_and(|found| found.devices.iter().any(|device| device.name == leaf));
                Err(if device {
                    format!(
                        "{as_written} is a device, which has no net inside: name the nets that it is on, as {as_net}"
                    )
                } else {
                    none("part")
                })
            }
            Some(Kind::PartPort) => (self.on_port(path, leaf))
                .and_then(|net| self.nets.get(&*net))
                .map(|net| vec![*net])
                .ok_or_else(|| none("port")),
            _ => {
                let module = self.reached(path).map(|(module, _)| module);
                if module.is_some_and(|module| has_port(module, leaf)) {
                    let port = connection(&join([self.element].iter().chain(path)), leaf);
                    return Err(format!(
                        "{as_written} is of a port: write {}",
                        Kind::PartPort.written(&port)
                    ));
                }
                (self.nets.get(&*whole))
                    .map(|net| vec![*net])
                    .ok_or_else(|| none("net"))
            }
        }
    }

    /// The net, by its path, that the port `port` of the block at `path` is on, of
    /// the outermost block that has it; none where there is no such port.
    fn on_port(&self, path: &[&str], port: &str) -> Option<String> {
        let (mut module, mut placed) = self.reached(path)?;
        let mut net = has_port(module, port).then_some(port)?;
        while let Some(instance) = placed.pop() {
            net = (instance.connections.iter())
                .find(|connection| connection.port == net)
                .map(|connection| &*connection.net)?;
            (module, _) = self.reached(&path[..placed.len()])?;
            if !has_port(module, net) {
                break;
            }
        }
        Some(join(path[..placed.len()].iter().chain([&net])))
    }

    /// The module of the block at `path`, and each instance on the way to it.
    fn reached(&self, path: &[&str]) -> Option<(&'a Module, Vec<&'a Instance>)> {
        let mut module = self.modules.get(self.top)?;
        let mut placed = Vec::new();
        for name in path {
            let instance = (netlist(module)?.instances.iter()).find(|found| found.name == *name)?;
            module = self.modules.get(&instance.module)?;
            placed.push(instance);
        }
        Some((module, placed))
    }

    /// The net `name`, by its path inside the block, as a group lists it.
    fn written(&self, name: &str) -> String {
        if (self.modules.get(self.top)).is_some_and(|top| has_port(top, name)) {
            Kind::PartPort.written(&connection(self.element, name))
        } else {
            Kind::Net.written(&join([self.element, name]))
        }
    }
}

/// What `module` has that a reference of `kind` in a group names, by its names.
fn names(module: &Module, kind: Option<Kind>) -> Vec<&str> {
    let ports = module.ports.iter().map(|port| &*port.name);
    let netlist = netlist(module);
    match kind {
        Some(Kind::PartPort) => ports.collect(),
        Some(Kind::Part) => (netlist.iter().flat_map(|netlist| &netlist.instances))
            .map(|instance| &*instance.name)
            .collect(),
        _ => (netlist.iter().flat_map(|netlist| &netlist.nets))
            .map(|net| &**net)
            .filter(|net| !has_port(module, net))
            .collect(),
    }
}

fn has_port(module: &Module, name: &str) -> bool {
    module.ports.iter().any(|port| port.name == name)
}

fn netlist(module: &Module) -> Option<&circuit_rust_proto::ledare::Netlist> {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => Some(netlist),
        _ => None,
    }
}
