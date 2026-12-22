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
mod interior;
mod joint;
pub mod plates;
mod solve;

#[cfg(test)]
#[path = "wiring/tests.rs"]
mod tests;

/// Experimental ways of reducing the wires on a net.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Method {
    /// Short small resistors, keeping all schematic names.
    Contract(Policy),
    /// Eliminate only fast interior nodes. Keep every terminal.
    Interior,
    /// Preserve the DC response between all terminal nodes.
    Terminals,
    /// Preserve contact-weighted mean drops at like terminals of fingers.
    Mean,
    /// Try subdividing each group by voltage drop before taking the mean.
    Bands,
    /// Use a resistor ladder on single-group nets and bands elsewhere.
    Ladder,
    /// Also model current redistribution on large multi-finger transistors
    /// and voltage differences along independent banks of gates.
    Distributed,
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

/// Which network survived the automatic size checks?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    /// Keep the original extraction.
    Full,
    /// Use the distributed fit with matched wires protected.
    Matched,
    /// Also eliminate fast interior nodes on otherwise unreduced wires.
    /// May keep extra contacts on symmetric wires.
    Hybrid,
}

/// Simulation candidate and the strategy used to produce it.
pub struct Sizing {
    /// A subset of the original nodes with the original device models.
    pub cards: Cards,
    /// Full means the cards are exactly those of the input.
    pub selection: Selection,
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
) -> Result<Pins<'a>, String> {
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

type Pins<'a> = BTreeMap<&'a str, (&'a str, Role, usize)>;

struct Plan<'a> {
    module: &'a Module,
    cards: &'a Cards,
    graph: Graph<'a>,
    pins: Pins<'a>,
    nets: BTreeMap<&'a str, Vec<&'a str>>,
    observed: &'a BTreeSet<String>,
    protected: BTreeSet<String>,
}

impl Source<'_> {
    /// Produce simulation cards. A fit which would require nonphysical
    /// elements, more resistors on that wire or an ill-conditioned solve
    /// leaves the wire alone. Discard a rewrite that grows the deck.
    ///
    /// # Errors
    ///
    /// Refuses malformed cards, invalid hierarchies, unresolved observations,
    /// ambiguous resistor components and inconsistent finger metadata.
    pub fn model(&self, module: &Module, method: Method, guard: Guard) -> Result<Cards, String> {
        let plan = self.plan(module, guard)?;
        match method {
            Method::Contract(policy) => plan.contract(policy),
            Method::Interior => plan.interior(plan.cards, guard),
            _ => plan.fit(method),
        }
    }

    /// Choose an experimental sizing model without a per-block setting.
    /// Always keep every distinct contact of devices on shared matched
    /// nets. If the first fit saves enough, try keeping the contacts
    /// on paired top-level wires at no increase in nodes or cards.
    /// Decline small reductions, which can slow a solve down.
    /// This screen predicts cost, not electrical accuracy.
    ///
    /// # Errors
    ///
    /// As for [Self::model]. Unusable numerical fits leave the wire intact.
    pub fn sizing(&self, module: &Module) -> Result<Sizing, String> {
        let plan = self.plan(module, Guard::Matched)?;
        let n = plan.graph.len();
        let k = plan.cards.cards.len();
        let nodes = |cards: &Cards| circuit_cards::nodes(module, cards);
        // At least the schematic roots and all observed nodes must survive.
        if n >= 100 + plan.nets.len().max(self.observed.len()) {
            let matched = plan.fit(Method::Distributed)?;
            let present = nodes(&matched);
            if worth_using(n, k, present.len(), matched.cards.len()) {
                if let Some(cards) = plan.with_symmetry(self.schematic, &matched, &present)? {
                    return Ok(Sizing {
                        cards,
                        selection: Selection::Hybrid,
                    });
                }
                return Ok(Sizing {
                    cards: matched,
                    selection: Selection::Matched,
                });
            }
            // On shared matched nets we may still eliminate wire interiors
            // while preserving DC exactly between all original contacts.
            let hybrid = plan.interior(&matched, Guard::None)?;
            if worth_using(n, k, nodes(&hybrid).len(), hybrid.cards.len()) {
                return Ok(Sizing {
                    cards: hybrid,
                    selection: Selection::Hybrid,
                });
            }
        }
        Ok(Sizing {
            cards: plan.cards.clone(),
            selection: Selection::Full,
        })
    }

    fn plan<'a>(&'a self, module: &'a Module, guard: Guard) -> Result<Plan<'a>, String> {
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
        let protected = match guard {
            Guard::None => BTreeSet::new(),
            Guard::Matched => shared(self.schematic, &flat),
        };
        // Require an exact schematic seed, then follow resistors only.
        // Never strip suffixes from names such as M1.d.
        for &root in graph.keys().filter(|&&n| anchors.contains(n)) {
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
            nodes[1..].sort_unstable();
            nets.insert(root, nodes);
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
        Ok(Plan {
            module,
            cards,
            graph,
            pins,
            nets,
            observed: self.observed,
            protected,
        })
    }
}

// Measured cutoffs on the development circuits. Require both the node
// count and the card count to fall, regardless of which method ran.
fn worth_using(n: usize, k: usize, nodes: usize, cards: usize) -> bool {
    nodes + 100 <= n && 5 * nodes <= 4 * n && 10 * cards <= 9 * k
}

impl Plan<'_> {
    // Try preserving the individual contacts on both members of each
    // top-level net pair. The extra interior pass can pay for them, often
    // on other wires. This consumes the plan so a failed alternative
    // cannot change the guard used by the original fit.
    fn with_symmetry(
        mut self,
        schematic: &Package,
        base: &Cards,
        present: &std::collections::HashSet<String>,
    ) -> Result<Option<Cards>, String> {
        let Some(module::Body::Netlist(netlist)) = schematic
            .modules
            .iter()
            .find(|m| m.name == schematic.top)
            .and_then(|m| m.body.as_ref())
        else {
            return Ok(None);
        };
        if !netlist.intents.iter().any(|i| {
            matches!(
                i.kind,
                Some(intent::Kind::Symmetry(_) | intent::Kind::Mirrored(_))
            )
        }) {
            return Ok(None);
        }
        let modules = circuit::modules::Modules::of(schematic);
        let Ok(images) = circuit::symmetry::partial(&modules, &schematic.top) else {
            // The mapping is optional. Do not guess missing pairs.
            return Ok(None);
        };
        // A declared pair alone must not enable an extra pass over
        // unrelated wires. Pay for a second fit only when the first
        // actually removed a contact on one of the paired nets.
        let mut lost_contact = false;
        for (wire, image) in images {
            if wire == image {
                continue;
            }
            if let Some(nodes) = self.nets.get(wire.as_str())
                && self.protected.insert(wire)
            {
                lost_contact |= nodes
                    .iter()
                    .any(|&n| self.pins.contains_key(n) && !present.contains(n));
            }
        }
        if !lost_contact {
            return Ok(None);
        }
        let held = self.fit(Method::Distributed)?;
        // Interior preserves every remaining contact, including those
        // on the protected wires. Their internal RC nodes may still go.
        let candidate = self.interior(&held, Guard::None)?;
        Ok((candidate.cards.len() <= base.cards.len()
            && candidate != *base
            && circuit_cards::nodes(self.module, &candidate).len() <= present.len())
        .then_some(candidate))
    }

    fn contract(&self, policy: Policy) -> Result<Cards, String> {
        let mut fixed = self.observed.clone();
        for (&root, nodes) in &self.nets {
            fixed.insert(root.to_owned());
            if self.protected.contains(root) {
                fixed.extend(nodes.iter().copied().map(str::to_owned));
            }
        }
        let fixed: Vec<_> = fixed.into_iter().collect();
        let candidate = crate::reduce(self.cards, &fixed, policy)?.cards;
        // A resistor-only stub can lose its last card.
        let nodes = circuit_cards::nodes(self.module, &candidate);
        Ok(if fixed.iter().all(|n| nodes.contains(n)) {
            candidate
        } else {
            self.cards.clone()
        })
    }

    fn edges(&self, nodes: &[&str]) -> Vec<solve::Resistor> {
        let ids: BTreeMap<_, _> = nodes.iter().copied().zip(0..).collect();
        let mut edges = Vec::new();
        for (i, &name) in nodes.iter().enumerate() {
            for &(other, r) in &self.graph[name] {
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
        edges
    }

    // When two large channels meet, current can redistribute across
    // both wires of either transistor. Tag the devices, including their
    // opposite ends. Count distinct channel nodes, irrespective of how
    // many fingers share each one. The fit itself still checks for
    // protected nets, observations and additional terminal groups.
    fn paired(&self) -> BTreeSet<&str> {
        let mut paired = BTreeSet::new();
        for nodes in self.nets.values() {
            if nodes.len() <= 2 * fit::PAIR_CONTACTS {
                continue;
            }
            let mut owners = BTreeMap::<&str, usize>::new();
            for node in &nodes[1..] {
                if let Some((owner, Role::Channel, _)) = self.pins.get(node).copied() {
                    *owners.entry(owner).or_default() += 1;
                }
            }
            if owners.len() == 2 && owners.values().all(|&n| n >= fit::PAIR_CONTACTS) {
                paired.extend(owners.into_keys());
            }
        }
        paired
    }

    fn fit(&self, method: Method) -> Result<Cards, String> {
        let mut result = emit::Rewrite::default();
        let geometry = std::cell::OnceCell::new();
        let mut meshes = Vec::new();
        let mut models = Vec::new();
        let paired = (method == Method::Distributed).then(|| self.paired());
        let ordinary = if paired.is_some() {
            Method::Ladder
        } else {
            method
        };
        for (&root, nodes) in &self.nets {
            if nodes.len() < 3 || self.protected.contains(root) {
                continue;
            }
            let mut groups = BTreeMap::<_, solve::Group>::new();
            for (i, &name) in nodes.iter().enumerate().skip(1) {
                let pin = self.pins.get(name).copied();
                if self.observed.contains(name) || (method == Method::Terminals && pin.is_some()) {
                    groups
                        .entry((name, Role::Separate))
                        .or_default()
                        .push((i, 1));
                } else if let Some((device, role, count)) = pin {
                    groups.entry((device, role)).or_default().push((i, count));
                }
            }
            let edges = self.edges(nodes);
            let distribution = paired.as_ref().and_then(|devices| {
                let mut keys = groups.keys().copied();
                let channels = match (keys.next(), keys.next(), keys.next()) {
                    (Some((_, Role::Channel)), None, None) => 1,
                    (Some((a, Role::Channel)), Some((b, Role::Body)), None) if a == b => 1,
                    (Some((_, Role::Channel)), Some((_, Role::Channel)), None) => 2,
                    _ => return None,
                };
                let pair = groups.keys().any(|(name, _)| devices.contains(name));
                Some((channels, pair))
            });
            // A gate bank can have its own branch while the single
            // contacts driving it lie on the other side of the root.
            let gate = if method == Method::Distributed && groups.len() > 1 {
                let mut banks = groups.iter().enumerate().filter(|(_, (_, g))| g.len() > 1);
                match (banks.next(), banks.next()) {
                    (Some((i, ((_, Role::Gate), _))), None) => Some(i),
                    _ => None,
                }
            } else {
                None
            };
            let groups: Vec<_> = groups.into_values().collect();
            if let Some((channels, pair)) = distribution
                && let Some(special) =
                    fit::distributed(nodes, &edges, &groups, channels, pair, || {
                        geometry.get_or_init(|| fit::geometry(self.cards))
                    })
            {
                match special {
                    fit::Distribution::Mesh(model) => {
                        meshes.push(joint::Side {
                            names: nodes,
                            edges,
                            channels: groups.into_iter().take(channels).collect(),
                            index: models.len(),
                        });
                        models.push((nodes.as_slice(), model));
                    }
                    fit::Distribution::Tree(model) => models.push((nodes.as_slice(), model)),
                }
                continue;
            }
            if let Some(fit) = fit::fit(nodes.len(), &edges, &groups, ordinary, gate) {
                models.push((nodes.as_slice(), fit));
            }
        }
        // Only the meshes can participate in a joint load experiment.
        joint::adjust(self.cards, &meshes, &mut models);
        for (nodes, model) in models {
            result.insert(nodes, model);
        }
        result.finish(self.cards)
    }

    fn interior(&self, cards: &Cards, guard: Guard) -> Result<Cards, String> {
        let present = circuit_cards::nodes(self.module, cards);
        let mut loads = BTreeMap::<_, Vec<_>>::new();
        for card in &cards.cards {
            if let Some(Element::Capacitor(c)) = &card.element {
                let value = circuit_cards::number(&c.value, 0).map_err(|e| e.to_string())?;
                for node in &c.nets {
                    loads.entry(node.as_str()).or_default().push(value);
                }
            }
        }
        let mut result = emit::Rewrite::default();
        for (&root, nodes) in &self.nets {
            // A successful fit removes at least one node, and has no
            // remaining interiors. All other wires retain their original
            // resistors. Couplings at their far ends may have moved.
            if nodes.len() < 2
                || (guard == Guard::Matched && self.protected.contains(root))
                || !nodes.iter().all(|&n| present.contains(n))
            {
                continue;
            }
            let fixed: Vec<_> = nodes
                .iter()
                .map(|&name| {
                    name == root || self.pins.contains_key(name) || self.observed.contains(name)
                })
                .collect();
            if fixed.iter().all(|&b| b) {
                continue;
            }
            let load = nodes
                .iter()
                .map(|&name| {
                    let mut terms = loads.remove(name).unwrap_or_default();
                    terms.sort_unstable_by(f64::total_cmp);
                    terms.iter().sum()
                })
                .collect();
            if let Some(fit) = interior::fit(&self.edges(nodes), &fixed, load) {
                result.insert(nodes, fit);
            }
        }
        let candidate = result.finish(cards)?;
        let after = circuit_cards::nodes(self.module, &candidate);
        if self.nets.keys().any(|&n| !after.contains(n))
            || self.observed.iter().any(|n| !after.contains(n))
        {
            return Ok(cards.clone());
        }
        Ok(candidate)
    }
}
