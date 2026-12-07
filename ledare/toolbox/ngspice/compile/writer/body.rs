// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The cards of a module of cards (circuit.proto's `Cards`), a block extracted
//! from its layout or a fixture's, as the netlister writes them into the decks
//! that ngspice reads (`body`, `Body::lines`), checked first against what
//! ngspice reads as the deck means and against the PDK's cells and their
//! parameters (decisions/netlists_and_simulation.md, "Ledare writes the
//! SPICE that ngspice reads of an extracted block from the block's typed
//! cards, ..."). A circuit holds no SPICE text:
//! the netlister writes its own of the cards, and a body that it refuses
//! fails the compile, not the runner's planning, which reads no PDK's
//! vocabulary (ledare/sim/compile/probed.rs).
//!
//! The rules, which the grammar of a module of SPICE text held until step 6
//! of proposals/done/pdk_packages.md, each of what ngspice would read
//! otherwise:
//!
//! - A card's name is R, C, X or D, then letters, digits and "_", its letter
//!   its element's: X or D of a device, R of a resistor, C of a capacitor.
//! - An R or a C card has two nets and its value, without a parameter:
//!   ngspice takes a resistor's `r=`, `m=` or `scale=`, or a capacitor's
//!   `m=`, as changing it, which Ledare's readers of its value wouldn't.
//! - An X card has its nets and its cell, one of the PDK's subcircuits
//!   (`Vocabulary.subcircuits`), and each parameter one that the cell may be
//!   given; a D card its anode, its cathode and its cell, a diode of the PDK's
//!   that is a model (`Vocabulary.models`). ngspice takes an instance's
//!   parameter in place of any of the subcircuit's own of that name, which
//!   it may compute for itself: `ledare_stress_on` would turn Ledare's
//!   estimate of the stress off, so no parameter begins with
//!   `ledare_stress`, which only the netlister writes.
//! - A net or a port is names of letters, digits and "_", the first
//!   beginning with a letter or "_", joined by "." (`XX1.mid`, `out.t3`).
//!   Not `gnd` or `0`, in any case, which ngspice takes as the global
//!   ground; not `temper`, on which ngspice 47 crashes, taking it for an
//!   expression's temperature; and not one of two names or more whose first
//!   is an X card's, in any case, as ngspice names a node inside an instance
//!   by the instance's name and its own, `x0.d` for `d` in X0, and would
//!   join the two. `x0` alone is a node of its own.
//! - A value, of an R or a C card or of a parameter, is a number of
//!   ledare/circuit/cards.rs's form, without a scale's suffix on an R card,
//!   whose value ngspice reads otherwise (`4k7`), and of an R card at least
//!   1 milliohm, Ledare's own least, at which `gmin` at a junction stays
//!   above a rounding step of the wire's conductance, so that KLU can
//!   factor the rounded matrix of a wire that `gmin` holds, and to which the
//!   extraction folds what Magic leaves under it
//!   (decisions/signoff.md, "Extraction joins the two nodes of a resistor
//!   that Magic leaves under 1 mΩ").
//! - ngspice reads names regardless of case, so no two cards' names, no two
//!   nets or ports, and no two parameters of a card differ in case alone, and
//!   no card's name or port is twice.
//! - The module's name, its subcircuit's, is `[A-Za-z][A-Za-z0-9_]*`, which
//!   the `.subckt` card and each X card of it write as one word, and not
//!   `temper`, `gnd` or `0`, in any case (spice_writer.rs's `check_subckt`),
//!   checked here as well as where the netlister writes the module, as the
//!   deck's diodes and noise read a body of their own.
//!
//! ledare/sim/cards_ngspice_test.py holds what the netlister writes of a body
//! to what ngspice makes of it.

use std::collections::{BTreeSet, HashMap, HashSet};

use circuit_rust_proto::ledare::cards::{Card as Typed, card};
use circuit_rust_proto::ledare::{Cards, Module};
use ledare_literals::quoted;
use magic_netlist::{NETLISTER, Vocabulary};

use crate::process::Process;

/// The least resistance of an R card, in ohms, and as Python's `:g` writes
/// it: Ledare's own, the grammar's (`magic_netlist::LEAST_OHMS`).
const LEAST_OHMS: f64 = 1e-3;
const LEAST_OHMS_WRITTEN: &str = "0.001";

/// A card as the netlister writes it: its words, its name, its nets, its
/// cell or its value, and its parameters, `<name>=<value>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub words: Vec<String>,
}

impl Card {
    /// Its name, its first word.
    pub fn name(&self) -> Option<&str> {
        self.words.first().map(String::as_str)
    }

    /// Its kind, its name's first letter: R, C, X or D.
    pub fn kind(&self) -> Option<char> {
        self.words.first()?.chars().next()
    }

    /// Its words before its parameters: its name, its nets, and its cell or
    /// its value.
    pub fn positional(&self) -> Vec<&str> {
        (self.words.iter())
            .filter(|word| !word.contains('='))
            .map(String::as_str)
            .collect()
    }

    /// Its nets, its words between its name and its last positional one.
    pub fn nodes(&self) -> Vec<&str> {
        let positional = self.positional();
        match positional.len() {
            0..=2 => Vec::new(),
            n => positional[1..n - 1].to_vec(),
        }
    }

    /// An X card's cell, a D card's model, or an R or a C card's value.
    pub fn cell(&self) -> Option<&str> {
        self.positional().last().copied()
    }

    /// Its parameters' values, by their names, in their order.
    pub fn parameters(&self) -> Vec<(&str, &str)> {
        (self.words.iter())
            .filter_map(|word| word.split_once('='))
            .collect()
    }
}

/// A module of cards as the netlister writes it: its subcircuit, the
/// module's name; its pins, the module's ports in order; and its cards, in
/// order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Body {
    pub subckt: String,
    pub pins: Vec<String>,
    pub cards: Vec<Card>,
}

impl Body {
    pub fn cards(&self) -> impl Iterator<Item = &Card> {
        self.cards.iter()
    }

    /// The lines that ngspice reads: the `.subckt` card on one line, each
    /// card's words, or those of `cards` in their place, separated by one
    /// blank, and the `.ends` card, as the extraction's netlist ends.
    pub fn lines(&self, cards: Option<&[Vec<String>]>) -> Vec<String> {
        let mut found = vec![
            [".subckt", &self.subckt]
                .into_iter()
                .chain(self.pins.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(" "),
        ];
        match cards {
            Some(cards) => found.extend(cards.iter().map(|words| words.join(" "))),
            None => found.extend(self.cards().map(|card| card.words.join(" "))),
        }
        found.push(".ends".to_string());
        found
    }
}

/// The cells and parameters that `pdk`'s cards take, as an extracted
/// netlist writes them (magic_netlist.rs's `vocabulary`), of its MOSFETs'
/// with the cards' facts' `mosfet_parameters`; none without a PDK.
pub fn vocabulary(pdk: Option<&Process>) -> Result<Vocabulary, String> {
    magic_netlist::vocabulary(pdk.map(|pdk| (&pdk.descriptor, &pdk.cards.mosfet_parameters[..])))
}

/// `name`, `[RCXD][A-Za-z0-9_]*`, whole.
fn is_card_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    matches!(bytes.first(), Some(b'R' | b'C' | b'X' | b'D'))
        && bytes[1..]
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || b == b'_')
}

/// `name`, `[A-Za-z][A-Za-z0-9_]*`, whole: a subcircuit's name, which the
/// `.subckt` card and each X card of it write as one word.
fn is_cell_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && bytes[1..]
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || b == b'_')
}

/// `node`, `[A-Za-z_][A-Za-z0-9_]*(\.[A-Za-z0-9_]+)*`, whole: of a net's
/// name's form (ledare/circuit/names.rs, `is_net_name`), as is the path to
/// it inside instances, which a deck saves and probes as the kernel runs it
/// (`deck_words::is_node`).
pub(crate) fn is_node(node: &str) -> bool {
    let alnum = |part: &[u8]| part.iter().all(|&b| b.is_ascii_alphanumeric() || b == b'_');
    let mut parts = node.split('.');
    let first = parts.next().unwrap_or_default().as_bytes();
    let starts = first
        .first()
        .is_some_and(|&b| b.is_ascii_alphabetic() || b == b'_');
    starts && alnum(&first[1..]) && parts.all(|part| !part.is_empty() && alnum(part.as_bytes()))
}

/// That `node` of `module` is a net or a port that ngspice reads as the
/// module's own.
fn check_node(module: &str, card: &str, node: &str) -> Result<(), String> {
    let at = if card.is_empty() {
        "a port".to_string()
    } else {
        format!("card {card}")
    };
    if !is_node(node) {
        return Err(format!(
            "{module}: {at} has a net outside the grammar: {}",
            quoted(node)
        ));
    }
    let lower = node.to_ascii_lowercase();
    if lower == "0" || lower == "gnd" {
        return Err(format!(
            "{module}: {at} has the net {node}, which ngspice takes as the global ground"
        ));
    }
    if lower == "temper" {
        return Err(format!(
            "{module}: {at} has the net {node}, which ngspice reads as an expression's \
             temperature"
        ));
    }
    Ok(())
}

/// That `value` is a number of a card of `kind`'s value or parameter.
fn check_value(module: &str, card: &str, kind: char, value: &str) -> Result<(), String> {
    let Some(found) =
        circuit_cards::parts(value).filter(|found| found.digits <= circuit_cards::DIGITS)
    else {
        return Err(format!(
            "{module}: card {card} has a value that isn't a number: {}",
            quoted(value)
        ));
    };
    if kind == 'R' && found.suffix.is_some() {
        return Err(format!(
            "{module}: card {card} has a value whose scale's suffix an R card doesn't take: \
             {value}"
        ));
    }
    Ok(())
}

/// The words of `card`, of module `module`, as the netlister writes them,
/// checked against `vocabulary`.
fn written(module: &str, card: &Typed, vocabulary: &Vocabulary) -> Result<Card, String> {
    let name = card.name.as_str();
    if !is_card_name(name) {
        return Err(format!(
            "{module}: card {} isn't named R, C, X or D and letters, digits and _",
            quoted(name)
        ));
    }
    let kind = name.chars().next().expect("a card's letter");
    let refuse = |what: String| format!("{module}: card {name} {what}");
    let mut words = vec![name.to_string()];
    let empty = BTreeSet::new();
    let allowed = match &card.element {
        Some(card::Element::Resistor(ideal) | card::Element::Capacitor(ideal)) => {
            let letter = if matches!(card.element, Some(card::Element::Resistor(_))) {
                'R'
            } else {
                'C'
            };
            if kind != letter {
                return Err(refuse(format!(
                    "is a {}, which an {letter} card is",
                    if letter == 'R' {
                        "resistor"
                    } else {
                        "capacitor"
                    }
                )));
            }
            if ideal.nets.len() != 2 {
                return Err(refuse(format!("is an {kind} card without two nets")));
            }
            check_value(module, name, kind, &ideal.value)?;
            if kind == 'R'
                && circuit_cards::number(&ideal.value, 0).is_ok_and(|ohms| ohms < LEAST_OHMS)
            {
                return Err(refuse(format!(
                    "has a resistance below {LEAST_OHMS_WRITTEN} ohm, the least that it may"
                )));
            }
            words.extend(ideal.nets.iter().cloned());
            words.push(ideal.value.clone());
            &empty
        }
        Some(card::Element::Device(device)) => {
            let allowed = match kind {
                'X' => {
                    if device.nets.is_empty() {
                        return Err(refuse("is an X card without its nets".to_string()));
                    }
                    vocabulary.subcircuits.get(&device.cell).ok_or_else(|| {
                        refuse(format!(
                            "instantiates {}, which isn't one of the PDK's cells",
                            device.cell
                        ))
                    })?
                }
                'D' => {
                    if device.nets.len() != 2 {
                        return Err(refuse(
                            "is a D card without its anode and its cathode".to_string(),
                        ));
                    }
                    vocabulary.models.get(&device.cell).ok_or_else(|| {
                        refuse(format!(
                            "is of {}, which isn't one of the PDK's diodes' models",
                            device.cell
                        ))
                    })?
                }
                _ => {
                    return Err(refuse("is a device, which an X or a D card is".to_string()));
                }
            };
            words.extend(device.nets.iter().cloned());
            words.push(device.cell.clone());
            allowed
        }
        None => return Err(refuse("has no element".to_string())),
    };
    for net in &words[1..words.len() - 1] {
        check_node(module, name, net)?;
    }
    let cell = words.last().expect("a cell").clone();
    let mut seen: HashSet<String> = HashSet::new();
    let parameters = match &card.element {
        Some(card::Element::Device(device)) => &device.parameters[..],
        _ => &[],
    };
    for parameter in parameters {
        let named = parameter.name.as_str();
        if named.to_ascii_lowercase().starts_with(NETLISTER) {
            return Err(refuse(format!(
                "gives {named}, a parameter of the netlister's own, which only it writes"
            )));
        }
        if !allowed.contains(named) {
            let joined = allowed.iter().cloned().collect::<Vec<_>>().join(", ");
            let listed = if joined.is_empty() {
                "none".to_string()
            } else {
                joined
            };
            return Err(refuse(format!(
                "gives {named}, which isn't one of the parameters that {cell} takes ({listed})"
            )));
        }
        if !seen.insert(named.to_ascii_lowercase()) {
            return Err(refuse(format!("gives {named} twice")));
        }
        check_value(module, name, kind, &parameter.value)?;
        words.push(format!("{named}={}", parameter.value));
    }
    Ok(Card { words })
}

/// That no two of `names` differ in case alone; of the cards' names, that
/// none is twice.
fn check_cases<'a>(
    module: &str,
    what: &str,
    names: impl IntoIterator<Item = &'a str>,
) -> Result<(), String> {
    let mut by_lower: HashMap<String, &str> = HashMap::new();
    for name in names {
        let other = *by_lower.entry(name.to_ascii_lowercase()).or_insert(name);
        if other == name {
            continue;
        }
        return Err(format!(
            "{module}: {what} {other} and {name} differ in case alone, which ngspice doesn't \
             tell apart"
        ));
    }
    Ok(())
}

/// The cards of `module`, a module of `cards`, as the netlister writes them,
/// checked against `vocabulary`, the PDK's (`vocabulary`); the words of what
/// ngspice would read otherwise, naming the module and the card.
pub fn body(module: &Module, cards: &Cards, vocabulary: &Vocabulary) -> Result<Body, String> {
    if !is_cell_name(&module.name) {
        return Err(format!(
            "{}: the module of cards is named outside the grammar of a subcircuit's name \
             ([A-Za-z][A-Za-z0-9_]*), which its .subckt card writes",
            quoted(&module.name)
        ));
    }
    crate::spice_writer::check_subckt(&module.name, &module.name)?;
    let pins: Vec<String> = module.ports.iter().map(|port| port.name.clone()).collect();
    let mut named: HashSet<&str> = HashSet::new();
    for pin in &pins {
        check_node(&module.name, "", pin)?;
        if !named.insert(pin.as_str()) {
            return Err(format!(
                "{}: the subcircuit has the pin {pin} twice",
                module.name
            ));
        }
    }
    let written = (cards.cards.iter())
        .map(|card| written(&module.name, card, vocabulary))
        .collect::<Result<Vec<_>, _>>()?;
    let mut names: HashSet<&str> = HashSet::new();
    for card in &written {
        let name = card.name().expect("a card's name");
        if !names.insert(name) {
            return Err(format!("{}: two cards are named {name}", module.name));
        }
    }
    check_cases(
        &module.name,
        "cards' names",
        written
            .iter()
            .map(|card| card.name().expect("a card's name")),
    )?;
    let mut nodes: Vec<&str> = pins.iter().map(String::as_str).collect();
    for card in &written {
        nodes.extend(card.nodes());
    }
    check_cases(&module.name, "nets", nodes.iter().copied())?;
    let instances: HashMap<String, &str> = (written.iter())
        .filter(|card| card.kind() == Some('X'))
        .map(|card| {
            let name = card.name().expect("a card's name");
            (name.to_ascii_lowercase(), name)
        })
        .collect();
    let mut checked: HashSet<&str> = HashSet::new();
    for node in nodes {
        if !checked.insert(node) {
            continue;
        }
        // Only a net of a dot can be one inside an instance: `x0` alone
        // beside X0 is a net of its own.
        let Some((first, _)) = node.split_once('.') else {
            continue;
        };
        if let Some(instance) = instances.get(&first.to_ascii_lowercase()) {
            return Err(format!(
                "{}: the net {node} is named as a net inside {instance}, which ngspice would \
                 join it to; rename the net",
                module.name
            ));
        }
    }
    Ok(Body {
        subckt: module.name.clone(),
        pins,
        cards: written,
    })
}
