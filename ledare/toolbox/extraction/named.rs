// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The nets of the netlist that Magic extracted with resistance named as
//! in the extraction of the same cell with every net labelled, as
//! extraction.py's `_named_nets` names them: Magic puts a net at the same
//! location in both. A net that a resistor network replaced gets a node of
//! its name too, the network's node of the most capacitance, so that
//! simulations can probe it.

use std::collections::{HashMap, HashSet};

use magic_netlist::{Item, Spice};
use net_names::{Card, NAMES_ERROR, Raised};

use crate::readers::{bare, nodes};

/// The NamesError of `words`, names.py's.
fn names_error(words: String) -> Raised {
    Raised::new(NAMES_ERROR, words)
}

/// The net whose resistor network `word` is a node of, where `word` isn't
/// itself one of `known` (`ext`'s nets), as `rpartition(".")` and
/// `^\.[a-z]\d+$` part it: the word before its last dot where what follows is
/// a lower-case letter and decimal digits, one newline at most after them;
/// none else (`net_names::net`'s reading).
fn network<'a>(word: &'a str, known: &HashSet<String>) -> Option<&'a str> {
    let net = net_names::net(word, known);
    (net != word).then(|| &word[..net.len()])
}

/// The netlist `spice`, parsed, extracted from the cell whose .ext file is
/// `ext`, with each net named as in `named_ext`, the .ext file of the same
/// cell with every net labelled, and a node of its name for a net that a
/// resistor network replaced: the network's node with the most
/// capacitance, where Magic puts the net's coupling capacitances
/// (extraction.py's `_named_nets`).
///
/// # Errors
///
/// The NamesError of two nets at one place, of a net that isn't in the
/// extraction with labels, or of two that are labelled alike; and what
/// Python raised of a .ext file's line or a capacitor's card.
pub fn named_nets(spice: &Spice, ext: &str, named_ext: &str) -> Result<Spice, Raised> {
    Ok(named_nets_renaming(spice, ext, named_ext)?.0)
}

/// `named_nets`' netlist, and each node of the netlist that it renames by
/// its new name (extraction/pins.rs carries a point's weights to it).
///
/// # Errors
///
/// `named_nets`'.
pub fn named_nets_renaming(
    spice: &Spice,
    ext: &str,
    named_ext: &str,
) -> Result<(Spice, HashMap<String, String>), Raised> {
    // `dict(_nodes(ext))`: each name once, in its first place, its last
    // location.
    let mut nets: Vec<(String, [String; 3])> = Vec::new();
    let mut net_at: HashMap<String, usize> = HashMap::new();
    for (name, location) in nodes(ext)? {
        match net_at.get(&name) {
            Some(&k) => nets[k].1 = location,
            None => {
                net_at.insert(name.clone(), nets.len());
                nets.push((name, location));
            }
        }
    }
    let mut by_location: HashMap<[String; 3], String> = HashMap::new();
    for (name, location) in nodes(named_ext)? {
        let held = by_location.entry(location).or_insert_with(|| name.clone());
        if *held != name {
            return Err(names_error(format!(
                "nets {held} and {name} are at one place"
            )));
        }
    }
    let mut names_of: HashMap<&str, &str> = HashMap::new();
    for (net, location) in &nets {
        let Some(name) = by_location.get(location) else {
            return Err(names_error(format!(
                "net {net} is not in the extraction with labels"
            )));
        };
        names_of.insert(net, name);
    }
    let mut renamed: HashMap<&str, &str> = HashMap::new();
    for (net, _) in &nets {
        let name = names_of[net.as_str()];
        let held = renamed.entry(name).or_insert(net.as_str());
        if *held != net.as_str() {
            return Err(names_error(format!(
                "two nets are labelled {name}: pieces of it that aren't connected"
            )));
        }
    }
    let mut used: HashSet<&str> = spice.pins.iter().map(String::as_str).collect();
    for card in spice.cards() {
        used.extend(Card::nodes(card));
    }
    let cards: Vec<_> = spice.cards().collect();
    let mut capacitance: HashMap<String, f64> = HashMap::new();
    for (a, b, femtofarads) in net_names::capacitors(&cards)? {
        for node in [a, b] {
            let held = capacitance.entry(node).or_insert(0.0);
            *held += femtofarads;
        }
    }
    let ext_nets: HashSet<String> = net_at.keys().cloned().collect();
    let mut networks: HashMap<&str, Vec<&str>> = HashMap::new();
    for &word in &used {
        if let Some(net) = network(word, &ext_nets)
            && net_at.contains_key(net)
        {
            networks.entry(net).or_default().push(word);
        }
    }
    let mut probed: HashMap<&str, &str> = HashMap::new();
    for (net, nodes) in &networks {
        if used.contains(net) || used.contains(format!("{net}#").as_str()) {
            continue;
        }
        let weight = |node: &str| capacitance.get(node).copied().unwrap_or(0.0);
        let max_weight = (nodes.iter())
            .copied()
            .map(weight)
            .fold(f64::NEG_INFINITY, f64::max);
        let tied = max_weight - max_weight.abs() * 1e-12;
        let most = (nodes.iter())
            .copied()
            .filter(|node| weight(node) >= tied)
            .max();
        if let Some(most) = most {
            probed.insert(most, net);
        }
    }
    let rename = |word: &str| -> String {
        let word = probed.get(word).copied().unwrap_or(word);
        if let Some(name) = names_of.get(bare(word)) {
            return (*name).to_string();
        }
        if let Some(net) = network(word, &ext_nets)
            && let Some(name) = names_of.get(net)
        {
            return format!("{name}{}", &word[net.len()..]);
        }
        word.to_string()
    };
    // Distinct nodes (modulo Magic's trailing `#`) must keep distinct
    // case-insensitive names after renaming: a split net's subnode (`XCTL.n0`)
    // must not collide with another net (`XCTL.n0` or `XCTL.N0`, which SPICE
    // treats as one node) and silently short them.
    let mut ordered_used: Vec<&str> = used.iter().copied().collect();
    ordered_used.sort_unstable();
    let mut by_target: HashMap<String, (&str, String)> = HashMap::with_capacity(ordered_used.len());
    let mut renaming: HashMap<String, String> = HashMap::new();
    for &word in &ordered_used {
        let name = rename(word);
        let key = name.to_ascii_lowercase();
        if let Some((earlier, earlier_name)) = by_target.get(&key) {
            if bare(earlier) != bare(word) {
                return Err(names_error(if *earlier_name == name {
                    format!(
                        "nodes {earlier} and {word} are both named {name}: a resistor network's \
                         node collides with another net"
                    )
                } else {
                    format!(
                        "nodes {earlier} ({earlier_name}) and {word} ({name}) differ only in \
                         case, which SPICE does not distinguish: a resistor network's node \
                         collides with another net"
                    )
                }));
            }
        } else {
            by_target.insert(key, (word, name.clone()));
        }
        if name != word {
            renaming.insert(word.to_string(), name);
        }
    }
    let mut body = Vec::with_capacity(spice.body.len());
    for item in &spice.body {
        let Item::Card(card) = item else {
            body.push(item.clone());
            continue;
        };
        // Its nodes are its words after its name, as many as it has nodes.
        let count = Card::nodes(card).len();
        let mut card = card.clone();
        for (index, word) in card.words.iter_mut().enumerate() {
            if (1..=count).contains(&index) {
                *word = rename(word);
            }
        }
        body.push(Item::Card(card));
    }
    Ok((
        Spice {
            pins: spice.pins.iter().map(|pin| rename(pin)).collect(),
            body,
            ..spice.clone()
        },
        renaming,
    ))
}
