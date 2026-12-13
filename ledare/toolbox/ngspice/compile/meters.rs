// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A look's meters of devices' terminals (proposals/done/looks.md, step 15, "A
//! device's terminal current"; decisions/netlists_and_simulation.md, "A
//! look's meter of a device's terminal is a 0 V source in the testbench,
//! ..."): the deck compiler moves each pin that makes up a terminal onto a
//! node of its own, carries the pin's node and the node that the pin was on
//! up to the testbench as ports, and joins them there through a 0 V source,
//! whose current, ngspice's `i(V)`, is the current into the pin. A
//! terminal's current is the sum of its pins' sources' currents.
//!
//! - **The pins.** The terminal is found by the walk that a break's shares
//!   (`sim_compile_terminal::metered`), with the meter's rules. A schematic
//!   device is one card, its fingers `nf` and its units `m` with it, and is
//!   one pin: under a gradient, which no look plans, the netlister's
//!   `_f<i>` cards share that pin's node, so that its meter meters their
//!   sum. Inside a block extracted from its layout, a MOSFET's terminal is
//!   each finger's that the block's places name, as a break after layout
//!   finds them (`sim_compile_cut::fingers`), a drain or a source by the net
//!   of the finger's channel pin; a PDK passive's, each pin of its cards
//!   that the block's pools give it, all of its key's or, of a pool of
//!   several, those whose places give them to it, a resistor's end by its
//!   net either way round, its body and a capacitor's plate by position
//!   (`sim_compile_reading::passive_pins`).
//! - **The edit**, on the driven fixture's copy, as a break's is
//!   (adapt.rs, `broken`): each module on a pin's path, the one that holds
//!   it and each that holds an instance on the path, is copied, named by
//!   its content, `<base>_<module_hash[:12]>`, so that no instance off the
//!   path shares the edit, and instances whose edits are the same share one
//!   copy (`copied_with`). Each pin moves onto a node of its own, a port of
//!   each copy up the path beside the node that it was on, where that isn't
//!   a port already; pins on one node share its port, each with a node of
//!   its own. Instances' and devices' names stay as they were, so that a
//!   Monte Carlo sample deals the draws that it dealt without the meters
//!   (mismatch.rs keys them by the instance path, the device, the unit and
//!   the parameter).
//! - **The sources** are in the testbench, one for each pin, its positive
//!   side on the node that the pin was on and its negative side on the
//!   pin's node, so that its current is into the pin: an extracted block's
//!   cards hold no voltage source, and the deck saves a source's current of
//!   the testbench's own alone, as it saves a fixture's.
//! - **A node that a meter carries up** is the testbench's net of the
//!   meter's positive side, and a probe or a look's save that names it as
//!   the fixture is written keeps its name, bound to that net (`Meters`).
//!   A reading of a voltage at a terminal reads each occurrence of the
//!   terminal at its pin's node, so the metered pin itself is read at its own
//!   node, the meter's negative side, and each other pin on the node that it
//!   was on, as a probe of that node is, at the positive side
//!   (`Meters::own`; proposals/done/names_and_terminals.md, "A terminal of
//!   several units").

use std::collections::{BTreeMap, BTreeSet, HashMap};

use buffa::MessageField;
use circuit_rust_proto::ledare::cards::card;
use circuit_rust_proto::ledare::{
    Connection, Device, Module, Package, SourceValue, VoltageSource, device, module,
};
use ledare_literals::quoted;
use sim_compile_reading::{Occurrence, Unit};
use sim_compile_terminal::MeteredKind;

use crate::adapt::{ExtractedFixture, base_of, break_port, copied_with, moved, path_netlist};
use crate::gradient::{Gradient, Parameter};
use crate::spice_writer;

/// A node of the fixture as it is written that a meter carries up to the
/// testbench as a port: the instances from the testbench that reach the
/// module that holds it, the node as that module names it, a net of a
/// module of nets or a node of a module of cards, and the testbench's net
/// that it is, the meters' positive side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lifted {
    pub inside: Vec<String>,
    pub node: String,
    pub net: String,
}

/// A pin that a meter moves onto a node of its own: the instances from the
/// testbench that reach the module that holds it, its edit there, and the
/// testbench's net that its node is, the meter's negative side.
#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    inside: Vec<String>,
    edit: Edit,
    net: String,
}

/// What a fixture's meters add to it: the testbench as written, on which
/// probes and a look's saves are resolved; each terminal, in order, with
/// the testbench's sources that meter its pins, in order; the testbench's
/// nets that they add, none of the fixture's; the nodes that they carry up
/// as ports; and each pin's own node.
#[derive(Clone, Debug, PartialEq)]
pub struct Meters {
    pub written: Package,
    pub terms: Vec<(String, Vec<String>)>,
    pub added: Vec<String>,
    pub lifted: Vec<Lifted>,
    pub own: Vec<Own>,
}

impl Meters {
    /// The testbench's sources that meter a terminal, every one.
    pub fn sources(&self) -> BTreeSet<&str> {
        self.terms
            .iter()
            .flat_map(|(_, sources)| sources.iter().map(String::as_str))
            .collect()
    }

    /// The testbench's net that the node `node` of the module that the
    /// instances `inside` reach, as the fixture is written, is, where a
    /// meter carries it up.
    pub fn lifted(&self, inside: &[impl AsRef<str>], node: &str) -> Option<&str> {
        self.lifted
            .iter()
            .find(|found| {
                found.node == node
                    && found.inside.len() == inside.len()
                    && found
                        .inside
                        .iter()
                        .zip(inside)
                        .all(|(a, b)| a == b.as_ref())
            })
            .map(|found| found.net.as_str())
    }

    /// The testbench's net of the node of its own that a meter moves
    /// `occurrence`, a terminal's pin as the fixture is written, onto, the
    /// meter's negative side, where a meter meters it; none of another pin,
    /// which a reading reads at the node that it is on.
    pub fn own(&self, occurrence: &Occurrence) -> Option<&str> {
        self.own
            .iter()
            .find(|own| {
                own.inside == occurrence.inside
                    && match (&own.edit, &occurrence.unit) {
                        (Edit::Card { at, position }, Unit::Card(card)) => {
                            at == card && *position == occurrence.position
                        }
                        (
                            Edit::Device { name, terminal },
                            Unit::Device {
                                name: device,
                                terminal: read,
                            },
                        ) => name == device && *terminal == read.as_str(),
                        _ => false,
                    }
            })
            .map(|own| own.net.as_str())
    }

    /// The testbench's net that the node whose voltage's vector is
    /// `vector`, as a deck of the fixture as written saves it, `v(xDUT.mid)`,
    /// is, where a meter carries it up.
    pub fn lifted_vector(&self, vector: &str) -> Option<&str> {
        self.lifted
            .iter()
            .find(|found| written_vector(found) == vector)
            .map(|found| found.net.as_str())
    }
}

/// The vector of the voltage of `lifted`'s node as a deck of the fixture as
/// written saves it: its path through the instances' cards, `v(xDUT.mid)`.
fn written_vector(lifted: &Lifted) -> String {
    let path: Vec<String> = lifted
        .inside
        .iter()
        .map(|name| deck_words::instance(name))
        .collect();
    deck_words::voltage(&deck_words::node(&path, &lifted.node))
}

/// How a pin of a terminal is edited in the module that holds it: a
/// schematic device's terminal, by its name, or a card's net, by the card's
/// position among the module's cards and the net's among the card's.
#[derive(Clone, Debug, PartialEq)]
enum Edit {
    Device {
        name: String,
        terminal: &'static str,
    },
    Card {
        at: usize,
        position: usize,
    },
}

/// One pin of a terminal: its terminal's place among the meters, the
/// instances from the testbench that reach the module that holds it, its
/// edit there, the node that it is on there, and the name that its nodes
/// are given, `<device>_<terminal>`.
#[derive(Clone, Debug)]
struct Pin {
    term: usize,
    at: Vec<String>,
    edit: Edit,
    node: String,
    base: String,
}

/// A module on the pins' paths, copied: its copy's name and, of each pin
/// through it, in the pins' order, the copy's port of the pin's node and the
/// copy's port of the node that the pin was on.
struct Copied {
    copy: String,
    carried: BTreeMap<usize, (String, String)>,
}

/// A net that a module's net, carried up as a port, is given in the module
/// above it: its name, a dot of an extracted block's piece made `_`, so that
/// a node of the testbench's isn't read as a path through instances.
fn plain(net: &str) -> String {
    net.replace('.', "_")
}

/// The pins of the terminal `path` of `fixture`, its place `term` among the
/// meters; or why it isn't metered.
fn pins(fixture: &ExtractedFixture, path: &str, term: usize) -> Result<Vec<Pin>, String> {
    let found = sim_compile_terminal::metered(&fixture.testbench, path, &fixture.schematics)?;
    let base = format!("{}_{}", found.device, found.terminal);
    let Some(extracted) = &found.extracted else {
        return Ok(vec![Pin {
            term,
            at: found.inside.clone(),
            edit: Edit::Device {
                name: found.device.clone(),
                terminal: found.terminal,
            },
            node: found.net.clone(),
            base,
        }]);
    };
    if found.kind != MeteredKind::Mosfet {
        return passive(fixture, path, term, &found, extracted, base);
    }
    let module = fixture
        .testbench
        .modules
        .iter()
        .find(|module| module.name == extracted.module)
        .ok_or_else(|| format!("the testbench has no module {}", quoted(&extracted.module)))?;
    let schematic = fixture.schematics.get(&extracted.module).ok_or_else(|| {
        format!(
            "terminal {}: {} has no schematic",
            quoted(path),
            extracted.module
        )
    })?;
    let places: Option<Vec<(&str, &str)>> = fixture
        .places
        .iter()
        .find(|(name, _)| *name == extracted.module)
        .map(|(_, own)| {
            own.iter()
                .map(|place| (place.instance.as_str(), place.device.as_str()))
                .collect()
        });
    let fingers = sim_compile_cut::fingers(
        module,
        schematic,
        places.as_deref(),
        &extracted.device,
        found.position,
    )
    .map_err(|words| format!("terminal {}: {words}", quoted(path)))?;
    let Some(module::Body::Cards(cards)) = &module.body else {
        return Err(format!(
            "terminal {}: {} isn't a module of cards",
            quoted(path),
            extracted.module
        ));
    };
    let at = found.inside[..extracted.reached].to_vec();
    fingers
        .into_iter()
        .map(|(card_at, position)| {
            let node = match cards
                .cards
                .get(card_at)
                .and_then(|found| found.element.as_ref())
            {
                Some(card::Element::Device(device)) => device.nets.get(position).cloned(),
                _ => None,
            }
            .ok_or_else(|| format!("terminal {}: a finger's card has no such pin", quoted(path)))?;
            Ok(Pin {
                term,
                at: at.clone(),
                edit: Edit::Card {
                    at: card_at,
                    position,
                },
                node,
                base: base.clone(),
            })
        })
        .collect()
}

/// The pins of the terminal `path`, `found`, of a PDK passive inside
/// `extracted`, a block extracted from its layout, its place `term` among the
/// meters: each pin of its cards that the block's pools give it
/// (`sim_compile_reading::passive_pins`), all of its key's where it is its
/// key's only device, else those whose places give them to it, a resistor's
/// end by its net either way round, its body and a capacitor's plate by its
/// position. Refuses what that refuses, and a resistor's end where its ends
/// are on one net, which no card's pins tell apart, whose current a meter of
/// one end can't part from the other's.
fn passive(
    fixture: &ExtractedFixture,
    path: &str,
    term: usize,
    found: &sim_compile_terminal::Metered,
    extracted: &sim_compile_terminal::Extracted,
    base: String,
) -> Result<Vec<Pin>, String> {
    let named = format!("terminal {}", quoted(path));
    let module = fixture
        .testbench
        .modules
        .iter()
        .find(|module| module.name == extracted.module)
        .ok_or_else(|| format!("the testbench has no module {}", quoted(&extracted.module)))?;
    let records = fixture
        .records(&extracted.module)
        .ok_or_else(|| format!("{named}: {} has no schematic", extracted.module))?;
    let pins = sim_compile_reading::passive_pins(
        &named,
        module,
        &records,
        &extracted.device,
        found.position,
        None,
        found.kind == MeteredKind::PdkResistor,
    )?;
    if pins.both {
        return Err(format!(
            "{named}: {}'s ends are on one net, so that no card's pins tell its a from its b, \
             and a meter takes one end's current",
            extracted.device
        ));
    }
    let Some(module::Body::Cards(cards)) = &module.body else {
        return Err(format!(
            "{named}: {} isn't a module of cards",
            extracted.module
        ));
    };
    let at = found.inside[..extracted.reached].to_vec();
    pins.pins
        .into_iter()
        .map(|(card_at, position)| {
            let node = match cards
                .cards
                .get(card_at)
                .and_then(|found| found.element.as_ref())
            {
                Some(card::Element::Device(device)) => device.nets.get(position).cloned(),
                _ => None,
            }
            .ok_or_else(|| format!("{named}: a card has no such pin"))?;
            Ok(Pin {
                term,
                at: at.clone(),
                edit: Edit::Card {
                    at: card_at,
                    position,
                },
                node,
                base: base.clone(),
            })
        })
        .collect()
}

/// The module of `package` that the instances `inside` reach from its top.
fn reached<'a>(package: &'a Package, inside: &[String]) -> Result<&'a Module, String> {
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|module| (module.name.as_str(), module))
        .collect();
    let mut module = *modules
        .get(package.top.as_str())
        .ok_or_else(|| format!("the testbench has no module {}", quoted(&package.top)))?;
    for name in inside {
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            return Err(format!("{} has no instance {}", module.name, quoted(name)));
        };
        let instance = netlist
            .instances
            .iter()
            .find(|instance| instance.name == *name)
            .ok_or_else(|| format!("{} has no instance {}", module.name, quoted(name)))?;
        module = *modules
            .get(instance.module.as_str())
            .ok_or_else(|| format!("the testbench has no module {}", quoted(&instance.module)))?;
    }
    Ok(module)
}

/// Refuses every meter of `terminals`, a simulation's, where `gradient`
/// shifts a threshold, naming the meters and the gradient. The deck writes
/// each finger that a threshold gradient shifts through a source of the
/// shift at its gate (writer/gradient.rs, `shifted`), between the node that
/// a meter moves the gate onto and the finger's pin, so a reading of a
/// metered gate, which the compile program binds at the meter's node, and
/// the node that the deck's card of a finger joins at its gate, which the
/// pool gate holds it to, would part. No look plans a gradient, so a
/// simulation of a threshold gradient meters nothing, whatever the gradient
/// shifts: a guard of the gates alone that the writer shifts would have to
/// follow its placement lookup, a module's own places and an annotated
/// ancestor's places of a path, `X1/MN` (netlister.rs), which each review of
/// one found it drifting from (decisions/netlists_and_simulation.md, the
/// reading's known limits).
///
/// # Errors
///
/// The refusal of a simulation of a threshold gradient and a meter.
pub fn gradient_refused(terminals: &[String], gradient: Option<&Gradient>) -> Result<(), String> {
    let Some(gradient) = gradient.filter(|found| found.parameter == Parameter::Threshold) else {
        return Ok(());
    };
    if terminals.is_empty() {
        return Ok(());
    }
    let meters: Vec<String> = terminals.iter().map(|path| quoted(path)).collect();
    Err(format!(
        "a look meters {} in a simulation under the condition's {}, which writes each \
         finger that it shifts through a source at its gate, between a meter's node and the \
         finger's pin, where a reading of a metered gate and the node at its finger's gate \
         would part; a look meters nothing in a simulation of a threshold gradient",
        meters.join(", "),
        gradient.describe()
    ))
}

/// Returns `fixture` metered at the terminals `terminals`, each a device's
/// terminal inside an instance of its testbench as a `ledare.Terminal` names
/// one (`DUT/M1.d`), each once, in their order, and what the meters add
/// (module doc): each pin of each terminal on a node of its own, which each
/// module on its path, copied and named by its content, carries up as a
/// port beside the node that the pin was on; and in the testbench a 0 V
/// source for each pin, `meter_<device>_<terminal>`, from the node that the
/// pin was on to the pin's node. Its top module is named by its content, as
/// [`crate::adapt::driven`] names it, and what no instance reaches any more
/// goes, with what the fixture carries of it.
///
/// Refuses a terminal that the walk refuses, of a kind or a name that no
/// look meters, and, inside a block extracted from its layout, a MOSFET's
/// whose fingers the block's places don't name one for one or whose drain
/// and source share a net, a passive's whose cards the block's pools don't
/// give it a card a unit, and a resistor's end where its ends share a net,
/// each naming the path and the reason.
pub fn metered(
    fixture: &ExtractedFixture,
    terminals: &[String],
) -> Result<(ExtractedFixture, Meters), String> {
    let mut lines: Vec<Pin> = Vec::new();
    for (term, path) in terminals.iter().enumerate() {
        lines.extend(pins(fixture, path, term)?);
    }
    let original = &fixture.testbench;
    let mut package = original.clone();
    let top = package.top.clone();
    let named = terminals.join(", ");

    // Each module on the pins' paths, deepest first, each path once.
    let mut paths: BTreeSet<Vec<String>> = BTreeSet::new();
    for line in &lines {
        for depth in 1..=line.at.len() {
            paths.insert(line.at[..depth].to_vec());
        }
    }
    let mut ordered: Vec<Vec<String>> = paths.into_iter().collect();
    ordered.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));

    let mut copies: BTreeMap<Vec<String>, Copied> = BTreeMap::new();
    let mut renamed: Vec<(String, String)> = Vec::new();
    // The nodes of the fixture as written that a copy carries up, each with
    // a pin through it, whose testbench's net it becomes.
    let mut lifted: Vec<(Vec<String>, String, usize)> = Vec::new();
    for path in &ordered {
        let old = reached(original, path)?;
        let mut module = old.clone();
        let old_ports: BTreeSet<&str> = old.ports.iter().map(|port| port.name.as_str()).collect();
        let mut carried: BTreeMap<usize, (String, String)> = BTreeMap::new();
        // The nodes that the module held before its edit.
        let held: BTreeSet<String> = match &old.body {
            Some(module::Body::Cards(cards)) => {
                circuit_cards::nodes(old, cards).into_iter().collect()
            }
            Some(module::Body::Netlist(netlist)) => netlist.nets.iter().cloned().collect(),
            None => BTreeSet::new(),
        };
        match &mut module.body {
            Some(module::Body::Cards(cards)) => {
                let mut names = spice_writer::Names::new(
                    circuit_cards::nodes(old, cards)
                        .iter()
                        .map(String::as_str)
                        .chain(cards.cards.iter().map(|card| card.name.as_str())),
                );
                for (index, line) in lines.iter().enumerate() {
                    if line.at != *path {
                        continue;
                    }
                    let Edit::Card { at, position } = line.edit else {
                        return Err(format!(
                            "terminal {}: a schematic device in a module of cards",
                            quoted(&terminals[line.term])
                        ));
                    };
                    let node = names.alloc(&line.base);
                    if let Some(card::Element::Device(device)) = &mut cards.cards[at].element {
                        device.nets[position] = node.clone();
                    }
                    carried.insert(index, (node, line.node.clone()));
                }
            }
            Some(module::Body::Netlist(_)) | None => {
                let netlist = path_netlist(&mut module, &named)?;
                let mut names = spice_writer::Names::new(netlist.nets.iter().map(String::as_str));
                for (index, line) in lines.iter().enumerate() {
                    if !line.at.starts_with(path) {
                        continue;
                    }
                    let node = names.alloc(&line.base);
                    netlist.nets.push(node.clone());
                    if line.at == *path {
                        let Edit::Device { name, terminal } = &line.edit else {
                            return Err(format!(
                                "terminal {}: a card in a module of nets",
                                quoted(&terminals[line.term])
                            ));
                        };
                        let device = netlist
                            .devices
                            .iter_mut()
                            .find(|device| device.name == *name)
                            .ok_or_else(|| {
                                format!(
                                    "terminal {}: no device {}",
                                    quoted(&terminals[line.term]),
                                    quoted(name)
                                )
                            })?;
                        if !sim_compile_terminal::set_terminal(device, terminal, &node) {
                            return Err(format!(
                                "terminal {}: {} has no terminal {terminal}",
                                quoted(&terminals[line.term]),
                                quoted(name)
                            ));
                        }
                        carried.insert(index, (node, line.node.clone()));
                        continue;
                    }
                    // A pin below an instance of this module's, which the
                    // instance's copy carries up.
                    let child = &line.at[..=path.len()];
                    let below = copies.get(child).expect("a deeper module is copied first");
                    let (node_port, net_port) = &below.carried[&index];
                    let instance = netlist
                        .instances
                        .iter_mut()
                        .find(|instance| instance.name == child[path.len()])
                        .ok_or_else(|| {
                            format!(
                                "terminal {}: no instance {}",
                                quoted(&terminals[line.term]),
                                quoted(&child[path.len()])
                            )
                        })?;
                    instance.module = below.copy.clone();
                    instance.connections.push(Connection {
                        port: node_port.clone(),
                        net: node.clone(),
                        ..Default::default()
                    });
                    let net = match instance
                        .connections
                        .iter()
                        .find(|connection| connection.port == *net_port)
                    {
                        Some(connection) => connection.net.clone(),
                        None => {
                            let net = names.alloc(&plain(net_port));
                            instance.connections.push(Connection {
                                port: net_port.clone(),
                                net: net.clone(),
                                ..Default::default()
                            });
                            netlist.nets.push(net.clone());
                            net
                        }
                    };
                    carried.insert(index, (node, net));
                }
            }
        }
        // Each pin's node a port, and the node that it was on, where it
        // isn't one already, once: a node that the module held is one that a
        // meter carries up.
        for (index, (node, net)) in &carried {
            module.ports.push(break_port(node));
            if !module.ports.iter().any(|port| port.name == *net) {
                module.ports.push(break_port(net));
                if held.contains(net) && !old_ports.contains(net.as_str()) {
                    lifted.push((path.clone(), net.clone(), *index));
                }
            }
        }
        let copy = copied_with(&mut package, module, &old.name, &named)?;
        renamed.push((old.name.clone(), copy.clone()));
        copies.insert(path.clone(), Copied { copy, carried });
    }

    // The testbench: each pin's node and the net of the node that it was
    // on, and a meter between them.
    let at = package
        .modules
        .iter()
        .position(|module| module.name == top)
        .ok_or_else(|| format!("the testbench has no module {}", quoted(&top)))?;
    let mut bench = package.modules[at].clone();
    let netlist = path_netlist(&mut bench, &named)?;
    // A net that the meters add to the testbench is one that every deck
    // saves, so it is named apart from the words that ngspice's `save`
    // reads as its own (`spice_writer::saved_nets`).
    let mut nets = spice_writer::Names::new(
        netlist
            .nets
            .iter()
            .map(String::as_str)
            .chain(spice_writer::UNSAVED_NETS.iter().map(|(word, _)| *word)),
    );
    let mut sources = spice_writer::Names::new(
        netlist
            .instances
            .iter()
            .map(|instance| instance.name.as_str())
            .chain(netlist.devices.iter().map(|device| device.name.as_str())),
    );
    let mut added: Vec<String> = Vec::new();
    let mut terms: Vec<(String, Vec<String>)> = terminals
        .iter()
        .map(|path| (path.clone(), Vec::new()))
        .collect();
    let mut positive: Vec<String> = Vec::with_capacity(lines.len());
    let mut own: Vec<Own> = Vec::with_capacity(lines.len());
    let mut meters: Vec<Device> = Vec::with_capacity(lines.len());
    for (index, line) in lines.iter().enumerate() {
        let child = &line.at[..1];
        let below = &copies[child];
        let (node_port, net_port) = &below.carried[&index];
        let node = nets.alloc(&line.base);
        netlist.nets.push(node.clone());
        added.push(node.clone());
        own.push(Own {
            inside: line.at.clone(),
            edit: line.edit.clone(),
            net: node.clone(),
        });
        let instance = netlist
            .instances
            .iter_mut()
            .find(|instance| instance.name == child[0])
            .ok_or_else(|| {
                format!(
                    "terminal {}: no instance {}",
                    quoted(&terminals[line.term]),
                    quoted(&child[0])
                )
            })?;
        instance.module = below.copy.clone();
        instance.connections.push(Connection {
            port: node_port.clone(),
            net: node.clone(),
            ..Default::default()
        });
        let net = match instance
            .connections
            .iter()
            .find(|connection| connection.port == *net_port)
        {
            Some(connection) => connection.net.clone(),
            None => {
                let net = nets.alloc(&plain(net_port));
                instance.connections.push(Connection {
                    port: net_port.clone(),
                    net: net.clone(),
                    ..Default::default()
                });
                netlist.nets.push(net.clone());
                added.push(net.clone());
                net
            }
        };
        let source = sources.alloc(&format!("meter_{}", line.base));
        meters.push(Device {
            name: source.clone(),
            kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
                p: net.clone(),
                n: node,
                value: MessageField::some(SourceValue::default()),
                ..Default::default()
            }))),
            ..Default::default()
        });
        terms[line.term].1.push(source);
        positive.push(net);
    }
    netlist.devices.extend(meters);
    package.modules[at] = bench;

    // The testbench named by its content, and what no instance reaches any
    // more gone.
    let hash = circuit::canonical::module_hash(&package, &top).map_err(|e| e.to_string())?;
    let new_top = format!("{}_{}", base_of(&top), &hash[..12]);
    package.modules[at].name = new_top.clone();
    package.top = new_top.clone();
    renamed.push((top, new_top.clone()));
    let package = circuit::canonical::closure(&package, &new_top).map_err(|e| e.to_string())?;
    let package = circuit::canonical::canonicalize(&package).map_err(|e| e.to_string())?;
    let lifted = lifted
        .into_iter()
        .map(|(inside, node, index)| Lifted {
            inside,
            node,
            net: positive[index].clone(),
        })
        .collect();
    Ok((
        moved(fixture, package, &renamed),
        Meters {
            written: original.clone(),
            terms,
            added,
            lifted,
            own,
        },
    ))
}

#[cfg(test)]
#[path = "meters_tests.rs"]
mod tests;
