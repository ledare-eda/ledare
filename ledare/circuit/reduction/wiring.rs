// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Simplify the wires of an extracted module using its source schematic
//! and the correspondence of extracted fingers to schematic transistors.
//! Keep all nonlinear devices. No simulation results enter the reduction.

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::cards::card::Element;
use circuit_rust_proto::ledare::{Cards, Module, Package, device, intent, match_group, module};

use crate::Policy;

mod emit;
mod fit;
mod solve;

#[cfg(test)]
#[path = "wiring/tests.rs"]
mod tests;

/// Experimental ways of reducing the wires on a net.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Method {
    /// Short small resistors, keeping all schematic names.
    Contract(Policy),
    /// Preserve the DC response between all terminal nodes.
    Terminals,
    /// Preserve contact-weighted mean drops at like terminals of fingers.
    Mean,
    /// Try subdividing each group by voltage drop before taking the mean.
    Bands,
    /// Use a resistor ladder on single-group nets and bands elsewhere.
    Ladder,
}

/// Additional protection, beyond ports, schematic nets and observed nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    /// No further restrictions.
    None,
    /// Leave the wires of nets shared by members asking for matched
    /// wiring drops intact, including nets on the symmetry axis.
    Matched,
}

/// Facts about a validated, flat extraction, supplied by the caller.
/// Device names here are card names, never SPICE syntax to be reparsed.
pub struct Source<'a> {
    /// The extraction's original schematic, with its hierarchy.
    pub schematic: &'a Package,
    /// Extracted MOS card name to slash-separated schematic device path.
    /// An absent entry (e.g. a dummy) keeps its terminals distinct.
    pub fingers: &'a BTreeMap<String, String>,
    /// Additional extracted node names which must remain individually
    /// addressable, including all constituents of a placed pin.
    pub observed: &'a BTreeSet<String>,
}

// Include groups in placed blocks, and keep a group's members distinct
// from one another even when both are instances. The three non-body
// terminals of a matched MOS device can meet at a shared source, gate,
// drain or some combination of these.
fn shared(schematic: &Package, flat: &[net_names::SchematicDevice<'_>]) -> BTreeSet<String> {
    let modules: BTreeMap<_, _> = schematic.modules.iter().map(|m| (&m.name, m)).collect();
    let mut first = BTreeMap::new();
    let mut shared = BTreeSet::new();
    for d in flat {
        let count = match d.message.kind {
            Some(device::Kind::Mosfet(_)) => 3,
            Some(device::Kind::PdkResistor(_) | device::Kind::PdkCapacitor(_)) => 2,
            None
            | Some(
                device::Kind::PdkDiode(_)
                | device::Kind::IdealResistor(_)
                | device::Kind::IdealCapacitor(_)
                | device::Kind::IdealInductor(_)
                | device::Kind::VoltageSource(_)
                | device::Kind::CurrentSource(_)
                | device::Kind::Vcvs(_)
                | device::Kind::Vccs(_)
                | device::Kind::Switch(_),
            ) => continue,
        };
        let mut path = d.path.as_str();
        let mut module = modules[&schematic.top];
        while let Some(module::Body::Netlist(netlist)) = &module.body {
            let (member, rest) = path.split_once('/').unwrap_or((path, ""));
            let prefix = &d.path[..d.path.len() - path.len()];
            for (i, request) in netlist.intents.iter().enumerate() {
                let Some(intent::Kind::Match(group)) = &request.kind else {
                    continue;
                };
                if group.members.iter().any(|m| m == member)
                    && group
                        .electrical
                        .iter()
                        .any(|e| e.to_i32() == match_group::Electrical::WIRING_DROP_MATCH as i32)
                {
                    for net in d.device.nets.iter().take(count) {
                        let found = first.entry((prefix, i, net)).or_insert(member);
                        if *found != member {
                            shared.insert(net.clone());
                        }
                    }
                }
            }
            if rest.is_empty() {
                break;
            }
            let child = netlist
                .instances
                .iter()
                .find(|c| c.name == member)
                .expect("walked instance");
            module = modules[&child.module];
            path = rest;
        }
    }
    shared
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Gate,
    Channel,
    Body,
    Separate,
}

// Group contacts of one kind on one device, inside a single net. A
// diffusion shared by two fingers carries two contacts. A node shared
// by different kinds or devices stays on its own. Source and drain are
// interchangeable in the extraction, hence the single channel role.
fn contacts<'a>(
    cards: &'a Cards,
    fingers: &'a BTreeMap<String, String>,
    flat: &[net_names::SchematicDevice<'_>],
    roots: &BTreeMap<&str, &str>,
) -> Result<BTreeMap<&'a str, (&'a str, Role, usize)>, String> {
    let devices: BTreeMap<_, _> = flat.iter().map(|d| (&d.path, d)).collect();
    let mut pins = BTreeMap::new();
    let mut seen = 0;
    for card in &cards.cards {
        let Some(Element::Device(d)) = &card.element else {
            continue;
        };
        let owner = fingers.get(&card.name);
        if let Some(path) = owner {
            let Some(device) = devices.get(path) else {
                return Err(format!("unknown device {path} for {}", card.name));
            };
            let n = &device.device.nets;
            let nets: Vec<_> = d.nets.iter().map(|s| roots[s.as_str()]).collect();
            if !matches!(device.message.kind, Some(device::Kind::Mosfet(_)))
                || d.cell != device.device.cell
                || nets.len() != 4
                || nets[1] != n[1]
                || nets[3] != n[3]
                || !((nets[0] == n[0] && nets[2] == n[2]) || (nets[0] == n[2] && nets[2] == n[0]))
            {
                return Err(format!("{} is not a finger of {path}", card.name));
            }
            seen += 1;
        }
        for (i, name) in d.nets.iter().enumerate() {
            let node = name.as_str();
            let (device, role) = match owner {
                Some(owner) => (
                    owner.as_str(),
                    [Role::Channel, Role::Gate, Role::Channel, Role::Body][i],
                ),
                None => (node, Role::Separate),
            };
            let pin = pins.entry(node).or_insert((device, role, 0));
            if pin.0 != device || pin.1 != role {
                *pin = (node, Role::Separate, 0);
            }
            pin.2 += 1;
        }
    }
    if seen != fingers.len() {
        return Err("unresolved MOS card in finger map".into());
    }
    Ok(pins)
}

type Graph<'a> = BTreeMap<&'a str, Vec<(&'a str, f64)>>;

fn graph<'a>(module: &'a Module, cards: &'a Cards) -> Result<Graph<'a>, String> {
    let mut graph = Graph::new();
    for port in &module.ports {
        graph.entry(&port.name).or_default();
    }
    let mut names = BTreeSet::new();
    for card in &cards.cards {
        if !names.insert(card.name.to_ascii_lowercase()) {
            return Err(format!("duplicate card {}", card.name));
        }
        let Some(element) = &card.element else {
            return Err(format!("empty card {}", card.name));
        };
        for node in circuit_cards::nets(card) {
            graph.entry(node).or_default();
        }
        if let Element::Resistor(rc) | Element::Capacitor(rc) = element {
            let [a, b] = rc.nets.as_slice() else {
                return Err(format!("{} needs two nodes", card.name));
            };
            let value = circuit_cards::number(&rc.value, 0).map_err(|e| e.to_string())?;
            if matches!(element, Element::Resistor(_)) {
                if value <= 0. {
                    return Err(format!("{} has zero resistance", card.name));
                }
                graph.entry(a).or_default().push((b, value));
                graph.entry(b).or_default().push((a, value));
            }
        }
    }
    Ok(graph)
}

impl Source<'_> {
    /// Produce simulation cards. A fit which would require nonphysical
    /// elements, dense fill or an ill-conditioned solve leaves that net
    /// alone. A reduction that grows the deck is discarded.
    ///
    /// # Errors
    ///
    /// Refuses malformed cards, invalid hierarchies, unresolved observations,
    /// ambiguous resistor components and inconsistent finger metadata.
    pub fn model(&self, module: &Module, method: Method, guard: Guard) -> Result<Cards, String> {
        let cards = circuit_cards::body(module).ok_or("expected an extraction")?;
        let graph = graph(module, cards)?;
        let flat = net_names::schematic_devices_with_paths(self.schematic).map_err(|e| e.words)?;
        let top = self
            .schematic
            .modules
            .iter()
            .find(|m| m.name == self.schematic.top)
            .ok_or("missing top")?;
        let mut anchors = net_names::flat_nets_of(top, flat.iter().map(|d| &d.device));
        anchors.extend(module.ports.iter().map(|p| p.name.clone()));
        // A child's local net can be present without any device terminal,
        // e.g. a shield. Only descend into prefixes seen in the extraction.
        let modules: BTreeMap<_, _> = self
            .schematic
            .modules
            .iter()
            .map(|m| (&m.name, m))
            .collect();
        let mut todo = vec![(top, String::new())];
        while let Some((m, prefix)) = todo.pop() {
            let Some(module::Body::Netlist(b)) = &m.body else {
                return Err(format!("missing schematic for {}", m.name));
            };
            for net in &b.nets {
                if !m.ports.iter().any(|p| p.name == *net) {
                    anchors.insert(format!("{prefix}{net}"));
                }
            }
            for child in &b.instances {
                let name = format!("{prefix}{}", net_names::inside(&child.name, ""));
                if graph
                    .range(name.as_str()..)
                    .next()
                    .is_some_and(|(key, _)| key.starts_with(&name))
                {
                    todo.push((modules[&child.module], name));
                }
            }
        }
        let mut roots = BTreeMap::new();
        let mut nets = BTreeMap::new();
        let mut fixed = self.observed.clone();
        let protected = match guard {
            Guard::None => BTreeSet::new(),
            Guard::Matched => shared(self.schematic, &flat),
        };
        // Require an exact schematic seed, then follow resistors only.
        // Never strip suffixes from names such as M1.d.
        for &root in graph.keys().filter(|&&n| anchors.contains(n)) {
            fixed.insert(root.to_owned());
            let mut nodes = vec![];
            let mut todo = vec![root];
            while let Some(i) = todo.pop() {
                if let Some(before) = roots.insert(i, root) {
                    if before != root {
                        return Err(format!("both {before} and {root} on one wire"));
                    }
                    continue;
                }
                nodes.push(i);
                todo.extend(graph[i].iter().map(|&(j, _)| j));
            }
            if protected.contains(root) {
                fixed.extend(nodes.into_iter().map(str::to_owned));
            } else if nodes.len() > 1 {
                nodes[1..].sort_unstable();
                nets.insert(root, nodes);
            }
        }
        if let Some(node) = graph.keys().find(|&&n| !roots.contains_key(n)) {
            return Err(format!("no schematic name for {node}"));
        }
        if let Some(node) = self
            .observed
            .iter()
            .find(|n| !graph.contains_key(n.as_str()))
        {
            return Err(format!("missing observed node {node}"));
        }
        let pins = contacts(cards, self.fingers, &flat, &roots)?;
        if let Method::Contract(policy) = method {
            let fixed: Vec<_> = fixed.into_iter().collect();
            let candidate = crate::reduce(cards, &fixed, policy)?.cards;
            // A resistor-only stub can lose its last card.
            let nodes = circuit_cards::nodes(module, &candidate);
            return Ok(if fixed.iter().all(|n| nodes.contains(n)) {
                candidate
            } else {
                cards.clone()
            });
        }
        let mut result = emit::Rewrite::default();
        for nodes in nets.into_values() {
            let mut groups = BTreeMap::<_, solve::Group>::new();
            let ids: BTreeMap<_, _> = nodes.iter().copied().zip(0..).collect();
            let mut edges = Vec::new();
            for (i, &name) in nodes.iter().enumerate() {
                if i != 0 {
                    let pin = pins.get(name).copied();
                    if self.observed.contains(name)
                        || (method == Method::Terminals && pin.is_some())
                    {
                        groups
                            .entry((name, Role::Separate))
                            .or_default()
                            .push((i, 1));
                    } else if let Some((device, role, count)) = pin {
                        groups.entry((device, role)).or_default().push((i, count));
                    }
                }
                for &(other, r) in &graph[name] {
                    let j = ids[other];
                    if i < j {
                        edges.push((i, j, r));
                    }
                }
            }
            edges.sort_unstable_by(|a, b| {
                (a.0, a.1)
                    .cmp(&(b.0, b.1))
                    .then_with(|| a.2.total_cmp(&b.2))
            });
            let groups: Vec<_> = groups.into_values().collect();
            if let Some(fit) = fit::fit(nodes.len(), &edges, &groups, method) {
                result.insert(&nodes, fit);
            }
        }
        result.finish(cards)
    }
}
