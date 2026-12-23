// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Simplify the wires of an extracted module using its source schematic
//! and the correspondence of extracted fingers to schematic transistors.
//! Keep all nonlinear devices. No simulation results enter the reduction.

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::cards::card::Element;
use circuit_rust_proto::ledare::{Cards, Module, Package, device, intent, match_group, module};

use crate::{Policy, Reduced};

mod cells;
mod emit;
mod fit;
mod interior;
mod joint;
mod logic;
pub mod plates;
mod rank;
mod solve;
mod sparse;

#[cfg(test)]
#[path = "wiring/random_tests.rs"]
mod random_tests;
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
    /// Eliminate weakly loaded contacts in complementary MOS logic.
    Logic,
    /// A matched fit picked only by the aggressive savings test.
    CompactMatched,
    /// Local moves, including weakly loaded channel contacts.
    Local,
    /// Approximate the impedance of the remaining terminal groups.
    Sparse,
}

/// Simulation candidate and the strategy used to produce it.
pub struct Sizing {
    /// The original device models with their candidate wiring. A group of
    /// interchangeable contacts can share a new tap.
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
// drain or some combination of these. Separately identify the common
// source of a pair driven by two sensitive signals. Current imbalance
// in that wire can change the input offset even at very low DC drops.
fn shared(
    schematic: &Package,
    flat: &[net_names::SchematicDevice<'_>],
) -> (BTreeSet<String>, BTreeSet<String>) {
    let modules: BTreeMap<_, _> = schematic.modules.iter().map(|m| (&m.name, m)).collect();
    let mut first = BTreeMap::new();
    let mut shared = BTreeSet::new();
    let mut gates = BTreeMap::new();
    let mut sources = BTreeSet::new();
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
                    // Require the transistor itself to be a member. Its
                    // local source is unambiguous in the schematic even
                    // if extraction interchanges drain and source.
                    if rest.is_empty()
                        && let Some(device::Kind::Mosfet(mos)) = &d.message.kind
                        && !module.ports.iter().any(|p| p.name == mos.s)
                        && netlist.intents.iter().any(|intent| {
                            matches!(&intent.kind, Some(intent::Kind::Sensitive(s)) if s.net == mos.g)
                        })
                    {
                        let source = &d.device.nets[2];
                        let gate = &d.device.nets[1];
                        if gates
                            .insert((prefix, i, source), gate)
                            .is_some_and(|other| other != gate)
                        {
                            sources.insert(source.clone());
                        }
                    }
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
    (shared, sources)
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
                // Even if this pin becomes a singleton group, keep the full
                // multiplicity independent of the order of the device cards.
                *pin = (node, Role::Separate, pin.2);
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
    sources: BTreeSet<String>,
    order: rank::Order<'a>,
}

/// How a caller of [Source::aggressive] supplied the observed node names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preserve {
    /// Retain the named taps on their wires, including placed pins.
    Taps,
    /// Also preserve original passive cards within fully observed wires.
    /// Include every node of a probed or broken wire in [Source::observed].
    Wires,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Search {
    Standard,
    Logic,
    Aggressive(Preserve),
}

/// Each net of `schematic`, by its flat name, with the nodes of its wire in
/// `module`, an extraction of it. A net that the extraction doesn't have has
/// none.
///
/// # Errors
///
/// As for [`Source::model`].
pub fn wires(
    schematic: &Package,
    module: &Module,
) -> Result<BTreeMap<String, Vec<String>>, String> {
    let source = Source {
        schematic,
        fingers: &BTreeMap::new(),
        observed: &BTreeSet::new(),
    };
    let (plan, nets) = source.unordered(module, Guard::None)?;
    let nodes = |net: &str| plan.nets.get(net).into_iter().flatten();
    Ok(nets
        .into_iter()
        .map(|net| {
            let nodes = nodes(&net).map(|&node| node.to_owned()).collect();
            (net, nodes)
        })
        .collect())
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
        if let Method::Contract(policy) = method {
            return Ok(self.unordered(module, guard)?.0.contract(policy)?.cards);
        }
        let plan = self.plan(module, guard)?;
        match method {
            Method::Interior => plan.interior(plan.cards, guard),
            _ => plan.fit(method),
        }
    }

    /// Join each wire into a node of its schematic net's name, which leaves
    /// the devices and the total capacitance between each pair of wires. A
    /// wire whose nodes are all in [Self::observed] stays as it is. One
    /// with some of them there keeps the resistors between those.
    ///
    /// # Errors
    ///
    /// As for [Self::model].
    pub fn capacitance(&self, module: &Module) -> Result<Reduced, String> {
        self.unordered(module, Guard::None)?
            .0
            .contract(Policy::Threshold(f64::MAX))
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
        self.choose(module, Search::Standard)
    }

    /// Also try moving weakly loaded contacts in complementary MOS logic
    /// if [Self::sizing] would return the full extraction. This can move
    /// clock edges even when every timing check passes.
    ///
    /// [Self::observed] keeps individual taps. This rewrites
    /// passive cards even on wires where every tap remains. Do not use it
    /// when a probe or loop break requires the original passive cards.
    ///
    /// # Errors
    ///
    /// As for [Self::sizing].
    pub fn sizing_with_logic(&self, module: &Module) -> Result<Sizing, String> {
        self.choose(module, Search::Logic)
    }

    /// Also try moving weakly loaded channel terminals and using a
    /// sparse approximation to the wire impedances. Select among
    /// passive models by size. This can spend matching accuracy,
    /// alter clock edges and change settling or pass/fail results.
    ///
    /// Keeps the names in [Self::observed]. For probes and loop breaks
    /// include the whole wire and request [Preserve::Wires].
    ///
    /// # Errors
    ///
    /// As for [Self::sizing].
    pub fn aggressive(&self, module: &Module, preserve: Preserve) -> Result<Sizing, String> {
        self.choose(module, Search::Aggressive(preserve))
    }

    fn choose(&self, module: &Module, search: Search) -> Result<Sizing, String> {
        let (plan, anchors) = self.unordered(module, Guard::Matched)?;
        let n = plan.graph.len();
        let lower = plan.nets.len().max(self.observed.len());
        // Every root and every observed node has to survive.
        if (!matches!(search, Search::Aggressive(_)) && n < 100 + lower) || 5 * lower > 4 * n {
            return Ok(plan.full());
        }
        let plan = plan.ordered(anchors);
        let matched = plan.fit(Method::Distributed)?;
        let default = if n < 100 + lower {
            plan.full()
        } else {
            plan.standard(self, &matched, search)?
        };
        if let Search::Aggressive(preserve) = search {
            self.smaller(&plan, &matched, default, preserve)
        } else {
            Ok(default)
        }
    }

    fn smaller(
        &self,
        plan: &Plan,
        matched: &Cards,
        default: Sizing,
        preserve: Preserve,
    ) -> Result<Sizing, String> {
        // Prefer the simpler approximation only for a material further
        // saving. This is a work estimate, not a simulator cost bound.
        let n = plan.graph.len();
        let k = plan.cards.cards.len();
        let nodes = |cards: &Cards| circuit_cards::nodes(plan.module, cards).len();
        let cost = |cards: &Cards| 4 * nodes(cards) + cards.cards.len();
        let mut best = cost(&default.cards);
        let limit = 9 * best;
        let mut result = default;
        let logic = result.selection == Selection::Logic;
        let mut consider = |cards: Cards, selection| {
            let count = nodes(&cards);
            let score = 4 * count + cards.cards.len();
            if 5 * count <= 4 * n
                && 10 * cards.cards.len() <= 9 * k
                && 10 * score <= limit
                && score < best
            {
                best = score;
                result = Sizing { cards, selection };
            }
        };
        if logic {
            if let Some(cards) = logic::local(self, plan, preserve) {
                consider(cards, Selection::Local);
            }
        } else {
            // Apply one of two alternatives to what the distributed
            // model left. Even a match-protected wire can change here.
            // Use the new circuit to weigh terminal and capacitor moves.
            let mut input = plan.module.clone();
            input.body = Some(module::Body::Cards(Box::new(matched.clone())));
            let mut remaining = self.plan(&input, Guard::None)?;
            remaining.sources.clone_from(&plan.sources);
            remaining.protected.extend(plan.sources.iter().cloned());
            for (&wire, original) in &plan.nets {
                if remaining
                    .nets
                    .get(wire)
                    .is_some_and(|new| new.len() < original.len())
                {
                    remaining.protected.insert(wire.to_string());
                }
            }
            // The first pass can change an adjacent wire's signature.
            // Keep the original comparisons on untouched wires too.
            // Include the fitted wires in the packing guard. Although
            // there is no second resistive fit for them, capacitor
            // packing could still change their transferred charges.
            remaining.order.between.extend(&plan.order.between);
            for group in &plan.order.peers {
                if group.wires.iter().all(|a| {
                    remaining.nets.get(a[0]).is_some_and(|b| {
                        b.len() == a.len() && a.iter().all(|&n| remaining.graph.contains_key(n))
                    })
                }) {
                    remaining.order.peers.push(group.clone());
                }
            }
            if let Some(cards) = logic::local(self, &remaining, preserve) {
                consider(cards, Selection::Local);
            }
            let sparse = sparse::extend(self, plan, matched)?;
            let method = if sparse == *matched {
                Selection::CompactMatched
            } else {
                Selection::Sparse
            };
            consider(sparse, method);
        }
        Ok(result)
    }

    fn plan<'a>(&'a self, module: &'a Module, guard: Guard) -> Result<Plan<'a>, String> {
        let (plan, anchors) = self.unordered(module, guard)?;
        Ok(plan.ordered(anchors))
    }

    // Validate even a circuit that will fail the cheap size screen.
    // Wait with electrical ordering until we know we can use it.
    fn unordered<'a>(
        &'a self,
        module: &'a Module,
        guard: Guard,
    ) -> Result<(Plan<'a>, std::collections::HashSet<String>), String> {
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
        let (protected, sources) = match guard {
            Guard::None => (BTreeSet::new(), BTreeSet::new()),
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
            // Establish the same input to the electrical ranking for any
            // order of the cards. The ranking records unresolved ties.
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
        Ok((
            Plan {
                order: rank::Order::default(),
                module,
                cards,
                graph,
                pins,
                nets,
                observed: self.observed,
                protected,
                sources,
            },
            anchors,
        ))
    }
}

// Measured cutoffs on the development circuits. Require both the node
// count and the card count to fall, regardless of which method ran.
fn worth_using(n: usize, k: usize, nodes: usize, cards: usize) -> bool {
    nodes + 100 <= n && 5 * nodes <= 4 * n && 10 * cards <= 9 * k
}

impl Plan<'_> {
    fn ordered(mut self, anchors: std::collections::HashSet<String>) -> Self {
        self.order = rank::sort(
            &mut self.nets,
            &self.pins,
            self.observed,
            self.cards,
            &anchors,
        );
        self
    }

    fn full(&self) -> Sizing {
        Sizing {
            cards: self.cards.clone(),
            selection: Selection::Full,
        }
    }

    fn standard(&self, source: &Source, matched: &Cards, search: Search) -> Result<Sizing, String> {
        let n = self.graph.len();
        let k = self.cards.cards.len();
        let nodes = |cards: &Cards| circuit_cards::nodes(self.module, cards).len();
        let present = circuit_cards::nodes(self.module, matched);
        if worth_using(n, k, present.len(), matched.cards.len()) {
            if let Some(cards) = self.with_symmetry(source.schematic, matched, &present)? {
                return Ok(Sizing {
                    cards,
                    selection: Selection::Hybrid,
                });
            }
            return Ok(Sizing {
                cards: matched.clone(),
                selection: Selection::Matched,
            });
        }
        // On shared matched nets we may still eliminate wire interiors
        // while preserving DC exactly between all original contacts.
        let hybrid = self.interior(matched, Guard::None)?;
        if worth_using(n, k, nodes(&hybrid), hybrid.cards.len()) {
            return Ok(Sizing {
                cards: hybrid,
                selection: Selection::Hybrid,
            });
        }
        if matches!(search, Search::Logic | Search::Aggressive(Preserve::Taps))
            && let Some(cards) = logic::trial(source, self)
            && worth_using(n, k, nodes(&cards), cards.cards.len())
        {
            return Ok(Sizing {
                cards,
                selection: Selection::Logic,
            });
        }
        Ok(self.full())
    }

    // Try preserving the individual contacts on both members of each
    // top-level net pair. The extra interior pass can pay for them, often
    // on other wires. Keep the extra guards local to this alternative.
    fn with_symmetry(
        &self,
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
        let mut protected = self.protected.clone();
        // A declared pair alone must not enable an extra pass over
        // unrelated wires. Pay for a second fit only when the first
        // actually removed a contact on one of the paired nets.
        let mut lost_contact = false;
        for (wire, image) in images {
            if wire == image {
                continue;
            }
            if let Some(nodes) = self.nets.get(wire.as_str())
                && protected.insert(wire)
            {
                lost_contact |= nodes
                    .iter()
                    .any(|&n| self.pins.contains_key(n) && !present.contains(n));
            }
        }
        if !lost_contact {
            return Ok(None);
        }
        let held = self.fit_except(Method::Distributed, &protected)?;
        // Interior preserves every remaining contact, including those
        // on the protected wires. Their internal RC nodes may still go.
        let candidate = self.interior(&held, Guard::None)?;
        Ok((candidate.cards.len() <= base.cards.len()
            && candidate != *base
            && circuit_cards::nodes(self.module, &candidate).len() <= present.len())
        .then_some(candidate))
    }

    fn contract(&self, policy: Policy) -> Result<Reduced, String> {
        let mut fixed = self.observed.clone();
        for (&root, nodes) in &self.nets {
            fixed.insert(root.to_owned());
            if self.protected.contains(root) {
                fixed.extend(nodes.iter().copied().map(str::to_owned));
            }
        }
        let fixed: Vec<_> = fixed.into_iter().collect();
        let candidate = crate::reduce(self.cards, &fixed, policy)?;
        // A resistor-only stub can lose its last card.
        let nodes = circuit_cards::nodes(self.module, &candidate.cards);
        if fixed.iter().all(|n| nodes.contains(n)) {
            Ok(candidate)
        } else {
            crate::reduce(self.cards, &fixed, Policy::Identity)
        }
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
        self.fit_except(method, &self.protected)
    }

    fn fit_except(&self, method: Method, protected: &BTreeSet<String>) -> Result<Cards, String> {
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
            if nodes.len() < 3 || protected.contains(root) {
                continue;
            }
            if let Some(family) = self.order.families.get(root) {
                if ordinary == Method::Ladder {
                    family.project(self, nodes, &mut result, false);
                }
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
            let mut groups: Vec<_> = groups.into_iter().collect();
            groups.sort_unstable_by_key(|((_, role), pins)| (*role, pins[0].0));
            let distribution = paired.as_ref().and_then(|devices| {
                let mut keys = groups.iter().map(|(key, _)| *key);
                let channels = match (keys.next(), keys.next(), keys.next()) {
                    (Some((_, Role::Channel)), None, None) => 1,
                    (Some((a, Role::Channel)), Some((b, Role::Body)), None) if a == b => 1,
                    (Some((_, Role::Channel)), Some((_, Role::Channel)), None) => 2,
                    _ => return None,
                };
                let pair = groups.iter().any(|((name, _), _)| devices.contains(name));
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
            let groups: Vec<_> = groups.into_iter().map(|(_, pins)| pins).collect();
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
        result.reconcile(self);
        self.finish(result, self.cards)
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
        let mut result = emit::Rewrite::interior();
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
        result.reconcile(self);
        self.finish(result, cards)
    }

    // Even a root with no device terminals can be named in a later
    // pass. Losing the last capacitor on a shield would remove the root
    // from the graph supplied to that pass.
    fn finish(&self, rewrite: emit::Rewrite<'_>, cards: &Cards) -> Result<Cards, String> {
        let candidate = rewrite.finish(cards)?;
        if candidate.cards.len() < cards.cards.len() && !self.keeps_nodes(&candidate) {
            return Ok(cards.clone());
        }
        Ok(candidate)
    }

    fn keeps_nodes(&self, cards: &Cards) -> bool {
        let after = circuit_cards::nodes(self.module, cards);
        self.nets.keys().all(|&n| after.contains(n))
            && self.observed.iter().all(|n| after.contains(n))
    }
}
