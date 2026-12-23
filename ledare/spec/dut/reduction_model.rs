// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Choose the wiring of a flat, LVS-checked module for simulation.
//!
//! Use the original PDK devices and annotation. No bench or simulated
//! values enter the choice. Never change the extraction itself.

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::{Cards, Module, cards::card::Element, device, module};
use compile_rust_proto::ledare::sim::{Annotated, NodeWeight, PlacedPin};
use pdk_rust_proto::ledare::Pdk;
use rc_reduction::wiring::{Preserve, Selection, Source, plates};

/// How much wiring detail the caller is prepared to trade for speed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Protect shared matched contacts and keep smaller extractions.
    Default,
    /// Also consider smaller models that can move sensitive contacts.
    Aggressive,
    /// Join each wire into one node, with no resistance and all of its
    /// capacitance to the others.
    Capacitance,
}

impl Level {
    /// The level that `pex` names so.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        [Self::Default, Self::Aggressive, Self::Capacitance]
            .into_iter()
            .find(|level| level.name() == name)
    }

    /// Its name in `pex`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "reduced",
            Self::Aggressive => "aggressively_reduced",
            Self::Capacitance => "capacitance_only",
        }
    }
}

/// How large a netlist is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    /// Its distinct nodes, the ports among them.
    pub nodes: usize,
    /// Its cards, devices and parasitics.
    pub cards: usize,
}

/// A replacement for the cards of one module, if worthwhile.
pub struct Trial {
    /// Effective level and fitted cards, or None for the full extraction.
    pub replacement: Option<(Level, Cards)>,
    /// The placed pins by the nodes of the replacement, where it joins those
    /// that they read, or None where they stay as annotated.
    pub pins: Option<Vec<PlacedPin>>,
    /// The full extraction.
    pub before: Size,
    /// What will be simulated, `before` without a replacement.
    pub after: Size,
    /// What was requested and what will actually be simulated.
    pub note: String,
}

struct Model {
    level: Level,
    cards: Cards,
    pins: Option<Vec<PlacedPin>>,
    method: &'static str,
}

fn taps(pins: &[PlacedPin]) -> impl Iterator<Item = String> + '_ {
    pins.iter()
        .flat_map(|p| &p.points)
        .flat_map(|p| &p.nodes)
        .map(|p| p.node.clone())
}

/// The capacitor-only case is separate because the port loss model
/// needs to account for every physical capacitor unit.
pub enum Array {
    /// Another kind of circuit. Try the general wiring fits.
    Other,
    /// An array, but the model was inapplicable or not worth using.
    Full,
    /// Passive wiring for the original units and its loss estimates.
    Reduced(plates::Model),
}

/// Try the array method without modifying the input. The private AC
/// comparison also reads the model's estimates before simulation.
///
/// # Errors
/// Inconsistent device, schematic, class or extraction data.
pub fn array(module: &Module, a: &Annotated, pdk: &Pdk) -> Result<Array, String> {
    let Some(schematic) = a.schematic.as_option() else {
        return Ok(Array::Full);
    };
    // A resistor can vary. A fixed capacitor can lack a unit entry.
    if !a.places.places.is_empty()
        || !schematic.modules.iter().all(|m| {
            let Some(module::Body::Netlist(b)) = &m.body else {
                return false;
            };
            b.devices
                .iter()
                .all(|d| matches!(&d.kind, Some(device::Kind::PdkCapacitor(_))))
        })
    {
        return Ok(Array::Other);
    }
    let units: BTreeMap<_, _> = a
        .units
        .units
        .iter()
        .map(|u| (u.instance.clone(), u.device.clone()))
        .collect();
    if units.len() != a.units.units.len() {
        return Err("a passive unit occurs more than once".into());
    }
    let cards = circuit_cards::body(module).ok_or("missing extracted cards")?;
    if units.is_empty()
        || cards
            .cards
            .iter()
            .any(|c| matches!(&c.element, Some(Element::Device(_))) && !units.contains_key(&c.name))
    {
        return Ok(Array::Full);
    }
    let mut used = BTreeSet::new();
    for m in &schematic.modules {
        if let Some(module::Body::Netlist(b)) = &m.body {
            for d in &b.devices {
                if let Some(device::Kind::PdkCapacitor(cap)) = &d.kind {
                    used.insert(cap.device_class.as_str());
                }
            }
        }
    }
    let classes = capacitor_classes(pdk, &used)?;
    let source = Source {
        schematic,
        fingers: &BTreeMap::new(),
        observed: &taps(&a.pins).collect(),
    };
    Ok(match source.plates(module, &units, &classes)? {
        None => Array::Full,
        Some(m) => Array::Reduced(m),
    })
}

fn select(
    module: &Module,
    a: &Annotated,
    pdk: &Pdk,
    level: Level,
    held: &BTreeSet<String>,
) -> Result<Option<Model>, String> {
    let Some(schematic) = a.schematic.as_option() else {
        return Ok(None);
    };
    let fingers: BTreeMap<_, _> = a
        .places
        .places
        .iter()
        .map(|p| (p.instance.clone(), p.device.clone()))
        .collect();
    if fingers.len() != a.places.places.len() {
        return Err("a finger occurs more than once in the placed devices".into());
    }
    if level == Level::Capacitance {
        let source = Source {
            schematic,
            fingers: &fingers,
            observed: held,
        };
        let joined = source.capacitance(module)?;
        // A layout whose wires are nodes already, or all held.
        if circuit_cards::body(module) == Some(&joined.cards) {
            return Ok(None);
        }
        return Ok(Some(Model {
            level,
            pins: Some(moved(&a.pins, &joined.representatives)?),
            cards: joined.cards,
            method: "wires to their capacitance",
        }));
    }
    if held.is_empty() {
        match array(module, a, pdk)? {
            Array::Reduced(m) => {
                return Ok(Some(Model {
                    cards: m.cards,
                    pins: None,
                    method: "capacitor plates",
                    level: Level::Default,
                }));
            }
            Array::Full => return Ok(None),
            Array::Other => {}
        }
    }
    let observed = taps(&a.pins).chain(held.iter().cloned()).collect();
    let source = Source {
        schematic,
        fingers: &fingers,
        observed: &observed,
    };

    let trial = match (level, held.is_empty()) {
        (Level::Default, true) => source.sizing_with_logic(module)?,
        (Level::Default, false) => source.sizing(module)?,
        (Level::Aggressive, true) => source.aggressive(module, Preserve::Taps)?,
        (Level::Aggressive, false) => source.aggressive(module, Preserve::Wires)?,
        (Level::Capacitance, _) => unreachable!("returned above"),
    };
    let method = match trial.selection {
        Selection::Full => return Ok(None),
        Selection::Matched | Selection::CompactMatched => "distributed contacts",
        Selection::Hybrid => "contacts and wire interiors",
        Selection::Logic => "logic wiring",
        Selection::Local => "nearby contacts",
        Selection::Sparse => "terminal impedances",
    };
    Ok(Some(Model {
        level: if matches!(
            trial.selection,
            Selection::Local | Selection::Sparse | Selection::CompactMatched
        ) {
            Level::Aggressive
        } else {
            Level::Default
        },
        cards: trial.cards,
        pins: None,
        method,
    }))
}

// The same pins, each point's nodes by the names in `names`. The weights of
// nodes that are now one add up.
fn moved(pins: &[PlacedPin], names: &BTreeMap<String, String>) -> Result<Vec<PlacedPin>, String> {
    let mut pins = pins.to_vec();
    for point in pins.iter_mut().flat_map(|pin| &mut pin.points) {
        let mut weights = BTreeMap::new();
        for read in &point.nodes {
            let node = names
                .get(&read.node)
                .ok_or_else(|| format!("a placed pin reads {}, which isn't a node", read.node))?;
            *weights.entry(node).or_insert(0.) += read.weight;
        }
        point.nodes = weights
            .into_iter()
            .map(|(node, weight)| NodeWeight {
                node: node.clone(),
                weight,
                ..Default::default()
            })
            .collect();
    }
    Ok(pins)
}

// Treat the model as a candidate. In particular a simulator pin lookup
// maps the name of a finger contact back to the original schematic net.
// Preserving resistive connectivity alone is insufficient for this.
fn preserves(
    annotation: &Annotated,
    pins: &[PlacedPin],
    held: &BTreeSet<String>,
    original: &Cards,
    model: &Cards,
    before: &std::collections::HashSet<String>,
    after: &std::collections::HashSet<String>,
) -> Result<bool, String> {
    let Some(schematic) = annotation.schematic.as_option() else {
        return Ok(false);
    };
    let roots = net_names::flat_nets(schematic).map_err(|e| e.words)?;
    if roots
        .iter()
        .any(|n| before.contains(n) && !after.contains(n))
        || taps(pins).any(|n| !after.contains(&n))
        || !held.iter().all(|n| after.contains(n))
    {
        return Ok(false);
    }
    fn devices(cards: &Cards) -> impl Iterator<Item = &circuit_rust_proto::ledare::cards::Card> {
        cards
            .cards
            .iter()
            .filter(|c| matches!(c.element, Some(Element::Device(_))))
    }
    let mut rewritten = devices(model);
    for card in devices(original) {
        let Some(next) = rewritten.next() else {
            return Ok(false);
        };
        let mut expected = card.clone();
        let Some(Element::Device(d)) = &mut expected.element else {
            unreachable!()
        };
        let pins = circuit_cards::nets(next);
        if d.nets.len() != pins.len() {
            return Ok(false);
        }
        for (old, new) in d.nets.iter_mut().zip(pins) {
            if old != new {
                if net_names::net(old, &roots) != net_names::net(new, &roots) {
                    return Ok(false);
                }
                old.clone_from(new);
            }
        }
        if &expected != next {
            return Ok(false);
        }
    }
    Ok(rewritten.next().is_none())
}

/// Select a passive wiring model for an extraction. `held` contains every
/// node of any complete wiring components that the caller must preserve.
///
/// # Errors
/// Inconsistent device, schematic or extraction data. When the input is
/// valid but a fit is unsuitable, keep the full extraction.
pub fn reduce(
    module: &Module,
    annotation: Option<&Annotated>,
    pdk: &Pdk,
    level: Level,
    held: &BTreeSet<String>,
) -> Result<Trial, String> {
    let cards = circuit_cards::body(module).ok_or("expected an extracted module of cards")?;
    let request = level.name();
    let before = circuit_cards::nodes(module, cards);
    let old = before.len();
    let count = cards.cards.len();
    let size = Size {
        nodes: old,
        cards: count,
    };
    let full = |why: &str| Trial {
        replacement: None,
        pins: None,
        before: size,
        after: size,
        note: format!(
            "Requested {request}. Kept the full extraction ({old} nodes, {count} cards).{why}"
        ),
    };
    let Some(a) = annotation else {
        return Ok(full(""));
    };
    let Some(model) = select(module, a, pdk, level, held)? else {
        return Ok(full(""));
    };
    let nodes = circuit_cards::nodes(module, &model.cards);
    let pins = model.pins.as_ref().unwrap_or(&a.pins);
    if !preserves(a, pins, held, cards, &model.cards, &before, &nodes)? {
        return Ok(full(
            " The candidate did not preserve all required nets, pins and devices.",
        ));
    }
    let new = nodes.len();
    let after = model.cards.cards.len();
    let fallback = if level != model.level {
        " Used the default reduction."
    } else {
        ""
    };
    let note = format!(
        "Requested {request}.{fallback} Reduced {} from {old} nodes and {count} cards to {new} nodes and {after} cards. Results are approximate. LVS covers the original layout.",
        model.method
    );
    Ok(Trial {
        replacement: Some((model.level, model.cards)),
        pins: model.pins,
        before: size,
        after: Size {
            nodes: new,
            cards: after,
        },
        note,
    })
}

fn capacitor_classes(
    pdk: &Pdk,
    used: &BTreeSet<&str>,
) -> Result<BTreeMap<String, plates::Class>, String> {
    let mut classes = BTreeMap::new();
    for c in &pdk.capacitor_classes {
        if !used.contains(c.name.as_str()) {
            continue;
        }
        let density = quantity::value_in(&c.density, "F/m^2")
            .map_err(|e| format!("density of {}: {e}", c.name))?;
        classes.insert(
            c.name.clone(),
            plates::Class {
                cell: c.cell.clone(),
                extracted_cell: c.extracted_cell.clone(),
                density,
            },
        );
    }
    Ok(classes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use circuit_rust_proto::ledare::{Netlist, Port, cards};
    use compile_rust_proto::ledare::sim::PinPoint;
    use pdk_rust_proto::ledare::CapacitorClass;

    fn cards(gate: &str) -> Cards {
        Cards {
            cards: vec![cards::Card {
                name: "X0".into(),
                element: Some(Element::from(cards::Device {
                    cell: "fet".into(),
                    nets: ["y", gate, "vss", "vss"].map(String::from).to_vec(),
                    ..Default::default()
                })),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn recognize_the_same_gate_and_preserve_every_anchor() {
        let mut a = Annotated::default();
        let package = a.schematic.get_or_insert_default();
        package.top = "dut".into();
        package.modules.push(Module {
            name: "dut".into(),
            ports: ["a", "y", "vss"]
                .map(|name| Port {
                    name: name.into(),
                    ..Default::default()
                })
                .to_vec(),
            body: Some(module::Body::from(Netlist {
                nets: ["a", "vss", "y"].map(String::from).to_vec(),
                ..Default::default()
            })),
            ..Default::default()
        });
        a.pins.push(PlacedPin {
            points: vec![PinPoint {
                nodes: vec![NodeWeight {
                    node: "a.t1".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        });
        let held = BTreeSet::from(["y.t1".to_string()]);
        let before = std::collections::HashSet::from(
            ["a", "a.t1", "a.t2", "y", "y.t1", "vss"].map(String::from),
        );
        let mut after = before.clone();
        after.remove("a.t2");
        after.insert("a.z1".into());
        let original = cards("a.t2");
        let ok = |model: &Cards, nodes: &std::collections::HashSet<String>| {
            preserves(&a, &a.pins, &held, &original, model, &before, nodes).unwrap()
        };
        assert!(ok(&cards("a.z1"), &after));
        for wrong in ["y.t1", "a.rc1", "a.z1_"] {
            let mut attempted = after.clone();
            attempted.insert(wrong.into());
            assert!(!ok(&cards(wrong), &attempted));
        }
        let mut changed = cards("a.z1");
        changed.cards[0].name = "X1".into();
        assert!(!ok(&changed, &after));
        let mut changed = cards("a.z1");
        let Some(Element::Device(d)) = &mut changed.cards[0].element else {
            unreachable!()
        };
        d.cell = "other".into();
        assert!(!ok(&changed, &after));
        assert!(!ok(&Cards::default(), &after));
        for n in ["a", "y.t1", "a.t1"] {
            let mut missing = after.clone();
            missing.remove(n);
            assert!(!ok(&cards("a.z1"), &missing), "{n}");
        }
    }

    #[test]
    fn read_density_only_for_used_classes() {
        let pdk = Pdk {
            capacitor_classes: vec![CapacitorClass {
                name: "unused".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(
            capacitor_classes(&pdk, &BTreeSet::new())
                .unwrap()
                .is_empty()
        );
        assert!(capacitor_classes(&pdk, &BTreeSet::from(["unused"])).is_err());
    }
    #[test]
    fn report_the_actual_fit_or_the_unchanged_extraction() {
        use circuit_rust_proto::ledare::{Device, Mosfet};
        use compile_rust_proto::ledare::sim::{Place, Unit};
        let pdk = Pdk::default();
        let mut a = Annotated::default();
        let pkg = a.schematic.get_or_insert_default();
        pkg.top = "dut".into();
        pkg.modules.push(Module {
            name: "dut".into(),
            body: Some(module::Body::from(Netlist {
                nets: ["a", "vss", "y"].map(String::from).to_vec(),
                devices: vec![Device {
                    name: "M".into(),
                    kind: Some(device::Kind::from(Mosfet {
                        d: "y".into(),
                        g: "a".into(),
                        s: "vss".into(),
                        b: "vss".into(),
                        cell: "fet".into(),
                        finger_width_nm: 1000,
                        length_nm: 150,
                        multiplier: 1,
                        fingers: 1,
                        ..Default::default()
                    })),
                    ..Default::default()
                }],
                ..Default::default()
            })),
            ..Default::default()
        });
        let finger = Place {
            instance: "X0".into(),
            device: "M".into(),
            ..Default::default()
        };
        a.places.get_or_insert_default().places.push(finger.clone());
        // The gate at the end of a wire of `links` resistors.
        let line = |links: usize| {
            let mut body = cards(&format!("a.t{links}"));
            let mut node = String::from("a");
            for i in 1..=links {
                let next = format!("a.t{i}");
                body.cards.push(cards::Card {
                    name: format!("R{i}"),
                    element: Some(Element::Resistor(Box::new(cards::Ideal {
                        nets: vec![node, next.clone()],
                        value: "1".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                });
                node = next;
            }
            Module {
                name: "dut_extracted".into(),
                body: Some(module::Body::from(body)),
                ..Default::default()
            }
        };
        // Too few nodes for the default to save, whose result it keeps.
        let short = line(8);
        for (level, used) in [
            (Level::Default, None),
            (Level::Aggressive, Some(Level::Aggressive)),
            (Level::Capacitance, Some(Level::Capacitance)),
        ] {
            let trial = reduce(&short, Some(&a), &pdk, level, &BTreeSet::new()).unwrap();
            assert_eq!(trial.replacement.map(|(used, _)| used), used, "{level:?}");
        }
        // Every node of a wire is one, so a placed pin reads that.
        let none = BTreeSet::new();
        let mut placed = a.clone();
        let weighed = |node: &str, weight| NodeWeight {
            node: node.into(),
            weight,
            ..Default::default()
        };
        let pin = |nodes| PlacedPin {
            points: vec![PinPoint {
                nodes,
                ..Default::default()
            }],
            ..Default::default()
        };
        placed.pins = vec![pin(vec![weighed("a.t1", 0.25), weighed("a.t2", 0.75)])];
        let joined = |m: &Module, held| reduce(m, Some(&placed), &pdk, Level::Capacitance, held);
        let trial = joined(&short, &none).unwrap();
        assert_eq!(trial.pins.unwrap(), [pin(vec![weighed("a", 1.)])]);
        assert_eq!(trial.replacement.unwrap().1, cards("a"));
        // Without wires to join, or with all of them held, nothing changes.
        placed.pins.clear();
        let bare = Module {
            body: Some(module::Body::from(cards("a"))),
            ..Default::default()
        };
        assert!(
            reduce(&bare, Some(&placed), &pdk, Level::Capacitance, &none)
                .unwrap()
                .replacement
                .is_none()
        );
        let all = circuit_cards::nodes(&short, circuit_cards::body(&short).unwrap())
            .into_iter()
            .collect();
        assert!(
            reduce(&short, Some(&placed), &pdk, Level::Capacitance, &all)
                .unwrap()
                .replacement
                .is_none()
        );
        let m = line(128);
        let go = |a: &Annotated, held: &BTreeSet<String>| {
            reduce(&m, Some(a), &pdk, Level::Aggressive, held)
        };
        let trial = go(&a, &none).unwrap();
        assert_eq!(trial.replacement.unwrap().0, Level::Default);
        assert!(trial.note.contains("Used the default reduction."));
        let held = circuit_cards::nodes(&m, circuit_cards::body(&m).unwrap())
            .into_iter()
            .collect();
        let full = go(&a, &held).unwrap();
        assert!(full.replacement.is_none());
        assert!(full.note.contains("Kept the full extraction"));
        a.places.get_or_insert_default().places.push(finger);
        assert!(
            go(&a, &none)
                .err()
                .unwrap()
                .contains("finger occurs more than once")
        );

        // An internal measurement must bypass the capacitor-only method.
        // Duplicate records make it observable whether we entered that method.
        let mut passive = Annotated::default();
        let pkg = passive.schematic.get_or_insert_default();
        pkg.top = "dut".into();
        pkg.modules.push(Module {
            name: "dut".into(),
            body: Some(module::Body::from(Netlist::default())),
            ..Default::default()
        });
        passive.units.get_or_insert_default().units = vec![Unit::default(); 2];
        let empty = Module {
            body: Some(module::Body::from(Cards::default())),
            ports: vec![Port {
                name: "p".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let try_fit =
            |held: &BTreeSet<String>| reduce(&empty, Some(&passive), &pdk, Level::Default, held);
        assert!(
            try_fit(&none)
                .err()
                .unwrap()
                .contains("unit occurs more than once")
        );
        assert!(
            try_fit(&BTreeSet::from(["p".into()]))
                .unwrap()
                .replacement
                .is_none()
        );
    }
}
