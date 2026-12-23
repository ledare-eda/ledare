// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The devices of a block extracted from its layout, as sign-off's own
//! testbenches place them (`transform`): each card that is a unit of a
//! device of the schematic, a MOSFET's finger, a resistor's, a capacitor's
//! or a diode's card, with the terminal that each of its pins is; and what
//! is left of the extraction without them, its wiring and the cards that no
//! device of the schematic has, as a dummy's.
//!
//! The units are found as a reading after layout finds them
//! (ledare/sim/compile/reading.rs): a finger by the block's places, a
//! passive's or a diode's card by its pools. A finger's drain and source,
//! and a resistor's ends, are told by the nets that they are on, as an
//! extraction swaps some.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use circuit::devices::{self, PassiveKinds};
use circuit_rust_proto::ledare::cards::{Card, card::Element};
use circuit_rust_proto::ledare::{Cards, Device, Module, Package, Port, device, module};
use signoff_devices::Placed;
pub use signoff_devices::{PORTS, device_of, one_unit, unit_name};
use signoff_readings::{Class, Raised};
use spec_fixtures::compile;
use spec_report_rust_proto::ledare::Pex;

/// The name of the one card of a unit's module (`transform`).
pub const CARD: &str = "X0";

/// A card of the extraction that is a unit of a device of the schematic.
#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    /// The device's place in the block's `flat_devices`.
    pub device: usize,
    /// Its card, by the extraction's name.
    pub card: Card,
    /// Each of its pins in the card's order: the terminal of the device, and
    /// the node that it is on.
    pub pins: Vec<(String, String)>,
}

/// A net of the extraction whose units' currents its wiring adds to: the
/// current that charges the wiring's capacitance enters at the block's port of
/// the net, or out of the units on it, and leaves along the wire.
#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    /// The port of the block that the net is, by its place among the ports.
    pub port: Option<usize>,
    /// The pins of units on it, each by its unit's place and its own in the
    /// unit's card, with the share of the net's wiring's current that is
    /// nearest it. The shares sum to 1.
    pub pins: Vec<(usize, usize, f64)>,
}

/// A block extracted from its layout, taken apart into its units and the
/// rest.
#[derive(Clone, Debug, PartialEq)]
pub struct Extraction {
    /// The units, each device's together, in the order of `flat_devices`,
    /// then of the cards.
    pub units: Vec<Unit>,
    /// The extraction's module without the units' cards.
    pub rest: Module,
    /// The scale of Ledare's estimate of each finger's stress
    /// (`Annotated.stress_scale`), which holds of the module's every card.
    pub stress_scale: Option<f64>,
    /// Where each pin of each block that it places is (`Annotated.pins`).
    pub pins: Vec<compile::PlacedPin>,
    /// Each net that a unit is on, in the order of their first units.
    pub wires: Vec<Wire>,
    /// The kinds of the PDK's passives among its cards: those of the devices
    /// that they are units of, and a dummy's those of the units of its cell,
    /// or both where no unit has it.
    pub passives: PassiveKinds,
    /// How much of its wiring it has by its target's `pex`, where that isn't
    /// all of it.
    pub pex: Option<Pex>,
    /// The nets of the schematic that it has a node named for.
    named: Vec<String>,
}

fn refused(words: impl Into<String>) -> Raised {
    Raised::new(Class::ValueError, words)
}

/// The device of the schematic of each card that is a unit of one, by the
/// card's name: a finger's by its place, another's by its pool, by its place
/// among a pool of several devices where the extraction found it. Devices of
/// one pool are in parallel and alike, so where a card's place isn't known the
/// pool's cards are dealt to its devices in turn.
fn owners(annotated: &compile::Annotated) -> Result<HashMap<&str, &str>, Raised> {
    let mut found: HashMap<&str, &str> = HashMap::new();
    let mut own = |card, device| match found.insert(card, device) {
        Some(other) if other != device => Err(refused(format!(
            "the extraction's card {card} is a unit of both {other} and {device}"
        ))),
        _ => Ok(()),
    };
    for place in &annotated.places.places {
        own(&place.instance, &place.device)?;
    }
    for pool in &annotated.pools {
        let placed = pool.placed.len() == pool.cards.len()
            && pool.placed.iter().all(|device| !device.is_empty());
        for (at, card) in pool.cards.iter().enumerate() {
            let device = if placed {
                &pool.placed[at]
            } else {
                // Taken to be as many of each: a pool's key gives no
                // multiplier, and the places, which the PDKs' resistors and
                // capacitors have, say whose each card is.
                &pool.devices[at * pool.devices.len() / pool.cards.len()]
            };
            own(card, device)?;
        }
    }
    Ok(found)
}

/// The terminal of `device` that each pin of `card` is, in the card's order,
/// with its node: the device's own order, but a MOSFET's drain and source and a
/// resistor's ends the other way round where the card's are. `nets` gives each
/// terminal's net in the extraction's names, and `all` every net of the
/// schematic.
fn pins(
    device: &Device,
    path: &str,
    card: &Card,
    nets: &[String],
    all: &HashSet<String>,
) -> Result<Vec<(String, String)>, Raised> {
    let terminals = devices::terminals(device).map_err(|e| refused(e.0))?;
    let nodes = circuit_cards::nets(card);
    if nodes.len() != terminals.len() || nets.len() != terminals.len() {
        return Err(refused(format!(
            "the extraction's card {} has {} pins, and {path} has {} terminals",
            card.name,
            nodes.len(),
            terminals.len()
        )));
    }
    let mut order: Vec<usize> = (0..terminals.len()).collect();
    let on = |order: &[usize]| {
        order
            .iter()
            .zip(nodes)
            .all(|(&at, node)| net_names::net(node, all) == nets[at])
    };
    if !on(&order) {
        match &device.kind {
            Some(device::Kind::Mosfet(_)) => order.swap(0, 2),
            Some(device::Kind::PdkResistor(_)) => order.swap(0, 1),
            _ => {}
        }
        if !on(&order) {
            return Err(refused(format!(
                "the extraction's card {} isn't on the nets of {path}, which it is a unit of",
                card.name
            )));
        }
    }
    Ok(order
        .into_iter()
        .zip(nodes)
        .map(|(at, node)| (terminals[at].0.to_string(), node.clone()))
        .collect())
}

/// The nets of `units`, with the share of its wiring's capacitance that is
/// nearest each unit's pin, by the resistance of the wire between them: a
/// capacitor's at both its ends, divided evenly among pins as near. A net whose
/// wiring has no capacitance divides evenly.
fn wires(
    units: &[Unit],
    cards: &Cards,
    ports: &[Port],
    all: &HashSet<String>,
) -> Result<Vec<Wire>, Raised> {
    let mut joined: HashMap<&str, Vec<(&str, f64)>> = HashMap::new();
    let mut farads: BTreeMap<&str, f64> = BTreeMap::new();
    for card in &cards.cards {
        let (Some(Element::Resistor(ideal)) | Some(Element::Capacitor(ideal))) = &card.element
        else {
            continue;
        };
        let [a, b] = ideal.nets.as_slice() else {
            return Err(refused(format!("{} needs two nodes", card.name)));
        };
        let value = circuit_cards::number(&ideal.value, 0)
            .map_err(|e| refused(format!("{}: {e}", card.name)))?;
        if matches!(card.element, Some(Element::Resistor(_))) {
            joined.entry(a).or_default().push((b, value));
            joined.entry(b).or_default().push((a, value));
        } else {
            *farads.entry(a).or_default() += value;
            *farads.entry(b).or_default() += value;
        }
    }
    // The units' pins on each node, and the nets that the nodes are of.
    let mut on: BTreeMap<&str, Vec<(usize, usize)>> = BTreeMap::new();
    let mut nets: Vec<(String, Vec<(usize, usize)>)> = Vec::new();
    let mut places: HashMap<String, usize> = HashMap::new();
    for (unit, found) in units.iter().enumerate() {
        for (pin, (_, node)) in found.pins.iter().enumerate() {
            on.entry(node).or_default().push((unit, pin));
            let net = net_names::net(node, all);
            let at = *places.entry(net.clone()).or_insert_with(|| {
                nets.push((net, Vec::new()));
                nets.len() - 1
            });
            nets[at].1.push((unit, pin));
        }
    }
    // The least resistance from a pin to each node, and the pins at it.
    let mut near: HashMap<&str, (f64, BTreeSet<&str>)> = on
        .keys()
        .map(|&node| (node, (0.0, BTreeSet::from([node]))))
        .collect();
    let mut queue: BTreeSet<(u64, &str)> = on.keys().map(|&node| (0, node)).collect();
    while let Some((bits, node)) = queue.pop_first() {
        let (ohms, from) = near[node].clone();
        if ohms.to_bits() != bits {
            continue;
        }
        for &(next, value) in joined.get(node).into_iter().flatten() {
            let through = ohms + value;
            match near.get_mut(next) {
                Some((least, _)) if *least < through => {}
                Some((least, pins)) if *least == through => pins.extend(&from),
                _ => {
                    near.insert(next, (through, from.clone()));
                    queue.insert((through.to_bits(), next));
                }
            }
        }
    }
    let mut shares: HashMap<(usize, usize), f64> = HashMap::new();
    for (node, farads) in farads {
        let Some((_, nodes)) = near.get(node) else {
            continue;
        };
        let pins: Vec<_> = nodes.iter().flat_map(|node| &on[node]).collect();
        for pin in &pins {
            *shares.entry(**pin).or_default() += farads / pins.len() as f64;
        }
    }
    Ok(nets
        .into_iter()
        .map(|(net, pins)| {
            let share = |pin: &(usize, usize)| shares.get(pin).copied().unwrap_or(0.0);
            let total: f64 = pins.iter().map(share).sum();
            Wire {
                port: ports.iter().position(|port| port.name == net),
                pins: pins
                    .iter()
                    .map(|pin| {
                        let part = if total > 0.0 {
                            share(pin) / total
                        } else {
                            1.0 / pins.len() as f64
                        };
                        (pin.0, pin.1, part)
                    })
                    .collect(),
            }
        })
        .collect())
}

impl Extraction {
    /// The extraction that `fixture` holds, a block under test's (`dut`), of
    /// the block whose circuit is `circuit` and whose devices are `placed`,
    /// `flat_devices`' of it.
    ///
    /// # Errors
    ///
    /// Of a fixture without one, and of a device of the block of which the
    /// extraction has no card.
    pub fn of(
        fixture: &compile::Fixture,
        circuit: &Package,
        placed: &[Placed],
    ) -> Result<Extraction, Raised> {
        let package = &fixture.testbench;
        let module = package
            .modules
            .iter()
            .find(|module| module.name == package.top)
            .ok_or_else(|| refused("the block under test has no module"))?;
        let Some(module::Body::Cards(cards)) = &module.body else {
            return Err(refused(format!(
                "{} isn't extracted from a layout",
                module.name
            )));
        };
        let annotated = fixture
            .annotated
            .iter()
            .find(|annotated| annotated.module == module.name)
            .ok_or_else(|| {
                refused(format!(
                    "{} says nothing of its schematic's devices",
                    module.name
                ))
            })?;
        let words = |raised: net_names::Raised| refused(raised.words);
        let all = net_names::flat_nets(circuit).map_err(words)?;
        let nets: HashMap<String, Vec<String>> = net_names::schematic_devices_with_paths(circuit)
            .map_err(words)?
            .into_iter()
            .map(|found| (found.path, found.device.nets))
            .collect();
        let devices: HashMap<String, usize> = placed
            .iter()
            .enumerate()
            .map(|(at, device)| {
                (
                    signoff_items::device(&device.instances, &device.device.name),
                    at,
                )
            })
            .collect();
        let owners = owners(annotated)?;
        let mut units: Vec<Unit> = Vec::new();
        let mut rest = (**cards).clone();
        rest.cards.clear();
        for card in &cards.cards {
            let owner = match &card.element {
                Some(Element::Device(_)) => owners.get(card.name.as_str()),
                Some(Element::Resistor(_) | Element::Capacitor(_)) | None => None,
            };
            let Some(&path) = owner else {
                rest.cards.push(card.clone());
                continue;
            };
            let (Some(&device), Some(nets)) = (devices.get(path), nets.get(path)) else {
                return Err(refused(format!(
                    "the extraction's card {} is a unit of {path}, which the schematic hasn't",
                    card.name
                )));
            };
            units.push(Unit {
                device,
                pins: pins(&placed[device].device, path, card, nets, &all)?,
                card: card.clone(),
            });
        }
        units.sort_by_key(|unit| unit.device);
        let mut kinds: HashMap<&str, PassiveKinds> = HashMap::new();
        for unit in &units {
            if let Some(Element::Device(card)) = &unit.card.element {
                let kind = devices::device_passive_kind(&placed[unit.device].device);
                let found = kinds.entry(&card.cell).or_default();
                *found = found.union(kind);
            }
        }
        let passives = cards
            .cards
            .iter()
            .filter_map(|card| match &card.element {
                Some(Element::Device(device)) => Some(&device.cell),
                Some(Element::Resistor(_) | Element::Capacitor(_)) | None => None,
            })
            .map(|cell| *kinds.get(cell.as_str()).unwrap_or(&PassiveKinds::ALL))
            .fold(PassiveKinds::NONE, PassiveKinds::union);
        let mut named: Vec<String> = circuit_cards::nodes(module, cards)
            .into_iter()
            .filter(|node| all.contains(node))
            .collect();
        named.sort_unstable();
        let wires = wires(&units, cards, &module.ports, &all)?;
        let having: HashSet<usize> = units.iter().map(|unit| unit.device).collect();
        for (at, device) in placed.iter().enumerate() {
            let drawn = devices::kind(&device.device).is_some_and(|kind| {
                matches!(
                    kind,
                    devices::Kind::Mosfet
                        | devices::Kind::PdkResistor
                        | devices::Kind::PdkCapacitor
                        | devices::Kind::PdkDiode
                )
            });
            if drawn && !having.contains(&at) {
                return Err(refused(format!(
                    "the extraction has no card of {}",
                    signoff_items::device(&device.instances, &device.device.name)
                )));
            }
        }
        Ok(Extraction {
            units,
            rest: Module {
                body: Some(module::Body::Cards(Box::new(rest))),
                ..module.clone()
            },
            stress_scale: annotated.stress_scale,
            pins: annotated.pins.clone(),
            wires,
            passives,
            pex: None,
            named,
        })
    }

    /// The nodes that a testbench has as nets of its own: those of the units'
    /// pins, the block's ports, the schematic's nets, and what its placed
    /// blocks' pins read.
    pub fn nodes(&self) -> BTreeSet<&str> {
        let units = self.units.iter().flat_map(|unit| &unit.pins);
        let points = self.pins.iter().flat_map(|pin| &pin.points);
        units
            .map(|(_, node)| node.as_str())
            .chain(self.rest.ports.iter().map(|port| port.name.as_str()))
            .chain(self.named.iter().map(String::as_str))
            .chain(
                points
                    .flat_map(|point| &point.nodes)
                    .map(|read| read.node.as_str()),
            )
            .collect()
    }
}

#[cfg(test)]
#[path = "extracted_tests.rs"]
mod tests;
