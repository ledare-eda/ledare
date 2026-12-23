// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a simulation leaves out of the wiring of one placed extracted block
//! (`ledare.sim.WiringAblation`; decisions/netlists_and_simulation.md, "A
//! simulation's condition can leave out part of one extracted block's wiring,
//! ..."), held to the same contract for every caller of the deck compiler: an
//! ablation's own lists wherever one is made ([`WiringAblation::from_proto`],
//! the only way to make one), and its instance and its nets where it is taken
//! out ([`ablated`], called by deck.rs's `compile_simulation` and batch.rs on
//! the fixture as its caller gives it, before a drive, a break or a meter
//! edits it).

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};

use circuit::modules::Modules;
use circuit_rust_proto::ledare::cards::card::Element;
use circuit_rust_proto::ledare::{Module, Package, module};
use compile_rust_proto::ledare::sim as compile;
use ledare_literals::quoted;
use rc_reduction::{Policy, Reduced, reduce, wiring};

use crate::adapt::{ExtractedFixture, copied_with, edited};

/// The capacitors and the resistance that a simulation leaves out of one
/// instance's wiring. Made only of lists that it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WiringAblation {
    instance: String,
    /// Each pair with its lesser side first.
    capacitance: BTreeSet<(BTreeSet<String>, BTreeSet<String>)>,
    resistance: BTreeSet<String>,
}

impl WiringAblation {
    /// `message` read, its lists held.
    ///
    /// # Errors
    ///
    /// An ablation that states nothing to take out, a pair without nets on one of its
    /// sides, a net twice in one list, and a pair twice, either way round.
    pub fn from_proto(message: &compile::WiringAblation) -> Result<Self, String> {
        let mut found = Self {
            instance: message.instance.clone(),
            capacitance: BTreeSet::new(),
            resistance: BTreeSet::new(),
        };
        let what = found.words();
        if message.capacitance.is_empty() && message.resistance.is_empty() {
            return Err(format!("{what} states nothing to take out"));
        }
        let listed = |nets: &[String]| {
            let mut set = BTreeSet::new();
            for net in nets {
                if !set.insert(net.clone()) {
                    return Err(format!("{what} has the net {} twice", quoted(net)));
                }
            }
            Ok(set)
        };
        for pair in &message.capacitance {
            let (a, b) = (listed(&pair.a)?, listed(&pair.b)?);
            let side = |nets: &BTreeSet<String>| {
                let nets: Vec<String> = nets.iter().map(|net| quoted(net)).collect();
                format!("[{}]", nets.join(", "))
            };
            let pairs = format!("{what} pairs {} with {}", side(&a), side(&b));
            if a.is_empty() || b.is_empty() {
                return Err(format!("{pairs}, where each side has a net"));
            }
            if !(found.capacitance).insert(if a <= b { (a, b) } else { (b, a) }) {
                return Err(format!("{pairs} twice"));
            }
        }
        found.resistance = listed(&message.resistance)?;
        Ok(found)
    }

    /// What a refusal calls it.
    fn words(&self) -> String {
        format!("a wiring ablation of {}", quoted(&self.instance))
    }

    /// Whether it takes out a capacitor between the nets `p` and `q`.
    fn takes(&self, p: &str, q: &str) -> bool {
        self.capacitance
            .iter()
            .any(|(a, b)| (a.contains(p) && b.contains(q)) || (a.contains(q) && b.contains(p)))
    }

    /// The cards of `module`, an extraction of `schematic`, without what it
    /// takes out, and the name that each of their nodes has then.
    fn applied(&self, module: &Module, schematic: &Package) -> Result<Reduced, String> {
        let what = self.words();
        let refused = |error: String| format!("{what}: {error}");
        let wires = wiring::wires(schematic, module).map_err(refused)?;
        let sides = self.capacitance.iter().flat_map(|(a, b)| a.iter().chain(b));
        if let Some(net) = (sides.chain(&self.resistance)).find(|net| !wires.contains_key(*net)) {
            return Err(format!(
                "{what} names the net {}, which its schematic doesn't have",
                quoted(net)
            ));
        }
        let net_of: HashMap<&str, &str> = (wires.iter())
            .flat_map(|(net, nodes)| nodes.iter().map(|node| (node.as_str(), net.as_str())))
            .collect();
        let mut cards = circuit_cards::body(module)
            .expect("a module of wires has cards")
            .clone();
        cards.cards.retain(|card| match &card.element {
            Some(Element::Capacitor(c)) => {
                !self.takes(net_of[c.nets[0].as_str()], net_of[c.nets[1].as_str()])
            }
            _ => true,
        });
        // The reduction joins what resistors join but for the nodes that it is
        // told to keep apart: every node of a net that isn't made one. It is
        // asked directly, as `Source::capacitance` gives the whole extraction
        // back where a net inside would lose its last card.
        let kept: Vec<String> = (wires.iter())
            .flat_map(|(net, nodes)| {
                let whole = !self.resistance.contains(net);
                nodes.iter().filter(move |node| whole || *node == net)
            })
            .cloned()
            .collect();
        reduce(&cards, &kept, Policy::Threshold(f64::MAX)).map_err(refused)
    }
}

/// `fixture` without the wiring that `ablation` takes out of its instance, or
/// as it is where there is none. The instance gets a copy of its module, named
/// by its content, with all that the fixture carries of the module, so that
/// the module's other instances keep their wiring.
///
/// # Errors
///
/// An instance that the testbench doesn't have, or that is no block extracted
/// from its layout with its source schematic; and a net that its schematic
/// doesn't have. A net that no device is on may lose its last card, as the
/// CDAC's `vss`, which has capacitors alone: a port stays one, and a net inside
/// is gone from the circuit, so that no capture saves it.
pub fn ablated<'a>(
    fixture: &'a ExtractedFixture,
    ablation: Option<&WiringAblation>,
) -> Result<Cow<'a, ExtractedFixture>, String> {
    let Some(ablation) = ablation else {
        return Ok(Cow::Borrowed(fixture));
    };
    let what = ablation.words();
    let testbench = &fixture.testbench;
    let modules = Modules::of(testbench);
    let instances = match modules.get(&testbench.top).map(|top| &top.body) {
        Some(Some(module::Body::Netlist(netlist))) => netlist.instances.as_slice(),
        _ => &[],
    };
    let placed = (instances.iter())
        .find(|instance| instance.name == ablation.instance)
        .ok_or_else(|| format!("{what}: the testbench has no such instance"))?;
    let old = &placed.module;
    let extracted = (modules.get(old)).filter(|module| circuit_cards::body(module).is_some());
    let (Some(module), Some(schematic)) = (extracted, fixture.schematics.get(old)) else {
        return Err(format!(
            "{what}: it is no block extracted from its layout with its source schematic, so it \
             has no wiring to take out"
        ));
    };
    let joined = ablation.applied(module, schematic)?;
    let mut copy = module.clone();
    copy.body = Some(module::Body::from(joined.cards));
    let mut package = testbench.clone();
    let name = copied_with(&mut package, copy, old, &what)?;
    for module in &mut package.modules {
        if module.name == testbench.top
            && let Some(module::Body::Netlist(netlist)) = &mut module.body
        {
            for instance in &mut netlist.instances {
                if instance.name == ablation.instance {
                    instance.module = name.clone();
                }
            }
        }
    }
    let mut found = edited(fixture, package, vec![(old.clone(), name.clone())])?;
    if let Some(pins) = found.pins.get_mut(&name) {
        *pins = sim_compile_reading::renamed_pins(pins, &joined.representatives)
            .map_err(|error| format!("{what}: {error}"))?;
    }
    Ok(Cow::Owned(found))
}
